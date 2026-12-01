//! Navigating in space: there is no manual flight. The player right-clicks something in space,
//! a planet, the star or a station, and picks "Move to": the probe flies itself there and holds
//! its station near it, following it along its orbit. The same menu builds a station core in
//! empty space, and opens the building mode on a station.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::probe::Piloting;
use crate::sky::MainCamera;
use crate::station::{ConstructionProgress, Station, StationOrder, StationRequest};
use crate::terrain::Ground;
use crate::{InGame, Screen};

const TEXT: Color = Color::srgb(0.88, 0.92, 1.0);
const ACCENT: Color = Color::srgb(0.35, 0.85, 1.0);

pub struct NavigationPlugin;

impl Plugin for NavigationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), reset)
            .add_systems(
                Update,
                (hover, open_menu, choose, close_menu)
                    .chain()
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

/// Something in space the player can click: what it is called, and how big it is.
#[derive(Component)]
pub struct Clickable {
    pub name: String,
    pub radius: f32,
}

/// What is under the cursor.
#[derive(Resource, Default)]
pub struct Hovered(pub Option<Entity>);

/// Where the probe is flying itself.
#[derive(Resource, Default)]
pub struct Destination {
    pub target: Option<Entity>,
    /// Arrived, and holding station near it.
    pub arrived: bool,
    /// The distance it holds, fixed on arrival: a station that grows while the player builds on
    /// it must not push the probe away.
    pub hold: Option<f64>,
    /// A low orbit, just above the highest ground, rather than the usual one half a radius up.
    pub low: bool,
}

/// How far above a world's highest ground a low orbit passes, metres.
pub const LOW_CLEARANCE: f64 = 15_000.0;

impl Destination {
    /// The radius of the orbit the drive drops the probe into around a body of this radius: half
    /// a radius up for a planet, three radii out for a star.
    pub fn orbit_radius(radius: f64) -> f64 {
        if radius > 1.0e8 {
            radius * 4.0
        } else {
            radius * 1.5
        }
    }
}

#[derive(Component)]
struct ContextMenu;

#[derive(Component, Clone, Copy)]
enum MenuAction {
    MoveTo(Entity),
    LowOrbit(Entity),
    Stop,
    BuildStationHere,
    EnterStation(Entity),
}

fn reset(mut commands: Commands) {
    commands.insert_resource(Hovered::default());
    commands.insert_resource(Destination::default());
}

/// The nearest clickable thing under the cursor. Small and far things are given a little room,
/// so a planet a few pixels wide can still be clicked.
fn hover(
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    things: Query<(Entity, &Clickable, &GlobalTransform)>,
    piloting: Res<Piloting>,
    mut hovered: ResMut<Hovered>,
) {
    let found = (|| {
        if *piloting != Piloting::Structure {
            return None;
        }
        let cursor = windows.single().ok()?.cursor_position()?;
        let (camera, camera_transform) = camera.single().ok()?;
        let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
        things
            .iter()
            .filter_map(|(entity, thing, transform)| {
                let center = transform.translation();
                let along = (center - ray.origin).dot(*ray.direction);
                if along <= 0.0 {
                    return None;
                }
                let miss = (ray.origin + *ray.direction * along).distance(center);
                let reach = thing.radius.max(along * 0.015);
                (miss <= reach).then_some((entity, along))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, _)| entity)
    })();
    if hovered.0 != found {
        hovered.0 = found;
    }
}

fn entry(action: MenuAction, label: String) -> impl Bundle {
    (
        action,
        Button,
        Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        children![(
            Text::new(label),
            TextFont::from_font_size(15.0),
            TextColor(TEXT)
        )],
    )
}

/// Right click: a small menu at the cursor, with what can be done with what is under it.
#[allow(clippy::too_many_arguments)]
fn open_menu(
    mut commands: Commands,
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    hovered: Res<Hovered>,
    destination: Res<Destination>,
    things: Query<(&Clickable, Has<Station>, Has<Ground>)>,
    menus: Query<Entity, With<ContextMenu>>,
    piloting: Res<Piloting>,
    construction: Res<ConstructionProgress>,
) {
    if !buttons.just_pressed(MouseButton::Right) || *piloting != Piloting::Structure {
        return;
    }
    for menu in &menus {
        commands.entity(menu).despawn();
    }
    let Some(cursor) = windows.single().ok().and_then(|w| w.cursor_position()) else {
        return;
    };
    let mut entries = Vec::new();
    match hovered
        .0
        .and_then(|t| things.get(t).ok().map(|thing| (t, thing)))
    {
        Some((target, (thing, is_station, has_ground))) => {
            entries.push((
                MenuAction::MoveTo(target),
                if is_station {
                    format!("Move to {}", thing.name)
                } else {
                    format!("Go into orbit around {}", thing.name)
                },
            ));
            if has_ground {
                entries.push((
                    MenuAction::LowOrbit(target),
                    format!("Go into low orbit around {}", thing.name),
                ));
            }
            if is_station {
                entries.push((
                    MenuAction::EnterStation(target),
                    "Build on this station".to_string(),
                ));
            }
        }
        // Empty space: a station core can be built there, one at a time.
        None if construction.0.is_none() => {
            entries.push((
                MenuAction::BuildStationHere,
                "Build a station core here".to_string(),
            ));
        }
        None => {}
    }
    if destination.target.is_some() {
        entries.push((MenuAction::Stop, "Stop here".to_string()));
    }
    if entries.is_empty() {
        return;
    }
    commands
        .spawn((
            InGame,
            ContextMenu,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(cursor.x + 6.0),
                top: Val::Px(cursor.y + 6.0),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                padding: UiRect::all(Val::Px(3.0)),
                ..default()
            },
            BorderColor::all(ACCENT.with_alpha(0.6)),
            BackgroundColor(Color::srgba(0.03, 0.06, 0.12, 0.92)),
            GlobalZIndex(5),
        ))
        .with_children(|menu| {
            for (action, label) in entries {
                menu.spawn(entry(action, label));
            }
        });
}

