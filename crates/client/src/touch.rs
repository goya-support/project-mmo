//! Playing on a phone or a tablet: touch controls beside the keyboard and the mouse.
//!
//! A finger put down on the left half of the screen is a stick: where it slides from where it
//! landed is where the person walks, and past the stick's edge they run. A finger on the right
//! half turns the view. A round button jumps. The buttons of the interface (the journal) keep
//! their own taps. The controls show once the screen has been touched, or from the start on a
//! device whose main pointer is a finger.

use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use crate::player::CameraRig;
use crate::{InGame, Screen};

/// How far the stick's finger goes, in logical pixels, for a full walk; past it, a run.
const STICK_RADIUS: f32 = 56.0;
const KNOB: f32 = 48.0;
const JUMP_SIZE: f32 = 78.0;
/// Radians of view per logical pixel a finger slides.
const LOOK_SENSITIVITY: f32 = 0.006;

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TouchControls {
            used: touch_first(),
            ..default()
        })
        .add_systems(OnEnter(Screen::Playing), spawn_controls)
        .add_systems(OnExit(Screen::Playing), reset)
        .add_systems(
            Update,
            (read_touches, show_controls)
                .chain()
                .in_set(TouchInput)
                .run_if(in_state(Screen::Playing)),
        );
    }
}

/// Reading the fingers, before the walk and the view use what they ask for.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TouchInput;

/// What the fingers ask for this frame.
#[derive(Resource, Default)]
pub struct TouchControls {
    /// The screen has been touched (or the device is a touch one): the controls show.
    pub used: bool,
    /// Where to walk, on the screen's axes (x to the right, y up), at most 1 long.
    pub walk: Vec2,
    pub running: bool,
    /// The jump button was touched this frame.
    pub jump: bool,
    /// The stick's finger and where it landed.
    stick: Option<(u64, Vec2)>,
    /// The view's finger and where it was last frame.
    look: Option<(u64, Vec2)>,
}

#[derive(Component)]
struct StickBase;

#[derive(Component)]
struct StickKnob;

#[derive(Component)]
struct JumpButton;

/// A phone or a tablet: the page's main pointer is a finger.
#[cfg(target_arch = "wasm32")]
pub fn touch_first() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(pointer: coarse)").ok().flatten())
        .is_some_and(|query| query.matches())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn touch_first() -> bool {
    false
}

fn reset(mut controls: ResMut<TouchControls>) {
    let used = controls.used;
    *controls = TouchControls { used, ..default() };
}

fn spawn_controls(mut commands: Commands) {
    let ring = Color::srgba(0.35, 0.84, 1.0, 0.45);
    commands.spawn((
        InGame,
        StickBase,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(STICK_RADIUS * 2.0),
            height: Val::Px(STICK_RADIUS * 2.0),
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(ring),
        BackgroundColor(Color::srgba(0.02, 0.05, 0.1, 0.25)),
        Visibility::Hidden,
        GlobalZIndex(3),
    ));
    commands.spawn((
        InGame,
        StickKnob,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(KNOB),
            height: Val::Px(KNOB),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(ring),
        Visibility::Hidden,
        GlobalZIndex(3),
    ));
    // Above the journal's button, in reach of the right thumb.
    commands.spawn((
        InGame,
        JumpButton,
        Button,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(22.0),
            bottom: Val::Px(74.0),
            width: Val::Px(JUMP_SIZE),
            height: Val::Px(JUMP_SIZE),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(ring),
        BackgroundColor(Color::srgba(0.02, 0.05, 0.1, 0.55)),
        Visibility::Hidden,
        children![(
            Text::new("Sauter"),
            TextFont::from_font_size(14.0),
            TextColor(Color::srgb(0.88, 0.92, 1.0)),
        )],
    ));
}

