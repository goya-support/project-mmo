//! Stations: a station core the probe builds in space, and the building mode it opens.
//!
//! The player right-clicks empty space and picks "Build a station core here": the probe stops,
//! and for a few seconds its lasers weave the core out of nothing, scaffold rings closing in on
//! a growing block. The finished core is fixed in the home system and kept by the server.
//!
//! Right-clicking the core offers "Build on this station": the building mode. It is the one place
//! in the game with an up, the station's own: a grid lies under the core, the view turns around a
//! focus point without rolling, and blocks are placed on the faces of the blocks already there.

use std::collections::HashSet;

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::DVec3;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use mmo_protocol::{ClientMessage, MAX_STATION_BLOCKS, StarSystem, StationOrbit};

use crate::navigation::{Clickable, Destination};
use crate::net::Connection;
use crate::probe::{Piloting, Probe, ProbeView};
use crate::sky::MainCamera;
use crate::space::{Rails, WorldPos, WorldVel, dvec, state, v3};
use crate::{InGame, Screen, Session};

/// The size of a block, in game units.
pub const BLOCK: f32 = 2.0;
/// How long building a station core takes, in seconds.
const BUILD_TIME: f32 = 10.0;
/// How far ahead of the probe a station core is built.
const BUILD_DISTANCE: f32 = 32.0;
/// How far the building grid reaches from the core, in blocks.
const GRID_REACH: i32 = 16;
const LOOK_SENSITIVITY: f32 = 0.005;
const FOCUS_SPEED: f32 = 12.0;
/// A right click that moved less than this, in pixels, removes a block instead of turning.
const CLICK_SLOP: f32 = 6.0;

pub struct StationPlugin;

