//! The player: a person aboard Everlasting Encounter, seen from behind (third person). They walk and run on the
//! deck with ZQSD (WASD on QWERTY, the keys are read by where they sit), jump with Space, and the
//! mouse turns the view. The station's artificial gravity holds them down.
//!
//! The character is a CC0 test model (Quaternius' "Man", from poly.pizza), with its idle, walk,
//! run and jump animations.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use mmo_protocol::{ClientMessage, Place};

use crate::net::Connection;
use crate::sky::MainCamera;
use crate::station::{ARRIVAL, ARRIVAL_HEADING, Deck, Station};
use crate::touch::TouchControls;
use crate::{InGame, Screen, Session};

const MODEL: &str = "embedded://man.glb";
/// The model's scale to a person about 1.8 m tall (it comes about 5.2 m tall).
const MODEL_SCALE: f32 = 0.35;
const RADIUS: f32 = 0.35;
const WALK: f32 = 2.6;
/// Running is faster than any person runs: the station is big, and time is precious.
const RUN: f32 = 8.0;
const JUMP: f32 = 4.2;
const GRAVITY: f32 = 9.81;
const EYE: f32 = 1.6;
const LOOK_SENSITIVITY: f32 = 0.0025;
const REPORT_EVERY: f32 = 1.0;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        // The model travels inside the game's binary: nothing to install beside it.
        app.world_mut()
            .resource_mut::<EmbeddedAssetRegistry>()
            .insert_asset(
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/man.glb")),
                Path::new("man.glb"),
                include_bytes!("../assets/man.glb").as_slice(),
            );
        app.add_systems(
            OnEnter(Screen::Playing),
            spawn_player.after(crate::station::spawn_station),
        )
        .add_systems(OnExit(Screen::Playing), release_cursor)
        .add_systems(
            Update,
            (grab_cursor, look, walk, animate, attach_animations, report)
                .chain()
                .after(crate::touch::TouchInput)
                .run_if(in_state(Screen::Playing)),
        )
        .add_systems(
            PostUpdate,
            follow_camera
                .after(crate::space::place_around_origin)
                .before(bevy::transform::TransformSystems::Propagate)
                .run_if(in_state(Screen::Playing)),
        );
    }
}

#[derive(Component)]
pub struct Player {
    pub velocity: Vec3,
    pub grounded: bool,
    /// Which way the body faces, radians about the station's up (0 looks along -z).
    pub heading: f32,
}

/// The view: turned about the station's up (yaw), tilted (pitch), at a distance behind.
#[derive(Resource)]
pub struct CameraRig {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

/// Which animation plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Motion {
    Idle,
    Walk,
    Run,
    Jump,
}

#[derive(Resource)]
struct Animations {
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; 4],
}

#[derive(Component)]
struct Model;

#[derive(Component)]
struct Animated(Motion);

/// Set by a capture scenario to move the player without a keyboard.
#[derive(Resource, Default)]
pub struct Autopilot(pub Option<Vec3>);

#[derive(Resource)]
struct ReportTimer(Timer, Place);

#[allow(clippy::too_many_arguments)]
fn spawn_player(
    mut commands: Commands,
    session: Res<Session>,
    assets: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    stations: Query<Entity, With<Station>>,
) {
    let Ok(station) = stations.single() else {
        return;
    };
    let place = session.welcome.place.unwrap_or(Place {
        position: ARRIVAL.to_array(),
        heading: ARRIVAL_HEADING,
    });
    let clip = |i: usize| assets.load(GltfAssetLabel::Animation(i).from_asset(MODEL));
    // In the model: 2 Idle, 3 Jump, 5 Run, 10 Walk.
    let (graph, nodes) = AnimationGraph::from_clips([clip(2), clip(10), clip(5), clip(3)]);
    commands.insert_resource(Animations {
        graph: graphs.add(graph),
        nodes: [nodes[0], nodes[1], nodes[2], nodes[3]],
    });
    commands.insert_resource(CameraRig {
        yaw: place.heading,
        pitch: -0.25,
        distance: 4.5,
    });
    commands.insert_resource(ReportTimer(
        Timer::from_seconds(REPORT_EVERY, TimerMode::Repeating),
        place,
    ));
    commands.init_resource::<Autopilot>();
    let player = commands
        .spawn((
            InGame,
            Player {
                velocity: Vec3::ZERO,
                grounded: true,
                heading: place.heading,
            },
            Transform::from_translation(Vec3::from_array(place.position)),
            Visibility::default(),
        ))
        .with_children(|body| {
            body.spawn((
                Model,
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(MODEL))),
                Transform::from_scale(Vec3::splat(MODEL_SCALE))
                    .with_rotation(Quat::from_rotation_y(place.heading + std::f32::consts::PI)),
            ));
        })
        .id();
    commands.entity(station).add_child(player);
}

