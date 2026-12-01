//! Everlasting Encounter: the station every player starts from, near the Sun–Earth L2 point. What can be walked on
//! is laid out on a grid of 2-metre cells: crew quarters, a corridor, an observation hall, a
//! second corridor, and the spaceport where the player's ship waits.
//!
//! The deck faces away from the Sun: above it is always the night side, the Milky Way overhead.
//! Artificial gravity holds everyone to the deck (along the station's -y), so nobody floats.
//!
//! The station is on rails ([`Rails::Station`]): its place comes from the universe clock, the same
//! for everyone. Everything aboard lives in its own frame: metres from its origin, the deck at y = 0.

use std::collections::VecDeque;

use bevy::asset::RenderAssetUsages;
use bevy::math::DVec3;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::space::{Focus, Rails, Step, WorldPos, WorldVel, dvec};
use crate::{InGame, Screen, Session};

/// A cell of the grid is this many metres a side.
pub const CELL: f32 = 2.0;

/// Where a new arrival appears, and which way they face (radians about the station's up; 0 looks
/// along -z, toward the spaceport).
pub const ARRIVAL: Vec3 = Vec3::new(5.0, 0.0, 5.0);
pub const ARRIVAL_HEADING: f32 = 0.0;

/// Where the player boards their ship: at the foot of its ramp.
pub const BOARDING: Vec3 = Vec3::new(6.0, 0.0, -96.0);
/// Within this many metres of it, they are aboard.
pub const BOARDING_REACH: f32 = 3.5;

/// The ship on its pad: its centre on the deck, its nose toward -z (the open side).
const SHIP_AT: Vec3 = Vec3::new(6.0, 0.0, -112.0);

pub struct StationPlugin;

impl Plugin for StationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Deck::layout())
            .add_systems(OnEnter(Screen::Playing), spawn_station)
            .add_systems(
                Update,
                turn_from_sun
                    .in_set(Step::Late)
                    .run_if(in_state(Screen::Playing)),
            );
    }
}

/// The station itself: the entity everything aboard hangs from.
#[derive(Component)]
pub struct Station;

/// What a cell of the deck is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cell {
    /// The station's hull: a wall where it meets the deck.
    Hull,
    /// Deck, in a room of this height (metres up to the ceiling's beams).
    Floor { ceiling: f32 },
    /// Open space beyond a force field: the spaceport's mouth.
    Field,
}

/// The walkable deck, as a grid.
#[derive(Resource)]
pub struct Deck {
    /// The grid's first cell, in cells.
    min: IVec2,
    size: IVec2,
    cells: Vec<Cell>,
}

impl Deck {
    /// The rooms, in cells: `[x0, x1) × [z0, z1)` and their ceiling's height.
    fn layout() -> Self {
        let rooms: [(i32, i32, i32, i32, f32); 5] = [
            // Crew quarters, where a new arrival appears.
            (0, 5, 0, 4, 4.0),
            // The first corridor, north.
            (2, 4, -12, 0, 4.0),
            // The observation hall.
            (-4, 10, -24, -12, 7.0),
            // The second corridor.
            (2, 4, -40, -24, 4.0),
            // The spaceport.
            (-10, 16, -66, -40, 16.0),
        ];
        let min = IVec2::new(-12, -70);
        let size = IVec2::new(30, 76);
        let mut cells = vec![Cell::Hull; (size.x * size.y) as usize];
        let index = |x: i32, z: i32| ((z - min.y) * size.x + (x - min.x)) as usize;
        for (x0, x1, z0, z1, ceiling) in rooms {
            for z in z0..z1 {
                for x in x0..x1 {
                    cells[index(x, z)] = Cell::Floor { ceiling };
                }
            }
        }
        // The spaceport's mouth, open to space beyond a force field.
        for x in -10..16 {
            for z in -68..-66 {
                cells[index(x, z)] = Cell::Field;
            }
        }
        Self { min, size, cells }
    }

