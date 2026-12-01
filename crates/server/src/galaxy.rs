//! The galaxy's state: its clock, and the players who have come aboard: where each stands on
//! Everlasting Encounter and which quests they have done.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use mmo_protocol::procgen::galaxy_info;
use mmo_protocol::sol::sol;
use mmo_protocol::{GalaxyInfo, Place, Welcome};
use serde::{Deserialize, Serialize};

/// The save file's format. A file of another format is set aside, not read: the galaxy starts
/// over (v0.4.0 left the probe behind for people aboard Everlasting Encounter).
const FORMAT: u32 = 4;

/// The longest quest id kept, and the most quests one player can have done.
const MAX_QUEST_ID: usize = 64;
const MAX_QUESTS: usize = 256;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PlayerRecord {
    pub player_id: u64,
    /// Where they last stood; none until they first move.
    pub place: Option<Place>,
    #[serde(default)]
    pub quests_done: Vec<String>,
}

/// What is written to disk. The solar system is not: it is the same for everyone.
#[derive(Serialize, Deserialize, Debug)]
struct Saved {
    #[serde(default)]
    format: u32,
    id: String,
    seed: u64,
    /// When the universe clock read zero, in seconds since 1970.
    epoch: f64,
    players: BTreeMap<String, PlayerRecord>,
}

pub struct Galaxy {
    pub info: GalaxyInfo,
    path: PathBuf,
    epoch: f64,
    players: BTreeMap<String, PlayerRecord>,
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
                        players: saved.players,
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
            players: BTreeMap::new(),
            dirty: true,
        })
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    /// The universe clock: seconds since the galaxy was created.
    pub fn time(&self) -> f64 {
        now() - self.epoch
    }

    /// A player connects: a known one finds where they stood, a new one is registered and will
    /// start at the station's arrival point.
    pub fn arrive(&mut self, name: &str) -> Welcome {
        if !self.players.contains_key(name) {
            let record = PlayerRecord {
                player_id: self.players.len() as u64 + 1,
                place: None,
                quests_done: Vec::new(),
            };
            self.players.insert(name.to_string(), record);
            self.dirty = true;
        }
        let record = &self.players[name];
        Welcome {
            player_id: record.player_id,
            galaxy: self.info.clone(),
            system: sol(),
            universe_time: self.time(),
            place: record.place,
            quests_done: record.quests_done.clone(),
            players: self.players.len() as u64,
        }
    }

    /// Where a player stands now. Nonsense (not a number, or far off the station) is ignored.
    pub fn moved(&mut self, name: &str, place: Place) {
        let sane = place
            .position
            .iter()
            .chain(std::iter::once(&place.heading))
            .all(|v| v.is_finite() && v.abs() < 10_000.0);
        if let (Some(record), true) = (self.players.get_mut(name), sane) {
            record.place = Some(place);
            self.dirty = true;
        }
    }

    pub fn quest_done(&mut self, name: &str, quest: &str) {
        if let Some(record) = self.players.get_mut(name)
            && !quest.is_empty()
            && quest.len() <= MAX_QUEST_ID
            && record.quests_done.len() < MAX_QUESTS
            && !record.quests_done.iter().any(|q| q == quest)
        {
            record.quests_done.push(quest.to_string());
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
            players: self.players.clone(),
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
    fn a_player_keeps_where_they_stood_and_their_quests() {
        let dir = temp("galaxy-test");
        let mut galaxy = Galaxy::load_or_create(&dir, "test", 9).unwrap();
        let a = galaxy.arrive("Alpha");
        let b = galaxy.arrive("Beta");
        assert_ne!(a.player_id, b.player_id);
        assert!(a.place.is_none());
        assert_eq!(a.system.planets[2].name, "Earth");
        let place = Place {
            position: [3.0, 0.0, -40.0],
            heading: 1.5,
        };
        galaxy.moved("Alpha", place);
        galaxy.moved(
            "Alpha",
            Place {
                position: [f32::NAN, 0.0, 0.0],
                heading: 0.0,
            },
        );
        galaxy.quest_done("Alpha", "reach-ship");
        galaxy.quest_done("Alpha", "reach-ship");
        galaxy.save().unwrap();

        let mut again = Galaxy::load_or_create(&dir, "test", 9).unwrap();
        let a2 = again.arrive("Alpha");
        assert_eq!(a2.player_id, a.player_id);
        assert_eq!(a2.place, Some(place));
        assert_eq!(a2.quests_done, vec!["reach-ship".to_string()]);
        assert!(a2.universe_time >= 0.0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn an_old_save_is_set_aside() {
        let dir = temp("old-save-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("test.json"),
            r#"{"format":3,"id":"test","seed":1,"epoch":0,"next_home":4,"probes":{}}"#,
        )
        .unwrap();
        let galaxy = Galaxy::load_or_create(&dir, "test", 1).unwrap();
        assert_eq!(galaxy.player_count(), 0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).ok();
    }
}
