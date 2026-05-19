use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};
use tokio::sync::RwLock;

use crate::utils::now_ms;

const MAX_EVENTS_PER_SESSION: usize = 200;

#[derive(Clone)]
pub struct AppState {
    pub base_domain: String,
    pub session_ttl: Duration,
    pub max_body_bytes: usize,
    pub sessions: Arc<RwLock<HashMap<String, Session>>>,
}

#[derive(Clone, Serialize)]
pub struct Session {
    pub code: String,
    pub hostname: String,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub last_seen_ms: Option<u64>,
    pub events: VecDeque<CapturedRequest>,
}

impl Session {
    pub fn new(code: String, hostname: String, ttl: Duration) -> Self {
        let now = now_ms();
        Self {
            code,
            hostname,
            created_at_ms: now,
            expires_at_ms: now + ttl.as_millis() as u64,
            last_seen_ms: None,
            events: VecDeque::new(),
        }
    }

    pub fn push_event(&mut self, event: CapturedRequest) {
        self.last_seen_ms = Some(event.received_at_ms);
        if self.events.len() >= MAX_EVENTS_PER_SESSION {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    pub fn is_expired(&self, now: u64) -> bool {
        now >= self.expires_at_ms
    }
}

#[derive(Clone, Serialize)]
pub struct CapturedRequest {
    pub received_at_ms: u64,
    pub method: String,
    pub path: String,
    pub query_string: Option<String>,
    pub host: String,
    pub remote_addr: Option<String>,
    pub forwarded_proto: Option<String>,
    pub route_security: String,
    pub forwarded_port: Option<u16>,
    pub detected_protocol: String,
    pub content_type: Option<String>,
    pub content_length: usize,
    pub parsed_fields: HashMap<String, String>,
    pub raw_body: Option<String>,
    pub headers: Vec<HeaderEntry>,
}

#[derive(Clone, Serialize)]
pub struct HeaderEntry {
    pub name: String,
    pub value: String,
}

#[derive(Serialize)]
pub struct CreateSessionResponse {
    pub code: String,
    pub hostname: String,
    pub results_url: String,
    pub api_url: String,
    pub expires_at_ms: u64,
}