    /// The cell at grid coordinates `(x, z)`; hull outside the grid.
    pub fn cell(&self, x: i32, z: i32) -> Cell {
        let local = IVec2::new(x, z) - self.min;
        if local.x < 0 || local.y < 0 || local.x >= self.size.x || local.y >= self.size.y {
            return Cell::Hull;
        }
        self.cells[(local.y * self.size.x + local.x) as usize]
    }

    fn cell_at(&self, x: f32, z: f32) -> Cell {
        self.cell((x / CELL).floor() as i32, (z / CELL).floor() as i32)
    }

    /// Whether a body of this radius can stand at `(x, z)`: every cell it touches is deck, and it
    /// keeps clear of the ship.
    pub fn walkable(&self, x: f32, z: f32, radius: f32) -> bool {
        let corners = [
            (x - radius, z - radius),
            (x + radius, z - radius),
            (x - radius, z + radius),
            (x + radius, z + radius),
            (x, z),
        ];
        let on_deck = corners
            .iter()
            .all(|(cx, cz)| matches!(self.cell_at(*cx, *cz), Cell::Floor { .. }));
        // The ship's body, a box on its pad (its ramp, behind, can be walked to).
        let ship = (x - SHIP_AT.x).abs() < 3.0 + radius && (z - SHIP_AT.z).abs() < 11.0 + radius;
        on_deck && !ship
    }

    /// The way from one point of the deck to another, cell by cell (breadth first), as points at
    /// the cells' centres. Empty when there is none.
    pub fn path(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let start = IVec2::new(
            (from.x / CELL).floor() as i32,
            (from.z / CELL).floor() as i32,
        );
        let goal = IVec2::new((to.x / CELL).floor() as i32, (to.z / CELL).floor() as i32);
        let mut came = std::collections::HashMap::new();
        let mut queue = VecDeque::from([start]);
        came.insert(start, start);
        while let Some(at) = queue.pop_front() {
            if at == goal {
                let mut path = vec![at];
                let mut step = at;
                while step != start {
                    step = came[&step];
                    path.push(step);
                }
                path.reverse();
                return path
                    .into_iter()
                    .map(|c| Vec3::new((c.x as f32 + 0.5) * CELL, 0.0, (c.y as f32 + 0.5) * CELL))
                    .collect();
            }
            for d in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = at + d;
                if matches!(self.cell(next.x, next.y), Cell::Floor { .. })
                    && !came.contains_key(&next)
                {
                    came.insert(next, at);
                    queue.push_back(next);
                }
            }
        }
        Vec::new()
    }

    fn floor_cells(&self) -> impl Iterator<Item = (i32, i32, f32)> + '_ {
        (self.min.y..self.min.y + self.size.y).flat_map(move |z| {
            (self.min.x..self.min.x + self.size.x).filter_map(move |x| match self.cell(x, z) {
                Cell::Floor { ceiling } => Some((x, z, ceiling)),
                _ => None,
            })
        })
    }
}

