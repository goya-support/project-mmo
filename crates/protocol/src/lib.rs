//! What the client and the server say to each other, and the procedural generation both sides
//! agree on.
//!
//! The wire format of v0.1 is one JSON object per line over TCP: easy to read in a log, easy to
//! change while the game takes shape. It will move to a binary encoding once the messages settle.

pub mod orbit;
pub mod procgen;
pub mod terrain;

use serde::{Deserialize, Serialize};

/// Bumped whenever a message changes shape; a client and a server of different versions refuse
/// each other at the handshake.
pub const PROTOCOL_VERSION: u32 = 4;

/// The port a galaxy server listens on by default.
pub const DEFAULT_PORT: u16 = 7777;

pub const MIN_NAME_CHARS: usize = 3;
pub const MAX_NAME_CHARS: usize = 24;

/// A name a probe may carry: letters, digits, `-` and `_`, within the length bounds.
pub fn is_valid_name(name: &str) -> bool {
    let count = name.chars().count();
    (MIN_NAME_CHARS..=MAX_NAME_CHARS).contains(&count)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

use orbit::{Elements, G, State, V3};

/// A rotation as a quaternion `[x, y, z, w]`.
pub type Quat = [f32; 4];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type")]
pub enum ClientMessage {
    /// The first message of every connection.
    Hello { protocol: u32, name: String },
    /// Where the player's probe is, a few times a second: its state around the star (metres,
    /// metres per second), at universe time `time`.
    ProbeState {
        state: State,
        time: f64,
        rotation: Quat,
    },
    /// The player saw the arrival sequence through: it is not played again.
    IntroSeen,
    /// A station core finished building. The client picks the id, unique among its stations.
    StationBuilt {
        id: u64,
        orbit: StationOrbit,
        rotation: Quat,
    },
    /// A block added to a station, at a cell of its grid.
    PlaceBlock { station: u64, cell: Cell },
    /// A block taken off a station. The core's own cell cannot be.
    RemoveBlock { station: u64, cell: Cell },
}

/// A cell of a station's grid, in blocks from the core at `[0, 0, 0]`.
pub type Cell = [i32; 3];

/// The most blocks a station may have, its core included.
pub const MAX_STATION_BLOCKS: usize = 4096;

/// Where a station goes: on an orbit of its own around a planet (by index) or the star (`None`),
/// given by its state relative to that body at universe time `epoch`. Stations are "on rails":
/// the same orbit, computed the same way, on every machine.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct StationOrbit {
    pub parent: Option<usize>,
    pub state: State,
    pub epoch: f64,
}

/// A station: a core on its orbit in the player's home system, and the blocks built around it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Station {
    pub id: u64,
    pub orbit: StationOrbit,
    pub rotation: Quat,
    /// Every block but the core.
    #[serde(default)]
    pub blocks: Vec<Cell>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type")]
