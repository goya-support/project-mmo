//! Orbital mechanics, the same on the server and every client: two-body motion propagated with
//! universal variables (any conic: circle, ellipse, parabola, hyperbola), orbital elements turned
//! into a position and a velocity, spheres of influence.
//!
//! Units are SI: metres, seconds, kilograms. Vectors are `[f64; 3]` here, so the crate needs no
//! maths library; the client converts them to its own types.

/// The gravitational constant, m³ kg⁻¹ s⁻².
pub const G: f64 = 6.674_30e-11;
/// The astronomical unit, in metres.
pub const AU: f64 = 1.495_978_707e11;
/// The mass of the Sun, in kilograms, and its radius, in metres.
pub const SOLAR_MASS: f64 = 1.988_47e30;
pub const SOLAR_RADIUS: f64 = 6.957e8;

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// A position and a velocity, relative to whatever is being orbited.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct State {
    pub position: V3,
    pub velocity: V3,
}

/// Stumpff's functions S(z) and C(z), with series near zero where the closed forms cancel out.
fn stumpff(z: f64) -> (f64, f64) {
    if z.abs() < 1e-6 {
        (
            1.0 / 6.0 - z / 120.0 + z * z / 5040.0,
            0.5 - z / 24.0 + z * z / 720.0,
        )
    } else if z > 0.0 {
        let s = z.sqrt();
        ((s - s.sin()) / (s * s * s), (1.0 - s.cos()) / z)
    } else {
        let s = (-z).sqrt();
        ((s.sinh() - s) / (s * s * s), (s.cosh() - 1.0) / -z)
    }
}

/// The period of a closed orbit around a body of gravitational parameter `mu`, or `None` when
/// the orbit is open (a parabola or a hyperbola: it escapes).
pub fn period(state: &State, mu: f64) -> Option<f64> {
    let r = length(state.position);
    let v = length(state.velocity);
    let alpha = 2.0 / r - v * v / mu;
    (alpha > 0.0).then(|| std::f64::consts::TAU * (1.0 / alpha).powf(1.5) / mu.sqrt())
}

/// Halfway between two bounds, or a step past the finite one when the other is not known yet.
fn between(lo: f64, hi: f64) -> f64 {
    match (lo.is_finite(), hi.is_finite()) {
        (true, true) => 0.5 * (lo + hi),
        (true, false) => 2.0 * lo + 1.0,
        (false, true) => 2.0 * hi - 1.0,
        (false, false) => 0.0,
    }
}

/// A first guess at the universal anomaly `dt` seconds on (Vallado's): proportional to time on a
/// closed orbit, logarithmic in it on an open one, where it grows like the hyperbolic anomaly.
fn initial_guess(r0: f64, vr0: f64, alpha: f64, mu: f64, dt: f64) -> f64 {
    let sqrt_mu = mu.sqrt();
    if alpha > 1e-12 / r0 {
        return sqrt_mu * alpha * dt;
    }
    if alpha < -1e-12 / r0 {
        let a = 1.0 / alpha;
        let sign = dt.signum();
        let denominator = r0 * vr0 + sign * (-mu * a).sqrt() * (1.0 - r0 * alpha);
        // Undefined when the orbit is barely open and the time short; the steps then find it.
        let guess = sign * (-a).sqrt() * (-2.0 * mu * alpha * dt / denominator).ln();
        if guess.is_finite() && guess * dt > 0.0 {
            return guess;
        }
    }
    sqrt_mu * dt / r0
}

