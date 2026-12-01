//! The probe's predicted path, drawn in space: the orbit it is on around the body whose gravity
//! rules where it is, closed when it goes round, open when it escapes. Hidden while the drive
//! carries the probe, since gravity is not what moves it then.

use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::DVec3;
use bevy::prelude::*;
use mmo_protocol::orbit;

use crate::probe::Probe;
use crate::space::{Gravity, Step, WorldPos, WorldVel, dvec, state, v3};
use crate::system::{PlanetBody, Star, line_loop, line_strip};
use crate::{InGame, Screen, Session};

/// Points along the drawn path.
const SAMPLES: usize = 360;
/// How often the path is recomputed, seconds: it changes slowly, only when the probe is pushed.
const REFRESH: f32 = 0.25;

pub struct TracePlugin;

impl Plugin for TracePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), spawn_trace)
            .add_systems(
                Update,
                trace.in_set(Step::Late).run_if(in_state(Screen::Playing)),
            );
    }
}

/// The drawn path. Its points are relative to the body it goes round, and it is placed there.
#[derive(Component)]
struct Trace {
    mesh: Handle<Mesh>,
    timer: Timer,
}

fn spawn_trace(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Two points in one place, not none: the renderer allocates nothing for an empty buffer,
    // then fails to fill it once the first real path replaces it.
    let mesh = meshes.add(line_strip([Vec3::ZERO; 2]));
    commands.spawn((
        InGame,
        Trace {
            mesh: mesh.clone(),
            timer: Timer::from_seconds(REFRESH, TimerMode::Repeating),
        },
        WorldPos::default(),
        Mesh3d(mesh),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.62, 0.25, 0.7),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        // The mesh changes under it: its bounds at spawn would cull it wrongly.
        NoFrustumCulling,
        Transform::default(),
        Visibility::Hidden,
    ));
}

/// Where the path goes, relative to the body: one period sampled when the orbit closes; when it
/// is open, the way out until `limit` from the body, the samples bunched near the probe.
pub fn path(relative: &orbit::State, mu: f64, limit: f64) -> (Vec<DVec3>, bool) {
    if let Some(period) = orbit::period(relative, mu) {
        let points = (0..SAMPLES)
            .map(|k| {
                let t = period * k as f64 / SAMPLES as f64;
                dvec(orbit::propagate(relative, mu, t).position)
            })
            .collect();
        return (points, true);
    }
    // Long enough to cross the limit at the speed it has, with room for slowing down.
    let r = orbit::length(relative.position);
    let v = orbit::length(relative.velocity).max(1.0);
    let horizon = 4.0 * (limit + r) / v;
    let mut points = Vec::with_capacity(SAMPLES);
    for k in 0..SAMPLES {
        let f = k as f64 / (SAMPLES - 1) as f64;
        let at = dvec(orbit::propagate(relative, mu, horizon * f * f).position);
        points.push(at);
        if at.length() > limit {
            break;
        }
    }
    (points, false)
}

#[allow(clippy::type_complexity)]
fn trace(
    time: Res<Time>,
    session: Res<Session>,
    mut meshes: ResMut<Assets<Mesh>>,
    probe: Query<(&Probe, &WorldPos, &WorldVel), Without<Trace>>,
    planets: Query<(&PlanetBody, &WorldPos, &WorldVel, &Gravity), Without<Trace>>,
    stars: Query<&Gravity, With<Star>>,
    mut traces: Query<(&mut Trace, &mut WorldPos, &mut Visibility)>,
) {
    let (Ok((probe, position, velocity)), Ok((mut trace, mut placed, mut visibility))) =
        (probe.single(), traces.single_mut())
    else {
        return;
    };
    let system = &session.welcome.home;
    let now = session.universe_time(&time);
    let ruling = system.dominant(v3(position.0), now);
    let around = match ruling {
        Some(i) => planets
            .iter()
            .find(|(p, ..)| p.1 == i)
            .map(|(_, at, v, g)| (at.0, v.0, *g, system.sphere_of_influence(i))),
        // Around the star, an open path is drawn out to well past the last world.
        None => stars.single().ok().map(|g| {
            let outer = system.planets.iter().map(|p| p.orbit.a).fold(0.0, f64::max);
            (DVec3::ZERO, DVec3::ZERO, *g, outer * 3.0)
        }),
    };
    let Some((body_at, body_velocity, gravity, limit)) = around else {
        return;
    };
    // The path rides with its body every frame; its shape is recomputed now and then.
    placed.0 = body_at;
    if probe.driving {
        *visibility = Visibility::Hidden;
        return;
    }
    *visibility = Visibility::Inherited;
    if !trace.timer.tick(time.delta()).just_finished() {
        return;
    }
    let relative = state(position.0 - body_at, velocity.0 - body_velocity);
    let (points, closed) = path(&relative, gravity.mu, limit);
    let points = points.into_iter().map(|p| p.as_vec3());
    let mesh = if closed {
        line_loop(points)
    } else {
        line_strip(points)
    };
    if let Some(mut slot) = meshes.get_mut(&trace.mesh) {
        *slot = mesh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU: f64 = 3.986e14;

    #[test]
    fn a_closed_orbit_is_drawn_round_and_an_open_one_out() {
        let r = 7.0e6;
        let v = (MU / r).sqrt();
        let circle = state(DVec3::new(r, 0.0, 0.0), DVec3::new(0.0, 0.0, -v));
        let (points, closed) = path(&circle, MU, 1.0e9);
        assert!(closed);
        assert_eq!(points.len(), SAMPLES);
        assert!(points.iter().all(|p| (p.length() - r).abs() < 1.0));

        let fast = state(DVec3::new(r, 0.0, 0.0), DVec3::new(0.0, 0.0, -2.0 * v));
        let (points, closed) = path(&fast, MU, 1.0e9);
        assert!(!closed);
        assert!(points.last().unwrap().length() > 1.0e9);
        // Outward all the way from periapsis (give or take rounding, where it barely moves).
        assert!(
            points
                .windows(2)
                .all(|w| w[1].length() >= w[0].length() - 1.0e-3)
        );
    }
}
