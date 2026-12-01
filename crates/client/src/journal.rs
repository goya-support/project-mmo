//! The journal: the player's quests. The first one, on arrival, is to reach their ship on the
//! spaceport; it is done when they stand at the foot of its ramp. Done quests are told to the
//! server, which remembers them.

use bevy::prelude::*;
use mmo_protocol::ClientMessage;

use crate::net::Connection;
use crate::player::Player;
use crate::station::{BOARDING, BOARDING_REACH};
use crate::{Screen, Session};

/// The first quest's id, as the server keeps it.
pub const REACH_SHIP: &str = "reach-ship";

pub struct JournalPlugin;

impl Plugin for JournalPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Playing), open_journal)
            .add_systems(Update, check_quests.run_if(in_state(Screen::Playing)));
    }
}

pub struct Quest {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// Where to go, in the station's frame.
    pub target: Option<Vec3>,
    pub done: bool,
}

#[derive(Resource)]
pub struct Journal {
    pub quests: Vec<Quest>,
    /// When (game clock) a quest was last added, and when one was last done.
    pub added_at: Option<f64>,
    pub done_at: Option<(f64, &'static str)>,
    pub open: bool,
}

impl Journal {
    /// The quest being followed: the first one not done.
    pub fn active(&self) -> Option<&Quest> {
        self.quests.iter().find(|q| !q.done)
    }
}

fn open_journal(mut commands: Commands, session: Res<Session>, time: Res<Time>) {
    let done = session.welcome.quests_done.iter().any(|q| q == REACH_SHIP);
    commands.insert_resource(Journal {
        quests: vec![Quest {
            id: REACH_SHIP,
            title: "Rejoindre votre vaisseau",
            description: "Votre vaisseau vous attend sur le spatioport de l'Éternelle Rencontre. Suivez les \
                          chevrons lumineux au sol, ou le repère à l'écran.",
            target: Some(BOARDING),
            done,
        }],
        added_at: (!done).then(|| time.elapsed_secs_f64()),
        done_at: None,
        open: false,
    });
}

/// A quest is done when its place is reached.
fn check_quests(
    time: Res<Time>,
    journal: Option<ResMut<Journal>>,
    connection: Option<Res<Connection>>,
    players: Query<&Transform, With<Player>>,
) {
    let (Some(mut journal), Ok(player)) = (journal, players.single()) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let mut finished = None;
    for quest in journal.quests.iter_mut().filter(|q| !q.done) {
        if let Some(target) = quest.target
            && player.translation.with_y(0.0).distance(target) < BOARDING_REACH
        {
            quest.done = true;
            finished = Some(quest.title);
            if let Some(connection) = &connection {
                connection.send(ClientMessage::QuestDone {
                    quest: quest.id.to_string(),
                });
            }
        }
    }
    if let Some(title) = finished {
        journal.done_at = Some((now, title));
    }
}
