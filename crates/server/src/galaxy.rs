//! The galaxy's state: its clock, who has woken up here, which home system is whose, where each
//! probe is, and the stations they built.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use mmo_protocol::orbit::State;
use mmo_protocol::procgen::{arrival_state, galaxy_info, home_system};
use mmo_protocol::{Cell, GalaxyInfo, MAX_STATION_BLOCKS, Quat, Station, StationOrbit, Welcome};
use serde::{Deserialize, Serialize};

/// The save file's format. A file of another format is set aside, not read: the galaxy starts
/// over (v0.2.0 moved everything to real scale, and nothing saved before fits).
const FORMAT: u32 = 3;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProbeRecord {
    pub player_id: u64,
    pub home_index: u64,
    /// The probe's state around its star, at universe time `time`.
    pub state: State,
    pub time: f64,
    pub rotation: Quat,
    pub intro_seen: bool,
    #[serde(default)]
    pub stations: Vec<Station>,
}

/// What is written to disk. The systems themselves are not: the seed gives them back.
#[derive(Serialize, Deserialize, Debug)]
struct Saved {
    #[serde(default)]
    format: u32,
    id: String,
    seed: u64,
    /// When the universe clock read zero, in seconds since 1970.
    epoch: f64,
    next_home: u64,
    probes: BTreeMap<String, ProbeRecord>,
}

pub struct Galaxy {
    pub info: GalaxyInfo,
    path: PathBuf,
    epoch: f64,
    next_home: u64,
    probes: BTreeMap<String, ProbeRecord>,
    dirty: bool,
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

impl Galaxy {
    pub fn load_or_create(data: &Path, id: &str, seed: u64) -> Result<Self> {
        std::fs::create_dir_all(data).with_context(|| format!("creating {}", data.display()))?;
        let path = data.join(format!("{id}.json"));
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            match serde_json::from_str::<Saved>(&text) {
                Ok(saved) if saved.format == FORMAT => {
                    return Ok(Self {
                        info: galaxy_info(&saved.id, saved.seed),
                        path,
                        epoch: saved.epoch,
                        next_home: saved.next_home,
                        probes: saved.probes,
                        dirty: false,
                    });
                }
                _ => {
                    let aside = path.with_extension(format!("old-{}.json", now() as u64));
                    std::fs::rename(&path, &aside)?;
                    println!(
                        "{} is from an older version: set aside as {}, the galaxy starts over",
                        path.display(),
                        aside.display()
                    );
                }
            }
        }
        Ok(Self {
            info: galaxy_info(id, seed),
            path,
            epoch: now(),
            next_home: 0,
            probes: BTreeMap::new(),
            dirty: true,
        })
    }

    pub fn probe_count(&self) -> usize {
        self.probes.len()
    }

    /// The universe clock: seconds since the galaxy was created.
    pub fn time(&self) -> f64 {
        now() - self.epoch
    }

    /// A probe connects: a known one finds its system and its orbit again, a new one gets the
    /// next free home system and wakes up on an orbit near its viable world.
    pub fn arrive(&mut self, name: &str) -> Welcome {
        let time = self.time();
        if !self.probes.contains_key(name) {
            let home_index = self.next_home;
            self.next_home += 1;
            let home = home_system(self.info.seed, home_index);
            let record = ProbeRecord {
                player_id: home_index + 1,
                home_index,
                state: arrival_state(&home, time),
                time,
                rotation: [0.0, 0.0, 0.0, 1.0],
                intro_seen: false,
                stations: Vec::new(),
            };
            self.probes.insert(name.to_string(), record);
            self.dirty = true;
        }
        let record = &self.probes[name];
        Welcome {
            player_id: record.player_id,
            galaxy: self.info.clone(),
            home: home_system(self.info.seed, record.home_index),
            universe_time: time,
            probe_state: record.state,
            probe_time: record.time,
            probe_rotation: record.rotation,
            first_arrival: !record.intro_seen,
            probes_in_galaxy: self.probes.len() as u64,
            stations: record.stations.clone(),
        }
    }

    pub fn moved(&mut self, name: &str, state: State, time: f64, rotation: Quat) {
        let finite = state
            .position
            .iter()
            .chain(&state.velocity)
            .chain(std::iter::once(&time))
            .all(|v| v.is_finite())
            && rotation.iter().all(|v| v.is_finite());
        if let (Some(record), true) = (self.probes.get_mut(name), finite) {
            record.state = state;
            record.time = time;
            record.rotation = rotation;
            self.dirty = true;
        }
    }

    /// A station core built by `name`. A second report of the same id is ignored.
    pub fn station_built(&mut self, name: &str, id: u64, orbit: StationOrbit, rotation: Quat) {
        let finite = orbit
            .state
            .position
            .iter()
            .chain(&orbit.state.velocity)
            .chain(std::iter::once(&orbit.epoch))
            .all(|v| v.is_finite())
            && rotation.iter().all(|v| v.is_finite());
        if let (Some(record), true) = (self.probes.get_mut(name), finite)
            && !record.stations.iter().any(|s| s.id == id)
        {
            record.stations.push(Station {
                id,
                orbit,
                rotation,
                blocks: Vec::new(),
            });
            self.dirty = true;
        }
    }

