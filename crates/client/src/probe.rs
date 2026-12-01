//! The player's probe: its model, how it flies, the views that follow it, and its position
//! reported to the server.
//!
//! The probe is three parts nested one inside the other, its whole shape a drop pulled backwards:
//! - the **structure**, outside: a hull of three petals swept back from a round nose, slits
//!   between them showing the core, closing into a tail cone around the main engine, with small
//!   thrusters set in the petals;
//! - the **core**, inside: the probe's thinking heart. It detaches: Tab sends the player into the
//!   core, which flies on its own with a simpler navigation, the one building will use;
//! - the **payload**, at the center of the core: the seed of life it carries.
//!
//! The structure is never flown by hand: the player right-clicks a body in space and picks "Move
//! to" (see `navigation.rs`), and the structure flies itself there. Its view has no up: it turns
//! freely on every axis, rolls included. The core is flown by hand, locally, around the
//! structure, which gives it its reference: up is the structure's up, as it will be when
//! building on it. An arrow on screen always points to the structure (see `hud.rs`).

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use mmo_protocol::ClientMessage;

use crate::navigation::{Clickable, Destination};
use crate::net::Connection;
use crate::shapes::{Drop, lathe, sector};
use crate::sky::MainCamera;
use crate::system::{PlanetBody, Star};
use crate::{InGame, Screen, Session};

/// The autopilot's acceleration, in units per second squared, and its cruising speeds: a share of
/// the distance left, within these bounds, so a far planet is reached in seconds, not minutes.
const NAV_ACCEL: f32 = 90.0;
const CRUISE_MIN: f32 = 25.0;
const CRUISE_MAX: f32 = 900.0;
/// With no destination, the stabilizers bleed off this share of the speed per second.
const DRIFT_DAMPING: f32 = 0.8;
/// Radians per second the view rolls while Q or E (A or E on AZERTY) is held.
const ROLL_SPEED: f32 = 1.4;
const LOOK_SENSITIVITY: f32 = 0.005;
/// How often the probe's position goes to the server.
const REPORT_EVERY: f32 = 0.1;

/// The core flies at this speed, three times faster with Shift, and stops when nothing is
/// pressed. It stays within this distance of the structure.
const CORE_SPEED: f32 = 18.0;
const CORE_LEASH: f32 = 250.0;

/// The structure's shape.
const HULL: Drop = Drop {
    nose: 1.9,
    tail: 6.5,
    radius: 1.9,
    tail_radius: 0.28,
};
/// The core's shape: the same drop, smaller.
const CORE: Drop = Drop {
    nose: 0.75,
    tail: 2.1,
    radius: 0.8,
    tail_radius: 0.05,
};
const PAYLOAD_RADIUS: f32 = 0.26;
/// The hull's petals: how many, how wide each is (half of it, in radians: the rest of each
/// third of the turn is the slit between two petals), and where the closed tail begins.
const PETALS: usize = 3;
const PETAL_HALF_WIDTH: f32 = 0.88;
const TAIL_START: f32 = 3.2;

const NOZZLE_IDLE: LinearRgba = LinearRgba::rgb(0.15, 0.35, 0.6);
const NOZZLE_FIRING: LinearRgba = LinearRgba::rgb(2.0, 6.0, 16.0);

pub struct ProbePlugin;

impl Plugin for ProbePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), spawn_probe)
            .add_systems(
                Update,
                (switch, look, fly, fly_core, collide, follow, report)
                    .chain()
                    .run_if(in_state(Screen::Playing)),
            )
            .add_systems(
                Update,
                (spin_core, pulse_payload, fire_nozzles)
                    .after(follow)
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

/// What the player flies: the whole probe, or the core alone.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piloting {
    Structure,
    Core,
    /// The building mode, on this station (see `station.rs`).
    Building(Entity),
}

