//! What is drawn over the game: the fade from black on arrival, the wake-up log of a first
//! arrival, the probe's readouts, and the names of the worlds in view.

use bevy::math::DVec3;
use bevy::prelude::*;
use mmo_protocol::{ClientMessage, PlanetKind};

use crate::navigation::{Clickable, Destination, Hovered};
use crate::net::Connection;
use crate::probe::{Core, Piloting, Probe};
use crate::sky::MainCamera;
use crate::space::{
    Gravity, WorldPos, WorldVel, apsides, distance_text, duration_text, speed_text, state, v3,
};
use crate::station::{ConstructionProgress, Station};
use crate::system::{PlanetBody, Star};
use crate::terrain::Ground;
use crate::{InGame, Screen, Session};

const TEXT: Color = Color::srgb(0.85, 0.92, 1.0);
const FAINT: Color = Color::srgb(0.5, 0.6, 0.75);
const ACCENT: Color = Color::srgb(0.35, 0.85, 1.0);
/// The arrow to the structure.
const STRUCTURE_COLOR: Color = Color::srgb(1.0, 0.72, 0.3);
const LIFE: Color = Color::srgb(0.5, 1.0, 0.6);

/// The wake-up log of a first arrival: each line, when it appears and for how long.
const WAKE_UP: &[(f32, f32, &str)] = &[
    (2.0, 4.5, "...signal. Systems waking."),
    (
        7.0,
        5.0,
        "Cruise phase complete. Time in transit: 41,206 years.",
    ),
    (
        12.5,
        5.0,
        "Origin: beyond the edge of any map you will ever read.",
    ),
    (18.0, 5.5, "Destination reached. A young star. Unclaimed."),
    (
        24.0,
        6.0,
        "Primary directive: find a world where life can take root. Deliver the payload.",
    ),
    (
        30.5,
        5.5,
        "Until then, this system is yours. Build. Explore. Take your time.",
    ),
];
/// How long the screen takes to come out of black: the long fade of a first arrival, a short
/// one when coming back.
const FIRST_FADE: f32 = 5.0;
const RETURN_FADE: f32 = 1.2;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        // After the system is spawned: there is a label for each of its planets.
        app.add_systems(
            OnEnter(Screen::Playing),
            spawn_hud.after(crate::system::spawn_system),
        )
        .add_systems(
            Update,
            (
                fade_in,
                wake_up_log,
                readouts,
                label_new_bodies,
                planet_labels,
                show_mode,
                point_to_structure,
            )
                .run_if(in_state(Screen::Playing)),
        );
    }
}

#[derive(Component)]
struct Fade;
#[derive(Component)]
struct WakeLine;
#[derive(Component)]
struct Readout;
#[derive(Component)]
struct Nearest;
#[derive(Component)]
struct Speed;
/// What the player flies, and the keys for it.
#[derive(Component)]
struct ModeLine;
#[derive(Component)]
struct Hint;
/// While the core is out: an arrow on a circle around the middle of the screen, always pointing
/// to the structure, and how far it is.
#[derive(Component)]
struct StructurePointer;
#[derive(Component)]
struct StructurePointerLabel;
#[derive(Component)]
struct PlanetLabel {
    body: Entity,
    color: Color,
}

/// Whether the server was told the wake-up log was seen.
#[derive(Resource)]
struct WakeUpDone(bool);

/// The shadow under every line of the HUD, so it reads over a bright world as over black space.
const SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.9);

fn text(value: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont::from_font_size(size),
        TextColor(color),
        TextShadow {
            offset: Vec2::splat(1.5),
            color: SHADOW,
        },
    )
}

