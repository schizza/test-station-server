use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, Request, StatusCode},
    response::{Html, IntoResponse, Json, Response},
};
use rand::{Rng, distr::Alphanumeric};
use std::collections::HashMap;
use std::time::Duration;

use crate::{
    i18n::detect_ui_lang,
    ingress::{
        HostTarget, build_request_capture, classify_request_host, debug_headers_only,
        describe_unknown_host, extract_forwarded_proto, extract_host,
    },
    models::{AppState, CapturedRequest, CreateSessionResponse, Session},
    utils::now_ms,
    views::{render_home_page, render_results_page},
};

pub async fn root_handler(State(state): State<AppState>, request: Request<Body>) -> Response {
    debug_headers_only(
        "root_handler",
        &state.base_domain,
        request.headers(),
        request.uri().path(),
    );
    let ui_lang = detect_ui_lang(request.headers());

    match resolve_session_code(&state, request.headers()).await {
        Some(code) => capture_for_session(state, request, code).await,
        None => match classify_request_host(&request.headers().clone(), &state.base_domain) {
            HostTarget::Base | HostTarget::Unknown => {
                Html(render_home_page(&state, ui_lang)).into_response()
            }
            HostTarget::Session(_) => unreachable!(),
        },
    }
}

pub async fn subdomain_results_page(
    State(_state): State<AppState>,
    _headers: HeaderMap,
) -> Result<Html<String>, (StatusCode, String)> {
    Err((
        StatusCode::NOT_FOUND,
        "Results are available only on the base domain via /results/{code}.".to_string(),
    ))
}

pub async fn results_page_by_code(
    State(state): State<AppState>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Html<String>, (StatusCode, String)> {
    if session_exists(&state, &code).await {
        let ui_lang = detect_ui_lang(&headers);
        Ok(Html(render_results_page(
            &state.base_domain,
            &code,
            &format!("/api/sessions/{code}"),
            ui_lang,
        )))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            "Session not found or expired.".to_string(),
        ))
    }
}

pub async fn create_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CreateSessionResponse>, (StatusCode, String)> {
    debug_headers_only(
        "create_session",
        &state.base_domain,
        &headers,
        "/api/sessions",
    );
    let mut sessions = state.sessions.write().await;
    let code = generate_unique_code(&sessions);
    let hostname = format!("{code}.{}", state.base_domain);
    let session = Session::new(code.clone(), hostname.clone(), state.session_ttl);
    let expires_at_ms = session.expires_at_ms;
    sessions.insert(code.clone(), session);

    let scheme = extract_forwarded_proto(&headers).unwrap_or_else(|| "https".to_string());
    let base_url = format!("{scheme}://{}", state.base_domain);

    Ok(Json(CreateSessionResponse {
        code: code.clone(),
        hostname,
        results_url: format!("{base_url}/results/{code}"),
        api_url: format!("{base_url}/api/sessions/{code}"),
        expires_at_ms,
    }))
}

pub async fn subdomain_session_json(
    State(_state): State<AppState>,
    _headers: HeaderMap,
) -> Result<Json<Session>, (StatusCode, String)> {
    Err((
        StatusCode::NOT_FOUND,
        "Session JSON is available only on the base domain via /api/sessions/{code}.".to_string(),
    ))
}

