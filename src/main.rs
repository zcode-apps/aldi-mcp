mod client;
mod server;
mod types;

use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{Json, Router, routing::get};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::client::AldiClient;
use crate::server::AldiMcp;

const DEFAULT_ADDR: &str = "127.0.0.1:8765";
const DEFAULT_BASE: &str = "https://asl.api.aldi-sued.de/commerce";
const DEFAULT_SERVICE_POINT: &str = "B384";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "aldi_mcp=info,tower_http=warn,rmcp=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let addr = std::env::var("ALDI_MCP_ADDR").unwrap_or_else(|_| DEFAULT_ADDR.to_owned());
    let base = std::env::var("ALDI_API_BASE").unwrap_or_else(|_| DEFAULT_BASE.to_owned());
    let service_point =
        std::env::var("ALDI_SERVICE_POINT").unwrap_or_else(|_| DEFAULT_SERVICE_POINT.to_owned());

    let client = AldiClient::new(base.clone(), service_point.clone())
        .context("creating ALDI API client")?;
    let mcp = AldiMcp::new(client);

    let cancellation = CancellationToken::new();
    let mut http_config = StreamableHttpServerConfig::default()
        .with_sse_keep_alive(None)
        .with_cancellation_token(cancellation.child_token());

    match std::env::var("ALDI_ALLOWED_HOSTS").ok().as_deref().map(str::trim) {
        Some("") | Some("*") => {
            tracing::warn!("Host header check disabled (ALDI_ALLOWED_HOSTS='*')");
            http_config = http_config.disable_allowed_hosts();
        }
        Some(list) => {
            let hosts: Vec<String> = list.split(',').map(|h| h.trim().to_owned()).collect();
            tracing::info!(?hosts, "restricting Host header to allowlist");
            http_config = http_config.with_allowed_hosts(hosts);
        }
        None if bind_is_public(&addr) => {
            tracing::warn!(
                %addr,
                "binding on a non-loopback address: Host header check disabled, keep this port on a trusted network"
            );
            http_config = http_config.disable_allowed_hosts();
        }
        None => {}
    }

    let service = StreamableHttpService::new(
        move || Ok(mcp.clone()),
        Arc::new(LocalSessionManager::default()),
        http_config,
    );

    let router = Router::new()
        .route("/health", get(health))
        .route_service("/mcp", service);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;

    tracing::info!(
        %addr,
        %base,
        %service_point,
        endpoint = format!("http://{addr}/mcp"),
        "aldi-mcp listening"
    );

    let shutdown = cancellation.clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutting down");
            shutdown.cancel();
        })
        .await
        .context("running HTTP server")
}

fn bind_is_public(addr: &str) -> bool {
    let host = addr.rsplit_once(':').map_or(addr, |(host, _)| host);
    let host = host.trim_start_matches('[').trim_end_matches(']');
    !(host == "localhost" || host == "::1" || host.starts_with("127."))
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "service": "aldi-mcp",
        "version": env!("CARGO_PKG_VERSION"),
        "endpoint": "/mcp",
    }))
}