/// Where a body on a two-body orbit around `mu` is, `dt` seconds after `state`.
pub fn propagate(state: &State, mu: f64, dt: f64) -> State {
    let r0v = state.position;
    let v0v = state.velocity;
    let r0 = length(r0v);
    if r0 == 0.0 || mu <= 0.0 || dt == 0.0 {
        return *state;
    }
    let v0 = length(v0v);
    let vr0 = dot(r0v, v0v) / r0;
    let alpha = 2.0 / r0 - v0 * v0 / mu;
    // A closed orbit comes back to where it was every period: only the remainder matters, which
    // keeps the solver's numbers small however far in time it is asked.
    let dt = match period(state, mu) {
        Some(t) => dt.rem_euclid(t),
        None => dt,
    };
    let sqrt_mu = mu.sqrt();

    let mut chi = initial_guess(r0, vr0, alpha, mu, dt);
    // Kepler's equation in chi rises steadily (its slope is the distance, never negative), so
    // the root stays between a bound below and one above: Newton's steps are taken while they
    // land inside, halving otherwise. Far out on a hyperbola a bad step would overflow cosh.
    let (mut lo, mut hi) = if dt > 0.0 {
        (0.0, f64::INFINITY)
    } else {
        (f64::NEG_INFINITY, 0.0)
    };
    for _ in 0..200 {
        let z = alpha * chi * chi;
        let (s, c) = stumpff(z);
        let f = r0 * vr0 / sqrt_mu * chi * chi * c
            + (1.0 - alpha * r0) * chi * chi * chi * s
            + r0 * chi
            - sqrt_mu * dt;
        let df = r0 * vr0 / sqrt_mu * chi * (1.0 - alpha * chi * chi * s)
            + (1.0 - alpha * r0) * chi * chi * c
            + r0;
        if !f.is_finite() || !df.is_finite() {
            // So far out that the numbers overflow: the root is nearer zero.
            if chi > 0.0 {
                hi = chi;
            } else {
                lo = chi;
            }
            chi = between(lo, hi);
            continue;
        }
        if f > 0.0 {
            hi = chi;
        } else {
            lo = chi;
        }
        let next = chi - f / df;
        let next = if next > lo && next < hi {
            next
        } else {
            between(lo, hi)
        };
        let step = next - chi;
        chi = next;
        if step.abs() < 1e-12 * chi.abs().max(1.0) || hi - lo < 1e-12 * chi.abs().max(1.0) {
            break;
        }
    }

    let z = alpha * chi * chi;
    let (s, c) = stumpff(z);
    let f = 1.0 - chi * chi / r0 * c;
    let g = dt - chi * chi * chi / sqrt_mu * s;
    let position = add(scale(r0v, f), scale(v0v, g));
    let r = length(position);
    let fdot = sqrt_mu / (r * r0) * (alpha * chi * chi * chi * s - chi);
    let gdot = 1.0 - chi * chi / r * c;
    State {
        position,
        velocity: add(scale(r0v, fdot), scale(v0v, gdot)),
    }
}

/// Orbital elements: the shape and the lie of an orbit, and where on it the body is at the epoch.
/// The reference plane is the XZ plane (the system's ecliptic); Y is its normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Elements {
    /// Semi-major axis, metres.
    pub a: f64,
    pub eccentricity: f64,
    /// Inclination, radians.
    pub inclination: f64,
    /// Longitude of the ascending node, radians.
    pub node: f64,
    /// Argument of periapsis, radians.
    pub periapsis: f64,
    /// True anomaly at the epoch, radians.
    pub anomaly: f64,
}

/// Turns `v` by `angle` about Y, then about X, as the elements require.
fn rotate_y(v: V3, angle: f64) -> V3 {
    let (s, c) = angle.sin_cos();
    [c * v[0] + s * v[2], v[1], -s * v[0] + c * v[2]]
}
fn rotate_x(v: V3, angle: f64) -> V3 {
    let (s, c) = angle.sin_cos();
    [v[0], c * v[1] - s * v[2], s * v[1] + c * v[2]]
}

impl Elements {
    /// The position and velocity at the epoch, around a body of gravitational parameter `mu`.
    pub fn state(&self, mu: f64) -> State {
        let e = self.eccentricity;
        let p = self.a * (1.0 - e * e);
        let (sin, cos) = self.anomaly.sin_cos();
        let r = p / (1.0 + e * cos);
        // In the orbit's own plane (XZ), periapsis along +X, moving toward -Z.
        let position = [r * cos, 0.0, -r * sin];
        let k = (mu / p).sqrt();
        let velocity = [-k * sin, 0.0, -k * (e + cos)];
        let place = |v: V3| {
            rotate_y(
                rotate_x(rotate_y(v, self.periapsis), self.inclination),
                self.node,
            )
        };
        State {
            position: place(position),
            velocity: place(velocity),
        }
    }
}

/// The speed of a circular orbit at distance `r` from a body of gravitational parameter `mu`.
pub fn circular_speed(mu: f64, r: f64) -> f64 {
    (mu / r).sqrt()
}