fn spawn_hud(mut commands: Commands, session: Res<Session>) {
    let w = &session.welcome;
    commands.insert_resource(WakeUpDone(!w.first_arrival));

    // Top left: who and where.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(18.0),
            top: Val::Px(14.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        },
        children![
            text(
                format!("PROBE {}", session.name.to_uppercase()),
                20.0,
                ACCENT
            ),
            text(format!("Galaxy  {}", w.galaxy.name), 14.0, TEXT),
            text(
                format!("System  {}  (home #{})", w.home.name, w.home.index + 1),
                14.0,
                TEXT
            ),
            text(
                format!(
                    "{} probe(s) woken in this galaxy. The nearest is light years away.",
                    w.probes_in_galaxy
                ),
                12.0,
                FAINT
            ),
        ],
    ));

    // Top right: the directive.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(18.0),
            top: Val::Px(14.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::End,
            row_gap: Val::Px(3.0),
            ..default()
        },
        children![
            text("PRIMARY DIRECTIVE", 12.0, FAINT),
            text("Find a world where life can take root", 15.0, LIFE),
            text("Payload: dormant, intact", 12.0, FAINT),
            (Nearest, text("", 13.0, TEXT)),
        ],
    ));

    // Bottom: speed and controls.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(10.0),
            bottom: Val::Px(8.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            ..default()
        },
        // A veil behind the readouts: they sit where a world near by often fills the view.
        BackgroundColor(Color::srgba(0.0, 0.02, 0.05, 0.72)),
        children![
            (ModeLine, text("", 14.0, ACCENT)),
            (Speed, Readout, text("", 18.0, TEXT)),
            (Hint, text("", 12.0, FAINT)),
        ],
    ));

    commands.spawn((
        InGame,
        StructurePointer,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(56.0),
            height: Val::Px(56.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        UiTransform::default(),
        Visibility::Hidden,
        children![text(">", 50.0, STRUCTURE_COLOR)],
    ));
    commands.spawn((
        InGame,
        StructurePointerLabel,
        Node {
            position_type: PositionType::Absolute,
            ..default()
        },
        text("", 12.0, STRUCTURE_COLOR),
        Visibility::Hidden,
    ));

    // The wake-up log, low in the middle.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            bottom: Val::Percent(22.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(WakeLine, text("", 22.0, TEXT.with_alpha(0.0)))],
    ));

    // Black over everything, fading away.
    commands.spawn((
        InGame,
        Fade,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(10),
    ));
}

fn since_arrival(time: &Time, session: &Session) -> f32 {
    (time.elapsed_secs_f64() - session.started) as f32
}

fn fade_in(
    time: Res<Time>,
    session: Res<Session>,
    mut fade: Query<(&mut BackgroundColor, &mut Visibility), With<Fade>>,
) {
    let length = if session.welcome.first_arrival {
        FIRST_FADE
    } else {
        RETURN_FADE
    };
    let t = (since_arrival(&time, &session) / length).clamp(0.0, 1.0);
    for (mut color, mut visibility) in &mut fade {
        // Slow at first, as eyes adjusting.
        color.0 = Color::BLACK.with_alpha(1.0 - t * t * (3.0 - 2.0 * t));
        if t >= 1.0 {
            *visibility = Visibility::Hidden;
        }
    }
}

fn wake_up_log(
    time: Res<Time>,
    session: Res<Session>,
    mut done: ResMut<WakeUpDone>,
    connection: Option<Res<Connection>>,
    mut lines: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<WakeLine>>,
) {
    if !session.welcome.first_arrival {
        return;
    }
    let t = since_arrival(&time, &session);
    let Ok((mut text, mut color, mut shadow)) = lines.single_mut() else {
        return;
    };
    let current = WAKE_UP
        .iter()
        .find(|(start, length, _)| t >= *start && t < start + length);
    match current {
        Some((start, length, line)) => {
            if text.0 != *line {
                text.0 = line.to_string();
            }
            let local = t - start;
            let alpha = (local / 0.8)
                .min(1.0)
                .min((length - local) / 0.8)
                .clamp(0.0, 1.0);
            color.0 = TEXT.with_alpha(alpha);
            shadow.color = SHADOW.with_alpha(SHADOW.alpha() * alpha);
        }
        None => {
            color.0 = TEXT.with_alpha(0.0);
            shadow.color = SHADOW.with_alpha(0.0);
        }
    }
    let (last_start, last_length, _) = WAKE_UP[WAKE_UP.len() - 1];
    if !done.0 && t > last_start + last_length {
        done.0 = true;
        if let Some(connection) = connection {
            connection.send(ClientMessage::IntroSeen);
        }
    }
}

