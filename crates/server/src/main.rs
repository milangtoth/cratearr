//! Cratearr server entrypoint.

mod admin;
mod auth;
mod catalog;
mod config;
mod db;
mod discover;
mod downloads;
mod error;
mod fallback;
mod images;
mod jobs;
mod media;
mod music;
mod notify;
mod requests;
mod resolve;
mod routes;
mod schedule;
mod send;
mod settings;
mod setup;
mod sliders;
mod sync;
#[cfg(test)]
mod tests;
mod users;
mod web;
mod webhook;

use std::{
    io::{IsTerminal, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::{Router, middleware, routing::get};
use sqlx::SqlitePool;
use tokio::signal::unix::{SignalKind, signal};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{EnvFilter, fmt};

use auth::{limit::Limiter, oidc::PendingLogins};
use catalog::{Catalog, Providers};
use config::Config;
use settings::Settings;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub settings: Arc<Settings>,
    pub http: reqwest::Client,
    pub catalog: Catalog,
    pub wake: Arc<jobs::Wake>,
    pub downloads: Arc<downloads::Downloads>,
    pub schedule: Arc<schedule::Schedule>,
    pub fallback: Arc<fallback::Runtime>,
    pub data_dir: PathBuf,
    pub image_dir: PathBuf,
    pub limiter: Arc<Limiter>,
    pub oidc: Arc<PendingLogins>,
    pub trust_proxy: bool,
}

impl AppState {
    async fn new(cfg: &Config, providers: Providers) -> anyhow::Result<Self> {
        let db = db::connect(&cfg.data_dir).await?;
        let settings = Arc::new(Settings::load(db.clone(), cfg.env.clone()).await?);
        let http = cratearr_core::http::client()?;
        Ok(Self {
            catalog: Catalog::new(db.clone(), http.clone(), Arc::clone(&settings), providers),
            wake: Arc::default(),
            downloads: Arc::default(),
            schedule: Arc::default(),
            fallback: Arc::new(fallback::Runtime::new(
                cfg.fallback.clone(),
                cfg.data_dir.clone(),
            )),
            data_dir: cfg.data_dir.clone(),
            image_dir: cfg.data_dir.join("cache/images"),
            settings,
            db,
            http,
            limiter: Arc::default(),
            oidc: Arc::default(),
            trust_proxy: cfg.trust_proxy,
        })
    }

    pub async fn has_owner(&self) -> sqlx::Result<bool> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM user)")
            .fetch_one(&self.db)
            .await
    }
}

fn app(state: AppState) -> Router {
    Router::new()
        .merge(routes::probes())
        .nest(
            "/api/v1",
            routes::router().layer(middleware::from_fn_with_state(
                state.clone(),
                auth::authenticate,
            )),
        )
        .route(
            "/imageproxy",
            get(images::proxy).layer(middleware::from_fn_with_state(
                state.clone(),
                auth::authenticate,
            )),
        )
        .fallback(web::handler)
        // Without the query: the webhook's token is in it.
        .layer(TraceLayer::new_for_http().make_span_with(|request: &axum::http::Request<_>| {
            tracing::debug_span!("request", method = %request.method(), path = %request.uri().path())
        }))
        .with_state(state)
}

fn main() -> anyhow::Result<()> {
    let cfg = Config::from_env()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => serve(cfg),
        // Lets the image have a health check without shipping curl
        ["healthcheck"] => healthcheck(cfg.listen.port()),
        ["backup", dest] => backup(&cfg, Path::new(dest)),
        ["reset-owner-password"] => reset_owner_password(&cfg),
        _ => anyhow::bail!("usage: cratearr [healthcheck | backup <file> | reset-owner-password]"),
    }
}

#[tokio::main]
async fn backup(cfg: &Config, dest: &Path) -> anyhow::Result<()> {
    db::backup(&cfg.data_dir, dest).await?;
    println!("backed up to {}", dest.display());
    Ok(())
}

/// For an owner who is locked out: nobody else can change their password.
#[tokio::main]
async fn reset_owner_password(cfg: &Config) -> anyhow::Result<()> {
    let db = db::connect(&cfg.data_dir).await?;
    let password = auth::random_token()[..24].to_owned();
    let hash = auth::local::hash_password(password.clone())
        .await
        .map_err(|error| anyhow::anyhow!(error.message))?;
    let changed = users::set_password_hash(&db, users::OWNER_ID, &hash).await?;
    anyhow::ensure!(
        changed == 1,
        "there is no owner yet; open Cratearr to set it up"
    );
    sqlx::query("DELETE FROM session WHERE user_id = ?")
        .bind(users::OWNER_ID)
        .execute(&db)
        .await?;
    db.close().await;
    println!("new owner password: {password}");
    Ok(())
}

#[tokio::main]
async fn serve(cfg: Config) -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_env("CRATEARR_LOG_LEVEL")
        .unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    if cfg.log_json {
        fmt().json().with_env_filter(filter).init();
    } else {
        fmt()
            .with_ansi(std::io::stdout().is_terminal())
            .with_env_filter(filter)
            .init();
    }

    let shutdown = shutdown_signal()?;
    let state = AppState::new(&cfg, Providers::default()).await?;
    let db = state.db.clone();
    fallback::startup(&state).await;
    let background = [
        tokio::spawn(schedule::run(state.clone())),
        tokio::spawn(fallback::work(state.clone())),
        tokio::spawn(jobs::work(state.clone(), jobs::Kind::Send)),
        tokio::spawn(jobs::work(state.clone(), jobs::Kind::Push)),
    ];
    let listener = tokio::net::TcpListener::bind(cfg.listen).await?;
    tracing::info!(version = routes::VERSION, addr = %cfg.listen, data_dir = %cfg.data_dir.display(), "Cratearr listening");

    let app = app(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await?;

    for task in background {
        task.abort();
    }
    // Closing the last connection checkpoints the WAL into the main file.
    db.close().await;
    tracing::info!("shut down cleanly");
    Ok(())
}

/// Resolves on SIGTERM (docker stop) or SIGINT (Ctrl-C).
fn shutdown_signal() -> std::io::Result<impl Future<Output = ()>> {
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        tracing::info!("shutting down");
    })
}

fn healthcheck(port: u16) -> anyhow::Result<()> {
    let timeout = Duration::from_secs(3);
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.write_all(b"GET /healthz HTTP/1.0\r\n\r\n")?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let status = response.lines().next().unwrap_or_default();
    anyhow::ensure!(status.contains(" 200 "), "unhealthy: {status}");
    Ok(())
}
