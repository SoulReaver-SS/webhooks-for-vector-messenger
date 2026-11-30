//! webhooks-for-vector-messenger: incoming webhooks for Vector Messenger.
//!
//! Lets anything that can make an HTTP request (n8n, curl, a cron script) post
//! into a Vector community channel or DM without speaking Concord itself. The
//! Vector SDK holds the bot identity, joins communities, keeps up with key
//! changes, and reconnects on its own; this program only exposes it over HTTP.
//!
//! Endpoints (all but /health need `Authorization: Bearer $WEBHOOK_TOKEN`):
//!   GET  /health    -> {"ok":true,"npub":"npub1..."}
//!   GET  /channels  -> communities the bot is in, with channel ids and names
//!   POST /send      {"channel":"<channel id or npub>","text":"..."} -> {"id":"<event id>"}
//!   POST /join      {"link":"<public invite link>"} -> {"community_id":"...","name":"..."}
//!
//! Configuration (environment):
//!   VECTOR_NSEC       bot private key (required; use a dedicated identity)
//!   WEBHOOK_TOKEN      shared secret for the HTTP API (required)
//!   VECTOR_WHITELIST  comma-separated npubs whose direct invites are auto-accepted
//!                     (empty: invites stay parked, join with /join instead)
//!   VECTOR_DATA_DIR   where the SDK keeps its database (default ./vector-data;
//!                     the Docker image sets /data)
//!   WEBHOOK_LISTEN    listen address (default 127.0.0.1:8787; the Docker image sets
//!                     0.0.0.0:8787 so other containers can reach it. Never expose it
//!                     to the internet)

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use vector_sdk::{BotEvent, VectorBot};

#[derive(Clone)]
struct App {
    bot: VectorBot,
    token: Arc<String>,
}

#[derive(Deserialize)]
struct SendReq {
    channel: String,
    text: String,
}

#[derive(Deserialize)]
struct JoinReq {
    link: String,
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "ok": false, "error": msg.into() }))).into_response()
}

/// Constant-time comparison so the token can't be guessed byte by byte from timing.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn authorized(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| same(t.trim().as_bytes(), app.token.as_bytes()))
        .unwrap_or(false)
}

async fn health(State(app): State<App>) -> Json<Value> {
    Json(json!({ "ok": true, "npub": app.bot.npub() }))
}

async fn channels(State(app): State<App>, headers: HeaderMap) -> Response {
    if !authorized(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "bad or missing bearer token");
    }
    let mut out = Vec::new();
    for c in app.bot.communities().await {
        let chans: Vec<Value> = c
            .channels()
            .await
            .iter()
            .map(|ch| json!({ "id": ch.id(), "name": ch.name() }))
            .collect();
        out.push(json!({ "community_id": c.id(), "name": c.name().await, "channels": chans }));
    }
    Json(json!({ "ok": true, "communities": out })).into_response()
}

async fn send(State(app): State<App>, headers: HeaderMap, Json(req): Json<SendReq>) -> Response {
    if !authorized(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "bad or missing bearer token");
    }
    let channel = req.channel.trim();
    if channel.is_empty() || req.text.trim().is_empty() {
        return err(StatusCode::BAD_REQUEST, "channel and text are required");
    }
    match app.bot.channel(channel).send(&req.text).await {
        Ok(id) => Json(json!({ "ok": true, "id": id })).into_response(),
        Err(e) => {
            eprintln!("send to {channel} failed: {e}");
            err(StatusCode::BAD_GATEWAY, e.to_string())
        }
    }
}

async fn join(State(app): State<App>, headers: HeaderMap, Json(req): Json<JoinReq>) -> Response {
    if !authorized(&app, &headers) {
        return err(StatusCode::UNAUTHORIZED, "bad or missing bearer token");
    }
    match app.bot.join(req.link.trim()).await {
        Ok(c) => {
            let _ = app.bot.sync_communities().await;
            Json(json!({ "ok": true, "community_id": c.id(), "name": c.name().await })).into_response()
        }
        Err(e) => err(StatusCode::BAD_GATEWAY, e.to_string()),
    }
}

/// Resolve on SIGINT or SIGTERM (docker stop sends SIGTERM).
async fn shutdown_signal() {
    let int = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler");
        tokio::select! {
            _ = int => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = int.await;
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let nsec = env("VECTOR_NSEC").ok_or("VECTOR_NSEC is required (the bot's own nsec)")?;
    let token = env("WEBHOOK_TOKEN").ok_or("WEBHOOK_TOKEN is required")?;
    let listen = env("WEBHOOK_LISTEN").unwrap_or_else(|| "127.0.0.1:8787".into());
    let data_dir = env("VECTOR_DATA_DIR").unwrap_or_else(|| "./vector-data".into());
    let whitelist: Vec<String> = env("VECTOR_WHITELIST")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut builder = VectorBot::builder().nsec(nsec).data_dir(&data_dir);
    if !whitelist.is_empty() {
        builder = builder.whitelist(whitelist.clone());
    }
    let bot = builder.build().await?;

    println!("webhooks-for-vector-messenger online as {}", bot.npub());
    println!("auto-accepting invites from {} npub(s)", whitelist.len());
    for c in bot.communities().await {
        println!("  member of {} ({})", c.name().await, c.id());
    }

    let app = App { bot: bot.clone(), token: Arc::new(token) };
    let router = Router::new()
        .route("/health", get(health))
        .route("/channels", get(channels))
        .route("/send", post(send))
        .route("/join", post(join))
        .with_state(app);
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    println!("listening on {listen}");
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, router).await {
            eprintln!("http server stopped: {e}");
            std::process::exit(1);
        }
    });

    // Keep the bot connected: the SDK reconnects and catches up on its own while this runs.
    // Inbound messages are ignored; this bot only posts.
    let listened = tokio::select! {
        r = bot.on_event(|_bot, event| async move {
            match event {
                BotEvent::Invite { community_id } => println!("invite to {community_id} (auto-joined if the inviter is whitelisted)"),
                BotEvent::Removed { community_id } => println!("removed from {community_id}"),
                BotEvent::Dissolved { community_id } => println!("community {community_id} dissolved"),
                _ => {}
            }
        }) => r,
        _ = shutdown_signal() => {
            println!("shutting down");
            Ok(())
        }
    };
    bot.logout().await;
    listened?;
    Ok(())
}
