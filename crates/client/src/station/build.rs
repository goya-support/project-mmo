//! The station's insides, built as meshes from the deck's layout: floors in each room's style,
//! panelled walls with their light strips, lintels over doorways, ceilings and glass roofs, and
//! what stands on the deck.
//!
//! Two meshes come out: what is painted (lit, its colours per vertex) and what glows (unlit, its
//! colours bright enough for the bloom).

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::deck::{CELL, Cell, Deck, PADS, Prop, ROOMS, Roof, Style, props};

pub type Rgba = [f32; 4];

/// Builds a mesh from quads and boxes, coloured per vertex.
#[derive(Default)]
pub struct Builder {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<Rgba>,
    pub indices: Vec<u32>,
}

impl Builder {
    /// A quad through four corners, counter-clockwise seen from the side it faces.
    pub fn quad(&mut self, corners: [Vec3; 4], color: Rgba) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let first = self.positions.len() as u32;
        for c in corners {
            self.positions.push(c.to_array());
            self.normals.push(normal.to_array());
            self.colors.push(color);
        }
        self.indices
            .extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    /// An axis-aligned box between two corners, every face out.
    pub fn cuboid(&mut self, min: Vec3, max: Vec3, color: Rgba) {
        let [x0, y0, z0] = min.to_array();
        let [x1, y1, z1] = max.to_array();
        let v = Vec3::new;
        self.quad(
            [v(x0, y1, z0), v(x0, y1, z1), v(x1, y1, z1), v(x1, y1, z0)],
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x1, y0, z0), v(x1, y0, z1), v(x0, y0, z1)],
            color,
        );
        self.quad(
            [v(x1, y0, z0), v(x1, y1, z0), v(x1, y1, z1), v(x1, y0, z1)],
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x0, y0, z1), v(x0, y1, z1), v(x0, y1, z0)],
            color,
        );
        self.quad(
            [v(x0, y0, z1), v(x1, y0, z1), v(x1, y1, z1), v(x0, y1, z1)],
            color,
        );
        self.quad(
            [v(x0, y0, z0), v(x0, y1, z0), v(x1, y1, z0), v(x1, y0, z0)],
            color,
        );
    }

    /// A box turned about the vertical by `yaw`, its centre at `at`.
    pub fn turned_box(&mut self, at: Vec3, half: Vec3, yaw: f32, color: Rgba) {
        let first = self.positions.len();
        self.cuboid(-half, half, color);
        let turn = Quat::from_rotation_y(yaw);
        for p in &mut self.positions[first..] {
            *p = (turn * Vec3::from(*p) + at).to_array();
        }
        for n in &mut self.normals[first..] {
            *n = (turn * Vec3::from(*n)).to_array();
        }
    }

    /// A vertical cylinder (a prism of `sides` faces), from `y0` to `y1`.
    pub fn cylinder(&mut self, at: Vec2, radius: f32, y0: f32, y1: f32, sides: u32, color: Rgba) {
        for i in 0..sides {
            let a0 = i as f32 / sides as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / sides as f32 * std::f32::consts::TAU;
            let p = |a: f32, y: f32| Vec3::new(at.x + radius * a.cos(), y, at.y + radius * a.sin());
            self.quad([p(a0, y0), p(a0, y1), p(a1, y1), p(a1, y0)], color);
            let c = |y: f32| Vec3::new(at.x, y, at.y);
            self.quad([c(y1), p(a1, y1), p(a0, y1), c(y1)], color);
        }
    }

    pub fn append(&mut self, other: Builder) {
        let offset = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.colors.extend(other.colors);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + offset));
    }

    pub fn build(self) -> Mesh {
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

pub fn shade(c: Rgba, k: f32) -> Rgba {
    [c[0] * k, c[1] * k, c[2] * k, c[3]]
}

const WHITE_PANEL: Rgba = [0.62, 0.64, 0.68, 1.0];
const PALE_PANEL: Rgba = [0.5, 0.53, 0.58, 1.0];
const DARK: Rgba = [0.08, 0.09, 0.11, 1.0];
const STEEL: Rgba = [0.28, 0.3, 0.34, 1.0];
const BEAM: Rgba = [0.18, 0.19, 0.22, 1.0];
const STRIPE: Rgba = [0.9, 0.62, 0.1, 1.0];
const WOOD: Rgba = [0.32, 0.2, 0.12, 1.0];
const FABRIC: Rgba = [0.12, 0.2, 0.32, 1.0];
const LEAF: Rgba = [0.08, 0.3, 0.1, 1.0];
const BARK: Rgba = [0.22, 0.14, 0.08, 1.0];

/// Glow colours (unlit, above 1 for the bloom).
const WARM: Rgba = [1.5, 1.2, 0.85, 1.0];
const COOL: Rgba = [0.35, 1.0, 1.5, 1.0];
const SCREEN: Rgba = [0.3, 1.2, 1.8, 1.0];
const GREEN: Rgba = [0.3, 2.2, 0.7, 1.0];
const AMBER: Rgba = [2.4, 1.2, 0.2, 1.0];

/// Builds the insides: the painted mesh and the glowing one.
pub fn insides(deck: &Deck) -> (Builder, Builder) {
    let mut paint = Builder::default();
    let mut glow = Builder::default();
    let v = Vec3::new;

    for (x, z, room) in deck.floor_cells() {
        let room_info = &ROOMS[room as usize];
        let (x0, z0) = (x as f32 * CELL, z as f32 * CELL);
        let (x1, z1) = (x0 + CELL, z0 + CELL);
        let ceiling = room_info.ceiling;
        floor_cell(&mut paint, room_info.style, x, z, x0, z0);

        // Beneath the deck, the hull: what keeps the Sun out.
        paint.cuboid(v(x0, -3.0, z0), v(x1, -0.05, z1), STEEL);

        // Each side of the cell: a wall, a lintel over a doorway, a sill at the force field.
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let neighbour = deck.cell(x + dx, z + dz);
            // The side's two ends, and which way it faces (into this cell).
            let (a, b) = match (dx, dz) {
                (1, 0) => (v(x1, 0.0, z0), v(x1, 0.0, z1)),
                (-1, 0) => (v(x0, 0.0, z1), v(x0, 0.0, z0)),
                (0, 1) => (v(x1, 0.0, z1), v(x0, 0.0, z1)),
                _ => (v(x0, 0.0, z0), v(x1, 0.0, z0)),
            };
            let inward = -Vec3::new(dx as f32, 0.0, dz as f32);
            match neighbour {
                Cell::Hull => wall(
                    &mut paint,
                    &mut glow,
                    room_info.style,
                    a,
                    b,
                    inward,
                    0.0,
                    ceiling,
                    x + z,
                ),
                Cell::Floor(other) => {
                    let lower = ROOMS[other as usize].ceiling;
                    if other != room && lower < ceiling {
                        // Over the doorway into a lower room: the wall goes on above it, and a
                        // light marks the opening.
                        wall(
                            &mut paint,
                            &mut glow,
                            room_info.style,
                            a,
                            b,
                            inward,
                            lower,
                            ceiling,
                            x + z,
                        );
                        glow.quad(
                            [
                                a + Vec3::Y * lower + inward * 0.02,
                                b + Vec3::Y * lower + inward * 0.02,
                                b + Vec3::Y * (lower + 0.12) + inward * 0.02,
                                a + Vec3::Y * (lower + 0.12) + inward * 0.02,
                            ],
                            COOL,
                        );
                    }
                }
                Cell::Field => {
                    // A sill, and a line of light along the force field's foot.
                    paint.cuboid(a.min(b) - inward * 0.3, a.max(b) + Vec3::Y * 0.4, STEEL);
                    glow.quad(
                        [
                            a + Vec3::new(0.0, 0.42, 0.0),
                            b + Vec3::new(0.0, 0.42, 0.0),
                            b + Vec3::new(0.0, 0.42, -0.25),
                            a + Vec3::new(0.0, 0.42, -0.25),
                        ],
                        COOL,
                    );
                }
            }
        }

        // Overhead.
        match room_info.roof {
            Roof::Solid => {
                paint.quad(
                    [
                        v(x0, ceiling, z0),
                        v(x1, ceiling, z0),
                        v(x1, ceiling, z1),
                        v(x0, ceiling, z1),
                    ],
                    PALE_PANEL,
                );
                // A light panel down the middle of corridors (between two cells).
                if room_info.style == Style::Corridor
                    && x.rem_euclid(2) == 0
                    && deck.cell(x + 1, z) == Cell::Floor(room)
                {
                    let cx = x0 + 2.0;
                    {
                        glow.quad(
                            [
                                v(cx - 0.3, ceiling - 0.02, z0 + 0.2),
                                v(cx - 0.3, ceiling - 0.02, z1 - 0.2),
                                v(cx + 0.3, ceiling - 0.02, z1 - 0.2),
                                v(cx + 0.3, ceiling - 0.02, z0 + 0.2),
                            ],
                            WARM,
                        );
                    }
                }
            }
            Roof::Glass => {
                // A lattice of beams, every three cells each way; the glass between them is clear.
                let beam = 0.35;
                if z.rem_euclid(3) == 0 {
                    paint.cuboid(v(x0, ceiling, z0), v(x1, ceiling + beam, z0 + beam), BEAM);
                }
                if x.rem_euclid(3) == 0 {
                    paint.cuboid(v(x0, ceiling, z0), v(x0 + beam, ceiling + beam, z1), BEAM);
                }
            }
        }
    }

    // What stands on the deck.
    for prop in props() {
        prop_mesh(&mut paint, &mut glow, &prop);
    }

    // The spaceport's pads: a ring of stripes and lights round each ship.
    for (at, _) in PADS {
        let ring = 13.0;
        for i in 0..48 {
            let a0 = i as f32 / 48.0 * std::f32::consts::TAU;
            let a1 = (i as f32 + 0.6) / 48.0 * std::f32::consts::TAU;
            let p = |a: f32, r: f32| at + Vec3::new(r * a.cos(), 0.012, r * a.sin());
            paint.quad(
                [
                    p(a0, ring),
                    p(a1, ring),
                    p(a1, ring + 0.6),
                    p(a0, ring + 0.6),
                ],
                STRIPE,
            );
            if i % 6 == 0 {
                glow.cuboid(
                    p(a0, ring + 1.0) - Vec3::splat(0.15),
                    p(a0, ring + 1.0) + Vec3::new(0.15, 0.2, 0.15),
                    AMBER,
                );
            }
        }
    }

    // The control tower's windows, all round, near its top.
    let ((tx0, tx1), (tz0, tz1)) = super::deck::TOWER;
    let (tx0, tx1, tz0, tz1) = (
        tx0 as f32 * CELL,
        tx1 as f32 * CELL,
        tz0 as f32 * CELL,
        tz1 as f32 * CELL,
    );
    for y in [18.0f32, 24.0] {
        let band = |a: Vec3, b: Vec3, glow: &mut Builder| {
            glow.quad(
                [
                    a + Vec3::Y * y,
                    b + Vec3::Y * y,
                    b + Vec3::Y * (y + 2.2),
                    a + Vec3::Y * (y + 2.2),
                ],
                SCREEN,
            )
        };
        band(v(tx1 + 0.03, 0.0, tz1), v(tx1 + 0.03, 0.0, tz0), &mut glow);
        band(v(tx0, 0.0, tz0 - 0.03), v(tx1, 0.0, tz0 - 0.03), &mut glow);
    }
    // ... and its green landing light, on top of the hangar's lattice.
    glow.cuboid(
        v(tx1 - 2.0, 31.0, tz0 + 1.0),
        v(tx1 - 1.0, 32.0, tz0 + 2.0),
        GREEN,
    );

    (paint, glow)
}

