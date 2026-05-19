mod handlers;
mod i18n;
mod ingress;
mod models;
mod utils;
mod views;

use axum::{
    Router,
    routing::{any, get, post},
};
use std::{collections::HashMap, env, error::Error, sync::Arc, time::Duration};
use tokio::sync::RwLock;

use handlers::{
    capture_request, create_session, results_page_by_code, root_handler, send_synthetic_test_event,
    session_json_by_code, spawn_cleanup_task, subdomain_results_page, subdomain_session_json,
};
use models::AppState;

const DEFAULT_BIND: &str = "0.0.0.0:8099";
const DEFAULT_BASE_DOMAIN: &str = "test-station.schizza.cz";
const DEFAULT_SESSION_TTL_SECS: u64 = 300;
const DEFAULT_MAX_BODY_BYTES: usize = 64 * 1024;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let bind_addr = env::var("TEST_STATION_BIND").unwrap_or_else(|_| DEFAULT_BIND.to_string());
    let base_domain =
        env::var("TEST_STATION_BASE_DOMAIN").unwrap_or_else(|_| DEFAULT_BASE_DOMAIN.to_string());
    let session_ttl_secs = env::var("TEST_STATION_SESSION_TTL_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SESSION_TTL_SECS);
    let max_body_bytes = env::var("TEST_STATION_MAX_BODY_BYTES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(DEFAULT_MAX_BODY_BYTES);

    let state = AppState {
        base_domain,
        session_ttl: Duration::from_secs(session_ttl_secs),
        max_body_bytes,
        sessions: Arc::new(RwLock::new(HashMap::new())),
    };
    let startup_base_domain = state.base_domain.clone();

    spawn_cleanup_task(state.clone());

    let app = Router::new()
        .route("/", any(root_handler))
        .route("/results", get(subdomain_results_page))
        .route("/results/{code}", get(results_page_by_code))
        .route("/api/session", get(subdomain_session_json))
        .route("/api/sessions", post(create_session))
        .route("/api/sessions/{code}", get(session_json_by_code))
        .route(
            "/api/sessions/{code}/test",
            post(send_synthetic_test_event),
        )
        .fallback(any(capture_request))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    println!("test-station-server listening on {bind_addr}, base_domain={startup_base_domain}");
    axum::serve(listener, app).await?;
    Ok(())
}