/// A click in the game takes the mouse for the view; Escape gives it back (to click the journal).
fn grab_cursor(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    interactions: Query<&Interaction>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else {
        return;
    };
    let over_ui = interactions.iter().any(|i| *i != Interaction::None);
    if buttons.just_pressed(MouseButton::Left) && !over_ui && window.focused {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyJ) || !window.focused {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

fn release_cursor(mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    if let Ok(mut cursor) = windows.single_mut() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// The mouse turns the view while it is held by the game (or while the right button is down).
fn look(
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&CursorOptions, With<PrimaryWindow>>,
    mut rig: ResMut<CameraRig>,
) {
    let held = windows
        .single()
        .is_ok_and(|c| c.grab_mode == CursorGrabMode::Locked)
        || buttons.pressed(MouseButton::Right);
    if held {
        rig.yaw -= motion.delta.x * LOOK_SENSITIVITY;
        rig.pitch = (rig.pitch - motion.delta.y * LOOK_SENSITIVITY).clamp(-1.3, 0.9);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    rig.distance = (rig.distance * (1.0 - lines * 0.1)).clamp(1.5, 12.0);
}

fn keys_direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    // Physical keys: Z/W, S, Q/A, D sit at the same places on AZERTY and QWERTY.
    let mut d = Vec2::ZERO;
    if keys.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        d.y += 1.0;
    }
    if keys.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        d.y -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        d.x -= 1.0;
    }
    if keys.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        d.x += 1.0;
    }
    d.normalize_or_zero()
}

/// Walking, running and jumping on the deck, held to it by the station's gravity, stopped by its
/// walls.
#[allow(clippy::too_many_arguments)]
fn walk(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    rig: Res<CameraRig>,
    deck: Res<Deck>,
    autopilot: Res<Autopilot>,
    touch: Res<TouchControls>,
    mut players: Query<(&mut Player, &mut Transform)>,
    mut models: Query<&mut Transform, (With<Model>, Without<Player>)>,
) {
    let dt = time.delta_secs().min(0.05);
    let Ok((mut player, mut transform)) = players.single_mut() else {
        return;
    };
    let at = transform.translation;
    // Wanted motion along the deck, relative to where the view looks.
    let forward = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
    let right = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
    let (wish, running) = match autopilot.0 {
        Some(target) => {
            let to = Vec3::new(target.x - at.x, 0.0, target.z - at.z);
            (
                to.normalize_or_zero() * (to.length() > 0.3) as u8 as f32,
                true,
            )
        }
        None => {
            // The keys, or else the stick of a finger (crate::touch), which can walk slowly.
            let keys_d = keys_direction(&keys);
            let d = if keys_d == Vec2::ZERO {
                touch.walk
            } else {
                keys_d
            };
            (
                forward * d.y + right * d.x,
                keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) || touch.running,
            )
        }
    };
    let speed = if running { RUN } else { WALK };
    let target = wish * speed;
    // Quick to start and stop on the ground, slow to change course in the air.
    let grip = if player.grounded { 12.0 } else { 2.0 };
    let horizontal = Vec3::new(player.velocity.x, 0.0, player.velocity.z);
    let horizontal = horizontal.lerp(target, (grip * dt).min(1.0));
    player.velocity.x = horizontal.x;
    player.velocity.z = horizontal.z;

    if player.grounded && (keys.just_pressed(KeyCode::Space) || touch.jump) {
        player.velocity.y = JUMP;
        player.grounded = false;
    }
    player.velocity.y -= GRAVITY * dt;

    // Moved axis by axis, so a wall stops one and lets the body slide along it.
    let mut next = at;
    let step = player.velocity * dt;
    if deck.walkable(next.x + step.x, next.z, RADIUS) {
        next.x += step.x;
    } else {
        player.velocity.x = 0.0;
    }
    if deck.walkable(next.x, next.z + step.z, RADIUS) {
        next.z += step.z;
    } else {
        player.velocity.z = 0.0;
    }
    next.y += step.y;
    if next.y <= 0.0 {
        next.y = 0.0;
        player.velocity.y = 0.0;
        player.grounded = true;
    }
    transform.translation = next;

    // The body turns toward where it goes.
    if horizontal.length() > 0.3 {
        let wanted = (-horizontal.x).atan2(-horizontal.z);
        let mut turn = (wanted - player.heading).rem_euclid(std::f32::consts::TAU);
        if turn > std::f32::consts::PI {
            turn -= std::f32::consts::TAU;
        }
        player.heading += turn * (10.0 * dt).min(1.0);
    }
    if let Ok(mut model) = models.single_mut() {
        model.rotation = Quat::from_rotation_y(player.heading + std::f32::consts::PI);
    }
}

