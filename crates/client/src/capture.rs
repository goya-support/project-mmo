//! `--capture <file.png>`: connects, waits a moment in the game, saves a screenshot and quits.
//! For checking what the game looks like without anyone at the keyboard. `--scenario` sets the
//! scene:
//!
//! - `arrival`: the picture at 1.6 s, with the objective's message and the journal's notice.
//! - `port`: the player at the spaceport's entrance, looking at their ship.
//! - `sky`: the view tilted up, at the night sky over the deck.
//! - `journal`: the journal open.
//! - `board`: the player walks (runs) the guided way from the arrival point to the ship; how long
//!   it took and whether the quest was done are printed. The picture is taken at the ship.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};

use crate::journal::Journal;
use crate::player::{Autopilot, CameraRig, Player};
use crate::station::{ARRIVAL, BOARDING, Deck};
use crate::{Screen, Session};

#[derive(Resource)]
pub struct Capture(pub Option<String>);

#[derive(Resource)]
pub struct CaptureScenario {
    pub name: Option<String>,
    pub step: u32,
}

pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (scenario, capture).run_if(in_state(Screen::Playing)),
        );
    }
}

/// Seconds into the session when the picture is taken.
fn after(scenario: &CaptureScenario) -> f64 {
    match scenario.name.as_deref() {
        Some("board") => 30.0,
        Some("arrival") => 1.6,
        _ => 9.0,
    }
}

fn capture(
    mut commands: Commands,
    mut wanted: ResMut<Capture>,
    scenario: Res<CaptureScenario>,
    time: Res<Time>,
    session: Res<Session>,
) {
    let elapsed = time.elapsed_secs_f64() - session.started;
    let done = scenario.name.as_deref() == Some("board") && scenario.step >= 3;
    if elapsed < after(&scenario) && !done {
        return;
    }
    let Some(path) = wanted.0.take() else {
        return;
    };
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            },
        );
}

#[allow(clippy::too_many_arguments)]
fn scenario(
    time: Res<Time>,
    session: Res<Session>,
    mut wanted: ResMut<CaptureScenario>,
    deck: Res<Deck>,
    rig: Option<ResMut<CameraRig>>,
    autopilot: Option<ResMut<Autopilot>>,
    journal: Option<ResMut<Journal>>,
    mut players: Query<(&mut Player, &mut Transform)>,
    mut route: Local<Vec<Vec3>>,
    mut started: Local<f64>,
) {
    let elapsed = time.elapsed_secs_f64() - session.started;
    let (Some(mut rig), Some(mut autopilot), Some(mut journal), Ok((mut player, mut transform))) =
        (rig, autopilot, journal, players.single_mut())
    else {
        return;
    };
    match (wanted.name.as_deref(), wanted.step) {
        (Some("port"), 0) if elapsed > 1.0 => {
            transform.translation = Vec3::new(4.0, 0.0, -114.0);
            player.heading = 0.0;
            rig.yaw = 0.25;
            rig.pitch = -0.12;
            rig.distance = 5.0;
            wanted.step = 1;
        }
        (Some("sky"), 0) if elapsed > 1.0 => {
            transform.translation = Vec3::new(6.0, 0.0, -50.0);
            rig.pitch = 0.85;
            rig.distance = 3.0;
            wanted.step = 1;
        }
        (Some(name), 0) if name.starts_with("at:") && elapsed > 1.0 => {
            // `at:x,z,yaw,pitch,distance`: the player placed there, the view set so.
            let v: Vec<f32> = name[3..]
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect();
            if v.len() == 5 {
                transform.translation = Vec3::new(v[0], 0.0, v[1]);
                player.heading = v[2];
                rig.yaw = v[2];
                rig.pitch = v[3];
                rig.distance = v[4];
            }
            wanted.step = 1;
        }
        (Some("journal"), 0) if elapsed > 1.0 => {
            journal.open = true;
            wanted.step = 1;
        }
        (Some("board"), 0) if elapsed > 1.0 => {
            *route = deck.path(ARRIVAL, BOARDING);
            route.push(BOARDING);
            *started = elapsed;
            wanted.step = 1;
        }
        (Some("board"), 1) => {
            // Along the guided way, one cell's centre after another.
            while let Some(next) = route.first().copied() {
                if transform.translation.with_y(0.0).distance(next) < 0.6 {
                    route.remove(0);
                } else {
                    break;
                }
            }
            autopilot.0 = route.first().copied();
            let heading = player.heading;
            rig.yaw += (heading - rig.yaw) * 0.1;
            if journal.quests.iter().all(|q| q.done) {
                println!(
                    "board: quest done after {:.1} s of running, at {:.1} m from the ramp's foot",
                    elapsed - *started,
                    transform.translation.distance(BOARDING)
                );
                autopilot.0 = None;
                wanted.step = 2;
            } else if elapsed - *started > 25.0 {
                println!("board: the ship was not reached in 25 s");
                autopilot.0 = None;
                wanted.step = 3;
            }
        }
        (Some("board"), 2) => {
            // A moment for the message, then the picture.
            if journal
                .done_at
                .is_some_and(|(at, _)| time.elapsed_secs_f64() - at > 1.0)
            {
                wanted.step = 3;
            }
        }
        _ => {}
    }
}