fn floor_cell(paint: &mut Builder, style: Style, x: i32, z: i32, x0: f32, z0: f32) {
    let v = Vec3::new;
    let (x1, z1) = (x0 + CELL, z0 + CELL);
    let flat = |paint: &mut Builder, a: f32, b: f32, c: f32, d: f32, y: f32, color: Rgba| {
        paint.quad([v(a, y, b), v(a, y, d), v(c, y, d), v(c, y, b)], color)
    };
    match style {
        Style::Cabin => {
            // Planks, along x.
            for i in 0..4 {
                let k = 0.85 + 0.15 * ((x * 7 + i * 3 + z * 5).rem_euclid(4) as f32 / 3.0);
                let za = z0 + i as f32 * 0.5;
                flat(paint, x0, za, x1, za + 0.48, 0.0, shade(WOOD, k));
            }
            flat(paint, x0, z0, x1, z1, -0.005, DARK);
        }
        Style::Corridor => {
            // Dark plates, a lighter path down the middle.
            let k = if (x + z).rem_euclid(2) == 0 { 1.0 } else { 0.9 };
            flat(
                paint,
                x0 + 0.03,
                z0 + 0.03,
                x1 - 0.03,
                z1 - 0.03,
                0.0,
                shade([0.2, 0.21, 0.24, 1.0], k),
            );
            flat(paint, x0, z0, x1, z1, -0.005, DARK);
        }
        Style::Promenade => {
            // Big pale tiles with dark joints, four metres a side.
            let k = if (x.div_euclid(2) + z.div_euclid(2)).rem_euclid(2) == 0 {
                1.0
            } else {
                0.92
            };
            let inset_x0 = if x.rem_euclid(2) == 0 { 0.04 } else { 0.0 };
            let inset_x1 = if x.rem_euclid(2) == 1 { 0.04 } else { 0.0 };
            let inset_z0 = if z.rem_euclid(2) == 0 { 0.04 } else { 0.0 };
            let inset_z1 = if z.rem_euclid(2) == 1 { 0.04 } else { 0.0 };
            flat(
                paint,
                x0 + inset_x0,
                z0 + inset_z0,
                x1 - inset_x1,
                z1 - inset_z1,
                0.0,
                shade([0.42, 0.43, 0.45, 1.0], k),
            );
            flat(paint, x0, z0, x1, z1, -0.005, DARK);
        }
        Style::Hangar => {
            let k = if (x * 3 + z * 7).rem_euclid(5) == 0 {
                0.9
            } else {
                1.0
            };
            flat(
                paint,
                x0,
                z0,
                x1,
                z1,
                0.0,
                shade([0.17, 0.17, 0.18, 1.0], k),
            );
            // Lanes: yellow lines along the way in, from the gallery to the pads.
            if (x == 1 || x == 4) && z > -76 {
                let lx = if x == 1 { x0 + 0.2 } else { x1 - 0.35 };
                flat(paint, lx, z0, lx + 0.15, z1, 0.01, STRIPE);
            }
        }
    }
}