/// The structure, and the probe as the server knows it.
#[derive(Component, Default)]
pub struct Probe {
    pub velocity: Vec3,
    /// Where the player pushes this frame, in world space, of length 0 to 1.
    pub push: Vec3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CoreState {
    /// In its place inside the structure, moving with it.
    Docked,
    /// Out, flown by the player.
    Free,
    /// Flying itself back into the structure.
    Returning,
}

/// The thinking heart.
#[derive(Component)]
pub struct Core {
    pub state: CoreState,
    pub velocity: Vec3,
}

/// The part of the core that turns on itself.
#[derive(Component)]
struct CoreSpin;

#[derive(Component)]
struct Payload;

/// A thruster on the structure. It glows when it pushes, that is when the player pushes away
/// from the way it points.
#[derive(Component)]
struct Nozzle {
    /// Which way it points, in the structure's own frame.
    outward: Vec3,
    material: Handle<StandardMaterial>,
    glow: f32,
    /// How long its flame grows at full thrust.
    flame: f32,
}

/// The view around the structure: any orientation at all, and how far back.
#[derive(Resource)]
pub struct ProbeView {
    pub rotation: Quat,
    distance: f32,
}

/// The view around the core: turning and tilting against the structure's axes, never rolling.
#[derive(Resource)]
pub struct CoreView {
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) distance: f32,
}

impl CoreView {
    /// The view's orientation in the world, against the structure's.
    pub fn rotation(&self, structure: Quat) -> Quat {
        structure * Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }
}

#[derive(Resource)]
struct ReportTimer(Timer);