/// How far around a body of mass `m`, orbiting at distance `a` a primary of mass `primary`, its
/// own gravity dominates the primary's (Laplace's sphere of influence).
pub fn sphere_of_influence(a: f64, m: f64, primary: f64) -> f64 {
    a * (m / primary).powf(0.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MU_EARTH: f64 = 3.986_004_418e14;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance * b.abs().max(1.0)
    }

    #[test]
    fn a_circular_orbit_comes_back_after_one_period() {
        let r = 6_771_000.0;
        let state = State {
            position: [r, 0.0, 0.0],
            velocity: [0.0, 0.0, -circular_speed(MU_EARTH, r)],
        };
        let t = period(&state, MU_EARTH).unwrap();
        assert!(close(t, 5_544.0, 1e-3), "{t}");
        let half = propagate(&state, MU_EARTH, t / 2.0);
        assert!(close(half.position[0], -r, 1e-9), "{:?}", half.position);
        let back = propagate(&state, MU_EARTH, t);
        assert!(close(back.position[0], r, 1e-9));
        assert!(back.position[2].abs() < 1.0);
        // Far in the future, still on the orbit.
        let far = propagate(&state, MU_EARTH, t * 1e6 + 10.0);
        assert!(close(length(far.position), r, 1e-9));
    }

    #[test]
    fn an_ellipse_keeps_its_energy_and_a_hyperbola_escapes() {
        let state = State {
            position: [7.0e6, 0.0, 0.0],
            velocity: [0.0, 1_000.0, -9_000.0],
        };
        let energy = |s: &State| dot(s.velocity, s.velocity) / 2.0 - MU_EARTH / length(s.position);
        let later = propagate(&state, MU_EARTH, 3_000.0);
        assert!(close(energy(&later), energy(&state), 1e-9));
        let fast = State {
            position: [7.0e6, 0.0, 0.0],
            velocity: [0.0, 0.0, -14_000.0],
        };
        assert!(period(&fast, MU_EARTH).is_none());
        let gone = propagate(&fast, MU_EARTH, 100_000.0);
        assert!(length(gone.position) > 5.0e8);
        assert!(close(energy(&gone), energy(&fast), 1e-8));
    }

    #[test]
    fn a_hyperbola_far_in_time_neither_overflows_nor_turns_back() {
        // Twice the circular speed: a first guess proportional to time would overflow cosh here.
        let r = 7.0e6;
        let fast = State {
            position: [r, 0.0, 0.0],
            velocity: [0.0, 0.0, -2.0 * circular_speed(MU_EARTH, r)],
        };
        let energy = |s: &State| dot(s.velocity, s.velocity) / 2.0 - MU_EARTH / length(s.position);
        let mut last = r;
        for dt in [1.0, 1.0e3, 1.0e5, 2.7e5, 1.0e7, 1.0e9] {
            let at = propagate(&fast, MU_EARTH, dt);
            let distance = length(at.position);
            assert!(distance.is_finite() && distance > last, "{dt}: {distance}");
            assert!(close(energy(&at), energy(&fast), 1e-8), "{dt}");
            last = distance;
        }
        // Back in time too, symmetric about periapsis.
        let before = propagate(&fast, MU_EARTH, -1.0e5);
        let after = propagate(&fast, MU_EARTH, 1.0e5);
        assert!(close(length(before.position), length(after.position), 1e-9));
    }

    #[test]
    fn elements_give_the_expected_state() {
        let elements = Elements {
            a: AU,
            eccentricity: 0.0,
            inclination: 0.0,
            node: 0.0,
            periapsis: 0.0,
            anomaly: 0.0,
        };
        let mu = G * SOLAR_MASS;
        let state = elements.state(mu);
        assert!(close(state.position[0], AU, 1e-12));
        assert!(close(length(state.velocity), 29_784.0, 1e-3));
        let year = period(&state, mu).unwrap();
        assert!(close(year / 86_400.0, 365.25, 2e-3), "{}", year / 86_400.0);
    }

    #[test]
    fn earth_sphere_of_influence() {
        let soi = sphere_of_influence(AU, 5.972e24, SOLAR_MASS);
        assert!(close(soi, 9.25e8, 1e-2), "{soi}");
    }
}