/// Builds meshes from boxes and quads, coloured per vertex.
#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Builder {
    fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, color: [f32; 4]) {
        let first = self.positions.len() as u32;
        for c in corners {
            self.positions.push(c.to_array());
            self.normals.push(normal.to_array());
            self.colors.push(color);
        }
        self.indices
            .extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    /// An axis-aligned box between two corners.
    fn cuboid(&mut self, min: Vec3, max: Vec3, color: [f32; 4]) {
        let [x0, y0, z0] = min.to_array();
        let [x1, y1, z1] = max.to_array();
        let v = Vec3::new;
        self.quad(
            [v(x0, y1, z0), v(x0, y1, z1), v(x1, y1, z1), v(x1, y1, z0)],
            Vec3::Y,
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x1, y0, z0), v(x1, y0, z1), v(x0, y0, z1)],
            Vec3::NEG_Y,
            color,
        );
        self.quad(
            [v(x1, y0, z0), v(x1, y1, z0), v(x1, y1, z1), v(x1, y0, z1)],
            Vec3::X,
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x0, y0, z1), v(x0, y1, z1), v(x0, y1, z0)],
            Vec3::NEG_X,
            color,
        );
        self.quad(
            [v(x0, y0, z1), v(x1, y0, z1), v(x1, y1, z1), v(x0, y1, z1)],
            Vec3::Z,
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x0, y1, z0), v(x1, y1, z0), v(x1, y0, z0)],
            Vec3::NEG_Z,
            color,
        );
    }

    fn build(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

const DECK: [f32; 4] = [0.16, 0.17, 0.19, 1.0];
const DECK_ALT: [f32; 4] = [0.13, 0.14, 0.16, 1.0];
const PAD: [f32; 4] = [0.24, 0.24, 0.22, 1.0];
const STRIPE: [f32; 4] = [0.9, 0.62, 0.1, 1.0];
const WALL: [f32; 4] = [0.55, 0.57, 0.6, 1.0];
const TRIM: [f32; 4] = [0.2, 0.22, 0.26, 1.0];
const HULL: [f32; 4] = [0.32, 0.33, 0.35, 1.0];
const PANEL: [f32; 4] = [0.05, 0.09, 0.2, 1.0];

#[allow(clippy::too_many_arguments)]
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
        perceptual_roughness: 0.7,
        ..default()
    });
    let glowing = |materials: &mut Assets<StandardMaterial>, color: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: color.into(),
            unlit: true,
            ..default()
        })
    };

    // The deck, the walls, the beams overhead, the hull beneath.
    let mut solid = Builder::default();
    for (x, z, ceiling) in deck.floor_cells() {
        let (x0, z0) = (x as f32 * CELL, z as f32 * CELL);
        let (x1, z1) = (x0 + CELL, z0 + CELL);
        let on_pad = (x0 + 1.0 - SHIP_AT.x).abs() < 9.0 && (z0 + 1.0 - SHIP_AT.z).abs() < 15.0;
        let color = if on_pad {
            let edge = (x0 + 1.0 - SHIP_AT.x).abs() > 7.0 || (z0 + 1.0 - SHIP_AT.z).abs() > 13.0;
            if edge { STRIPE } else { PAD }
        } else if (x + z).rem_euclid(2) == 0 {
            DECK
        } else {
            DECK_ALT
        };
        let v = Vec3::new;
        solid.quad(
            [
                v(x0, 0.0, z0),
                v(x0, 0.0, z1),
                v(x1, 0.0, z1),
                v(x1, 0.0, z0),
            ],
            Vec3::Y,
            color,
        );
        // Beneath the deck, the hull: what keeps the Sun out.
        solid.cuboid(v(x0, -2.5, z0), v(x1, -0.02, z1), HULL);

        // Walls where the deck meets the hull; a low sill where it meets the force field.
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (wx0, wx1, wz0, wz1) = match (dx, dz) {
                (1, 0) => (x1, x1 + 0.4, z0, z1),
                (-1, 0) => (x0 - 0.4, x0, z0, z1),
                (0, 1) => (x0, x1, z1, z1 + 0.4),
                _ => (x0, x1, z0 - 0.4, z0),
            };
            match deck.cell(x + dx, z + dz) {
                Cell::Hull => {
                    solid.cuboid(v(wx0, -2.5, wz0), v(wx1, ceiling, wz1), WALL);
                    // A dark band at the foot of the wall, and one at the top.
                    solid.cuboid(v(wx0, 0.0, wz0), v(wx1, 0.25, wz1), TRIM);
                }
                Cell::Field => solid.cuboid(v(wx0, -2.5, wz0), v(wx1, 0.5, wz1), TRIM),
                Cell::Floor { .. } => {}
            }
        }
        // Beams across the open ceiling, every other cell: the sky between them.
        if z.rem_euclid(3) == 0 {
            solid.cuboid(v(x0, ceiling, z0), v(x1, ceiling + 0.35, z0 + 0.3), TRIM);
        }
    }
    let solid = meshes.add(solid.build());

    // The force field across the spaceport's mouth.
    let mut field = Builder::default();
    field.quad(
        [
            Vec3::new(-20.0, 0.0, -132.0),
            Vec3::new(32.0, 0.0, -132.0),
            Vec3::new(32.0, 16.0, -132.0),
            Vec3::new(-20.0, 16.0, -132.0),
        ],
        Vec3::Z,
        [1.0, 1.0, 1.0, 1.0],
    );
    let field_material = materials.add(StandardMaterial {
        base_color: Color::srgba(0.3, 0.7, 1.0, 0.07),
        emissive: LinearRgba::rgb(0.02, 0.06, 0.1),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });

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
                Vec3::Y,
                [1.0, 1.0, 1.0, 1.0],
            );
        }
    }
    let guide_material = materials.add(StandardMaterial {
        base_color: LinearRgba::rgb(0.1, 0.9, 1.2).into(),
        unlit: true,
        cull_mode: None,
        ..default()
    });

    // Outside: the station's long spine across the deck, its modules, its radiators and its
    // solar wings, out where the Sun reaches them.
    let mut outside = Builder::default();
    let v = Vec3::new;
    outside.cuboid(v(-260.0, -9.0, -60.0), v(280.0, -3.0, -54.0), HULL);
    for i in 0..9 {
        let x = -240.0 + i as f32 * 60.0;
        if (-30.0..40.0).contains(&x) {
            continue;
        }
        outside.cuboid(v(x, -12.0, -66.0), v(x + 26.0, 2.0, -48.0), WALL);
    }
    for side in [-1.0f32, 1.0] {
        let x = if side < 0.0 { -300.0 } else { 300.0 };
        outside.cuboid(v(x - 20.0, -6.5, -200.0), v(x + 20.0, -5.5, 90.0), PANEL);
    }
    outside.cuboid(v(-6.0, -40.0, -64.0), v(14.0, -2.5, -44.0), HULL);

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
        aboard.spawn((Mesh3d(solid), MeshMaterial3d(painted.clone())));
        aboard.spawn((
            Mesh3d(meshes.add(outside.build())),
            MeshMaterial3d(painted.clone()),
        ));
        aboard.spawn((
            Mesh3d(meshes.add(field.build())),
            MeshMaterial3d(field_material),
        ));
        aboard.spawn((
            Mesh3d(meshes.add(guide.build())),
            MeshMaterial3d(guide_material),
        ));
        spawn_ship(aboard, &mut meshes, &mut materials, painted.clone());

        // The boarding point: a ring of light at the foot of the ramp.
        aboard.spawn((
            Mesh3d(meshes.add(Torus::new(1.1, 1.3).mesh().major_resolution(48))),
            MeshMaterial3d(glowing(&mut materials, LinearRgba::rgb(0.3, 2.5, 0.8))),
            Transform::from_translation(BOARDING + Vec3::Y * 0.03)
                .with_scale(Vec3::new(1.0, 0.05, 1.0)),
        ));

        // Lights: in every room, and along the corridors.
        let lamps = [
            (v(5.0, 3.5, 4.0), 1.0),
            (v(6.0, 3.5, -8.0), 1.0),
            (v(6.0, 3.5, -18.0), 1.0),
            (v(2.0, 6.0, -36.0), 1.6),
            (v(14.0, 6.0, -36.0), 1.6),
            (v(6.0, 3.5, -56.0), 1.0),
            (v(6.0, 3.5, -70.0), 1.0),
            (v(-8.0, 13.0, -95.0), 3.0),
            (v(20.0, 13.0, -95.0), 3.0),
            (v(-8.0, 13.0, -122.0), 3.0),
            (v(20.0, 13.0, -122.0), 3.0),
        ];
        for (at, strength) in lamps {
            aboard.spawn((
                PointLight {
                    color: Color::srgb(1.0, 0.92, 0.8),
                    intensity: 250_000.0 * strength,
                    range: 30.0 * strength,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(at),
            ));
        }
    });
}

