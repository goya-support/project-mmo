//! Everlasting Encounter (Éternelle Rencontre): humanity's first giant station, near the Sun–Earth
//! L2 point, where every player first arrives. Its walkable deck ([`deck`]): a cabin, a corridor,
//! the promenade under the stars, the boarding gallery, the spaceport where the player's ship
//! waits among others. Built from the layout ([`build`], [`ship`]) and seen from inside against
//! the rest of the giant station ([`outside`]).
//!
//! The deck faces away from the Sun: above it is always the night side, the Milky Way overhead.
//! Artificial gravity holds everyone to the deck (along the station's -y), so nobody floats.
//!
//! The station is on rails ([`Rails::Station`]): its place comes from the universe clock, the same
//! for everyone. Everything aboard lives in its frame: metres from its origin, the deck at y = 0.

mod build;
pub mod deck;
mod outside;
mod ship;

use bevy::math::DVec3;
use bevy::prelude::*;

pub use deck::{ARRIVAL, ARRIVAL_HEADING, BOARDING, BOARDING_REACH, Deck};

use crate::space::{Focus, Rails, Step, WorldPos, WorldVel, dvec};
use crate::{InGame, Screen, Session};
use build::Builder;
use deck::{PADS, ROOMS, Style};

pub struct StationPlugin;

impl Plugin for StationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Deck::layout())
            .add_systems(OnEnter(Screen::Playing), spawn_station)
            .add_systems(
                Update,
                (turn_from_sun.in_set(Step::Late), outside::spin).run_if(in_state(Screen::Playing)),
            );
    }
}

/// The station itself: the entity everything aboard hangs from.
#[derive(Component)]
pub struct Station;