fn choose(
    mut commands: Commands,
    mut entries: Query<(&MenuAction, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
    menus: Query<Entity, With<ContextMenu>>,
    mut destination: ResMut<Destination>,
    mut request: ResMut<StationRequest>,
) {
    for (action, interaction, mut background) in &mut entries {
        match interaction {
            Interaction::Pressed => {
                match *action {
                    MenuAction::MoveTo(target) => {
                        *destination = Destination {
                            target: Some(target),
                            ..default()
                        }
                    }
                    MenuAction::LowOrbit(target) => {
                        *destination = Destination {
                            target: Some(target),
                            low: true,
                            ..default()
                        }
                    }
                    MenuAction::Stop => *destination = Destination::default(),
                    MenuAction::BuildStationHere => request.0 = Some(StationOrder::BuildHere),
                    MenuAction::EnterStation(station) => {
                        request.0 = Some(StationOrder::Enter(station))
                    }
                }
                for menu in &menus {
                    commands.entity(menu).despawn();
                }
                return;
            }
            Interaction::Hovered => background.0 = ACCENT.with_alpha(0.25),
            Interaction::None => background.0 = Color::NONE,
        }
    }
}

/// A left click anywhere else, Escape, or leaving the structure closes the menu.
fn close_menu(
    mut commands: Commands,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    piloting: Res<Piloting>,
    entries: Query<&Interaction, With<MenuAction>>,
    menus: Query<Entity, With<ContextMenu>>,
) {
    let over_menu = entries.iter().any(|i| *i != Interaction::None);
    let close = (buttons.just_pressed(MouseButton::Left) && !over_menu)
        || keys.just_pressed(KeyCode::Escape)
        || *piloting != Piloting::Structure;
    if close {
        for menu in &menus {
            commands.entity(menu).despawn();
        }
    }
}