/// A wall's face, along `a`→`b` (a side of a cell), from `y0` to `y1`, facing `inward`: panels,
/// a dark baseboard standing off it, a band of light.
#[allow(clippy::too_many_arguments)]
fn wall(
    paint: &mut Builder,
    glow: &mut Builder,
    style: Style,
    a: Vec3,
    b: Vec3,
    inward: Vec3,
    y0: f32,
    y1: f32,
    seed: i32,
) {
    let up = Vec3::Y;
    let face = |paint: &mut Builder, lo: f32, hi: f32, off: f32, color: Rgba| {
        paint.quad(
            [
                a + up * lo + inward * off,
                b + up * lo + inward * off,
                b + up * hi + inward * off,
                a + up * hi + inward * off,
            ],
            color,
        )
    };
    let panel = if seed.rem_euclid(2) == 0 {
        WHITE_PANEL
    } else {
        PALE_PANEL
    };
    let (base, band, band_color) = match style {
        Style::Cabin => (0.15, 2.6, WARM),
        Style::Corridor => (0.2, 2.5, COOL),
        Style::Promenade => (0.3, 4.0, WARM),
        Style::Hangar => (0.5, 8.0, COOL),
    };
    let panel = match style {
        Style::Hangar => shade(panel, 0.6),
        Style::Cabin => shade(panel, 0.9),
        _ => panel,
    };
    face(paint, y0, y1, 0.0, panel);
    if y0 <= 0.0 {
        // The baseboard stands a few centimetres off the wall: no flicker where they meet.
        face(paint, 0.0, base, 0.03, DARK);
        paint.quad(
            [
                a + up * base + inward * 0.03,
                b + up * base + inward * 0.03,
                b + up * base,
                a + up * base,
            ],
            DARK,
        );
    }
    if band > y0 && band + 0.1 < y1 {
        let off = inward * 0.02;
        glow.quad(
            [
                a + up * band + off,
                b + up * band + off,
                b + up * (band + 0.08) + off,
                a + up * (band + 0.08) + off,
            ],
            band_color,
        );
    }
    // The wall's top, seen from under a glass roof.
    let back = -inward * 0.4;
    paint.quad(
        [
            a + up * y1,
            b + up * y1,
            b + up * y1 + back,
            a + up * y1 + back,
        ],
        STEEL,
    );
}