fn spawn_probe(
    mut commands: Commands,
    session: Res<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let w = &session.welcome;
    let position = Vec3::from(w.spawn_position);
    // A new probe faces the star, tilted any which way; a returning one as it was left.
    let attitude = if w.first_arrival {
        let tilt = Vec3::new(0.45, 1.0, -0.6).normalize();
        Transform::from_translation(position)
            .looking_at(Vec3::ZERO, tilt)
            .rotation
    } else {
        Quat::from_array(w.spawn_rotation).normalize()
    };
    commands.insert_resource(Piloting::Structure);
    commands.insert_resource(ProbeView {
        // Three quarters from behind: the star ahead, the probe's long side in view.
        rotation: attitude * Quat::from_rotation_y(0.6) * Quat::from_rotation_x(-0.25),
        distance: 16.0,
    });
    commands.insert_resource(CoreView {
        yaw: 0.0,
        pitch: 0.0,
        distance: 5.0,
    });
    commands.insert_resource(ReportTimer(Timer::from_seconds(
        REPORT_EVERY,
        TimerMode::Repeating,
    )));

    let seam = materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.9, 1.0),
        emissive: LinearRgba::rgb(0.5, 2.4, 3.6),
        ..default()
    });
    let shell = materials.add(StandardMaterial {
        base_color: Color::srgba(0.35, 0.8, 1.0, 0.3),
        emissive: LinearRgba::rgb(0.05, 0.25, 0.45),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 0.15,
        ..default()
    });
    let payload = materials.add(StandardMaterial {
        base_color: Color::srgb(0.6, 1.0, 0.7),
        emissive: LinearRgba::rgb(1.2, 6.0, 2.0),
        unlit: true,
        ..default()
    });

    // The hull: three petals from the nose back, each sweeping a little around the axis as it
    // runs to the tail, with slits between them where the core shows through; behind them, the
    // tail closes into a cone around the main engine.
    let hull = materials.add(StandardMaterial {
        base_color: Color::srgb(0.86, 0.87, 0.9),
        emissive: LinearRgba::rgb(0.02, 0.025, 0.035),
        metallic: 0.25,
        perceptual_roughness: 0.45,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let twist = |z: f32| 0.35 * (z / HULL.tail).max(0.0);
    let profile = HULL.profile(48);
    let petals_profile: Vec<_> = profile
        .iter()
        .copied()
        .filter(|(z, _)| *z <= TAIL_START)
        .collect();
    let mut tail_profile = vec![(TAIL_START, HULL.radius_at(TAIL_START))];
    tail_profile.extend(profile.iter().copied().filter(|(z, _)| *z > TAIL_START));
    let petal_centers: Vec<f32> = (0..PETALS)
        .map(|k| std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / PETALS as f32)
        .collect();
    let petals: Vec<_> = petal_centers
        .iter()
        .map(|center| {
            meshes.add(sector(
                &petals_profile,
                center - PETAL_HALF_WIDTH,
                center + PETAL_HALF_WIDTH,
                24,
                twist,
            ))
        })
        .collect();
    let tail_twist = twist(TAIL_START);
    let tail_cone = meshes.add(sector(
        &tail_profile,
        0.0,
        std::f32::consts::TAU,
        36,
        move |_| tail_twist,
    ));
    // Where the petals meet the tail, a ring of light.
    let collar = meshes.add(Torus {
        minor_radius: 0.05,
        major_radius: HULL.radius_at(TAIL_START) + 0.02,
    });
    let small_nozzle = meshes.add(Cone {
        radius: 0.14,
        height: 0.24,
    });
    let engine_bell = meshes.add(Cone {
        radius: 0.42,
        height: 0.6,
    });
    let core_shell = meshes.add(lathe(&CORE.profile(28), 24));
    let core_band = meshes.add(Torus {
        minor_radius: 0.025,
        major_radius: CORE.radius * 1.02,
    });
    let seed = meshes.add(Sphere::new(PAYLOAD_RADIUS).mesh().ico(3).expect("fine"));

    // Rings lie across the axis: the torus's own axis (Y) turned onto Z.
    let across = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let mut nozzles = Vec::new();
    // The main engine at the tail, pointing back.
    nozzles.push((Vec3::Z, Vec3::Z * (HULL.tail + 0.25), engine_bell, 9.0));
    // Thrusters set in each petal, near the nose and further back, for every other direction.
    for z in [-0.9f32, 2.4] {
        let r = HULL.radius_at(z);
        for center in &petal_centers {
            let a = center + twist(z);
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            nozzles.push((
                out,
                out * (r + 0.1) + Vec3::Z * z,
                small_nozzle.clone(),
                2.5,
            ));
        }
    }
    // And one at the tip of the nose, pointing forward, to brake and back off.
    nozzles.push((
        Vec3::NEG_Z,
        Vec3::NEG_Z * (HULL.nose + 0.1),
        small_nozzle.clone(),
        2.5,
    ));

    commands
        .spawn((
            InGame,
            Probe::default(),
            Transform::from_translation(position).with_rotation(attitude),
            Visibility::default(),
        ))
        .with_children(|probe| {
            for petal in petals {
                probe.spawn((Mesh3d(petal), MeshMaterial3d(hull.clone())));
            }
            probe.spawn((Mesh3d(tail_cone), MeshMaterial3d(hull.clone())));
            probe.spawn((
                Mesh3d(collar),
                MeshMaterial3d(seam.clone()),
                Transform::from_xyz(0.0, 0.0, TAIL_START).with_rotation(across),
            ));
            for (outward, at, mesh, flame) in nozzles {
                let material = materials.add(StandardMaterial {
                    base_color: Color::srgb(0.4, 0.7, 1.0),
                    emissive: NOZZLE_IDLE,
                    unlit: true,
                    ..default()
                });
                probe.spawn((
                    Nozzle {
                        outward,
                        material: material.clone(),
                        glow: 0.0,
                        flame,
                    },
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    // The cone's apex is +Y: turned to point inward, its bell opens outward.
                    Transform::from_translation(at)
                        .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, outward)),
                ));
            }
        });

    // The core is its own entity, carried by the structure while docked.
    commands
        .spawn((
            InGame,
            Core {
                state: CoreState::Docked,
                velocity: Vec3::ZERO,
            },
            Transform::from_translation(position).with_rotation(attitude),
            Visibility::default(),
        ))
        .with_children(|core| {
            core.spawn((CoreSpin, Transform::default(), Visibility::default()))
                .with_children(|spin| {
                    spin.spawn((Mesh3d(core_shell), MeshMaterial3d(shell)));
                    for tilt in [0.0, 0.9] {
                        spin.spawn((
                            Mesh3d(core_band.clone()),
                            MeshMaterial3d(seam.clone()),
                            Transform::from_rotation(across * Quat::from_rotation_z(tilt)),
                        ));
                    }
                });
            core.spawn((
                Payload,
                Mesh3d(seed),
                MeshMaterial3d(payload),
                Transform::default(),
            ));
        });
}

/// Tab: out into the core, or back into the structure.
pub(crate) fn switch(
    keys: Res<ButtonInput<KeyCode>>,
    mut piloting: ResMut<Piloting>,
    mut core_view: ResMut<CoreView>,
    view: Res<ProbeView>,
    probe: Query<&Transform, With<Probe>>,
    mut cores: Query<&mut Core>,
) {
    if !keys.just_pressed(KeyCode::Tab) {
        return;
    }
    let (Ok(structure), Ok(mut core)) = (probe.single(), cores.single_mut()) else {
        return;
    };
    match *piloting {
        Piloting::Building(_) => {}
        Piloting::Structure => {
            *piloting = Piloting::Core;
            core.state = CoreState::Free;
            core.velocity = Vec3::ZERO;
            // Looking the way the probe's view looked, as far as the structure's axes allow.
            let relative = structure.rotation.inverse() * view.rotation;
            let forward = relative * Vec3::NEG_Z;
            core_view.yaw = (-forward.x).atan2(-forward.z);
            core_view.pitch = forward.y.clamp(-1.0, 1.0).asin().clamp(-1.4, 1.4);
        }
        Piloting::Core => {
            *piloting = Piloting::Structure;
            core.state = CoreState::Returning;
        }
    }
}