#[allow(clippy::type_complexity)]
fn readouts(
    time: Res<Time>,
    session: Res<Session>,
    probe: Query<(&WorldPos, &WorldVel), With<Probe>>,
    planets: Query<(
        &PlanetBody,
        &WorldPos,
        &WorldVel,
        &Gravity,
        Option<&Ground>,
        &Transform,
    )>,
    stars: Query<(&Clickable, &Gravity), With<Star>>,
    mut speed: Query<&mut Text, (With<Speed>, Without<Nearest>)>,
    mut nearest: Query<&mut Text, (With<Nearest>, Without<Speed>)>,
) {
    let Ok((position, velocity)) = probe.single() else {
        return;
    };
    let now = session.universe_time(&time);
    // Speed and orbit around the body whose gravity rules here.
    let ruling = session.welcome.home.dominant(v3(position.0), now);
    let around = ruling
        .and_then(|i| planets.iter().find(|(p, ..)| p.1 == i))
        .map(|(p, at, v, g, ground, turn)| {
            // Above the ground under the probe where there is ground, above the sea on a sea.
            let below = ground.map(|ground| {
                ground.height(turn.rotation.as_dquat().inverse() * (position.0 - at.0))
            });
            (p.0.name.clone(), at.0, v.0, *g, below)
        })
        .or_else(|| {
            stars
                .single()
                .ok()
                .map(|(c, g)| (c.name.clone(), DVec3::ZERO, DVec3::ZERO, *g, None))
        });
    if let (Ok(mut text), Some((name, at, body_velocity, gravity, below))) =
        (speed.single_mut(), around)
    {
        let relative = state(position.0 - at, velocity.0 - body_velocity);
        let altitude = (position.0 - at).length() - gravity.radius - below.unwrap_or(0.0);
        let orbit = match apsides(&relative, gravity.mu) {
            (periapsis, Some(apoapsis)) => format!(
                "orbit {} - {}, {}",
                distance_text(periapsis - gravity.radius),
                distance_text(apoapsis - gravity.radius),
                duration_text(mmo_protocol::orbit::period(&relative, gravity.mu).unwrap_or(0.0))
            ),
            (_, None) => "escaping".to_string(),
        };
        text.0 = format!(
            "{} around {name}   |   altitude {}   |   {orbit}",
            speed_text((velocity.0 - body_velocity).length()),
            distance_text(altitude),
        );
    }
    let closest = planets
        .iter()
        .map(|(p, at, ..)| (p, (at.0 - position.0).length() - p.0.radius))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let (Ok(mut text), Some((planet, distance))) = (nearest.single_mut(), closest) {
        text.0 = format!(
            "Nearest world: {} ({})  {}",
            planet.0.name,
            planet.0.kind.label(),
            distance_text(distance)
        );
    }
}

