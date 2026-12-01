//! The ground of a planet: its height in every direction, from the planet's seed alone, the same
//! on every machine. The client draws it; later the server will land probes on it.
//!
//! Heights come from gradient noise summed over octaves (fractal noise): broad continents, ridged
//! mountain ranges where the land rises, hills and finer relief on top. A viable world has seas:
//! below the sea's level the ground shown is the water's surface.

use crate::orbit::V3;
use crate::{Planet, PlanetKind};

/// The ground of one planet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Terrain {
    pub seed: u64,
    pub kind: PlanetKind,
    /// The mean radius the heights are measured from, metres.
    pub radius: f64,
    /// How high the ground can rise above the mean radius, metres; seas are at zero.
    pub relief: f64,
    pub ocean: bool,
}

impl Terrain {
    /// The ground of a planet that has one: a gas giant has none.
    pub fn of(planet: &Planet) -> Option<Self> {
        let (relief, ocean) = match planet.kind {
            PlanetKind::GasGiant => return None,
            PlanetKind::Viable => (8_000.0, true),
            PlanetKind::Rocky => (9_000.0, false),
            PlanetKind::Molten => (5_000.0, false),
            PlanetKind::Ice => (4_000.0, false),
        };
        Some(Self {
            seed: planet.seed,
            kind: planet.kind,
            radius: planet.radius,
            relief,
            ocean,
        })
    }

    /// The height above the mean radius of what is underfoot in direction `dir` (a unit vector in
    /// the planet's own frame, turning with it): the ground, or the sea's surface over it.
    pub fn height(&self, dir: V3) -> f64 {
        let ground = self.elevation(dir);
        if self.ocean { ground.max(0.0) } else { ground }
    }

    /// The height of the rock itself, under the sea too, metres above the mean radius.
    pub fn elevation(&self, dir: V3) -> f64 {
        let s = self.seed;
        let p = [dir[0] * 1.6, dir[1] * 1.6, dir[2] * 1.6];
        let at = |k: f64| [p[0] * k, p[1] * k, p[2] * k];
        let continents = fbm(s, p, 7);
        let ridges = ridged(s.wrapping_add(101), at(2.5), 12);
        let hills = fbm(s.wrapping_add(202), at(12.0), 8);
        let detail = fbm(s.wrapping_add(303), at(60.0), 7);
        let e = match self.kind {
            PlanetKind::Viable => {
                let land = continents + 0.04;
                let inland = smoothstep(0.0, 0.22, land);
                land * 0.45
                    + ridges * ridges * inland * 0.8
                    + (hills * 0.08 + detail * 0.025) * inland.max(0.15)
            }
            PlanetKind::Rocky => {
                let highlands = smoothstep(-0.25, 0.3, continents);
                continents * 0.35 + ridges * ridges * highlands * 0.6 + hills * 0.1 + detail * 0.03
            }
            PlanetKind::Molten => continents * 0.5 + ridges * 0.35 + hills * 0.1 + detail * 0.04,
            PlanetKind::Ice => continents * 0.5 + hills * 0.25 + detail * 0.05,
            PlanetKind::GasGiant => 0.0,
        };
        e.clamp(-1.0, 1.0) * self.relief
    }

    /// No ground rises higher than this above the mean radius, metres.
    pub fn max_height(&self) -> f64 {
        self.relief
    }
}

fn smoothstep(low: f64, high: f64, x: f64) -> f64 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A well-mixed 64-bit hash of a lattice corner.
fn hash(seed: u64, x: i64, y: i64, z: i64) -> u64 {
    let mut h = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^ (h >> 33)
}