pub enum ServerMessage {
    /// The handshake succeeded: who the player is in this galaxy and where they wake up.
    Welcome(Box<Welcome>),
    /// The handshake failed; the server closes the connection after it.
    Rejected { reason: String },
    /// Reserved for linking galaxies: the player leaves this server for another one, which knows
    /// them by `ticket`. Not sent yet in v0.1 (see docs/galaxies.md).
    Transfer {
        address: String,
        galaxy_id: String,
        ticket: String,
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Welcome {
    pub player_id: u64,
    pub galaxy: GalaxyInfo,
    /// The player's home system: theirs alone, far from anyone else's.
    pub home: StarSystem,
    /// The universe clock, in seconds: planets are where their orbits put them at this time.
    pub universe_time: f64,
    /// Where the probe was last known: its state around the star at universe time `probe_time`.
    pub probe_state: State,
    pub probe_time: f64,
    pub probe_rotation: Quat,
    /// True until the player has seen the arrival sequence once.
    pub first_arrival: bool,
    /// How many probes this galaxy has woken so far.
    pub probes_in_galaxy: u64,
    /// The stations the player has built.
    #[serde(default)]
    pub stations: Vec<Station>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GalaxyInfo {
    /// Stable across restarts: what other galaxies will use to address this one.
    pub id: String,
    pub name: String,
    pub seed: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StarSystem {
    pub index: u64,
    pub name: String,
    /// Where the system lies in its galaxy, in light years from the galactic center.
    pub galactic_position: [f64; 3],
    pub star: Star,
    pub planets: Vec<Planet>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Star {
    /// Metres.
    pub radius: f64,
    /// Kilograms.
    pub mass: f64,
    /// Linear RGB.
    pub color: [f32; 3],
}

impl Star {
    /// The gravitational parameter, G times the mass.
    pub fn mu(&self) -> f64 {
        G * self.mass
    }
}

/// Orbital elements as they travel: see [`orbit::Elements`].
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    pub a: f64,
    pub eccentricity: f64,
    pub inclination: f64,
    pub node: f64,
    pub periapsis: f64,
    /// True anomaly at universe time zero.
    pub anomaly: f64,
}

impl Orbit {
    pub fn elements(&self) -> Elements {
        Elements {
            a: self.a,
            eccentricity: self.eccentricity,
            inclination: self.inclination,
            node: self.node,
            periapsis: self.periapsis,
            anomaly: self.anomaly,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Planet {
    pub name: String,
    pub kind: PlanetKind,
    /// Metres.
    pub radius: f64,
    /// Kilograms.
    pub mass: f64,
    /// Its orbit around the star.
    pub orbit: Orbit,
    /// How long it takes to turn once on itself, seconds.
    pub day: f64,
    /// Linear RGB.
    pub color: [f32; 3],
    pub has_ring: bool,
    /// What its ground is shaped from (see [`terrain`]).
    pub seed: u64,
}

impl Planet {
    pub fn mu(&self) -> f64 {
        G * self.mass
    }
}

impl StarSystem {
    /// Where planet `index` is around the star at universe time `time`.
    pub fn planet_state(&self, index: usize, time: f64) -> State {
        let mu = self.star.mu();
        let start = self.planets[index].orbit.elements().state(mu);
        orbit::propagate(&start, mu, time)
    }

    /// How far around planet `index` its own gravity rules rather than the star's.
    pub fn sphere_of_influence(&self, index: usize) -> f64 {
        let planet = &self.planets[index];
        orbit::sphere_of_influence(planet.orbit.a, planet.mass, self.star.mass)
    }

    /// The body whose gravity rules at `position` (around the star) at `time`: a planet by index
    /// when inside its sphere of influence, the star (`None`) otherwise.
    pub fn dominant(&self, position: V3, time: f64) -> Option<usize> {
        (0..self.planets.len()).find(|&i| {
            let planet = self.planet_state(i, time).position;
            orbit::length(orbit::sub(position, planet)) < self.sphere_of_influence(i)
        })
    }

    /// Where something on a free orbit, at `state` around the star at `from`, is at `to`: carried
    /// along its orbit around whichever body rules where it was (patched conics, one patch).
    pub fn coast(&self, state: &State, from: f64, to: f64) -> State {
        match self.dominant(state.position, from) {
            None => orbit::propagate(state, self.star.mu(), to - from),
            Some(i) => {
                let planet_then = self.planet_state(i, from);
                let relative = State {
                    position: orbit::sub(state.position, planet_then.position),
                    velocity: orbit::sub(state.velocity, planet_then.velocity),
                };
                let moved = orbit::propagate(&relative, self.planets[i].mu(), to - from);
                let planet_now = self.planet_state(i, to);
                State {
                    position: orbit::add(moved.position, planet_now.position),
                    velocity: orbit::add(moved.velocity, planet_now.velocity),
                }
            }
        }
    }

    /// Where a station is around the star at `time`.
    pub fn station_state(&self, station: &StationOrbit, time: f64) -> State {
        let (mu, parent) = match station.parent {
            Some(i) => (self.planets[i].mu(), self.planet_state(i, time)),
            None => (
                self.star.mu(),
                State {
                    position: [0.0; 3],
                    velocity: [0.0; 3],
                },
            ),
        };
        let relative = orbit::propagate(&station.state, mu, time - station.epoch);
        State {
            position: orbit::add(relative.position, parent.position),
            velocity: orbit::add(relative.velocity, parent.velocity),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanetKind {
    Molten,
    Rocky,
    /// The one world of a home system where the payload can take root.
    Viable,
    Ice,
    GasGiant,
}

impl PlanetKind {
    pub fn label(self) -> &'static str {
        match self {
            PlanetKind::Molten => "molten",
            PlanetKind::Rocky => "rocky",
            PlanetKind::Viable => "viable?",
            PlanetKind::Ice => "ice",
            PlanetKind::GasGiant => "gas giant",
        }
    }
}

/// One message as a line of the wire format.
pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).expect("messages always serialize");
    line.push('\n');
    line
}

pub fn decode<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, serde_json::Error> {
    serde_json::from_str(line.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(is_valid_name("Probe-7_Kestrel"));
        assert!(!is_valid_name("ab"));
        assert!(!is_valid_name("has space"));
        assert!(!is_valid_name(&"x".repeat(MAX_NAME_CHARS + 1)));
    }

    #[test]
    fn round_trip() {
        let message = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            name: "Probe".into(),
        };
        let line = encode(&message);
        assert!(line.ends_with('\n'));
        assert_eq!(decode::<ClientMessage>(&line).unwrap(), message);
    }
}