/// With the structure: drag to turn the view on its own axes, Q and E (A and E on AZERTY) to
/// roll it; nothing holds it level, there is no level. Flying the core: drag to turn and tilt
/// against the structure's axes. The wheel brings either view closer.
#[allow(clippy::too_many_arguments)]
fn look(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    piloting: Res<Piloting>,
    mut view: ResMut<ProbeView>,
    mut core_view: ResMut<CoreView>,
) {
    // The left button turns the view; the right one is for the menu of what is clicked.
    let dragging = buttons.pressed(MouseButton::Left);
    let delta = if dragging { motion.delta } else { Vec2::ZERO };
    let notches = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    let zoom = 0.9f32.powf(notches);

    match *piloting {
        Piloting::Building(_) => {}
        Piloting::Structure => {
            let mut roll = 0.0;
            // Physical keys: Q and E on QWERTY are A and E on AZERTY.
            if keys.pressed(KeyCode::KeyQ) {
                roll += 1.0;
            }
            if keys.pressed(KeyCode::KeyE) {
                roll -= 1.0;
            }
            let turn = Quat::from_rotation_y(-delta.x * LOOK_SENSITIVITY)
                * Quat::from_rotation_x(-delta.y * LOOK_SENSITIVITY)
                * Quat::from_rotation_z(roll * ROLL_SPEED * time.delta_secs());
            view.rotation = (view.rotation * turn).normalize();
            view.distance = (view.distance * zoom).clamp(7.0, 140.0);
        }
        Piloting::Core => {
            core_view.yaw -= delta.x * LOOK_SENSITIVITY;
            core_view.pitch = (core_view.pitch - delta.y * LOOK_SENSITIVITY).clamp(-1.4, 1.4);
            core_view.distance = (core_view.distance * zoom).clamp(2.5, 40.0);
        }
    }
}

/// The keys as a direction in the view's own axes: x right, y up, z back.
fn keys_direction(keys: &ButtonInput<KeyCode>) -> Vec3 {
    // Physical keys: WASD on QWERTY is ZQSD on AZERTY.
    let pressed = |codes: &[KeyCode]| codes.iter().any(|c| keys.pressed(*c));
    let mut input = Vec3::ZERO;
    if pressed(&[KeyCode::KeyW, KeyCode::ArrowUp]) {
        input.z -= 1.0;
    }
    if pressed(&[KeyCode::KeyS, KeyCode::ArrowDown]) {
        input.z += 1.0;
    }
    if pressed(&[KeyCode::KeyD, KeyCode::ArrowRight]) {
        input.x += 1.0;
    }
    if pressed(&[KeyCode::KeyA, KeyCode::ArrowLeft]) {
        input.x -= 1.0;
    }
    if pressed(&[KeyCode::Space, KeyCode::KeyR]) {
        input.y += 1.0;
    }
    if pressed(&[KeyCode::ControlLeft, KeyCode::KeyC, KeyCode::KeyF]) {
        input.y -= 1.0;
    }
    input
}

fn boosting(keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
}