/// The player's ship, built from simple shapes: a fuselage, a cockpit, two swept wings, two
/// engines glowing at the back, a ramp down to the deck.
fn spawn_ship(
    aboard: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    painted: Handle<StandardMaterial>,
) {
    let mut hull = Builder::default();
    let white = [0.82, 0.84, 0.86, 1.0];
    let grey = [0.35, 0.37, 0.4, 1.0];
    let orange = [0.95, 0.45, 0.1, 1.0];
    let v = Vec3::new;
    // Fuselage, nose to tail along -z to +z around the ship's centre.
    hull.cuboid(v(-2.2, 2.0, -9.0), v(2.2, 5.2, 9.0), white);
    hull.cuboid(v(-1.6, 2.4, -12.0), v(1.6, 4.6, -9.0), white);
    hull.cuboid(v(-2.25, 4.0, -9.0), v(2.25, 4.3, 9.0), orange);
    // Wings.
    hull.cuboid(v(-9.0, 2.6, 0.0), v(-2.2, 3.1, 7.0), grey);
    hull.cuboid(v(2.2, 2.6, 0.0), v(9.0, 3.1, 7.0), grey);
    hull.cuboid(v(-9.5, 2.4, 4.0), v(-8.6, 5.0, 7.5), orange);
    hull.cuboid(v(8.6, 2.4, 4.0), v(9.5, 5.0, 7.5), orange);
    // Engines.
    hull.cuboid(v(-3.6, 2.2, 6.0), v(-2.2, 4.2, 11.0), grey);
    hull.cuboid(v(2.2, 2.2, 6.0), v(3.6, 4.2, 11.0), grey);
    // Legs.
    for (x, z) in [(-1.6, -6.0), (1.6, -6.0), (-1.6, 6.0), (1.6, 6.0)] {
        hull.cuboid(v(x - 0.25, 0.0, z - 0.25), v(x + 0.25, 2.0, z + 0.25), grey);
    }
    // The ramp from the tail down to the deck, toward the boarding point.
    let first = hull.positions.len();
    hull.cuboid(v(-1.2, 0.0, 9.0), v(1.2, 0.25, 15.0), grey);
    for p in &mut hull.positions[first..] {
        // Sloped: high at the hatch, at deck level at its foot.
        let t = ((p[2] - 9.0) / 6.0).clamp(0.0, 1.0);
        p[1] += 2.0 * (1.0 - t);
    }
    let ship = SHIP_AT;
    aboard
        .spawn((Transform::from_translation(ship), Visibility::default()))
        .with_children(|ship| {
            ship.spawn((Mesh3d(meshes.add(hull.build())), MeshMaterial3d(painted)));
            // The cockpit's canopy.
            ship.spawn((
                Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(24, 12))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.05, 0.12, 0.2),
                    perceptual_roughness: 0.1,
                    reflectance: 0.8,
                    ..default()
                })),
                Transform::from_xyz(0.0, 5.0, -7.0).with_scale(Vec3::new(1.6, 0.9, 3.0)),
            ));
            // The engines' glow.
            for x in [-2.9f32, 2.9] {
                ship.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.7, 0.1).mesh().resolution(24))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: LinearRgba::rgb(0.4, 1.2, 3.0).into(),
                        unlit: true,
                        ..default()
                    })),
                    Transform::from_xyz(x, 3.2, 11.05)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                ));
            }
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
    fn the_ship_can_be_reached_from_the_arrival_point_quickly() {
        let deck = Deck::layout();
        assert!(deck.walkable(ARRIVAL.x, ARRIVAL.z, 0.35));
        assert!(deck.walkable(BOARDING.x, BOARDING.z, 0.35));
        let path = deck.path(ARRIVAL, BOARDING);
        assert!(!path.is_empty());
        let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        // Under two minutes at a walk (a little over 1.4 m/s), well under at a run.
        assert!(length < 150.0, "{length} m");
        assert!(length / 1.4 < 120.0);
    }

    #[test]
    fn walls_and_the_ship_stop_a_walker() {
        let deck = Deck::layout();
        // Through the wall beside the arrival point, into the hull.
        assert!(!deck.walkable(-1.0, 5.0, 0.35));
        // Into the force field's open space.
        assert!(!deck.walkable(6.0, -133.0, 0.35));
        // Into the ship's body.
        assert!(!deck.walkable(SHIP_AT.x, SHIP_AT.z, 0.35));
    }

    #[test]
    fn the_deck_faces_away_from_the_sun() {
        let at = DVec3::new(1.5e11, 7.0e8, -3.0e10);
        let turn = facing_away_from(at);
        let up = turn * Vec3::Y;
        assert!(up.dot(at.normalize().as_vec3()) > 0.999);
    }
}
