//! `--capture <file.png>`: connects, waits a moment in the game, saves a screenshot and quits.
//! For checking what the game looks like without anyone at the keyboard. With `--in-core`, the
//! core is out of the structure by then, and the view is the core's. With `--travel`, the probe
//! was sent to the nearest planet two seconds in.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};

use crate::navigation::{Clickable, Destination, LOW_CLEARANCE};
use crate::probe::{Core, CoreState, CoreView, Piloting, Probe};
use crate::space::{Gravity, WorldPos, WorldVel};
use crate::station::{Station, StationOrder, StationRequest};
use crate::system::PlanetBody;
use crate::terrain::{Chunk, Ground};
use crate::{Screen, Session};
use bevy::math::DVec3;
use mmo_protocol::PlanetKind;

/// Seconds into the session when the picture is taken.
const AFTER: f64 = 9.0;

#[derive(Resource)]
pub struct Capture(pub Option<String>);

/// `--scenario lasers`: a station core is being built when the picture is taken.
/// `--scenario build`: a station with a few blocks, in the building mode.
#[derive(Resource)]
pub struct CaptureScenario {
    pub name: Option<String>,
    pub step: u32,
}

/// `--travel`: still to do, or done.
#[derive(Resource)]
pub struct CaptureTravel(pub bool);

/// `--in-core`: still to do, or done.
#[derive(Resource)]
pub struct CaptureInCore(pub bool);

pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (go_into_core, travel, scenario, orbit_scenario, capture)
                .run_if(in_state(Screen::Playing)),
        );
    }
}

fn capture(
    mut commands: Commands,
    mut wanted: ResMut<Capture>,
    time: Res<Time>,
    session: Res<Session>,
) {
    if time.elapsed_secs_f64() - session.started < AFTER {
        return;
    }
    let Some(path) = wanted.0.take() else {
        return;
    };
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            },
        );
}

/// Two seconds in, the core leaves the structure and floats off to one side, looking back at it.
fn go_into_core(
    time: Res<Time>,
    session: Res<Session>,
    mut wanted: ResMut<CaptureInCore>,
    mut piloting: ResMut<Piloting>,
    mut view: ResMut<CoreView>,
    probe: Query<&Transform, (With<Probe>, Without<Core>)>,
    mut cores: Query<&mut Core, Without<Probe>>,
) {
    if !wanted.0 || time.elapsed_secs_f64() - session.started < 2.0 {
        return;
    }
    let (Ok(structure), Ok(mut core)) = (probe.single(), cores.single_mut()) else {
        return;
    };
    wanted.0 = false;
    *piloting = Piloting::Core;
    core.state = CoreState::Free;
    core.offset = structure.rotation * Vec3::new(4.0, 1.5, -5.0);
    view.yaw = 2.2;
    view.pitch = -0.25;
    view.distance = 6.0;
}

