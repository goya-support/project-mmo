//! What is seen of the giant station from its deck: the hull the deck is set in, two habitat rings
//! more than a kilometre across rising over the horizon, spires lit window by window, and solar
//! arrays far out. The Sun is below the deck, so all of it stands dark against the Milky Way, lit
//! from beneath, its windows glowing.

use bevy::prelude::*;
use mmo_protocol::procgen::Rng;

use super::build::{Builder, Rgba, shade};

/// A habitat ring: it turns slowly about its axis.
#[derive(Component)]
pub struct Spin(pub f32);

const HULL: Rgba = [0.3, 0.31, 0.34, 1.0];
const PANEL: Rgba = [0.05, 0.08, 0.18, 1.0];
const WINDOW: Rgba = [2.2, 1.7, 1.1, 1.0];
const NAV_RED: Rgba = [3.0, 0.3, 0.2, 1.0];

pub fn spawn_outside(
    aboard: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    painted: Handle<StandardMaterial>,
    glowing: Handle<StandardMaterial>,
) {
    let mut paint = Builder::default();
    let mut glow = Builder::default();
    let v = Vec3::new;
    let mut rng = Rng::new(0xE7E2);

    // The hull the deck is set in, reaching out past the spaceport's mouth as an apron.
    paint.cuboid(
        v(-110.0, -45.0, -300.0),
        v(130.0, -3.05, 40.0),
        shade(HULL, 0.8),
    );

    // Spires around the deck, near and far, their windows lit here and there.
    for i in 0..14 {
        let angle = i as f32 / 14.0 * std::f32::consts::TAU + rng.range(-0.15, 0.15);
        let distance = rng.range(350.0, 1100.0);
        let at = v(
            angle.cos() * distance + 10.0,
            0.0,
            angle.sin() * distance - 100.0,
        );
        let half = rng.range(18.0, 40.0);
        let height = rng.range(120.0, 520.0);
        let base = -60.0;
        paint.cuboid(
            v(at.x - half, base, at.z - half),
            v(at.x + half, height, at.z + half),
            HULL,
        );
        // A crown, a little wider.
        paint.cuboid(
            v(at.x - half * 1.2, height, at.z - half * 1.2),
            v(at.x + half * 1.2, height + 8.0, at.z + half * 1.2),
            shade(HULL, 0.7),
        );
        // Rows of windows on its four faces.
        for floor in 0..((height / 12.0) as i32) {
            let y = floor as f32 * 12.0 + 6.0;
            for side in 0..4 {
                if rng.unit() < 0.45 {
                    continue;
                }
                let (n, t) = match side {
                    0 => (Vec3::X, Vec3::Z),
                    1 => (Vec3::NEG_X, Vec3::NEG_Z),
                    2 => (Vec3::Z, Vec3::NEG_X),
                    _ => (Vec3::NEG_Z, Vec3::X),
                };
                let c = at + n * (half + 0.3) + Vec3::Y * y;
                let w = half * rng.range(0.3, 0.9);
                glow.quad(
                    [
                        c - t * w,
                        c + t * w,
                        c + t * w + Vec3::Y * 2.0,
                        c - t * w + Vec3::Y * 2.0,
                    ],
                    WINDOW,
                );
            }
        }
        // A red light on top, for the ships.
        let top = at + Vec3::Y * (height + 8.0);
        glow.cuboid(top - Vec3::splat(1.5), top + Vec3::splat(1.5), NAV_RED);
    }

    // Solar arrays, far out either side, raised on masts.
    for side in [-1.0f32, 1.0] {
        let x = side * 1700.0;
        paint.cuboid(v(x - 6.0, -100.0, -306.0), v(x + 6.0, 60.0, -294.0), HULL);
        for k in 0..6 {
            let z0 = -900.0 + k as f32 * 220.0;
            paint.cuboid(
                v(x - 180.0, 60.0, z0),
                v(x + 180.0, 63.0, z0 + 200.0),
                PANEL,
            );
        }
        paint.cuboid(v(x - 3.0, 58.0, -900.0), v(x + 3.0, 61.0, 420.0), HULL);
    }

    aboard.spawn((
        Mesh3d(meshes.add(paint.build())),
        MeshMaterial3d(painted.clone()),
    ));
    aboard.spawn((
        Mesh3d(meshes.add(glow.build())),
        MeshMaterial3d(glowing.clone()),
    ));

    // Two habitat rings, standing across the deck's line, one behind the cabin, one beyond the
    // spaceport's mouth: arches climbing out of the horizon.
    for (center, radius) in [
        (v(0.0, -250.0, 1100.0), 800.0),
        (v(0.0, -300.0, -1700.0), 1000.0),
    ] {
        let tube = radius * 0.04;
        let mut ring_glow = Builder::default();
        // Windows all round the ring's inner face, in its own frame (its axis along y).
        for k in 0..240 {
            let a = k as f32 / 240.0 * std::f32::consts::TAU;
            let (sin, cos) = a.sin_cos();
            let inner = radius - tube * 0.98;
            let c = v(cos * inner, 0.0, sin * inner);
            let t = v(-sin, 0.0, cos) * (radius * 0.008);
            ring_glow.quad(
                [
                    c - t - Vec3::Y * 2.5,
                    c + t - Vec3::Y * 2.5,
                    c + t + Vec3::Y * 2.5,
                    c - t + Vec3::Y * 2.5,
                ],
                WINDOW,
            );
        }
        // Spokes to a hub.
        let mut spokes = Builder::default();
        for k in 0..6 {
            let a = k as f32 / 6.0 * std::f32::consts::TAU;
            spokes.turned_box(
                v(a.cos(), 0.0, a.sin()) * radius * 0.5,
                v(radius * 0.5, tube * 0.3, tube * 0.3),
                -a,
                HULL,
            );
        }
        spokes.cylinder(Vec2::ZERO, tube * 2.5, -tube * 3.0, tube * 3.0, 24, HULL);
        // Turned so the ring stands upright, across the deck (its axis along x).
        let stand = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        aboard
            .spawn((
                Spin(0.01),
                Transform::from_translation(center).with_rotation(stand),
                Visibility::default(),
            ))
            .with_children(|ring| {
                ring.spawn((
                    Mesh3d(
                        meshes.add(
                            Torus::new(radius - tube, radius + tube)
                                .mesh()
                                .major_resolution(160)
                                .minor_resolution(16),
                        ),
                    ),
                    MeshMaterial3d(painted.clone()),
                ));
                ring.spawn((
                    Mesh3d(meshes.add(ring_glow.build())),
                    MeshMaterial3d(glowing.clone()),
                ));
                ring.spawn((
                    Mesh3d(meshes.add(spokes.build())),
                    MeshMaterial3d(painted.clone()),
                ));
            });
    }
}

/// The rings turn, slowly, as habitat rings do.
pub fn spin(time: Res<Time>, mut rings: Query<(&Spin, &mut Transform)>) {
    for (spin, mut transform) in &mut rings {
        transform.rotate_local_y(spin.0 * time.delta_secs());
    }
}