/// The labels follow their bodies on screen. The one under the cursor, and the destination,
/// light up.
#[allow(clippy::type_complexity)]
fn planet_labels(
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    bodies: Query<(&Clickable, &GlobalTransform)>,
    probe: Query<&Transform, With<Probe>>,
    hovered: Res<Hovered>,
    destination: Res<Destination>,
    piloting: Res<Piloting>,
    mut labels: Query<(
        &PlanetLabel,
        &mut Node,
        &mut Visibility,
        &mut Text,
        &mut TextColor,
    )>,
) {
    let (Ok((camera, camera_transform)), Ok(probe)) = (camera.single(), probe.single()) else {
        return;
    };
    for (label, mut node, mut visibility, mut text, mut color) in &mut labels {
        // Building, the labels of space would only clutter the view.
        if matches!(*piloting, Piloting::Building(_)) {
            *visibility = Visibility::Hidden;
            continue;
        }
        let Ok((body, transform)) = bodies.get(label.body) else {
            continue;
        };
        // Above the body as the camera sees it: there is no other above.
        let top = transform.translation() + camera_transform.up() * body.radius * 1.3;
        let in_front = camera_transform
            .forward()
            .dot(top - camera_transform.translation())
            > 0.0;
        match camera.world_to_viewport(camera_transform, top) {
            Ok(at) if in_front => {
                *visibility = Visibility::Inherited;
                node.left = Val::Px(at.x - 40.0);
                node.top = Val::Px(at.y - 22.0);
                let distance =
                    probe.translation.distance(transform.translation()) as f64 - body.radius as f64;
                let heading = destination.target == Some(label.body);
                let wanted = format!(
                    "{}{}  {}",
                    if heading { "> " } else { "" },
                    body.name,
                    distance_text(distance)
                );
                if text.0 != wanted {
                    text.0 = wanted;
                }
                let lit = heading || hovered.0 == Some(label.body);
                let wanted_color = if lit { ACCENT } else { label.color };
                if color.0 != wanted_color {
                    color.0 = wanted_color;
                }
            }
            _ => *visibility = Visibility::Hidden,
        }
    }
}

const BUILD_KEYS: &str = "Left click: place a block   |   right click: take it off   |   right drag: turn   |   ZQSD (WASD), Space/R, Ctrl/F: move   |   wheel zoom   |   Esc or Tab: leave";
const STRUCTURE_KEYS: &str = "Right-click a body: go into orbit around it   |   right-click empty space: build a station core   |   left drag to look   |   A/E (Q/E) roll   |   wheel zoom   |   Tab core";
const CORE_KEYS: &str = "ZQSD (WASD) move where you look   |   Space or R up, Ctrl or F down (as on screen)   |   Shift faster   |   left drag to look   |   wheel zoom   |   Tab back into the structure";

#[allow(clippy::too_many_arguments)]
fn show_mode(
    piloting: Res<Piloting>,
    destination: Res<Destination>,
    bodies: Query<(&Clickable, &Transform)>,
    cores: Query<&Core>,
    probe: Query<&Transform, With<Probe>>,
    core_transforms: Query<&Transform, With<Core>>,
    mut lines: Query<&mut Text, (With<ModeLine>, Without<Hint>)>,
    mut hints: Query<&mut Text, (With<Hint>, Without<ModeLine>)>,
    construction: Res<ConstructionProgress>,
    stations: Query<&Station>,
) {
    let (Ok(mut line), Ok(mut hint)) = (lines.single_mut(), hints.single_mut()) else {
        return;
    };
    let wanted_line = match *piloting {
        Piloting::Structure => {
            let course = match destination.target.and_then(|t| bodies.get(t).ok()) {
                _ if construction.0.is_some() => format!(
                    "building a station core: {:.0}%",
                    construction.0.unwrap_or(0.0) * 100.0
                ),
                Some((body, _)) if destination.arrived => {
                    format!("arrived at {}", body.name)
                }
                Some((body, at)) => {
                    let distance = probe
                        .single()
                        .map(|p| p.translation.distance(at.translation) as f64 - body.radius as f64)
                        .unwrap_or(0.0);
                    format!(
                        "drive engaged to {}, {}",
                        body.name,
                        distance_text(distance)
                    )
                }
                None => "free fall: right-click a body to go into orbit around it".to_string(),
            };
            let core = match cores.single().map(|c| c.state) {
                Ok(crate::probe::CoreState::Returning) => "  -  core returning",
                _ => "",
            };
            format!("STRUCTURE  -  {course}{core}")
        }
        Piloting::Core => {
            let distance = match (probe.single(), core_transforms.single()) {
                (Ok(p), Ok(c)) => p.translation.distance(c.translation),
                _ => 0.0,
            };
            format!("CORE  -  {distance:.0} m from the structure")
        }
        Piloting::Building(station) => {
            let blocks = stations.get(station).map_or(0, |s| s.cells.len());
            format!("CONSTRUCTION  -  station core, {blocks} block(s)")
        }
    };
    if line.0 != wanted_line {
        line.0 = wanted_line;
    }
    let wanted_hint = match *piloting {
        Piloting::Structure => STRUCTURE_KEYS,
        Piloting::Core => CORE_KEYS,
        Piloting::Building(_) => BUILD_KEYS,
    };
    if hint.0 != wanted_hint {
        hint.0 = wanted_hint.to_string();
    }
}