#[allow(clippy::type_complexity)]
fn read_touches(
    touches: Res<Touches>,
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Has<JumpButton>,
        ),
        With<Button>,
    >,
    mut controls: ResMut<TouchControls>,
    rig: Option<ResMut<CameraRig>>,
) {
    let (Ok(window), Some(mut rig)) = (windows.single(), rig) else {
        return;
    };
    controls.jump = false;
    if touches.any_just_pressed() && !controls.used {
        controls.used = true;
    }

    for touch in touches.iter_just_pressed() {
        let at = touch.position();
        // A button under the finger takes the touch: the jump here, the others by their own
        // `Interaction`.
        let physical = at * window.scale_factor();
        let button = buttons.iter().find(|(node, transform, visible, _)| {
            visible.get() && node.contains_point(**transform, physical)
        });
        if let Some((.., jump)) = button {
            controls.jump |= jump;
            continue;
        }
        if at.x < window.width() / 2.0 {
            if controls.stick.is_none() {
                controls.stick = Some((touch.id(), at));
            }
        } else if controls.look.is_none() {
            controls.look = Some((touch.id(), at));
        }
    }

    controls.walk = Vec2::ZERO;
    controls.running = false;
    if let Some((id, origin)) = controls.stick {
        match touches.get_pressed(id) {
            Some(touch) => {
                let slide = touch.position() - origin;
                let reach = slide.length() / STICK_RADIUS;
                controls.walk = Vec2::new(slide.x, -slide.y).normalize_or_zero() * reach.min(1.0);
                controls.running = reach > 1.15;
            }
            None => controls.stick = None,
        }
    }

    if let Some((id, last)) = controls.look {
        match touches.get_pressed(id) {
            Some(touch) => {
                let slide = touch.position() - last;
                rig.yaw -= slide.x * LOOK_SENSITIVITY;
                rig.pitch = (rig.pitch - slide.y * LOOK_SENSITIVITY).clamp(-1.3, 0.9);
                controls.look = Some((id, touch.position()));
            }
            None => controls.look = None,
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_controls(
    controls: Res<TouchControls>,
    touches: Res<Touches>,
    mut bases: Query<
        (&mut Node, &mut Visibility),
        (With<StickBase>, Without<StickKnob>, Without<JumpButton>),
    >,
    mut knobs: Query<
        (&mut Node, &mut Visibility),
        (With<StickKnob>, Without<StickBase>, Without<JumpButton>),
    >,
    mut jumps: Query<&mut Visibility, (With<JumpButton>, Without<StickBase>, Without<StickKnob>)>,
    mut texts: Query<
        (&mut Text, Has<crate::hud::JournalLabel>),
        Or<(
            With<crate::hud::ControlsHint>,
            With<crate::hud::JournalLabel>,
        )>,
    >,
    journal: Option<Res<crate::journal::Journal>>,
) {
    let stick = controls
        .stick
        .and_then(|(id, origin)| Some((origin, touches.get_pressed(id)?.position())));
    let shown = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (mut node, mut visibility) in &mut bases {
        visibility.set_if_neq(shown(stick.is_some()));
        if let Some((origin, _)) = stick {
            node.left = Val::Px(origin.x - STICK_RADIUS);
            node.top = Val::Px(origin.y - STICK_RADIUS);
        }
    }
    for (mut node, mut visibility) in &mut knobs {
        visibility.set_if_neq(shown(stick.is_some()));
        if let Some((origin, at)) = stick {
            let knob = origin + (at - origin).clamp_length_max(STICK_RADIUS);
            node.left = Val::Px(knob.x - KNOB / 2.0);
            node.top = Val::Px(knob.y - KNOB / 2.0);
        }
    }
    // Hidden under the journal's panel while it is open, where it would take its taps.
    let journal_open = journal.is_some_and(|j| j.open);
    for mut visibility in &mut jumps {
        visibility.set_if_neq(shown(controls.used && !journal_open));
    }
    if controls.used {
        for (mut text, journal_label) in &mut texts {
            let wanted = if journal_label {
                "Journal"
            } else {
                crate::hud::TOUCH_HINT
            };
            if text.0 != wanted {
                text.0 = wanted.to_string();
            }
        }
    }
}