/// The structure flies itself: to its destination if it has one, holding station once there and
/// following the body along its orbit; otherwise it slows to a stop.
#[allow(clippy::type_complexity)]
fn fly(
    time: Res<Time>,
    session: Res<Session>,
    view: Res<ProbeView>,
    mut destination: ResMut<Destination>,
    bodies: Query<(&Clickable, &Transform, Option<&PlanetBody>), Without<Probe>>,
    mut probe: Query<(&mut Probe, &mut Transform)>,
) {
    let Ok((mut probe, mut transform)) = probe.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    let target = destination.target.and_then(|t| bodies.get(t).ok());
    if destination.target.is_some() && target.is_none() {
        *destination = Destination::default();
    }
    let wanted_velocity = match target {
        Some((body, body_transform, planet)) => {
            // Where the body goes: a planet along its orbit, the star nowhere.
            let body_velocity = planet.map_or(Vec3::ZERO, |planet| {
                let t = time.elapsed_secs_f64() - session.started;
                (Vec3::from(planet.0.position_at(t + 0.05))
                    - Vec3::from(planet.0.position_at(t - 0.05)))
                    / 0.1
            });
            let to = body_transform.translation - transform.translation;
            let distance = to.length();
            // Until arrival, the standoff follows the body's size; from then on, the distance
            // held stays what it was.
            let standoff = destination
                .hold
                .unwrap_or_else(|| Destination::standoff(body.radius));
            let left = distance - standoff;
            if destination.hold.is_none() && left > 1.0 {
                destination.arrived = false;
                // As fast as it can still stop in time, within the cruising bounds.
                let cruise = (left * 0.5).clamp(CRUISE_MIN, CRUISE_MAX);
                let speed = (2.0 * NAV_ACCEL * left).sqrt().min(cruise);
                body_velocity + to / distance * speed
            } else {
                destination.arrived = true;
                destination.hold = Some(standoff);
                // Holding station: matching the body, and easing back to the distance held.
                body_velocity
                    + to / distance.max(0.01) * (left * 2.0).clamp(-CRUISE_MAX, CRUISE_MAX)
            }
        }
        None => probe.velocity * (-DRIFT_DAMPING * dt).exp(),
    };

    let change = wanted_velocity - probe.velocity;
    let step = change.clamp_length_max(NAV_ACCEL * dt);
    probe.velocity += step;
    // The thrusters show the push: full while it accelerates hard, nothing while it coasts.
    probe.push = change.normalize_or_zero() * (change.length() / (NAV_ACCEL * 0.25)).min(1.0);
    let velocity = probe.velocity;
    transform.translation += velocity * dt;

    // The nose turns toward where it is pushed hardest, keeping the view's roll.
    if probe.push.length() > 0.3 {
        let up = view.rotation * Vec3::Y;
        let aim = Transform::default().looking_to(probe.push, up).rotation;
        transform.rotation = transform.rotation.slerp(aim, (dt * 1.5).min(1.0));
    }
}

/// The core: carried while docked, flown while free, flying itself home while returning.
///
/// Free, it moves like a builder: no inertia, along the view (forward where the camera looks, up
/// to the top of the screen), the view itself turning against the structure's axes, never rolled.
fn fly_core(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    core_view: Res<CoreView>,
    probe: Query<&Transform, (With<Probe>, Without<Core>)>,
    mut cores: Query<(&mut Core, &mut Transform)>,
) {
    let (Ok(structure), Ok((mut core, mut transform))) = (probe.single(), cores.single_mut())
    else {
        return;
    };
    let dt = time.delta_secs();
    match core.state {
        CoreState::Docked => {
            *transform = structure.with_scale(Vec3::ONE);
        }
        CoreState::Free => {
            // Along the view: forward is where the camera looks, up is the top of the screen.
            let view = core_view.rotation(structure.rotation);
            let heading = structure.rotation * Quat::from_rotation_y(core_view.yaw);
            let speed = CORE_SPEED * if boosting(&keys) { 3.0 } else { 1.0 };
            let wanted = view * keys_direction(&keys).normalize_or_zero() * speed;
            core.velocity = core.velocity.lerp(wanted, (dt * 10.0).min(1.0));
            let velocity = core.velocity;
            transform.translation += velocity * dt;
            let offset = transform.translation - structure.translation;
            if offset.length() > CORE_LEASH {
                transform.translation = structure.translation + offset.normalize() * CORE_LEASH;
            }
            transform.rotation = transform.rotation.slerp(heading, (dt * 6.0).min(1.0));
        }
        CoreState::Returning => {
            let offset = structure.translation - transform.translation;
            let distance = offset.length();
            let step = (30.0 + distance * 3.0) * dt;
            if distance <= step.max(0.05) {
                core.state = CoreState::Docked;
                core.velocity = Vec3::ZERO;
                *transform = structure.with_scale(Vec3::ONE);
            } else {
                transform.translation += offset / distance * step;
                transform.rotation = transform
                    .rotation
                    .slerp(structure.rotation, (dt * 4.0).min(1.0));
            }
        }
    }
}

/// The core turns on its long axis.
fn spin_core(time: Res<Time>, mut spins: Query<&mut Transform, With<CoreSpin>>) {
    for mut spin in &mut spins {
        spin.rotate_local_z(0.6 * time.delta_secs());
    }
}