/// Places the arrow to the structure: on a circle around the middle of the screen, on the side
/// where the structure is, turned toward it. Behind the camera, it still points the shortest way
/// round.
#[allow(clippy::type_complexity)]
fn point_to_structure(
    piloting: Res<Piloting>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    probe: Query<&GlobalTransform, With<Probe>>,
    cores: Query<&GlobalTransform, With<Core>>,
    mut pointers: Query<
        (&mut Node, &mut UiTransform, &mut Visibility),
        (With<StructurePointer>, Without<StructurePointerLabel>),
    >,
    mut labels: Query<
        (&mut Node, &mut Text, &mut Visibility),
        (With<StructurePointerLabel>, Without<StructurePointer>),
    >,
) {
    let (
        Ok((mut node, mut transform, mut visibility)),
        Ok((mut label_node, mut label, mut label_visibility)),
    ) = (pointers.single_mut(), labels.single_mut())
    else {
        return;
    };
    let shown = (|| {
        if *piloting != Piloting::Core {
            return None;
        }
        let window = windows.single().ok()?;
        let camera = camera.single().ok()?;
        let structure = probe.single().ok()?.translation();
        let core = cores.single().ok()?.translation();
        // The structure's direction as the camera sees it: x right, y up, z toward the viewer.
        let seen = camera.rotation().inverse() * (structure - camera.translation());
        let mut across = Vec2::new(seen.x, -seen.y);
        if across.length() < 1e-3 {
            across = Vec2::new(0.0, 1.0);
        }
        let direction = across.normalize();
        let size = Vec2::new(window.width(), window.height());
        let at = size / 2.0 + direction * size.min_element() * 0.3;
        Some((at, direction, core.distance(structure)))
    })();
    match shown {
        Some((at, direction, distance)) => {
            *visibility = Visibility::Inherited;
            *label_visibility = Visibility::Inherited;
            node.left = Val::Px(at.x - 28.0);
            node.top = Val::Px(at.y - 28.0);
            transform.rotation = Rot2::radians(direction.y.atan2(direction.x));
            label_node.left = Val::Px(at.x - 40.0);
            label_node.top = Val::Px(at.y + 28.0);
            let wanted = format!("structure  {distance:.0} m");
            if label.0 != wanted {
                label.0 = wanted;
            }
        }
        None => {
            *visibility = Visibility::Hidden;
            *label_visibility = Visibility::Hidden;
        }
    }
}

/// A label over every body that can be clicked, as soon as it appears: the viable world's in the
/// color of life, stations in the color of the structure.
#[allow(clippy::type_complexity)]
fn label_new_bodies(
    mut commands: Commands,
    bodies: Query<(Entity, &Clickable, Option<&PlanetBody>, Has<Station>), Added<Clickable>>,
) {
    for (entity, body, planet, station) in &bodies {
        let color = match planet {
            Some(planet) if planet.0.kind == PlanetKind::Viable => LIFE,
            Some(_) => FAINT,
            None if station => STRUCTURE_COLOR,
            None => TEXT,
        };
        commands.spawn((
            InGame,
            PlanetLabel {
                body: entity,
                color,
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            text(body.name.clone(), 13.0, color),
            Visibility::Hidden,
        ));
    }
}