pub async fn session_json_by_code(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<Json<Session>, (StatusCode, String)> {
    session_json_response(&state, &code).await
}

pub async fn capture_request(State(state): State<AppState>, request: Request<Body>) -> Response {
    debug_headers_only(
        "capture_request",
        &state.base_domain,
        request.headers(),
        request.uri().path(),
    );
    match resolve_session_code(&state, request.headers()).await {
        Some(code) => capture_for_session(state, request, code).await,
        None => (
            StatusCode::NOT_FOUND,
            describe_unknown_host(request.headers(), &state.base_domain),
        )
            .into_response(),
    }
}

pub async fn send_synthetic_test_event(
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut sessions = state.sessions.write().await;
    let now = now_ms();

    let Some(session) = sessions.get_mut(&code) else {
        return Err((
            StatusCode::NOT_FOUND,
            "Session not found or expired.".to_string(),
        ));
    };

    if session.is_expired(now) {
        sessions.remove(&code);
        return Err((StatusCode::GONE, "Session expired.".to_string()));
    }

    let mut parsed_fields: HashMap<String, String> = HashMap::new();
    parsed_fields.insert("ID".to_string(), "TESTSTATION".to_string());
    parsed_fields.insert("PASSWORD".to_string(), "test".to_string());
    parsed_fields.insert("action".to_string(), "updateraw".to_string());
    parsed_fields.insert("dateutc".to_string(), "now".to_string());
    parsed_fields.insert("tempf".to_string(), "72.5".to_string());
    parsed_fields.insert("humidity".to_string(), "45".to_string());
    parsed_fields.insert("baromin".to_string(), "29.92".to_string());

    let query =
        "ID=TESTSTATION&PASSWORD=test&action=updateraw&dateutc=now&tempf=72.5&humidity=45&baromin=29.92";

    let event = CapturedRequest {
        received_at_ms: now,
        method: "GET".to_string(),
        path: "/weatherstation/updateweatherstation.php".to_string(),
        query_string: Some(query.to_string()),
        host: format!("{code}.{}", state.base_domain),
        remote_addr: Some("synthetic-test-button".to_string()),
        forwarded_proto: Some("https".to_string()),
        route_security: "ssl".to_string(),
        forwarded_port: Some(443),
        detected_protocol: "PWS/WU".to_string(),
        content_type: None,
        content_length: 0,
        parsed_fields,
        raw_body: None,
        headers: Vec::new(),
    };

    session.push_event(event);
    Ok(StatusCode::ACCEPTED)
}

pub fn spawn_cleanup_task(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let now = now_ms();
            let mut sessions = state.sessions.write().await;
            sessions.retain(|_, session| !session.is_expired(now));
        }
    });
}

async fn resolve_session_code(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let classified = classify_request_host(headers, &state.base_domain);
    let resolved = match &classified {
        HostTarget::Session(code) => Some(code.clone()),
        HostTarget::Base | HostTarget::Unknown => {
            guess_session_code_from_host(state, headers).await
        }
    };
    eprintln!(
        "[debug] resolve_session_code host={} base_domain={} classified={classified:?} resolved={resolved:?}",
        extract_host(headers).unwrap_or_else(|| "<missing-host>".to_string()),
        state.base_domain,
    );
    resolved
}

async fn guess_session_code_from_host(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let host = extract_host(headers)?;
    let candidate = host.split('.').next()?.trim().to_ascii_lowercase();
    if candidate.is_empty() || candidate == state.base_domain.to_ascii_lowercase() {
        return None;
    }

    if session_exists(state, &candidate).await {
        Some(candidate)
    } else {
        None
    }
}

async fn capture_for_session(state: AppState, request: Request<Body>, code: String) -> Response {
    let event = match build_request_capture(request, state.max_body_bytes).await {
        Ok(event) => event,
        Err(response) => return response,
    };

    let mut sessions = state.sessions.write().await;
    let now = now_ms();

    let Some(session) = sessions.get_mut(&code) else {
        return (
            StatusCode::NOT_FOUND,
            "Session not found or expired. Create a new code on the homepage.",
        )
            .into_response();
    };

    if session.is_expired(now) {
        sessions.remove(&code);
        return (
            StatusCode::GONE,
            "Session expired. Create a new code on the homepage.",
        )
            .into_response();
    };

    session.push_event(event);
    (
        StatusCode::ACCEPTED,
        "Captured. Open /results/{code} on the base daomain to inspect the request.",
    )
        .into_response()
}

async fn session_json_response(
    state: &AppState,
    code: &str,
) -> Result<Json<Session>, (StatusCode, String)> {
    let now = now_ms();
    let mut sessions = state.sessions.write().await;

    let Some(session) = sessions.get(code).cloned() else {
        return Err((
            StatusCode::NOT_FOUND,
            "Session not found or expired.".to_string(),
        ));
    };

    if session.is_expired(now) {
        sessions.remove(code);
        return Err((StatusCode::GONE, "Session expired.".to_string()));
    }

    Ok(Json(session))
}

async fn session_exists(state: &AppState, code: &str) -> bool {
    let now = now_ms();
    let sessions = state.sessions.read().await;
    match sessions.get(code) {
        Some(session) => !session.is_expired(now),
        None => false,
    }
}

fn generate_unique_code(sessions: &HashMap<String, Session>) -> String {
    let mut length = 4;

    loop {
        for _ in 0..50 {
            let code: String = rand::rng()
                .sample_iter(Alphanumeric)
                .map(char::from)
                .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                .take(length)
                .collect();

            if !sessions.contains_key(&code) {
                return code;
            }
        }
        length += 1;
    }
}
