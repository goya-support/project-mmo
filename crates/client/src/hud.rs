//! What is drawn over the view: who and where the player is, the objective's message on arrival,
//! a marker on where the quest leads, the journal (its button, its discreet notice when a quest is
//! added, its panel), and the controls.

use bevy::prelude::*;

use crate::journal::Journal;
use crate::player::Player;
use crate::sky::MainCamera;
use crate::station::Station;
use crate::{InGame, Screen, Session};

const ACCENT: Color = Color::srgb(0.35, 0.85, 1.0);
const TEXT: Color = Color::srgb(0.88, 0.92, 1.0);
const FAINT: Color = Color::srgb(0.55, 0.62, 0.75);
const DONE: Color = Color::srgb(0.45, 0.95, 0.6);
const SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.9);

/// The objective's message: shown at once, then gone within a few seconds.
const OBJECTIVE_HOLD: f64 = 2.5;
const OBJECTIVE_FADE: f64 = 1.2;
/// The journal's notice of a new quest.
const NOTICE_HOLD: f64 = 3.0;
const NOTICE_FADE: f64 = 1.5;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), spawn_hud)
            .add_systems(
                Update,
                (
                    fade_in,
                    objective_message,
                    journal_notice,
                    journal_button,
                    journal_panel,
                    quest_done_message,
                )
                    .run_if(in_state(Screen::Playing)),
            )
            .add_systems(
                PostUpdate,
                waypoint
                    .after(bevy::transform::TransformSystems::Propagate)
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

#[derive(Component)]
struct Fade;
#[derive(Component)]
struct Objective;
#[derive(Component)]
struct Notice;
#[derive(Component)]
struct JournalButton;
#[derive(Component)]
struct JournalPanel;
#[derive(Component)]
struct JournalText;
#[derive(Component)]
struct DoneMessage;
#[derive(Component)]
struct Waypoint;
#[derive(Component)]
struct WaypointLabel;
/// The line that says how to play, at the bottom left: the keys, or the fingers once the screen
/// has been touched (crate::touch).
#[derive(Component)]
pub struct ControlsHint;
/// The journal button's text, without its key once the screen has been touched.
#[derive(Component)]
pub struct JournalLabel;

const KEYS_HINT: &str = "ZQSD (WASD) se déplacer   ·   Maj courir   ·   Espace sauter   ·   clic : la souris tourne la vue, Échap la rend   ·   molette distance   ·   J journal";
pub const TOUCH_HINT: &str =
    "Glissez à gauche pour marcher, plus loin pour courir   ·   à droite pour tourner la vue";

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
            text(session.name.clone(), 20.0, ACCENT),
            text(
                "Éternelle Rencontre  ·  point de Lagrange L2 Soleil–Terre",
                14.0,
                TEXT
            ),
            text(
                match session.welcome.players {
                    1 => "Vous êtes le premier à bord".to_string(),
                    n => format!("{n} personnes sont passées à bord"),
                },
                12.0,
                FAINT
            ),
        ],
    ));

    // Middle: the objective, on arrival.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            top: Val::Percent(30.0),
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(Val::Px(16.0)),
            ..default()
        },
        children![(
            Objective,
            text("", 30.0, TEXT.with_alpha(0.0)),
            TextLayout::justify(Justify::Center),
        )],
    ));
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            top: Val::Percent(38.0),
            justify_content: JustifyContent::Center,
            padding: UiRect::horizontal(Val::Px(16.0)),
            ..default()
        },
        children![(
            DoneMessage,
            text("", 24.0, DONE.with_alpha(0.0)),
            TextLayout::justify(Justify::Center),
        )],
    ));

    // Bottom right: the journal's button, and its notice beside it.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(16.0),
            bottom: Val::Px(14.0),
            column_gap: Val::Px(12.0),
            align_items: AlignItems::Center,
            ..default()
        },
        children![
            (Notice, text("", 12.0, FAINT.with_alpha(0.0))),
            (
                JournalButton,
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    ..default()
                },
                BorderColor::all(ACCENT.with_alpha(0.5)),
                BackgroundColor(Color::srgba(0.02, 0.05, 0.1, 0.75)),
                children![(JournalLabel, text("Journal  [J]", 14.0, TEXT))],
            ),
        ],
    ));

    // The journal's panel, hidden until opened.
    commands.spawn((
        InGame,
        JournalPanel,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(16.0),
            bottom: Val::Px(56.0),
            width: Val::Px(380.0),
            // A phone held upright is narrower than the panel.
            max_width: Val::Vw(90.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(14.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..default()
        },
        BorderColor::all(ACCENT.with_alpha(0.5)),
        BackgroundColor(Color::srgba(0.02, 0.05, 0.1, 0.9)),
        Visibility::Hidden,
        GlobalZIndex(4),
        children![
            text("JOURNAL", 13.0, FAINT),
            (JournalText, text("", 14.0, TEXT)),
        ],
    ));

    // Bottom left: the controls.
    commands.spawn((
        InGame,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(18.0),
            bottom: Val::Px(14.0),
            // On a narrow screen, short of the journal's button.
            max_width: Val::Percent(62.0),
            ..default()
        },
        children![(ControlsHint, text(KEYS_HINT, 12.0, FAINT))],
    ));

    // The quest's marker, placed on screen each frame.
    commands.spawn((
        InGame,
        Waypoint,
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        Visibility::Hidden,
        children![text("◆", 22.0, DONE), (WaypointLabel, text("", 13.0, DONE)),],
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

fn since_arrival(time: &Time, session: &Session) -> f64 {
    time.elapsed_secs_f64() - session.started
}

/// Visible, then fading out: 1 until `hold`, down to 0 at `hold + fade`.
fn fading(t: f64, hold: f64, fade: f64) -> f32 {
    (1.0 - (t - hold) / fade).clamp(0.0, 1.0) as f32
}

fn fade_in(
    time: Res<Time>,
    session: Res<Session>,
    mut fade: Query<(&mut BackgroundColor, &mut Visibility), With<Fade>>,
) {
    let Ok((mut color, mut visibility)) = fade.single_mut() else {
        return;
    };
    let alpha = 1.0 - (since_arrival(&time, &session) / 0.8).clamp(0.0, 1.0) as f32;
    color.0 = Color::BLACK.with_alpha(alpha);
    if alpha <= 0.0 {
        *visibility = Visibility::Hidden;
    }
}

/// "Rejoignez votre vaisseau sur le spatioport", at once, briefly: the player can move all along.
fn objective_message(
    time: Res<Time>,
    journal: Option<Res<Journal>>,
    mut texts: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<Objective>>,
) {
    let (Some(journal), Ok((mut text, mut color, mut shadow))) = (journal, texts.single_mut())
    else {
        return;
    };
    let Some(added) = journal.added_at else {
        return;
    };
    let t = time.elapsed_secs_f64() - added;
    let alpha = fading(t, OBJECTIVE_HOLD, OBJECTIVE_FADE);
    if text.0.is_empty() && alpha > 0.0 {
        text.0 = "Rejoignez votre vaisseau sur le spatioport".to_string();
    }
    color.0 = TEXT.with_alpha(alpha);
    shadow.color = SHADOW.with_alpha(0.9 * alpha);
}

/// "Une quête a été ajoutée", small, beside the journal's button.
fn journal_notice(
    time: Res<Time>,
    journal: Option<Res<Journal>>,
    mut texts: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<Notice>>,
) {
    let (Some(journal), Ok((mut text, mut color, mut shadow))) = (journal, texts.single_mut())
    else {
        return;
    };
    let Some(added) = journal.added_at else {
        return;
    };
    let t = time.elapsed_secs_f64() - added;
    let alpha = fading(t, NOTICE_HOLD, NOTICE_FADE);
    if text.0.is_empty() {
        text.0 = "Une quête a été ajoutée".to_string();
    }
    color.0 = ACCENT.with_alpha(alpha * 0.85);
    shadow.color = SHADOW.with_alpha(0.9 * alpha);
}

#[allow(clippy::type_complexity)]
fn journal_button(
    keys: Res<ButtonInput<KeyCode>>,
    journal: Option<ResMut<Journal>>,
    mut buttons: Query<
        (&Interaction, &mut BackgroundColor),
        (With<JournalButton>, Changed<Interaction>),
    >,
) {
    let Some(mut journal) = journal else {
        return;
    };
    if keys.just_pressed(KeyCode::KeyJ) {
        journal.open = !journal.open;
    }
    for (interaction, mut background) in &mut buttons {
        match interaction {
            Interaction::Pressed => journal.open = !journal.open,
            Interaction::Hovered => background.0 = ACCENT.with_alpha(0.25),
            Interaction::None => background.0 = Color::srgba(0.02, 0.05, 0.1, 0.75),
        }
    }
}

fn journal_panel(
    journal: Option<Res<Journal>>,
    mut panels: Query<&mut Visibility, With<JournalPanel>>,
    mut texts: Query<&mut Text, With<JournalText>>,
) {
    let (Some(journal), Ok(mut panel), Ok(mut text)) =
        (journal, panels.single_mut(), texts.single_mut())
    else {
        return;
    };
    panel.set_if_neq(if journal.open {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let wanted = journal
        .quests
        .iter()
        .map(|q| {
            format!(
                "{} {}\n{}",
                if q.done { "✓" } else { "•" },
                q.title,
                if q.done { "Accomplie." } else { q.description }
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.0 != wanted {
        text.0 = wanted;
    }
}

fn quest_done_message(
    time: Res<Time>,
    journal: Option<Res<Journal>>,
    mut texts: Query<(&mut Text, &mut TextColor, &mut TextShadow), With<DoneMessage>>,
) {
    let (Some(journal), Ok((mut text, mut color, mut shadow))) = (journal, texts.single_mut())
    else {
        return;
    };
    let Some((at, title)) = journal.done_at else {
        return;
    };
    let alpha = fading(time.elapsed_secs_f64() - at, 3.0, 1.5);
    let wanted = format!("Quête accomplie : {title}");
    if text.0 != wanted {
        text.0 = wanted;
    }
    color.0 = DONE.with_alpha(alpha);
    shadow.color = SHADOW.with_alpha(0.9 * alpha);
}

/// The marker on where the active quest leads, with its distance; kept at the screen's edge when
/// the place is off screen or behind.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn waypoint(
    time: Res<Time>,
    journal: Option<Res<Journal>>,
    windows: Query<&Window>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    stations: Query<&GlobalTransform, With<Station>>,
    players: Query<&Transform, With<Player>>,
    mut markers: Query<(&mut Node, &mut Visibility), With<Waypoint>>,
    mut labels: Query<&mut Text, With<WaypointLabel>>,
) {
    let (Ok((mut node, mut visibility)), Ok(mut label)) =
        (markers.single_mut(), labels.single_mut())
    else {
        return;
    };
    let target = journal
        .as_ref()
        .and_then(|j| j.active())
        .and_then(|q| q.target);
    let (Some(target), Ok((camera, eye)), Ok(station), Ok(player), Ok(window)) = (
        target,
        camera.single(),
        stations.single(),
        players.single(),
        windows.single(),
    ) else {
        *visibility = Visibility::Hidden;
        return;
    };
    // Not while the objective's message is up: they would overlap.
    let message_up = journal
        .as_ref()
        .and_then(|j| j.added_at)
        .is_some_and(|added| {
            time.elapsed_secs_f64() - added < OBJECTIVE_HOLD + OBJECTIVE_FADE * 0.5
        });
    *visibility = if message_up {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    let world = station.transform_point(target + Vec3::Y * 1.5);
    let size = window.size();
    let ahead = eye.forward().dot(world - eye.translation()) > 0.0;
    let mut at = camera.world_to_viewport(eye, world).unwrap_or(size / 2.0);
    if !ahead {
        // Behind: mirrored, and pushed to the bottom edge.
        at = Vec2::new(size.x - at.x, size.y);
    }
    // Kept inside the screen, clear of the lines along its top and bottom.
    at = at.clamp(Vec2::new(85.0, 110.0), size - Vec2::new(85.0, 70.0));
    node.left = Val::Px(at.x - 120.0);
    node.top = Val::Px(at.y - 14.0);
    node.width = Val::Px(240.0);
    let distance = player.translation.distance(target);
    let wanted = format!("Votre vaisseau  {distance:.0} m");
    if label.0 != wanted {
        label.0 = wanted;
    }
}
