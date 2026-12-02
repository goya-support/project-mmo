//! Ships on their pads, built from cross-sections: a hull lofted through rounded sections from
//! nose to tail, wings, fins, engine nacelles, a canopy, legs and, for the player's, a ramp down to
//! the deck. Basic shapes, but smooth and of a piece.

use bevy::prelude::*;

use super::build::{Builder, Rgba, shade};
use super::deck::ShipKind;

/// A cross-section of a hull: where it is along the ship (z, toward -z is the nose), its half
/// width and half height, the height of its middle.
#[derive(Clone, Copy)]
struct Section {
    z: f32,
    width: f32,
    height: f32,
    y: f32,
}

const fn s(z: f32, width: f32, height: f32, y: f32) -> Section {
    Section {
        z,
        width,
        height,
        y,
    }
}

/// A hull through `sections`, round as a superellipse of exponent `squareness` (2 is an ellipse,
/// more is boxier). The top is painted `top`, the belly `belly`, with a `band` of colour along the
/// sides. Smooth normals.
fn loft(sections: &[Section], squareness: f32, top: Rgba, belly: Rgba, band: Rgba) -> Builder {
    const AROUND: usize = 28;
    let mut b = Builder::default();
    let point = |sec: &Section, k: usize| {
        let a = k as f32 / AROUND as f32 * std::f32::consts::TAU;
        let (sin, cos) = a.sin_cos();
        let e = 2.0 / squareness;
        let x = cos.signum() * cos.abs().powf(e) * sec.width;
        let y = sin.signum() * sin.abs().powf(e) * sec.height;
        (Vec3::new(x, sec.y + y, sec.z), sin)
    };
    for sec in sections {
        for k in 0..AROUND {
            let (p, sin) = point(sec, k);
            b.positions.push(p.to_array());
            b.normals.push([0.0, 1.0, 0.0]);
            let color = if sin.abs() < 0.12 {
                band
            } else if sin > 0.0 {
                top
            } else {
                belly
            };
            b.colors.push(color);
        }
    }
    for i in 0..sections.len() as u32 - 1 {
        for k in 0..AROUND as u32 {
            let a = i * AROUND as u32 + k;
            let next = i * AROUND as u32 + (k + 1) % AROUND as u32;
            let (c, d) = (a + AROUND as u32, next + AROUND as u32);
            b.indices.extend_from_slice(&[a, next, d, a, d, c]);
        }
    }
    // Caps at both ends.
    for (end, flip) in [(0usize, true), (sections.len() - 1, false)] {
        let sec = &sections[end];
        let center = b.positions.len() as u32;
        b.positions.push([0.0, sec.y, sec.z]);
        b.normals.push([0.0, 0.0, if flip { -1.0 } else { 1.0 }]);
        b.colors.push(belly);
        let ring = (end * AROUND) as u32;
        for k in 0..AROUND as u32 {
            let (p, q) = (ring + k, ring + (k + 1) % AROUND as u32);
            if flip {
                b.indices.extend_from_slice(&[center, q, p]);
            } else {
                b.indices.extend_from_slice(&[center, p, q]);
            }
        }
    }
    // Smooth normals, from the faces around each vertex.
    let mut normals = vec![Vec3::ZERO; b.positions.len()];
    for t in b.indices.chunks(3) {
        let [p0, p1, p2] = [t[0], t[1], t[2]].map(|i| Vec3::from(b.positions[i as usize]));
        let n = (p1 - p0).cross(p2 - p0);
        for i in t {
            normals[*i as usize] += n;
        }
    }
    b.normals = normals
        .into_iter()
        .map(|n| n.normalize_or(Vec3::Y).to_array())
        .collect();
    b
}

/// A flat wing or fin: a slab through four corners (root front, root back, tip back, tip front),
/// `thickness` thick.
fn slab(b: &mut Builder, corners: [Vec3; 4], thickness: Vec3, color: Rgba) {
    let [a, c, d, e] = corners;
    let h = thickness / 2.0;
    let top = [a + h, e + h, d + h, c + h];
    let bottom = [a - h, c - h, d - h, e - h];
    b.quad(top, color);
    b.quad(bottom, shade(color, 0.8));
    for (p, q) in [(a, c), (c, d), (d, e), (e, a)] {
        b.quad([p - h, p + h, q + h, q - h], shade(color, 0.9));
    }
}

/// Where a ship's engines glow, in its frame, and how wide.
pub struct Glow {
    pub at: Vec3,
    pub radius: f32,
}