fn motion_of(player: &Player) -> Motion {
    let speed = Vec2::new(player.velocity.x, player.velocity.z).length();
    if !player.grounded {
        Motion::Jump
    } else if speed > (WALK + RUN) / 2.0 {
        Motion::Run
    } else if speed > 0.4 {
        Motion::Walk
    } else {
        Motion::Idle
    }
}

/// Once the model's scene is in, its animation player gets the graph and starts idling.
fn attach_animations(
    mut commands: Commands,
    animations: Option<Res<Animations>>,
    mut players: Query<(Entity, &mut AnimationPlayer), Without<AnimationGraphHandle>>,
) {
    let Some(animations) = animations else {
        return;
    };
    for (entity, mut player) in &mut players {
        let mut transitions = AnimationTransitions::new();
        transitions
            .play(&mut player, animations.nodes[0], Duration::ZERO)
            .repeat();
        commands.entity(entity).insert((
            AnimationGraphHandle(animations.graph.clone()),
            transitions,
            Animated(Motion::Idle),
        ));
    }
}

fn animate(
    animations: Option<Res<Animations>>,
    players: Query<&Player>,
    mut animated: Query<(
        &mut AnimationPlayer,
        &mut AnimationTransitions,
        &mut Animated,
    )>,
) {
    let (Some(animations), Ok(player)) = (animations, players.single()) else {
        return;
    };
    let wanted = motion_of(player);
    for (mut animation, mut transitions, mut current) in &mut animated {
        if current.0 == wanted {
            continue;
        }
        current.0 = wanted;
        let node = animations.nodes[wanted as usize];
        let playing = transitions.play(&mut animation, node, Duration::from_millis(200));
        if wanted != Motion::Jump {
            playing.repeat();
        }
        if wanted == Motion::Run {
            playing.set_speed(1.3);
        }
    }
}

/// The view, behind and above the player, turned by the mouse; in the station's frame, then placed
/// in the scene as the station is.
#[allow(clippy::type_complexity)]
pub fn follow_camera(
    rig: Option<Res<CameraRig>>,
    deck: Res<Deck>,
    stations: Query<&Transform, (With<Station>, Without<MainCamera>, Without<Player>)>,
    players: Query<&Transform, (With<Player>, Without<MainCamera>)>,
    mut cameras: Query<&mut Transform, With<MainCamera>>,
) {
    let (Some(rig), Ok(station), Ok(player), Ok(mut camera)) = (
        rig,
        stations.single(),
        players.single(),
        cameras.single_mut(),
    ) else {
        return;
    };
    let look = Quat::from_rotation_y(rig.yaw) * Quat::from_rotation_x(rig.pitch);
    let target = player.translation + Vec3::Y * EYE;
    // Pulled in when a wall stands between the player and the camera.
    let back = look * Vec3::Z;
    let mut distance = rig.distance;
    while distance > 0.6 {
        let at = target + back * distance;
        // In a room, under its ceiling, above its floor: not inside a wall, a roof or the deck.
        let inside = deck
            .room_at(at.x, at.z)
            .is_some_and(|room| at.y < room.ceiling - 0.25 && at.y > 0.15)
            && deck.on_deck(at.x, at.z, 0.25);
        if inside {
            break;
        }
        distance -= 0.25;
    }
    let local = Transform::from_translation(target + back * distance).with_rotation(look);
    camera.translation = station.translation + station.rotation * local.translation;
    camera.rotation = station.rotation * local.rotation;
}

/// Where the player stands, sent now and then while it changes.
fn report(
    time: Res<Time>,
    mut timer: ResMut<ReportTimer>,
    connection: Option<Res<Connection>>,
    players: Query<(&Player, &Transform)>,
) {
    let (Some(connection), Ok((player, transform))) = (connection, players.single()) else {
        return;
    };
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }
    let place = Place {
        position: transform.translation.to_array(),
        heading: player.heading,
    };
    let last = timer.1;
    if Vec3::from_array(last.position).distance(transform.translation) > 0.1
        || (last.heading - place.heading).abs() > 0.1
    {
        connection.send(ClientMessage::Moved { place });
        timer.1 = place;
    }
}
