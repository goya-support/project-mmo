// A release build opens no console window beside the game on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod atmosphere;
#[cfg(not(target_arch = "wasm32"))]
mod capture;
mod hud;
mod journal;
mod menu;
mod net;
mod player;
mod sky;
mod space;
mod station;
mod system;
mod terrain;
mod touch;

use bevy::prelude::*;
use mmo_protocol::Welcome;

/// Where the game looks for its galaxy unless `--server host:port` says otherwise.
const DEFAULT_SERVER: &str = "127.0.0.1:7777";

#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    Menu,
    Playing,
}

/// The server address the game connects to (`--server host:port`). `--connect` presses EMBARQUER
/// at once, for testing.
#[derive(Resource)]
pub struct ServerAddress(pub String);

/// What the server said when the player came in, and when (by the game's clock).
#[derive(Resource)]
pub struct Session {
    pub name: String,
    pub welcome: Welcome,
    pub started: f64,
}

/// Everything that belongs to a session, removed when it ends.
#[derive(Component)]
pub struct InGame;

/// Where a page finds its server: beside itself, `wss://<host>/<its directory>/ws`, which the web
/// server carries to the game server; on a development machine (`localhost`, `127.0.0.1`), the
/// local server's plain `ws://`. `?server=` in the page's address overrides both.
#[cfg(target_arch = "wasm32")]
fn page_server() -> String {
    let Some(location) = web_sys::window().map(|w| w.location()) else {
        return DEFAULT_SERVER.to_string();
    };
    if let Ok(search) = location.search()
        && let Ok(params) = web_sys::UrlSearchParams::new_with_str(&search)
        && let Some(server) = params.get("server")
    {
        return server;
    }
    let host = location.host().unwrap_or_default();
    let hostname = location.hostname().unwrap_or_default();
    if hostname == "localhost" || hostname == "127.0.0.1" || hostname.is_empty() {
        return DEFAULT_SERVER.to_string();
    }
    let path = location.pathname().unwrap_or_default();
    let directory = path.rsplit_once('/').map_or("", |(before, _)| before);
    let secure = location.protocol().is_ok_and(|p| p == "https:");
    format!(
        "{}://{host}{directory}/ws",
        if secure { "wss" } else { "ws" }
    )
}

/// A switch in the page's address, `?<name>=1` or `?<name>=0`, to try a setting on a device
/// (outside the browser, never set).
#[cfg(target_arch = "wasm32")]
pub fn page_flag(name: &str) -> Option<bool> {
    let search = web_sys::window()?.location().search().ok()?;
    let value = web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)?;
    Some(!matches!(value.as_str(), "0" | "false" | "non" | "off"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn page_flag(_name: &str) -> Option<bool> {
    None
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    let mut server = DEFAULT_SERVER.to_string();
    #[cfg(target_arch = "wasm32")]
    let mut server = page_server();
    let mut auto_connect = false;
    let mut capture = None;
    let mut scenario = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--server"
            && let Some(value) = args.next()
        {
            server = value;
        }
        if arg == "--capture"
            && let Some(value) = args.next()
        {
            capture = Some(value);
        }
        if arg == "--scenario"
            && let Some(value) = args.next()
        {
            scenario = Some(value);
        }
        if arg == "--connect" {
            auto_connect = true;
        }
    }

    let mut window = Window {
        title: format!("Project MMO v{}", env!("CARGO_PKG_VERSION")),
        // In the browser: the canvas fills the page.
        fit_canvas_to_parent: true,
        ..default()
    };
    // A capture runs out of sight: off every screen and without taking the focus, so it never
    // pops up over what the player is doing. Not minimized: a minimized window draws nothing.
    if capture.is_some() {
        window.focused = false;
        window.position = bevy::window::WindowPosition::At(IVec2::new(-20_000, -20_000));
    }

    let auto_connect = auto_connect || capture.is_some();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(window),
                ..default()
            })
            // Every asset is inside the binary: nothing to ask the web server for, not even a
            // `.meta` beside it.
            .set(AssetPlugin {
                meta_check: bevy::asset::AssetMetaCheck::Never,
                ..default()
            }),
    );
    #[cfg(not(target_arch = "wasm32"))]
    app.insert_resource(capture::Capture(capture))
        .insert_resource(capture::CaptureScenario {
            name: scenario,
            step: 0,
        })
        .add_plugins(capture::CapturePlugin);
    #[cfg(target_arch = "wasm32")]
    let _ = (capture, scenario);
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(ServerAddress(server))
        .insert_resource(menu::AutoConnect(auto_connect))
        .add_systems(Startup, use_full_font)
        .init_state::<Screen>()
        .add_plugins((
            sky::SkyPlugin,
            menu::MenuPlugin,
            system::SystemPlugin,
            station::StationPlugin,
            player::PlayerPlugin,
            journal::JournalPlugin,
            hud::HudPlugin,
            space::SpacePlugin,
            terrain::TerrainPlugin,
            atmosphere::AtmospherePlugin,
            touch::TouchPlugin,
        ))
        .add_systems(OnExit(Screen::Playing), end_session)
        .run();
}

fn end_session(mut commands: Commands, entities: Query<Entity, With<InGame>>) {
    for entity in &entities {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<Session>();
}

/// The font every text uses: DejaVu Sans, which has the accents and signs French needs (the
/// built-in one has ASCII only). Its licence is beside it in `assets/`.
fn use_full_font(mut fonts: ResMut<Assets<Font>>) {
    let font = Font::from_bytes(include_bytes!("../assets/DejaVuSans.ttf").to_vec());
    fonts.insert(AssetId::default(), font).ok();
}