    /// A block placed on one of `name`'s stations: not on the core, not twice, not past the
    /// limit.
    pub fn place_block(&mut self, name: &str, station: u64, cell: Cell) {
        if let Some(station) = self.station_mut(name, station)
            && cell != [0, 0, 0]
            && !station.blocks.contains(&cell)
            && station.blocks.len() + 1 < MAX_STATION_BLOCKS
        {
            station.blocks.push(cell);
            self.dirty = true;
        }
    }

    pub fn remove_block(&mut self, name: &str, station: u64, cell: Cell) {
        if let Some(station) = self.station_mut(name, station) {
            let before = station.blocks.len();
            station.blocks.retain(|c| *c != cell);
            if station.blocks.len() != before {
                self.dirty = true;
            }
        }
    }

    fn station_mut(&mut self, name: &str, id: u64) -> Option<&mut Station> {
        self.probes
            .get_mut(name)?
            .stations
            .iter_mut()
            .find(|s| s.id == id)
    }

    pub fn intro_seen(&mut self, name: &str) {
        if let Some(record) = self.probes.get_mut(name) {
            record.intro_seen = true;
            self.dirty = true;
        }
    }

    pub fn save_if_dirty(&mut self) -> Result<()> {
        if self.dirty { self.save() } else { Ok(()) }
    }

    pub fn save(&mut self) -> Result<()> {
        let saved = Saved {
            format: FORMAT,
            id: self.info.id.clone(),
            seed: self.info.seed,
            epoch: self.epoch,
            next_home: self.next_home,
            probes: self.probes.clone(),
        };
        // Written aside, then moved over the old file: a crash mid-write loses nothing.
        let temporary = self.path.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_string_pretty(&saved)?)?;
        std::fs::rename(&temporary, &self.path)?;
        self.dirty = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mmo-{name}-{}", std::process::id()))
    }

    #[test]
    fn each_probe_gets_its_own_home_and_keeps_it() {
        let dir = temp("galaxy-test");
        let mut galaxy = Galaxy::load_or_create(&dir, "test", 9).unwrap();
        let a = galaxy.arrive("Alpha");
        let b = galaxy.arrive("Beta");
        assert_ne!(a.home.index, b.home.index);
        assert!(a.first_arrival);
        galaxy.intro_seen("Alpha");
        let state = State {
            position: [1.0e11, 2.0, 3.0],
            velocity: [0.0, 0.0, -3.0e4],
        };
        galaxy.moved("Alpha", state, 42.0, [0.0, 0.0, 0.0, 1.0]);
        galaxy.save().unwrap();

        let mut again = Galaxy::load_or_create(&dir, "test", 9).unwrap();
        let a2 = again.arrive("Alpha");
        assert_eq!(a2.home.index, a.home.index);
        assert_eq!(a2.probe_state, state);
        assert_eq!(a2.probe_time, 42.0);
        assert!(!a2.first_arrival);
        assert!(a2.universe_time >= 0.0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_old_save_is_set_aside() {
        let dir = temp("old-save-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("test.json"),
            r#"{"id":"test","seed":1,"next_home":4,"probes":{}}"#,
        )
        .unwrap();
        let galaxy = Galaxy::load_or_create(&dir, "test", 1).unwrap();
        assert_eq!(galaxy.next_home, 0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn stations_and_blocks_are_kept() {
        let dir = temp("station-test");
        let mut galaxy = Galaxy::load_or_create(&dir, "test", 3).unwrap();
        galaxy.arrive("Builder");
        let orbit = StationOrbit {
            parent: Some(1),
            state: State {
                position: [7.0e6, 0.0, 0.0],
                velocity: [0.0, 0.0, -7.5e3],
            },
            epoch: 12.0,
        };
        galaxy.station_built("Builder", 7, orbit, [0.0, 0.0, 0.0, 1.0]);
        galaxy.station_built("Builder", 7, orbit, [0.0, 0.0, 0.0, 1.0]);
        galaxy.place_block("Builder", 7, [1, 0, 0]);
        galaxy.place_block("Builder", 7, [1, 0, 0]);
        galaxy.place_block("Builder", 7, [0, 0, 0]);
        galaxy.place_block("Builder", 7, [0, 1, 0]);
        galaxy.remove_block("Builder", 7, [0, 1, 0]);
        galaxy.save().unwrap();

        let mut again = Galaxy::load_or_create(&dir, "test", 3).unwrap();
        let welcome = again.arrive("Builder");
        assert_eq!(welcome.stations.len(), 1);
        assert_eq!(welcome.stations[0].orbit, orbit);
        assert_eq!(welcome.stations[0].blocks, vec![[1, 0, 0]]);
        std::fs::remove_dir_all(dir).ok();
    }
}
