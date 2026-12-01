//! The player's home system at real scale: its star, its planets on their Kepler orbits around
//! the universe clock, their orbits traced, and the star's light.

use bevy::asset::RenderAssetUsages;
use bevy::math::{DQuat, DVec3};
use bevy::mesh::{MeshBuilder, PrimitiveTopology, TorusMeshBuilder};
use bevy::prelude::*;
use mmo_protocol::orbit;
use mmo_protocol::terrain::Terrain;
use mmo_protocol::{Planet, PlanetKind};

use crate::atmosphere::Atmospheres;
use crate::navigation::Clickable;
use crate::space::{Gravity, Rails, Step, WorldPos, WorldVel, dvec};
use crate::terrain::Ground;
use crate::{InGame, Screen, Session};

pub struct SystemPlugin;

impl Plugin for SystemPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), spawn_system)
            .add_systems(
                Update,
                turn_planets
                    .in_set(Step::Late)
                    .run_if(in_state(Screen::Playing)),
            )
            .add_systems(
                PostUpdate,
                aim_starlight
                    .after(crate::probe::follow)
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

#[derive(Component)]
pub struct Star;

/// A planet: its description, and its index in the system.
#[derive(Component)]
pub struct PlanetBody(pub Planet, pub usize);

#[derive(Component)]
struct Starlight;

fn rgb(c: [f32; 3]) -> Color {
    Color::linear_rgb(c[0], c[1], c[2])
}

/// A closed curve through `points`, drawn as lines.
pub fn line_loop(points: impl IntoIterator<Item = Vec3>) -> Mesh {
    let mut positions: Vec<Vec3> = points.into_iter().collect();
    if let Some(first) = positions.first().copied() {
        positions.push(first);
    }
    line_strip(positions)
}

/// An open curve through `points`, drawn as lines.
pub fn line_strip(points: impl IntoIterator<Item = Vec3>) -> Mesh {
    let positions: Vec<[f32; 3]> = points.into_iter().map(|p| p.to_array()).collect();
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(PrimitiveTopology::LineStrip, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

pub fn spawn_system(
    mut commands: Commands,
    session: Res<Session>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut atmospheres: Atmospheres,
) {
    let system = &session.welcome.home;
    let now = session.universe_time(&time);
    let star_color = rgb(system.star.color);
    let star_radius = system.star.radius as f32;

    // The star: drawn far brighter than white, so the bloom gives it a corona. Its orbits are
    // drawn as its children, around it.
    let star = commands
        .spawn((
            InGame,
            Star,
            Gravity {
                mu: system.star.mu(),
                radius: system.star.radius,
            },
            Clickable {
                name: system.name.clone(),
                radius: star_radius,
            },
            WorldPos(DVec3::ZERO),
            WorldVel(DVec3::ZERO),
            Mesh3d(meshes.add(Sphere::new(star_radius).mesh().ico(5).expect("fine"))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: star_color,
                emissive: star_color.to_linear() * 30.0,
                unlit: true,
                ..default()
            })),
            Transform::default(),
        ))
        .with_children(|star| {
            star.spawn((
                Mesh3d(meshes.add(Sphere::new(star_radius * 1.6).mesh().ico(4).expect("fine"))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: star_color.with_alpha(0.08),
                    emissive: star_color.to_linear() * 0.6,
                    unlit: true,
                    alpha_mode: AlphaMode::Add,
                    ..default()
                })),
            ));
        })
        .id();

    commands.spawn((
        InGame,
        Starlight,
        DirectionalLight {
            color: star_color,
            illuminance: 9_000.0,
            ..default()
        },
        Transform::default(),
    ));

    let orbit_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.4, 0.6, 1.0, 0.35),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });

    for (index, planet) in system.planets.iter().enumerate() {
        let color = rgb(planet.color);
        let radius = planet.radius as f32;
        let state = system.planet_state(index, now);
        let mut body = commands.spawn((
            InGame,
            PlanetBody(planet.clone(), index),
            Clickable {
                name: planet.name.clone(),
                radius,
            },
            Gravity {
                mu: planet.mu(),
                radius: planet.radius,
            },
            Rails::Planet(index),
            WorldPos(dvec(state.position)),
            WorldVel(dvec(state.velocity)),
            Transform::default(),
            Visibility::default(),
        ));
        match Terrain::of(planet) {
            // Its ground, streamed in chunks (see terrain.rs), coloured vertex by vertex.
            Some(terrain) => {
                let ground = materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.9,
                    // Lava glows a little on the night side.
                    emissive: if planet.kind == PlanetKind::Molten {
                        LinearRgba::rgb(0.12, 0.03, 0.0)
                    } else {
                        LinearRgba::BLACK
                    },
                    // The skirts under the chunks' edges face either way.
                    cull_mode: None,
                    ..default()
                });
                body.insert(Ground::new(terrain, ground));
            }
            // A gas giant is all clouds: a smooth sphere.
            None => {
                body.insert((
                    Mesh3d(meshes.add(Sphere::new(radius).mesh().uv(384, 192))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: color,
                        perceptual_roughness: 0.85,
                        ..default()
                    })),
                ));
            }
        }
        let air = atmospheres.add(planet, &mut meshes);
        body.with_children(|body| {
            for shell in air {
                body.spawn(shell);
            }
            if planet.has_ring {
                body.spawn((
                    Mesh3d(
                        meshes.add(
                            TorusMeshBuilder {
                                torus: Torus {
                                    minor_radius: radius * 0.45,
                                    major_radius: radius * 1.9,
                                },
                                minor_resolution: 12,
                                major_resolution: 128,
                                ..default()
                            }
                            .build(),
                        ),
                    ),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: color.mix(&Color::WHITE, 0.4).with_alpha(0.55),
                        alpha_mode: AlphaMode::Blend,
                        perceptual_roughness: 1.0,
                        ..default()
                    })),
                    Transform::from_rotation(Quat::from_rotation_x(0.35))
                        .with_scale(Vec3::new(1.0, 0.03, 1.0)),
                ));
            }
        });

        // Its orbit, traced around the star: one period, sampled.
        let mu = system.star.mu();
        let start = planet.orbit.elements().state(mu);
        let period = orbit::period(&start, mu).unwrap_or(1.0);
        let points = (0..720).map(|k| {
            let at = orbit::propagate(&start, mu, period * k as f64 / 720.0).position;
            dvec(at).as_vec3()
        });
        commands.entity(star).with_child((
            Mesh3d(meshes.add(line_loop(points))),
            MeshMaterial3d(orbit_material.clone()),
        ));
    }
}