/// Two seconds in, "Move to" the nearest planet, as a right click would.
#[allow(clippy::type_complexity)]
fn travel(
    time: Res<Time>,
    session: Res<Session>,
    mut wanted: ResMut<CaptureTravel>,
    mut destination: ResMut<Destination>,
    probe: Query<&Transform, With<Probe>>,
    bodies: Query<(Entity, &Transform), (With<Clickable>, Without<Probe>)>,
) {
    if !wanted.0 || time.elapsed_secs_f64() - session.started < 2.0 {
        return;
    }
    let Ok(probe) = probe.single() else {
        return;
    };
    wanted.0 = false;
    destination.target = bodies
        .iter()
        .min_by(|a, b| {
            let da = a.1.translation.distance(probe.translation);
            let db = b.1.translation.distance(probe.translation);
            da.total_cmp(&db)
        })
        .map(|(entity, _)| entity);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn scenario(
    time: Res<Time>,
    session: Res<Session>,
    mut wanted: ResMut<CaptureScenario>,
    mut request: ResMut<StationRequest>,
    mut destination: ResMut<Destination>,
    mut stations: Query<(Entity, &mut Station, &Transform)>,
    probe: Query<&Transform, (With<Probe>, Without<Station>)>,
) {
    let distance = |stations: &Query<(Entity, &mut Station, &Transform)>| match (
        stations.iter().next(),
        probe.single(),
    ) {
        (Some((_, _, station)), Ok(probe)) => station.translation.distance(probe.translation),
        _ => f32::NAN,
    };
    let elapsed = time.elapsed_secs_f64() - session.started;
    let Some(name) = wanted.name.clone() else {
        return;
    };
    match (name.as_str(), wanted.step) {
        ("lasers", 0) if elapsed > 1.5 => {
            request.0 = Some(StationOrder::BuildHere);
            wanted.name = None;
        }
        ("build", 0) if elapsed > 1.5 => {
            let blocks = [
                [1, 0, 0],
                [2, 0, 0],
                [2, 1, 0],
                [-1, 0, 0],
                [0, 0, 1],
                [0, 0, 2],
                [0, 1, 2],
                [0, 1, 0],
            ];
            request.0 = Some(StationOrder::BuildInstantly(
                blocks.into_iter().map(IVec3::from_array).collect(),
            ));
            wanted.step = 1;
        }
        // `grow`: move to a station, then let it grow while holding near it. The probe must not
        // back away (the distance is printed before and after).
        ("grow", 0) if elapsed > 1.0 => {
            request.0 = Some(StationOrder::BuildInstantly(Vec::new()));
            wanted.step = 1;
        }
        ("grow", 1) => {
            if let Some((station, _, _)) = stations.iter().next() {
                *destination = Destination {
                    target: Some(station),
                    ..default()
                };
                wanted.step = 2;
            }
        }
        ("grow", 2) if elapsed > 5.0 => {
            println!(
                "grow: arrived {}, distance {:.1}",
                destination.arrived,
                distance(&stations)
            );
            if let Some((_, mut station, _)) = stations.iter_mut().next() {
                for i in 1..=8 {
                    for cell in [IVec3::X * i, IVec3::NEG_X * i, IVec3::Y * i, IVec3::Z * i] {
                        station.cells.insert(cell);
                    }
                }
            }
            wanted.step = 3;
        }
        ("grow", 3) if elapsed > 8.5 => {
            println!(
                "grow: arrived {}, distance {:.1}",
                destination.arrived,
                distance(&stations)
            );
            wanted.name = None;
        }
        ("build", 1) => {
            if let Some((station, _, _)) = stations.iter().next() {
                request.0 = Some(StationOrder::Enter(station));
                wanted.name = None;
            }
        }
        _ => {}
    }
}

/// `--scenario orbit`: the probe put on a circular orbit around the viable world, half a radius
/// up, its altitude printed as it goes round: gravity alone must keep it there.
/// `--scenario low-orbit`: the same, just above the highest ground, looking at the horizon, with
/// how many chunks of ground are shown printed too.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn orbit_scenario(
    time: Res<Time>,
    session: Res<Session>,
    mut wanted: ResMut<CaptureScenario>,
    mut destination: ResMut<Destination>,
    mut view: ResMut<crate::probe::ProbeView>,
    planets: Query<
        (
            Entity,
            &PlanetBody,
            &WorldPos,
            &WorldVel,
            &Gravity,
            Option<&Ground>,
        ),
        Without<Probe>,
    >,
    mut probe: Query<(&mut WorldPos, &mut WorldVel), With<Probe>>,
    chunks: Query<&ViewVisibility, With<Chunk>>,
) {
    let low = match wanted.name.as_deref() {
        Some("orbit") => false,
        Some("low-orbit") => true,
        _ => return,
    };
    let elapsed = time.elapsed_secs_f64() - session.started;
    let Some((entity, _, at, velocity, gravity, ground)) = planets
        .iter()
        .find(|(_, p, ..)| p.0.kind == PlanetKind::Viable)
    else {
        return;
    };
    let Ok((mut position, mut probe_velocity)) = probe.single_mut() else {
        return;
    };
    let altitude = (position.0 - at.0).length() - gravity.radius;
    match wanted.step {
        0 if elapsed > 1.0 => {
            let r = match ground {
                Some(ground) if low => gravity.radius + ground.terrain.max_height() + LOW_CLEARANCE,
                _ => gravity.radius * 1.5,
            };
            let out = DVec3::new(0.3, 0.2, 1.0).normalize();
            position.0 = at.0 + out * r;
            let along = DVec3::Y.cross(out).normalize();
            probe_velocity.0 = velocity.0 + along * (gravity.mu / r).sqrt();
            *destination = Destination {
                target: Some(entity),
                arrived: true,
                low,
                ..default()
            };
            // Looking past the probe at the planet's limb; low, ahead at the horizon.
            let down = if low {
                (-out * 0.12 + along).normalize().as_vec3()
            } else {
                (-out + along * 0.9).normalize().as_vec3()
            };
            view.rotation = Transform::default()
                .looking_to(down, along.as_vec3())
                .rotation;
            wanted.step = 1;
        }
        1 if elapsed > 2.0 => {
            println!(
                "orbit: altitude {:.1} km at {elapsed:.1} s",
                altitude / 1000.0
            );
            wanted.step = 2;
        }
        2 if elapsed > 8.8 => {
            println!(
                "orbit: altitude {:.1} km at {elapsed:.1} s",
                altitude / 1000.0
            );
            if low {
                let shown = chunks.iter().filter(|v| v.get()).count();
                println!("orbit: {shown} chunks of ground in view");
            }
            wanted.step = 3;
        }
        _ => {}
    }
}