/// The gradient at a corner, one of the twelve edges of a cube, dotted with the offset to it.
fn gradient(h: u64, x: f64, y: f64, z: f64) -> f64 {
    match h % 12 {
        0 => x + y,
        1 => -x + y,
        2 => x - y,
        3 => -x - y,
        4 => x + z,
        5 => -x + z,
        6 => x - z,
        7 => -x - z,
        8 => y + z,
        9 => -y + z,
        10 => y - z,
        _ => -y - z,
    }
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Gradient noise (Perlin's), about -1 to 1, smooth everywhere.
pub fn noise(seed: u64, p: V3) -> f64 {
    let cell = [p[0].floor(), p[1].floor(), p[2].floor()];
    let (x, y, z) = (p[0] - cell[0], p[1] - cell[1], p[2] - cell[2]);
    let (i, j, k) = (cell[0] as i64, cell[1] as i64, cell[2] as i64);
    let corner = |a: i64, b: i64, c: i64| {
        gradient(
            hash(seed, i + a, j + b, k + c),
            x - a as f64,
            y - b as f64,
            z - c as f64,
        )
    };
    let (u, v, w) = (fade(x), fade(y), fade(z));
    lerp(
        lerp(
            lerp(corner(0, 0, 0), corner(1, 0, 0), u),
            lerp(corner(0, 1, 0), corner(1, 1, 0), u),
            v,
        ),
        lerp(
            lerp(corner(0, 0, 1), corner(1, 0, 1), u),
            lerp(corner(0, 1, 1), corner(1, 1, 1), u),
            v,
        ),
        w,
    )
}

/// Octaves of noise, each twice as fine and half as strong: about -1 to 1.
fn fbm(seed: u64, p: V3, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut frequency, mut total) = (0.0, 1.0, 1.0, 0.0);
    for octave in 0..octaves {
        let q = [p[0] * frequency, p[1] * frequency, p[2] * frequency];
        sum += noise(seed.wrapping_add(octave as u64), q) * amplitude;
        total += amplitude;
        amplitude *= 0.5;
        frequency *= 2.03;
    }
    sum / total
}

/// Ridged noise: sharp crests where the noise crosses zero, each octave weighted by the one
/// before so the ridges carry their own finer ridges. 0 to 1.
fn ridged(seed: u64, p: V3, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut frequency, mut total, mut weight) =
        (0.0, 1.0, 1.0, 0.0, 1.0_f64);
    for octave in 0..octaves {
        let q = [p[0] * frequency, p[1] * frequency, p[2] * frequency];
        let crest = 1.0 - noise(seed.wrapping_add(octave as u64), q).abs();
        let crest = crest * crest * weight;
        weight = (crest * 1.6).clamp(0.0, 1.0);
        sum += crest * amplitude;
        total += amplitude;
        amplitude *= 0.5;
        frequency *= 2.03;
    }
    sum / total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procgen::home_system;

    fn directions(n: usize) -> impl Iterator<Item = V3> {
        // A Fibonacci sphere: evenly spread directions.
        let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
        (0..n).map(move |i| {
            let y = 1.0 - 2.0 * (i as f64 + 0.5) / n as f64;
            let r = (1.0 - y * y).sqrt();
            let a = golden * i as f64;
            [r * a.cos(), y, r * a.sin()]
        })
    }

    #[test]
    fn the_same_seed_gives_the_same_ground() {
        let system = home_system(1234, 0);
        let again = home_system(1234, 0);
        for (planet, twin) in system.planets.iter().zip(&again.planets) {
            let (Some(a), Some(b)) = (Terrain::of(planet), Terrain::of(twin)) else {
                continue;
            };
            for dir in directions(50) {
                assert_eq!(a.height(dir), b.height(dir));
            }
        }
        assert_ne!(system.planets[0].seed, system.planets[1].seed);
    }

    #[test]
    fn the_ground_stays_within_its_relief_and_is_smooth() {
        let system = home_system(1234, 0);
        for planet in &system.planets {
            let Some(terrain) = Terrain::of(planet) else {
                assert_eq!(planet.kind, PlanetKind::GasGiant);
                continue;
            };
            for dir in directions(2_000) {
                let h = terrain.height(dir);
                assert!(h.abs() <= terrain.max_height(), "{h}");
                // A step of about ten metres on the ground changes the height by far less than a
                // cliff would: no tears.
                let step = 10.0 / terrain.radius;
                let near = [dir[0] + step, dir[1], dir[2]];
                let len = (near[0] * near[0] + near[1] * near[1] + near[2] * near[2]).sqrt();
                let near = [near[0] / len, near[1] / len, near[2] / len];
                assert!((terrain.height(near) - h).abs() < 50.0, "{}", planet.name);
            }
        }
    }

    #[test]
    fn a_viable_world_has_seas_and_land_and_mountains() {
        for index in 0..6 {
            let system = home_system(99, index);
            let planet = system
                .planets
                .iter()
                .find(|p| p.kind == PlanetKind::Viable)
                .unwrap();
            let terrain = Terrain::of(planet).unwrap();
            let heights: Vec<f64> = directions(4_000).map(|d| terrain.elevation(d)).collect();
            let land = heights.iter().filter(|h| **h > 0.0).count() as f64 / heights.len() as f64;
            let high = heights.iter().cloned().fold(f64::MIN, f64::max);
            assert!((0.2..0.7).contains(&land), "land {land}");
            assert!(high > 2_000.0, "highest {high}");
            assert!(directions(500).all(|d| terrain.height(d) >= 0.0));
        }
    }
}