pub fn spawn_station(
    mut commands: Commands,
    session: Res<Session>,
    time: Res<Time>,
    deck: Res<Deck>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut focus: ResMut<Focus>,
) {
    let now = session.universe_time(&time);
    let state = mmo_protocol::sol::station_state(&session.welcome.system, now);
    let painted = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.65,
        ..default()
    });
    // Ships' wings and fins are thin slabs, seen from both sides.
    let painted_both = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.45,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    // What glows: unlit, its colours per vertex (above 1 for the bloom), seen from both sides.
    let glowing = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        cull_mode: None,
        ..default()
    });

    let (paint, glow) = build::insides(&deck);

    // The way to the ship, marked on the deck: chevrons every cell, glowing.
    let mut guide = Builder::default();
    let path = deck.path(ARRIVAL, BOARDING);
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let along = (b - a).normalize_or(Vec3::NEG_Z);
        let side = along.cross(Vec3::Y);
        let at = a + Vec3::Y * 0.02;
        let tip = at + along * 0.45;
        let back = at - along * 0.15;
        for w in [-1.0f32, 1.0] {
            let wing = back + side * 0.4 * w;
            guide.quad(
                [tip, wing, wing - along * 0.18, tip - along * 0.18],
                [0.15, 1.3, 1.8, 1.0],
            );
        }
    }

    // The force field across the spaceport's mouth.
    let port = &ROOMS[4];
    let (port_min, port_max) = port.bounds();
    let mut field = Builder::default();
    field.quad(
        [
            Vec3::new(port_min.x, 0.0, port_min.y),
            Vec3::new(port_max.x, 0.0, port_min.y),
            Vec3::new(port_max.x, port.ceiling, port_min.y),
            Vec3::new(port_min.x, port.ceiling, port_min.y),
        ],
        [1.0, 1.0, 1.0, 1.0],
    );
    let field_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.3, 0.7, 1.0, 0.06),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });

    let station = commands
        .spawn((
            InGame,
            Station,
            Rails::Station,
            WorldPos(dvec(state.position)),
            WorldVel(dvec(state.velocity)),
            Transform::from_rotation(facing_away_from(dvec(state.position))),
            Visibility::default(),
        ))
        .id();
    focus.0 = Some(station);
    commands.entity(station).with_children(|aboard| {
        aboard.spawn((
            Mesh3d(meshes.add(paint.build())),
            MeshMaterial3d(painted.clone()),
        ));
        aboard.spawn((
            Mesh3d(meshes.add(glow.build())),
            MeshMaterial3d(glowing.clone()),
        ));
        aboard.spawn((
            Mesh3d(meshes.add(guide.build())),
            MeshMaterial3d(glowing.clone()),
        ));
        aboard.spawn((
            Mesh3d(meshes.add(field.build())),
            MeshMaterial3d(field_material),
        ));

        // The ships on their pads.
        for (at, kind) in PADS {
            let (hull, glows, canopy) = ship::ship(kind);
            aboard
                .spawn((Transform::from_translation(at), Visibility::default()))
                .with_children(|ship| {
                    ship.spawn((
                        Mesh3d(meshes.add(hull.build())),
                        MeshMaterial3d(painted_both.clone()),
                    ));
                    ship.spawn((
                        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(24, 12))),
                        MeshMaterial3d(materials.add(StandardMaterial {
                            base_color: Color::srgb(0.04, 0.08, 0.14),
                            perceptual_roughness: 0.08,
                            reflectance: 0.9,
                            ..default()
                        })),
                        Transform::from_translation(canopy).with_scale(Vec3::new(1.4, 0.8, 2.6)),
                    ));
                    for engine in glows {
                        ship.spawn((
                            Mesh3d(meshes.add(Circle::new(engine.radius))),
                            MeshMaterial3d(materials.add(StandardMaterial {
                                base_color: LinearRgba::rgb(0.3, 0.8, 1.8).into(),
                                unlit: true,
                                cull_mode: None,
                                ..default()
                            })),
                            Transform::from_translation(engine.at),
                        ));
                    }
                });
        }

        // The boarding point: a ring of light at the foot of the ramp.
        aboard.spawn((
            Mesh3d(meshes.add(Annulus::new(1.0, 1.25).mesh().resolution(48))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: LinearRgba::rgb(0.3, 2.5, 0.8).into(),
                unlit: true,
                cull_mode: None,
                ..default()
            })),
            Transform::from_translation(BOARDING + Vec3::Y * 0.03)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        ));

        // Lights: in every room, spread over its floor, warmer in the cabin and the promenade.
        for room in &ROOMS {
            let (min, max) = room.bounds();
            let (spacing, color, strength) = match room.style {
                Style::Cabin => (12.0, Color::srgb(1.0, 0.85, 0.65), 0.6),
                Style::Corridor => (10.0, Color::srgb(0.85, 0.92, 1.0), 0.7),
                Style::Promenade => (20.0, Color::srgb(1.0, 0.9, 0.75), 2.5),
                Style::Hangar => (40.0, Color::srgb(0.85, 0.9, 1.0), 8.0),
            };
            let count = ((max - min) / spacing).ceil().max(Vec2::ONE);
            for i in 0..count.x as i32 {
                for j in 0..count.y as i32 {
                    // Off the glass roofs' beams (every 6 m), so no beam glows like a tube.
                    let p = min
                        + (max - min) * (Vec2::new(i as f32, j as f32) + 0.5) / count
                        + Vec2::splat(1.5);
                    aboard.spawn((
                        PointLight {
                            color,
                            intensity: 180_000.0 * strength,
                            range: room.ceiling.max(8.0) * 2.5 + spacing,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(p.x, room.ceiling * 0.65, p.y),
                    ));
                }
            }
        }

        outside::spawn_outside(aboard, &mut meshes, painted.clone(), glowing.clone());
    });
}

/// The station's turning: its up (the deck's normal) points away from the Sun, so the deck is
/// always on the night side; its -z (toward the spaceport) points as near the ecliptic's north as
/// that allows.
pub fn facing_away_from(position: DVec3) -> Quat {
    let up = position.normalize_or(DVec3::X).as_vec3();
    let north = Vec3::Y;
    let forward = (north - up * north.dot(up)).normalize_or(up.any_orthonormal_vector());
    Transform::default().looking_to(forward, up).rotation
}

fn turn_from_sun(mut stations: Query<(&WorldPos, &mut Transform), With<Station>>) {
    for (position, mut transform) in &mut stations {
        transform.rotation = facing_away_from(position.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deck_faces_away_from_the_sun() {
        let at = DVec3::new(1.5e11, 7.0e8, -3.0e10);
        let turn = facing_away_from(at);
        let up = turn * Vec3::Y;
        assert!(up.dot(at.normalize().as_vec3()) > 0.999);
    }
}