/// The payload beats, slowly, like something asleep.
fn pulse_payload(time: Res<Time>, mut seeds: Query<&mut Transform, With<Payload>>) {
    let beat = 1.0 + 0.08 * (time.elapsed_secs() * 1.6).sin();
    for mut seed in &mut seeds {
        seed.scale = Vec3::new(beat, beat, beat * 1.25);
    }
}

/// A thruster glows, and its flame grows, when it pushes: when the player pushes away from the
/// way it points.
fn fire_nozzles(
    time: Res<Time>,
    probe: Query<(&Probe, &Transform)>,
    mut nozzles: Query<(&mut Nozzle, &mut Transform), Without<Probe>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok((probe, attitude)) = probe.single() else {
        return;
    };
    let ease = (time.delta_secs() * 8.0).min(1.0);
    for (mut nozzle, mut transform) in &mut nozzles {
        let outward = attitude.rotation * nozzle.outward;
        let wanted = (-outward.dot(probe.push)).max(0.0);
        nozzle.glow += (wanted - nozzle.glow) * ease;
        transform.scale = Vec3::new(1.0, 1.0 + nozzle.glow * nozzle.flame, 1.0);
        if let Some(mut material) = materials.get_mut(&nozzle.material) {
            material.emissive = NOZZLE_IDLE + (NOZZLE_FIRING - NOZZLE_IDLE) * nozzle.glow;
        }
    }
}

/// Pushes a point out of every body it entered, and cancels its speed into them.
fn push_out(position: &mut Vec3, velocity: &mut Vec3, bodies: impl Iterator<Item = (Vec3, f32)>) {
    for (center, radius) in bodies {
        let offset = *position - center;
        let distance = offset.length();
        if distance < radius && distance > 0.0 {
            let normal = offset / distance;
            *position = center + normal * radius;
            let into = velocity.dot(normal);
            if into < 0.0 {
                *velocity -= normal * into;
            }
        }
    }
}

/// Neither the probe nor its core can fly through the star or a planet.
#[allow(clippy::type_complexity)]
fn collide(
    mut probe: Query<(&mut Probe, &mut Transform), Without<Core>>,
    mut cores: Query<(&mut Core, &mut Transform), Without<Probe>>,
    stars: Query<(&Star, &Transform), (Without<Probe>, Without<Core>)>,
    planets: Query<(&PlanetBody, &Transform), (Without<Probe>, Without<Core>)>,
) {
    let bodies = || {
        stars
            .iter()
            .map(|(s, t)| (t.translation, s.radius * 1.15))
            .chain(
                planets
                    .iter()
                    .map(|(p, t)| (t.translation, p.0.radius + 4.0)),
            )
    };
    if let Ok((mut probe, mut transform)) = probe.single_mut() {
        let mut velocity = probe.velocity;
        push_out(&mut transform.translation, &mut velocity, bodies());
        probe.velocity = velocity;
    }
    if let Ok((mut core, mut transform)) = cores.single_mut()
        && core.state == CoreState::Free
    {
        let mut velocity = core.velocity;
        push_out(&mut transform.translation, &mut velocity, bodies());
        core.velocity = velocity;
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn follow(
    piloting: Res<Piloting>,
    view: Res<ProbeView>,
    core_view: Res<CoreView>,
    probe: Query<&Transform, (With<Probe>, Without<MainCamera>, Without<Core>)>,
    cores: Query<&Transform, (With<Core>, Without<MainCamera>, Without<Probe>)>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
    let (Ok(probe), Ok(core), Ok(mut camera)) =
        (probe.single(), cores.single(), camera.single_mut())
    else {
        return;
    };
    let (target, rotation, distance) = match *piloting {
        // The building mode has its own view.
        Piloting::Building(_) => return,
        Piloting::Structure => (probe.translation, view.rotation, view.distance),
        Piloting::Core => (
            core.translation,
            core_view.rotation(probe.rotation),
            core_view.distance,
        ),
    };
    camera.rotation = rotation;
    camera.translation = target + rotation * Vec3::new(0.0, distance * 0.12, distance);
}

fn report(
    time: Res<Time>,
    mut timer: ResMut<ReportTimer>,
    connection: Option<Res<Connection>>,
    probe: Query<&Transform, With<Probe>>,
) {
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }
    if let (Some(connection), Ok(probe)) = (connection, probe.single()) {
        connection.send(ClientMessage::ProbeState {
            position: probe.translation.to_array(),
            rotation: probe.rotation.to_array(),
        });
    }
}