/// A ship's painted mesh (in its own frame: centred on its pad, nose toward -z) and its engines.
pub fn ship(kind: ShipKind) -> (Builder, Vec<Glow>, Vec3) {
    let white: Rgba = [0.85, 0.86, 0.88, 1.0];
    let grey: Rgba = [0.3, 0.32, 0.35, 1.0];
    let orange: Rgba = [0.95, 0.42, 0.08, 1.0];
    let blue: Rgba = [0.12, 0.3, 0.55, 1.0];
    let v = Vec3::new;
    match kind {
        ShipKind::Explorer => {
            let mut b = loft(
                &[
                    s(-13.0, 0.15, 0.15, 3.9),
                    s(-11.5, 1.1, 0.9, 3.9),
                    s(-8.0, 2.2, 1.6, 4.0),
                    s(-2.0, 2.9, 2.0, 4.0),
                    s(5.0, 3.0, 2.0, 4.0),
                    s(10.0, 2.6, 1.8, 4.0),
                    s(13.0, 2.0, 1.4, 4.0),
                ],
                2.6,
                white,
                grey,
                orange,
            );
            // Swept wings, low on the hull; a fin on top at the back.
            for side in [-1.0f32, 1.0] {
                slab(
                    &mut b,
                    [
                        v(2.6 * side, 3.1, -2.0),
                        v(2.6 * side, 3.1, 8.0),
                        v(12.0 * side, 2.7, 11.0),
                        v(12.0 * side, 2.7, 6.0),
                    ],
                    Vec3::Y * 0.35,
                    white,
                );
                slab(
                    &mut b,
                    [
                        v(11.6 * side, 2.7, 5.8),
                        v(11.6 * side, 2.7, 11.2),
                        v(12.3 * side, 3.8, 11.4),
                        v(12.3 * side, 3.8, 7.5),
                    ],
                    Vec3::X * 0.25,
                    orange,
                );
            }
            slab(
                &mut b,
                [
                    v(0.0, 5.6, 5.0),
                    v(0.0, 5.6, 12.0),
                    v(0.0, 8.6, 13.5),
                    v(0.0, 8.6, 10.0),
                ],
                Vec3::X * 0.3,
                white,
            );
            // Engine nacelles either side of the tail.
            let mut glows = Vec::new();
            for side in [-1.0f32, 1.0] {
                let mut nacelle = loft(
                    &[
                        s(4.0, 0.3, 0.3, 0.0),
                        s(6.0, 1.0, 1.0, 0.0),
                        s(13.5, 1.1, 1.1, 0.0),
                        s(14.5, 0.9, 0.9, 0.0),
                    ],
                    2.0,
                    grey,
                    grey,
                    orange,
                );
                for p in &mut nacelle.positions {
                    p[0] += 3.7 * side;
                    p[1] += 3.4;
                }
                b.append(nacelle);
                glows.push(Glow {
                    at: v(3.7 * side, 3.4, 14.55),
                    radius: 0.8,
                });
            }
            legs(
                &mut b,
                &[
                    v(-1.8, 0.0, -7.0),
                    v(1.8, 0.0, -7.0),
                    v(-2.2, 0.0, 7.0),
                    v(2.2, 0.0, 7.0),
                ],
                2.4,
                grey,
            );
            // The ramp, from under the tail down to the deck.
            let first = b.positions.len();
            b.cuboid(v(-1.3, 0.0, 12.0), v(1.3, 0.2, 19.5), grey);
            for p in &mut b.positions[first..] {
                let t = ((p[2] - 12.0) / 7.5).clamp(0.0, 1.0);
                p[1] += 2.3 * (1.0 - t);
            }
            (b, glows, v(0.0, 5.3, -7.0))
        }
        ShipKind::Hauler => {
            let mut b = loft(
                &[
                    s(-16.0, 1.5, 1.5, 4.5),
                    s(-14.0, 3.6, 3.0, 5.0),
                    s(-10.0, 4.6, 3.6, 5.2),
                    s(10.0, 4.6, 3.6, 5.2),
                    s(15.0, 4.0, 3.2, 5.2),
                    s(16.0, 3.0, 2.6, 5.2),
                ],
                4.0,
                orange,
                grey,
                white,
            );
            // Cargo pods along its back.
            for i in 0..4 {
                let z = -8.0 + i as f32 * 5.0;
                b.cuboid(
                    v(-3.6, 8.6, z),
                    v(3.6, 10.2, z + 4.2),
                    [0.55, 0.57, 0.6, 1.0],
                );
            }
            legs(
                &mut b,
                &[
                    v(-3.5, 0.0, -10.0),
                    v(3.5, 0.0, -10.0),
                    v(-3.5, 0.0, 10.0),
                    v(3.5, 0.0, 10.0),
                ],
                1.9,
                grey,
            );
            let glows = [-2.5f32, 2.5]
                .into_iter()
                .map(|x| Glow {
                    at: v(x, 5.2, 16.05),
                    radius: 1.3,
                })
                .collect();
            (b, glows, v(0.0, 7.2, -13.0))
        }
        ShipKind::Shuttle => {
            let mut b = loft(
                &[
                    s(-8.0, 0.2, 0.2, 3.0),
                    s(-6.5, 1.6, 1.2, 3.2),
                    s(-2.0, 2.6, 1.8, 3.3),
                    s(5.0, 2.6, 1.8, 3.3),
                    s(8.0, 1.8, 1.3, 3.3),
                ],
                2.4,
                white,
                blue,
                blue,
            );
            for side in [-1.0f32, 1.0] {
                slab(
                    &mut b,
                    [
                        v(2.4 * side, 3.0, 0.0),
                        v(2.4 * side, 3.0, 6.0),
                        v(6.0 * side, 3.4, 7.0),
                        v(6.0 * side, 3.4, 4.0),
                    ],
                    Vec3::Y * 0.3,
                    blue,
                );
            }
            legs(
                &mut b,
                &[
                    v(-1.6, 0.0, -4.0),
                    v(1.6, 0.0, -4.0),
                    v(-1.6, 0.0, 5.0),
                    v(1.6, 0.0, 5.0),
                ],
                1.6,
                [0.3, 0.32, 0.35, 1.0],
            );
            (
                b,
                vec![Glow {
                    at: v(0.0, 3.3, 8.05),
                    radius: 0.9,
                }],
                v(0.0, 4.6, -4.5),
            )
        }
    }
}

fn legs(b: &mut Builder, at: &[Vec3], height: f32, color: Rgba) {
    for p in at {
        b.cuboid(
            *p + Vec3::new(-0.18, 0.0, -0.18),
            *p + Vec3::new(0.18, height, 0.18),
            color,
        );
        b.cuboid(
            *p + Vec3::new(-0.5, 0.0, -0.5),
            *p + Vec3::new(0.5, 0.12, 0.5),
            color,
        );
    }
}
