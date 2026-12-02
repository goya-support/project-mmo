//! A galaxy server: one running instance is one galaxy.
//!
//! It accepts players over WebSocket (one JSON message per text frame; the native game and the
//! browser speak it alike) and remembers, in `data/<galaxy id>.json`, where each one stands aboard
//! Everlasting Encounter and which quests they have done.
//!
//!     mmo-server [--host 0.0.0.0] [--port 7777] [--galaxy-id milky-0] [--seed 1234] [--data data]
//!
//! Deployed, it listens on the loopback only (`--host 127.0.0.1`), behind Apache, which carries
//! `wss://<host>/project-mmo/ws` to it (docs/deploy.md).

mod galaxy;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use mmo_protocol::{
    ClientMessage, DEFAULT_PORT, PROTOCOL_VERSION, ServerMessage, decode, encode, is_valid_name,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message;

use galaxy::Galaxy;

struct Options {
    host: String,
    port: u16,
    galaxy_id: String,
    seed: u64,
    data: PathBuf,
}

fn options() -> Result<Options> {
    let mut options = Options {
        host: "0.0.0.0".into(),
        port: DEFAULT_PORT,
        galaxy_id: "galaxy-0".into(),
        seed: 0x5EED_0001,
        data: PathBuf::from("data"),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--host" => options.host = value()?,
            "--port" => options.port = value()?.parse()?,
            "--galaxy-id" => options.galaxy_id = value()?,
            "--seed" => options.seed = value()?.parse()?,
            "--data" => options.data = value()?.into(),
            other => anyhow::bail!("unknown option {other}"),
        }
    }
    Ok(options)
}

#[tokio::main]
async fn main() -> Result<()> {
    let options = options()?;
    let galaxy = Galaxy::load_or_create(&options.data, &options.galaxy_id, options.seed)?;
    println!(
        "galaxy {} ({}), {} player(s) known",
        galaxy.info.name,
        galaxy.info.id,
        galaxy.player_count()
    );
    let galaxy = Arc::new(Mutex::new(galaxy));

    // Saved every few seconds when something changed, and once more on Ctrl+C.
    let saver = galaxy.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        loop {
            tick.tick().await;
            if let Err(error) = saver.lock().await.save_if_dirty() {
                eprintln!("saving the galaxy failed: {error:#}");
            }
        }
    });

    let listener = TcpListener::bind((options.host.as_str(), options.port))
        .await
        .with_context(|| format!("listening on {}:{}", options.host, options.port))?;
    println!("listening on {}:{} (WebSocket)", options.host, options.port);

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, address) = accepted?;
                let galaxy = galaxy.clone();
                tokio::spawn(async move {
                    if let Err(error) = serve(stream, address, galaxy).await {
                        println!("{address}: {error:#}");
                    }
                });
            }
            _ = tokio::signal::ctrl_c() => {
                galaxy.lock().await.save()?;
                println!("saved, stopping");
                return Ok(());
            }
        }
    }
}

/// One player's connection: a WebSocket, whatever path it was asked on (Apache forwards `/ws`).
async fn serve(stream: TcpStream, address: SocketAddr, galaxy: Arc<Mutex<Galaxy>>) -> Result<()> {
    stream.set_nodelay(true)?;
    let socket = tokio::time::timeout(
        Duration::from_secs(10),
        tokio_tungstenite::accept_async(stream),
    )
    .await
    .context("no WebSocket handshake in time")?
    .context("not a WebSocket")?;
    let (mut write, mut read) = socket.split();

    // The first text frame says who is there.
    let hello = loop {
        let frame = tokio::time::timeout(Duration::from_secs(10), read.next())
            .await
            .context("no hello in time")?
            .context("closed before hello")??;
        if let Message::Text(text) = frame {
            break text;
        }
    };
    let name = match decode::<ClientMessage>(&hello)? {
        ClientMessage::Hello { protocol, name } => {
            let refusal = if protocol != PROTOCOL_VERSION {
                Some(format!(
                    "this galaxy speaks protocol {PROTOCOL_VERSION}, the game speaks {protocol}: update the game"
                ))
            } else if !is_valid_name(&name) {
                Some("names are 3 to 24 letters, digits, - or _".to_string())
            } else {
                None
            };
            if let Some(reason) = refusal {
                write
                    .send(Message::text(encode(&ServerMessage::Rejected { reason })))
                    .await?;
                return Ok(());
            }
            name
        }
        other => anyhow::bail!("expected hello, got {other:?}"),
    };

    let welcome = galaxy.lock().await.arrive(&name);
    println!(
        "{address}: {name} comes aboard {}{}",
        mmo_protocol::sol::STATION_NAME,
        if welcome.place.is_none() {
            ", first arrival"
        } else {
            ""
        }
    );
    write
        .send(Message::text(encode(&ServerMessage::Welcome(Box::new(
            welcome,
        )))))
        .await?;

    while let Some(frame) = read.next().await {
        let text = match frame {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) | Err(_) => break,
            Ok(_) => continue,
        };
        match decode::<ClientMessage>(&text) {
            Ok(ClientMessage::Moved { place }) => galaxy.lock().await.moved(&name, place),
            Ok(ClientMessage::QuestDone { quest }) => {
                println!("{address}: {name} completed quest {quest}");
                galaxy.lock().await.quest_done(&name, &quest);
            }
            Ok(ClientMessage::Hello { .. }) => {}
            Err(error) => println!("{address}: unreadable message: {error}"),
        }
    }
    println!("{address}: {name} disconnected");
    Ok(())
}