impl Plugin for StationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StationRequest>()
            .init_resource::<ConstructionProgress>()
            .add_systems(
                OnEnter(Screen::Playing),
                (setup_assets, spawn_known_stations).chain(),
            )
            .add_systems(
                Update,
                (
                    (handle_request, construct)
                        .chain()
                        .in_set(crate::space::Step::Late),
                    turn_rings,
                    fit_click_radius,
                    (
                        leave_building.after(crate::probe::switch),
                        aim_block,
                        place_and_remove,
                    )
                        .chain(),
                )
                    .run_if(in_state(Screen::Playing)),
            )
            // The building view is set around the floating origin, like the probe's.
            .add_systems(
                PostUpdate,
                build_view
                    .after(crate::probe::follow)
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

/// What the menu asked of stations, done on the next frame.
#[derive(Resource, Default)]
pub struct StationRequest(pub Option<StationOrder>);

pub enum StationOrder {
    /// Start building a station core in front of the probe.
    BuildHere,
    /// Open the building mode on this station.
    Enter(Entity),
    /// A finished station with these blocks, at once, for captures.
    BuildInstantly(Vec<IVec3>),
}

/// How far the station core under construction is, from 0 to 1, if one is.
#[derive(Resource, Default)]
pub struct ConstructionProgress(pub Option<f32>);

/// A station: its id on the server, and the cells of its blocks, the core's included.
#[derive(Component)]
pub struct Station {
    pub id: u64,
    pub cells: HashSet<IVec3>,
}

/// A block of a station, at its cell.
#[derive(Component)]
struct BlockCell(IVec3);

/// The ring of light turning around a station core.
#[derive(Component)]
struct StationRing(f32);

/// A station core being built, on the orbit it will keep.
#[derive(Component)]
struct Construction {
    id: u64,
    started: f64,
    orbit: StationOrbit,
}

#[derive(Component)]
struct Scaffold {
    axis: Vec3,
    speed: f32,
}

#[derive(Component)]
struct Growing;

#[derive(Component)]
struct Spark(u32);

#[derive(Component)]
struct Laser(usize);

/// Where the next block goes (shown by the ghost), and which block a right click would take off.
#[derive(Resource, Default)]
struct Aim {
    place: Option<IVec3>,
    remove: Option<IVec3>,
}

#[derive(Component)]
struct Ghost;

#[derive(Component)]
struct Grid;

/// The building view: around a focus point in the station's grid, turning against the station's
/// axes, never rolling.
#[derive(Resource)]
pub struct BuildView {
    focus: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    /// How far the cursor has moved since the right button went down.
    right_drag: f32,
}

#[derive(Resource)]
struct StationAssets {
    core: Handle<Mesh>,
    block: Handle<Mesh>,
    ring: Handle<Mesh>,
    scaffold: Handle<Mesh>,
    spark: Handle<Mesh>,
    beam: Handle<Mesh>,
    hull: Handle<StandardMaterial>,
    panel: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    laser: Handle<StandardMaterial>,
    growing: Handle<StandardMaterial>,
    ghost: Handle<StandardMaterial>,
    grid: Handle<StandardMaterial>,
}

fn setup_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Aim::default());
    commands.insert_resource(StationRequest::default());
    commands.insert_resource(ConstructionProgress::default());
    commands.insert_resource(StationAssets {
        core: meshes.add(Cuboid::from_length(BLOCK)),
        block: meshes.add(Cuboid::from_length(BLOCK * 0.97)),
        ring: meshes.add(Torus {
            minor_radius: 0.06,
            major_radius: BLOCK * 0.95,
        }),
        scaffold: meshes.add(Torus {
            minor_radius: 0.05,
            major_radius: 1.0,
        }),
        spark: meshes.add(Sphere::new(0.09).mesh().ico(1).expect("fine")),
        beam: meshes.add(Cylinder::new(0.045, 1.0)),
        // Hardly metallic: metal mirrors the black of space, and a station on the night side
        // went black with it. A faint glow of their own keeps their shapes readable there.
        hull: materials.add(StandardMaterial {
            base_color: Color::srgb(0.88, 0.89, 0.92),
            emissive: LinearRgba::rgb(0.06, 0.065, 0.08),
            metallic: 0.05,
            perceptual_roughness: 0.6,
            ..default()
        }),
        panel: materials.add(StandardMaterial {
            base_color: Color::srgb(0.62, 0.68, 0.78),
            emissive: LinearRgba::rgb(0.04, 0.05, 0.07),
            metallic: 0.05,
            perceptual_roughness: 0.7,
            ..default()
        }),
        glow: materials.add(StandardMaterial {
            base_color: Color::srgb(0.3, 0.9, 1.0),
            emissive: LinearRgba::rgb(0.6, 2.8, 4.0),
            unlit: true,
            ..default()
        }),
        laser: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.6, 0.3),
            emissive: LinearRgba::rgb(9.0, 3.5, 0.8),
            unlit: true,
            ..default()
        }),
        growing: materials.add(StandardMaterial {
            base_color: Color::srgba(0.5, 0.9, 1.0, 0.45),
            emissive: LinearRgba::rgb(0.4, 1.6, 2.6),
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        ghost: materials.add(StandardMaterial {
            base_color: Color::srgba(0.4, 0.9, 1.0, 0.25),
            emissive: LinearRgba::rgb(0.2, 0.8, 1.2),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
        grid: materials.add(StandardMaterial {
            base_color: Color::srgba(0.4, 0.7, 1.0, 0.22),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

fn spawn_known_stations(
    mut commands: Commands,
    session: Res<Session>,
    time: Res<Time>,
    assets: Res<StationAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let now = session.universe_time(&time);
    for station in &session.welcome.stations {
        let cells = station.blocks.iter().map(|c| IVec3::from_array(*c));
        let at = session.welcome.home.station_state(&station.orbit, now);
        spawn_station(
            &mut commands,
            &assets,
            &mut meshes,
            station.id,
            station.orbit,
            dvec(at.position),
            Quat::from_array(station.rotation).normalize(),
            cells,
        );
    }
}

/// The orbit something at `position` with `velocity` (around the star) keeps from `now` on:
/// around the body whose gravity rules there.
fn orbit_here(system: &StarSystem, position: DVec3, velocity: DVec3, now: f64) -> StationOrbit {
    let parent = system.dominant(v3(position), now);
    let (body_position, body_velocity) = match parent {
        Some(i) => {
            let body = system.planet_state(i, now);
            (dvec(body.position), dvec(body.velocity))
        }
        None => (DVec3::ZERO, DVec3::ZERO),
    };
    StationOrbit {
        parent,
        state: state(position - body_position, velocity - body_velocity),
        epoch: now,
    }
}

fn block_bundle(assets: &StationAssets, cell: IVec3) -> impl Bundle {
    (
        BlockCell(cell),
        Mesh3d(assets.block.clone()),
        MeshMaterial3d(assets.panel.clone()),
        Transform::from_translation(cell.as_vec3() * BLOCK),
    )
}

/// A finished station on its orbit: the core, its ring, its blocks, and the grid of the building
/// mode, hidden until then.
#[allow(clippy::too_many_arguments)]
fn spawn_station(
    commands: &mut Commands,
    assets: &StationAssets,
    meshes: &mut Assets<Mesh>,
    id: u64,
    orbit: StationOrbit,
    at: DVec3,
    rotation: Quat,
    blocks: impl IntoIterator<Item = IVec3>,
) -> Entity {
    let blocks: Vec<IVec3> = blocks.into_iter().filter(|c| *c != IVec3::ZERO).collect();
    let mut cells: HashSet<IVec3> = blocks.iter().copied().collect();
    cells.insert(IVec3::ZERO);
    let grid = meshes.add(grid_mesh());
    commands
        .spawn((
            InGame,
            Station { id, cells },
            Clickable {
                name: "Station core".into(),
                radius: BLOCK,
            },
            Rails::Station(orbit),
            WorldPos(at),
            WorldVel::default(),
            Transform::from_rotation(rotation),
            Visibility::default(),
        ))
        .with_children(|station| {
            station.spawn((
                BlockCell(IVec3::ZERO),
                Mesh3d(assets.core.clone()),
                MeshMaterial3d(assets.hull.clone()),
            ));
            for (k, speed) in [(0, 0.6f32), (1, -0.45)] {
                station.spawn((
                    StationRing(speed),
                    Mesh3d(assets.ring.clone()),
                    MeshMaterial3d(assets.glow.clone()),
                    Transform::from_rotation(Quat::from_rotation_x(k as f32 * 1.2)),
                ));
            }
            for cell in blocks {
                station.spawn(block_bundle(assets, cell));
            }
            station.spawn((
                Grid,
                Mesh3d(grid),
                MeshMaterial3d(assets.grid.clone()),
                Transform::from_xyz(0.0, -BLOCK / 2.0, 0.0),
                Visibility::Hidden,
            ));
        })
        .id()
}

/// Lines across the station's horizontal plane, one per cell: the building mode's floor.
fn grid_mesh() -> Mesh {
    let mut positions = Vec::new();
    let reach = GRID_REACH as f32 * BLOCK + BLOCK / 2.0;
    for i in -GRID_REACH..=GRID_REACH + 1 {
        let at = (i as f32 - 0.5) * BLOCK;
        positions.push([at, 0.0, -reach]);
        positions.push([at, 0.0, reach]);
        positions.push([-reach, 0.0, at]);
        positions.push([reach, 0.0, at]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    let indices = (0..positions.len() as u32).collect();
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
}

fn new_station_id(time: &Time) -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    mmo_protocol::procgen::Rng::new(nanos ^ time.elapsed().as_nanos() as u64).next_u64() >> 11
}

#[allow(clippy::too_many_arguments)]
fn handle_request(
    mut commands: Commands,
    mut request: ResMut<StationRequest>,
    time: Res<Time>,
    assets: Res<StationAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut piloting: ResMut<Piloting>,
    mut destination: ResMut<Destination>,
    view: Res<ProbeView>,
    session: Res<Session>,
    probe: Query<(&Transform, &WorldPos, &WorldVel), With<Probe>>,
    constructions: Query<(), With<Construction>>,
    connection: Option<Res<Connection>>,
) {
    let Some(order) = request.0.take() else {
        return;
    };
    let Ok((probe, probe_at, probe_velocity)) = probe.single() else {
        return;
    };
    // Ahead of the probe and off to one side, where the view sees it past the hull, moving as
    // the probe moves: the station keeps the probe's orbit.
    let now = session.universe_time(&time);
    let site_at =
        probe_at.0 + (view.rotation * (Vec3::new(0.45, 0.15, -1.0) * BUILD_DISTANCE)).as_dvec3();
    let orbit = orbit_here(&session.welcome.home, site_at, probe_velocity.0, now);
    let site = Transform::from_rotation(probe.rotation);
    match order {
        StationOrder::BuildHere => {
            if !constructions.is_empty() {
                return;
            }
            // The probe stops to build.
            *destination = Destination::default();
            commands
                .spawn((
                    Rails::Station(orbit),
                    WorldPos(site_at),
                    WorldVel(probe_velocity.0),
                ))
                .insert(construction_bundle(
                    new_station_id(&time),
                    time.elapsed_secs_f64(),
                    orbit,
                    site,
                ))
                .with_children(|c| construction_parts(c, &assets));
            spawn_lasers(&mut commands, &assets);
        }
        StationOrder::Enter(station) => {
            *piloting = Piloting::Building(station);
            commands.insert_resource(BuildView {
                focus: Vec3::ZERO,
                yaw: 0.7,
                pitch: -0.45,
                distance: 16.0,
                right_drag: 0.0,
            });
        }
        StationOrder::BuildInstantly(blocks) => {
            let id = new_station_id(&time);
            spawn_station(
                &mut commands,
                &assets,
                &mut meshes,
                id,
                orbit,
                site_at,
                site.rotation,
                blocks.iter().copied(),
            );
            if let Some(connection) = &connection {
                connection.send(ClientMessage::StationBuilt {
                    id,
                    orbit,
                    rotation: site.rotation.to_array(),
                });
                for cell in blocks {
                    connection.send(ClientMessage::PlaceBlock {
                        station: id,
                        cell: cell.to_array(),
                    });
                }
            }
        }
    }
}

/// The construction site: three scaffold rings, the block growing between them, sparks where the
/// lasers touch it, and the lasers themselves from the probe.
fn construction_bundle(id: u64, now: f64, orbit: StationOrbit, site: Transform) -> impl Bundle {
    (
        InGame,
        Construction {
            id,
            started: now,
            orbit,
        },
        site,
        Visibility::default(),
    )
}

fn construction_parts(c: &mut ChildSpawnerCommands, assets: &StationAssets) {
    for (axis, speed) in [
        (Vec3::X, 2.4f32),
        (Vec3::new(0.0, 0.6, 0.8).normalize(), -1.9),
        (Vec3::new(0.7, 0.7, 0.0).normalize(), 1.5),
    ] {
        c.spawn((
            Scaffold { axis, speed },
            Mesh3d(assets.scaffold.clone()),
            MeshMaterial3d(assets.glow.clone()),
            Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, axis)),
        ));
    }
    c.spawn((
        Growing,
        Mesh3d(assets.core.clone()),
        MeshMaterial3d(assets.growing.clone()),
        Transform::from_scale(Vec3::splat(0.01)),
    ));
    for k in 0..14 {
        c.spawn((
            Spark(k),
            Mesh3d(assets.spark.clone()),
            MeshMaterial3d(assets.laser.clone()),
        ));
    }
}

fn spawn_lasers(commands: &mut Commands, assets: &StationAssets) {
    for k in 0..3 {
        commands.spawn((
            InGame,
            Laser(k),
            Mesh3d(assets.beam.clone()),
            MeshMaterial3d(assets.laser.clone()),
            Transform::default(),
        ));
    }
}

/// A cheap, stable pseudo-random number in [0, 1) from two integers.
fn noise(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65536.0
}

/// A point on the surface of the growing block, picked by `seed`.
fn surface_point(seed: u32, half: f32) -> Vec3 {
    let face = seed % 6;
    let u = (noise(seed, 1) * 2.0 - 1.0) * half;
    let v = (noise(seed, 2) * 2.0 - 1.0) * half;
    match face {
        0 => Vec3::new(half, u, v),
        1 => Vec3::new(-half, u, v),
        2 => Vec3::new(u, half, v),
        3 => Vec3::new(u, -half, v),
        4 => Vec3::new(u, v, half),
        _ => Vec3::new(u, v, -half),
    }
}

/// The construction under way, and its end: the finished core, sent to the server.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn construct(
    mut commands: Commands,
    time: Res<Time>,
    assets: Res<StationAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut progress: ResMut<ConstructionProgress>,
    connection: Option<Res<Connection>>,
    sites: Query<(Entity, &Construction, &Transform, &WorldPos, &Children)>,
    probe: Query<&Transform, (With<Probe>, Without<Construction>)>,
    mut parts: Query<
        (
            &mut Transform,
            Option<&Scaffold>,
            Option<&Spark>,
            Has<Growing>,
        ),
        (Without<Construction>, Without<Probe>, Without<Laser>),
    >,
    mut lasers: Query<
        (Entity, &Laser, &mut Transform),
        (
            Without<Construction>,
            Without<Probe>,
            Without<Scaffold>,
            Without<Growing>,
            Without<Spark>,
        ),
    >,
) {
    let Ok((site_entity, construction, site, site_at, children)) = sites.single() else {
        progress.0 = None;
        return;
    };
    let now = time.elapsed_secs_f64();
    let t = (((now - construction.started) as f32) / BUILD_TIME).clamp(0.0, 1.0);
    progress.0 = Some(t);
    let eased = t * t * (3.0 - 2.0 * t);
    let tick = (now * 14.0) as u32;

    for child in children.iter() {
        let Ok((mut transform, scaffold, spark, growing)) = parts.get_mut(child) else {
            continue;
        };
        if let Some(scaffold) = scaffold {
            // The rings close in on the block as it grows.
            let radius = 6.0 - 4.4 * eased;
            transform.rotate_axis(
                Dir3::new(scaffold.axis.cross(Vec3::Y).normalize_or(Vec3::Z)).unwrap_or(Dir3::Z),
                scaffold.speed * time.delta_secs(),
            );
            transform.scale = Vec3::splat(radius);
        } else if let Some(spark) = spark {
            let half = BLOCK / 2.0 * eased.max(0.05);
            transform.translation = surface_point(tick.wrapping_add(spark.0 * 7919), half);
            transform.scale = Vec3::splat(0.6 + noise(tick, spark.0) * 1.4);
        } else if growing {
            transform.scale = Vec3::splat(eased.max(0.01));
            transform.rotation = Quat::from_rotation_y((1.0 - eased) * 3.0);
        }
    }

    // The lasers: from three points around the probe's nose to the block, flickering.
    if let Ok(probe) = probe.single() {
        for (_, laser, mut transform) in &mut lasers {
            let angle = std::f32::consts::FRAC_PI_2 + laser.0 as f32 * std::f32::consts::TAU / 3.0;
            let from = probe.transform_point(Vec3::new(1.3 * angle.cos(), 1.3 * angle.sin(), -1.0));
            let half = BLOCK / 2.0 * eased.max(0.05);
            let to = site.transform_point(surface_point(
                tick.wrapping_add(laser.0 as u32 * 104_729),
                half,
            ));
            let span = to - from;
            let width = 0.6 + noise(tick, 99 + laser.0 as u32) * 0.9;
            transform.translation = from + span / 2.0;
            transform.rotation = Quat::from_rotation_arc(Vec3::Y, span.normalize_or(Vec3::Y));
            transform.scale = Vec3::new(width, span.length(), width);
        }
    }

    if t >= 1.0 {
        commands.entity(site_entity).despawn();
        for (laser, _, _) in &lasers {
            commands.entity(laser).despawn();
        }
        progress.0 = None;
        spawn_station(
            &mut commands,
            &assets,
            &mut meshes,
            construction.id,
            construction.orbit,
            site_at.0,
            site.rotation,
            [],
        );
        if let Some(connection) = connection {
            connection.send(ClientMessage::StationBuilt {
                id: construction.id,
                orbit: construction.orbit,
                rotation: site.rotation.to_array(),
            });
        }
    }
}

fn turn_rings(time: Res<Time>, mut rings: Query<(&StationRing, &mut Transform)>) {
    for (ring, mut transform) in &mut rings {
        transform.rotate_local_z(ring.0 * time.delta_secs());
    }
}

/// A station is clicked within the sphere around all its blocks.
fn fit_click_radius(mut stations: Query<(&Station, &mut Clickable), Changed<Station>>) {
    for (station, mut clickable) in &mut stations {
        let reach = station
            .cells
            .iter()
            .map(|c| c.as_vec3().length())
            .fold(0.0, f32::max);
        clickable.radius = reach * BLOCK + BLOCK;
    }
}

/// Escape or Tab leaves the building mode, back to the structure.
fn leave_building(
    keys: Res<ButtonInput<KeyCode>>,
    mut piloting: ResMut<Piloting>,
    mut grids: Query<&mut Visibility, With<Grid>>,
    mut ghosts: Query<Entity, With<Ghost>>,
    mut commands: Commands,
) {
    let building = matches!(*piloting, Piloting::Building(_));
    if building && (keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::Tab)) {
        *piloting = Piloting::Structure;
    }
    if !matches!(*piloting, Piloting::Building(_)) {
        for mut grid in &mut grids {
            *grid = Visibility::Hidden;
        }
        for ghost in &mut ghosts {
            commands.entity(ghost).despawn();
        }
    }
}

/// The building view: right drag turns it, the wheel brings it closer, ZQSD move its focus across
/// the station's floor, Space or R and Ctrl or F up and down the station's up.
#[allow(clippy::too_many_arguments)]
fn build_view(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    piloting: Res<Piloting>,
    view: Option<ResMut<BuildView>>,
    stations: Query<&Transform, (With<Station>, Without<MainCamera>)>,
    mut grids: Query<(&ChildOf, &mut Visibility), With<Grid>>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
    let (Piloting::Building(station_entity), Some(mut view)) = (*piloting, view) else {
        return;
    };
    let (Ok(station), Ok(mut camera)) = (stations.get(station_entity), camera.single_mut()) else {
        return;
    };
    for (parent, mut visibility) in &mut grids {
        *visibility = if parent.parent() == station_entity {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    if buttons.just_pressed(MouseButton::Right) {
        view.right_drag = 0.0;
    }
    if buttons.pressed(MouseButton::Right) {
        view.right_drag += motion.delta.length();
        view.yaw -= motion.delta.x * LOOK_SENSITIVITY;
        view.pitch = (view.pitch - motion.delta.y * LOOK_SENSITIVITY).clamp(-1.5, 1.5);
    }
    let notches = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    view.distance = (view.distance * 0.9f32.powf(notches)).clamp(4.0, 120.0);

    let pressed = |codes: &[KeyCode]| codes.iter().any(|c| keys.pressed(*c));
    let mut walk = Vec3::ZERO;
    if pressed(&[KeyCode::KeyW, KeyCode::ArrowUp]) {
        walk.z -= 1.0;
    }
    if pressed(&[KeyCode::KeyS, KeyCode::ArrowDown]) {
        walk.z += 1.0;
    }
    if pressed(&[KeyCode::KeyD, KeyCode::ArrowRight]) {
        walk.x += 1.0;
    }
    if pressed(&[KeyCode::KeyA, KeyCode::ArrowLeft]) {
        walk.x -= 1.0;
    }
    if pressed(&[KeyCode::Space, KeyCode::KeyR]) {
        walk.y += 1.0;
    }
    if pressed(&[KeyCode::ControlLeft, KeyCode::KeyC, KeyCode::KeyF]) {
        walk.y -= 1.0;
    }
    // Across the floor as the view faces it, and straight up and down the station's up.
    let flat = Quat::from_rotation_y(view.yaw) * Vec3::new(walk.x, 0.0, walk.z);
    let step = (flat.normalize_or_zero() + Vec3::Y * walk.y) * FOCUS_SPEED * time.delta_secs();
    view.focus += step;
    let reach = GRID_REACH as f32 * BLOCK;
    view.focus = view.focus.clamp(Vec3::splat(-reach), Vec3::splat(reach));

    let local = Quat::from_euler(EulerRot::YXZ, view.yaw, view.pitch, 0.0);
    camera.rotation = station.rotation * local;
    camera.translation = station.transform_point(view.focus + local * Vec3::Z * view.distance);
}

/// Where a ray enters a box, and through which face: the distance along the ray, and the face's
/// outward normal.
fn ray_box(origin: Vec3, direction: Vec3, min: Vec3, max: Vec3) -> Option<(f32, IVec3)> {
    let mut near = f32::NEG_INFINITY;
    let mut far = f32::INFINITY;
    let mut normal = IVec3::ZERO;
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d.abs() < 1e-8 {
            if o < min[axis] || o > max[axis] {
                return None;
            }
            continue;
        }
        let (mut t1, mut t2) = ((min[axis] - o) / d, (max[axis] - o) / d);
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        if t1 > near {
            near = t1;
            normal = IVec3::ZERO;
            normal[axis] = if d > 0.0 { -1 } else { 1 };
        }
        far = far.min(t2);
        if near > far {
            return None;
        }
    }
    (far >= 0.0 && near >= 0.0).then_some((near, normal))
}

/// The block under the cursor: where a new block would go, against the face pointed at, and
/// which block a right click would take off. A ghost shows the first.
#[allow(clippy::too_many_arguments)]
fn aim_block(
    mut commands: Commands,
    piloting: Res<Piloting>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    stations: Query<(&Station, &GlobalTransform)>,
    assets: Res<StationAssets>,
    mut aim: ResMut<Aim>,
    mut ghosts: Query<(Entity, &mut Transform, &ChildOf), With<Ghost>>,
) {
    let Piloting::Building(station_entity) = *piloting else {
        *aim = Aim::default();
        return;
    };
    let found = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (camera, camera_transform) = camera.single().ok()?;
        let ray = camera.viewport_to_world(camera_transform, cursor).ok()?;
        let (station, transform) = stations.get(station_entity).ok()?;
        let to_local = transform.affine().inverse();
        let origin = to_local.transform_point3(ray.origin);
        let direction = to_local.transform_vector3(*ray.direction).normalize();
        let half = Vec3::splat(BLOCK / 2.0);
        station
            .cells
            .iter()
            .filter_map(|cell| {
                let center = cell.as_vec3() * BLOCK;
                ray_box(origin, direction, center - half, center + half)
                    .map(|(t, normal)| (t, *cell, normal))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    })();
    *aim = match found {
        Some((_, cell, normal)) => Aim {
            place: Some(cell + normal),
            remove: (cell != IVec3::ZERO).then_some(cell),
        },
        None => Aim::default(),
    };

    match (aim.place, ghosts.single_mut()) {
        (Some(cell), Ok((_, mut transform, parent))) if parent.parent() == station_entity => {
            transform.translation = cell.as_vec3() * BLOCK;
        }
        (Some(cell), ghost) => {
            if let Ok((entity, _, _)) = ghost {
                commands.entity(entity).despawn();
            }
            commands.entity(station_entity).with_child((
                Ghost,
                Mesh3d(assets.core.clone()),
                MeshMaterial3d(assets.ghost.clone()),
                Transform::from_translation(cell.as_vec3() * BLOCK),
            ));
        }
        (None, Ok((entity, _, _))) => commands.entity(entity).despawn(),
        (None, Err(_)) => {}
    }
}

/// Left click places a block where the ghost is; a right click (not a drag) takes the pointed
/// block off. The core stays.
#[allow(clippy::too_many_arguments)]
fn place_and_remove(
    mut commands: Commands,
    piloting: Res<Piloting>,
    buttons: Res<ButtonInput<MouseButton>>,
    view: Option<Res<BuildView>>,
    aim: Res<Aim>,
    assets: Res<StationAssets>,
    connection: Option<Res<Connection>>,
    mut stations: Query<(&mut Station, &Children)>,
    blocks: Query<&BlockCell>,
) {
    let (Piloting::Building(station_entity), Some(view)) = (*piloting, view) else {
        return;
    };
    let Ok((mut station, children)) = stations.get_mut(station_entity) else {
        return;
    };
    let reach = GRID_REACH;
    if buttons.just_pressed(MouseButton::Left)
        && let Some(cell) = aim.place
        && cell.abs().max_element() <= reach
        && !station.cells.contains(&cell)
        && station.cells.len() < MAX_STATION_BLOCKS
    {
        station.cells.insert(cell);
        commands
            .entity(station_entity)
            .with_child(block_bundle(&assets, cell));
        if let Some(connection) = &connection {
            connection.send(ClientMessage::PlaceBlock {
                station: station.id,
                cell: cell.to_array(),
            });
        }
    }
    if buttons.just_released(MouseButton::Right)
        && view.right_drag < CLICK_SLOP
        && let Some(cell) = aim.remove
        && station.cells.remove(&cell)
    {
        for child in children.iter() {
            if blocks.get(child).is_ok_and(|b| b.0 == cell) {
                commands.entity(child).despawn();
            }
        }
        if let Some(connection) = &connection {
            connection.send(ClientMessage::RemoveBlock {
                station: station.id,
                cell: cell.to_array(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_enters_a_box_through_the_face_it_meets() {
        let (min, max) = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let (t, normal) = ray_box(Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, min, max).unwrap();
        assert!((t - 4.0).abs() < 1e-5);
        assert_eq!(normal, IVec3::Z);
        let (_, normal) = ray_box(Vec3::new(-5.0, 0.2, 0.1), Vec3::X, min, max).unwrap();
        assert_eq!(normal, IVec3::NEG_X);
        assert!(ray_box(Vec3::new(0.0, 3.0, 5.0), Vec3::NEG_Z, min, max).is_none());
        assert!(ray_box(Vec3::new(0.0, 0.0, 5.0), Vec3::Z, min, max).is_none());
    }
}