/// Planets turn on themselves, each in its own day.
fn turn_planets(
    time: Res<Time>,
    session: Res<Session>,
    mut planets: Query<(&PlanetBody, &mut Transform)>,
) {
    let now = session.universe_time(&time);
    for (planet, mut transform) in &mut planets {
        transform.rotation = planet_spin(&planet.0, now).as_quat();
    }
}

/// How far a planet has turned on itself at universe time `now`: in 64 bits, as its ground is
/// placed by it to the centimetre.
pub fn planet_spin(planet: &Planet, now: f64) -> DQuat {
    let turns = (now / planet.day).fract();
    DQuat::from_rotation_y(turns * std::f64::consts::TAU)
}

/// The star is a point, but a directional light aimed from it at what the camera looks at lights
/// everything there as the star would.
fn aim_starlight(
    stars: Query<&Transform, (With<Star>, Without<Starlight>)>,
    mut light: Query<&mut Transform, With<Starlight>>,
) {
    let (Ok(star), Ok(mut light)) = (stars.single(), light.single_mut()) else {
        return;
    };
    // What the camera looks at is rendered at the origin.
    let direction = (-star.translation).normalize_or(Vec3::NEG_Z);
    *light = Transform::default().looking_to(direction, direction.any_orthonormal_vector());
}