fn prop_mesh(paint: &mut Builder, glow: &mut Builder, prop: &Prop) {
    let v = Vec3::new;
    match *prop {
        Prop::Planter { at, radius } => {
            paint.cylinder(at, radius, 0.0, 0.8, 20, STEEL);
            paint.cylinder(at, radius - 0.25, 0.8, 0.85, 20, [0.12, 0.08, 0.05, 1.0]);
            glow.cylinder(at, radius + 0.02, 0.05, 0.1, 20, WARM);
            // A tree: a trunk, and a crown of three boxes turned about it.
            paint.cylinder(at, 0.25, 0.85, 4.5, 8, BARK);
            for (i, (h, s)) in [(4.0, 2.4), (5.4, 1.9), (6.6, 1.2)].iter().enumerate() {
                paint.turned_box(
                    v(at.x, *h, at.y),
                    Vec3::new(*s, 0.7, *s),
                    i as f32 * 0.5,
                    shade(LEAF, 1.0 + i as f32 * 0.15),
                );
            }
        }
        Prop::Bench { at, along_x } => {
            let half = if along_x {
                v(1.5, 0.05, 0.3)
            } else {
                v(0.3, 0.05, 1.5)
            };
            paint.cuboid(v(at.x, 0.45, at.y) - half, v(at.x, 0.45, at.y) + half, WOOD);
            for s in [-1.0f32, 1.0] {
                let leg = if along_x {
                    v(s * 1.3, 0.0, 0.0)
                } else {
                    v(0.0, 0.0, s * 1.3)
                };
                let c = v(at.x, 0.0, at.y) + leg;
                paint.cuboid(c - v(0.08, 0.0, 0.25), c + v(0.08, 0.42, 0.25), STEEL);
            }
        }
        Prop::Kiosk { min, max, facing } => {
            paint.cuboid(
                v(min.x, 0.0, min.y),
                v(max.x, 3.2, max.y),
                shade(WHITE_PANEL, 0.8),
            );
            paint.cuboid(
                v(min.x - 0.2, 3.2, min.y - 0.2),
                v(max.x + 0.2, 3.4, max.y + 0.2),
                DARK,
            );
            // Its counter's screen, toward the promenade.
            let x = if facing.x > 0.0 {
                max.x + 0.02
            } else {
                min.x - 0.02
            };
            let (za, zb) = if facing.x > 0.0 {
                (max.y - 0.6, min.y + 0.6)
            } else {
                (min.y + 0.6, max.y - 0.6)
            };
            glow.quad(
                [v(x, 1.2, za), v(x, 1.2, zb), v(x, 2.6, zb), v(x, 2.6, za)],
                SCREEN,
            );
            glow.quad(
                [v(x, 3.0, za), v(x, 3.0, zb), v(x, 3.15, zb), v(x, 3.15, za)],
                AMBER,
            );
        }
        Prop::Pillar { at } => {
            paint.cuboid(
                v(at.x - 1.0, 0.0, at.y - 1.0),
                v(at.x + 1.0, 4.5, at.y + 1.0),
                DARK,
            );
            for (a, b) in [
                (v(1.02, 0.0, 0.8), v(1.02, 0.0, -0.8)),
                (v(-1.02, 0.0, -0.8), v(-1.02, 0.0, 0.8)),
                (v(-0.8, 0.0, 1.02), v(0.8, 0.0, 1.02)),
                (v(0.8, 0.0, -1.02), v(-0.8, 0.0, -1.02)),
            ] {
                let c = v(at.x, 0.0, at.y);
                glow.quad(
                    [
                        c + a + Vec3::Y * 1.0,
                        c + b + Vec3::Y * 1.0,
                        c + b + Vec3::Y * 4.0,
                        c + a + Vec3::Y * 4.0,
                    ],
                    SCREEN,
                );
            }
        }
        Prop::Container {
            min,
            max,
            height,
            color,
        } => {
            paint.cuboid(v(min.x, 0.0, min.y), v(max.x, height, max.y), color);
            // Ribs along its sides.
            let ribs = ((max.y - min.y) / 0.6) as i32;
            for i in 1..ribs {
                let z = min.y + i as f32 * 0.6;
                paint.cuboid(
                    v(min.x - 0.04, 0.05, z - 0.04),
                    v(max.x + 0.04, height - 0.05, z + 0.04),
                    shade(color, 0.8),
                );
            }
        }
        Prop::Bed { min, max } => {
            paint.cuboid(v(min.x, 0.0, min.y), v(max.x, 0.35, max.y), WOOD);
            paint.cuboid(
                v(min.x + 0.05, 0.35, min.y + 0.05),
                v(max.x - 0.05, 0.55, max.y - 0.05),
                FABRIC,
            );
            paint.cuboid(
                v(min.x + 0.2, 0.55, max.y - 0.7),
                v(max.x - 0.2, 0.7, max.y - 0.15),
                [0.8, 0.8, 0.82, 1.0],
            );
        }
        Prop::Desk { min, max } => {
            paint.cuboid(v(min.x, 0.72, min.y), v(max.x, 0.78, max.y), WOOD);
            paint.cuboid(
                v(min.x + 0.05, 0.0, min.y + 0.05),
                v(min.x + 0.15, 0.72, max.y - 0.05),
                STEEL,
            );
            paint.cuboid(
                v(max.x - 0.15, 0.0, min.y + 0.05),
                v(max.x - 0.05, 0.72, max.y - 0.05),
                STEEL,
            );
            let mid = (min.y + max.y) / 2.0;
            glow.quad(
                [
                    v(max.x - 0.1, 0.9, mid + 0.7),
                    v(max.x - 0.1, 0.9, mid - 0.7),
                    v(max.x - 0.1, 1.7, mid - 0.7),
                    v(max.x - 0.1, 1.7, mid + 0.7),
                ],
                SCREEN,
            );
        }
    }
}
