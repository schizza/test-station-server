use axum::{
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use std::collections::HashMap;
use url::form_urlencoded;

use crate::{
    models::{CapturedRequest, HeaderEntry},
    utils::now_ms,
};

#[derive(Debug, PartialEq, Eq)]
pub enum HostTarget {
    Base,
    Session(String),
    Unknown,
}

pub async fn build_request_capture(
    request: Request<Body>,
    max_body_bytes: usize,
) -> Result<CapturedRequest, Response> {
    let (parts, body) = request.into_parts();
    let headers = parts.headers;
    let host = extract_host(&headers).unwrap_or_default();
    let forwarded_proto = extract_forwarded_proto(&headers);
    let route_security = detect_route_security(&headers).to_string();
    let forwarded_port = extract_forwarded_port(&headers, &host);
    let remote_addr = extract_remote_addr(&headers);
    let content_type = header_value(&headers, header::CONTENT_TYPE);
    let query_string = parts.uri.query().map(ToOwned::to_owned);

    let body_bytes = match to_bytes(body, max_body_bytes).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "Payload exceeded configured size limit.",
            )
                .into_response());
        }
    };

    let raw_body = if body_bytes.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&body_bytes).into_owned())
    };

    let mut parsed_fields = parse_form_fields(parts.uri.query());
    if is_form_content_type(content_type.as_deref()) {
        parsed_fields.extend(parse_form_fields(raw_body.as_deref()));
    }

    let detected_protocol =
        detect_protocol(parts.uri.path(), &parsed_fields, raw_body.as_deref()).to_string();

    Ok(CapturedRequest {
        received_at_ms: now_ms(),
        method: parts.method.to_string(),
        path: parts.uri.path().to_string(),
        query_string,
        host,
        remote_addr,
        forwarded_proto,
        route_security,
        forwarded_port,
        detected_protocol,
        content_type,
        content_length: body_bytes.len(),
        parsed_fields,
        raw_body,
        headers: collect_interesting_headers(&headers),
    })
}

pub fn classify_request_host(headers: &HeaderMap, base_domain: &str) -> HostTarget {
    let Some(host) = extract_host(headers) else {
        return HostTarget::Unknown;
    };

    classify_host(&host, base_domain)
}

pub fn classify_host(host: &str, base_domain: &str) -> HostTarget {
    let normalized_host = normalize_host(host);
    let normalized_base = normalize_host(base_domain);

    if normalized_host.is_empty() {
        return HostTarget::Unknown;
    }

    if normalized_host == normalized_base {
        return HostTarget::Base;
    }

    let suffix = format!(".{normalized_base}");
    if let Some(code) = normalized_host.strip_suffix(&suffix) {
        if !code.is_empty() && !code.contains('.') {
            return HostTarget::Session(code.to_string());
        }
    }

    HostTarget::Unknown
}

pub fn normalize_host(host: &str) -> String {
    let trimmed = host.trim().trim_end_matches('.').to_ascii_lowercase();

    if let Some((left, right)) = trimmed.rsplit_once(':')
        && (!left.contains(']') && right.chars().all(|character| character.is_ascii_digit()))
    {
        return left.to_string();
    }

    trimmed
}

pub fn extract_host(headers: &HeaderMap) -> Option<String> {
    header_value_named(headers, "x-forwarded-host")
        .map(|value| {
            value
                .split(',')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .or_else(|| forwarded_field(headers, "host"))
        .or_else(|| header_value(headers, header::HOST))
        .map(|value| normalize_host(&value))
}

pub fn extract_forwarded_proto(headers: &HeaderMap) -> Option<String> {
    header_value_named(headers, "x-forwarded-proto")
        .map(|value| {
            value
                .split(',')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        })
        .or_else(|| forwarded_field(headers, "proto").map(|value| value.to_ascii_lowercase()))
}

pub fn extract_forwarded_port(headers: &HeaderMap, host: &str) -> Option<u16> {
    if let Some(value) = header_value_named(headers, "x-forwarded-port") {
        if let Ok(port) = value.trim().parse::<u16>() {
            return Some(port);
        }
    }

    let raw_host = header_value(headers, header::HOST)?;
    let (_, port) = raw_host.rsplit_once(':')?;
    port.parse::<u16>().ok().or_else(|| {
        let (_, port) = host.rsplit_once(':')?;
        port.parse::<u16>().ok()
    })
}

pub fn extract_remote_addr(headers: &HeaderMap) -> Option<String> {
    header_value_named(headers, "x-forwarded-for")
        .map(|value| {
            value
                .split(',')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .filter(|value| !value.is_empty())
}

pub fn detect_route_security(headers: &HeaderMap) -> &'static str {
    if let Some(value) = header_value_named(headers, "x-test-station-route-security") {
        match value.trim().to_ascii_lowercase().as_str() {
            "ssl" | "https" | "tls" | "wss" => return "ssl",
            "non-ssl" | "http" | "plain" | "ws" => return "non-ssl",
            _ => {}
        }
    }

    if let Some(proto) = extract_forwarded_proto(headers) {
        match proto.as_str() {
            "https" | "wss" => return "ssl",
            "http" | "ws" => return "non-ssl",
            _ => {}
        }
    }

    "unknown"
}

pub fn detect_protocol(
    path: &str,
    fields: &HashMap<String, String>,
    raw_body: Option<&str>,
) -> &'static str {
    let path = path.to_ascii_lowercase();
    if path.contains("wslink") || contains_any_field(fields, &["wsid", "wspw", "t1tem", "t1hum"]) {
        return "WSLink";
    }

    if path.contains("weatherstation")
        || contains_any_field(
            fields,
            &[
                "id", "password", "action", "dateutc", "tempf", "humidity", "winddir",
            ],
        )
    {
        return "PWS/WU";
    }

    if let Some(body) = raw_body {
        let body = body.to_ascii_lowercase();
        if body.contains("wsid=") || body.contains("wspw=") {
            return "WSLink";
        }
        if body.contains("id=") || body.contains("password=") || body.contains("dateutc=") {
            return "PWS/WU";
        }
    }

    "Unknown"
}

pub fn collect_interesting_headers(headers: &HeaderMap) -> Vec<HeaderEntry> {
    const NAMES: &[&str] = &[
        "host",
        "forwarded",
        "x-forwarded-for",
        "x-forwarded-host",
        "x-forwarded-port",
        "x-forwarded-proto",
        "x-test-station-route-security",
        "content-type",
        "user-agent",
    ];

    let mut items = Vec::new();
    for name in NAMES {
        if let Some(value) = header_value_named(headers, name) {
            items.push(HeaderEntry {
                name: (*name).to_string(),
                value,
            });
        }
    }
    items
}

pub fn header_value(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

pub fn header_value_named(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(ToOwned::to_owned)
}

pub fn describe_unknown_host(headers: &HeaderMap, base_domain: &str) -> String {
    let observed_host = extract_host(headers).unwrap_or_else(|| "<missing-host>".to_string());
    format!(
        "Unknown host '{observed_host}'. Expected base domain '{base_domain}' or an existing session subdomain. Check Traefik Host/HostRegexp and TEST_STATION_BASE_DOMAIN."
    )
}

pub fn debug_headers_only(handler: &str, base_domain: &str, headers: &HeaderMap, path: &str) {
    let host = extract_host(headers).unwrap_or_else(|| "<missing-host>".to_string());
    let raw_host = header_value(headers, header::HOST).unwrap_or_else(|| "<none>".to_string());
    let x_forwarded_host =
        header_value_named(headers, "x-forwarded-host").unwrap_or_else(|| "<none>".to_string());
    let x_forwarded_proto =
        extract_forwarded_proto(headers).unwrap_or_else(|| "<none>".to_string());
    let x_forwarded_port = extract_forwarded_port(headers, &host)
        .map(|port| port.to_string())
        .unwrap_or_else(|| "<none>".to_string());
    let forwarded =
        header_value(headers, header::FORWARDED).unwrap_or_else(|| "<none>".to_string());
    let classification = classify_request_host(headers, base_domain);

    eprintln!(
        "[debug] handler={handler} path={path} base_domain={base_domain} raw_host={raw_host} host={host} x_forwarded_host={x_forwarded_host} x_forwarded_proto={x_forwarded_proto} x_forwarded_port={x_forwarded_port} forwarded={forwarded} classification={classification:?}",
    );
}

fn contains_any_field(fields: &HashMap<String, String>, candidates: &[&str]) -> bool {
    fields.keys().any(|key| {
        let normalized = key.to_ascii_lowercase();
        candidates
            .iter()
            .any(|candidate| normalized == candidate.to_ascii_lowercase())
    })
}

fn parse_form_fields(source: Option<&str>) -> HashMap<String, String> {
    source
        .map(|value| {
            form_urlencoded::parse(value.as_bytes())
                .into_owned()
                .collect::<HashMap<_, _>>()
        })
        .unwrap_or_default()
}

fn is_form_content_type(content_type: Option<&str>) -> bool {
    content_type
        .map(|value| {
            value
                .to_ascii_lowercase()
                .starts_with("application/x-www-form-urlencoded")
        })
        .unwrap_or(false)
}

fn forwarded_field(headers: &HeaderMap, key: &str) -> Option<String> {
    let forwarded = header_value(headers, header::FORWARDED)?;

    for group in forwarded.split(',') {
        for pair in group.split(';') {
            let (name, value) = pair.trim().split_once('=')?;
            if name.trim().eq_ignore_ascii_case(key) {
                return Some(value.trim().trim_matches('"').to_string());
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_base_host() {
        assert_eq!(
            classify_host("test-station.schizza.cz", "test-station.schizza.cz"),
            HostTarget::Base
        );
    }

    #[test]
    fn classify_session_subdomain() {
        assert_eq!(
            classify_host("h4a2.test-station.schizza.cz", "test-station.schizza.cz"),
            HostTarget::Session("h4a2".to_string())
        );
    }

    #[test]
    fn detect_wslink_protocol() {
        let mut fields = HashMap::new();
        fields.insert("wsid".to_string(), "id".to_string());
        fields.insert("wspw".to_string(), "key".to_string());

        assert_eq!(detect_protocol("/upload", &fields, None), "WSLink");
    }

    #[test]
    fn detect_pws_protocol() {
        let mut fields = HashMap::new();
        fields.insert("ID".to_string(), "id".to_string());
        fields.insert("PASSWORD".to_string(), "key".to_string());
        fields.insert("tempf".to_string(), "71.1".to_string());

        assert_eq!(
            detect_protocol("/weatherstation/updateweatherstation.php", &fields, None),
            "PWS/WU"
        );
    }

    #[test]
    fn detect_route_security_from_custom_header() {
        let mut headers = HeaderMap::new();
        headers.insert("x-test-station-route-security", "ssl".parse().unwrap());

        assert_eq!(detect_route_security(&headers), "ssl");
    }

    #[test]
    fn parse_forwarded_proto_header() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-proto", "https".parse().unwrap());

        assert_eq!(extract_forwarded_proto(&headers), Some("https".to_string()));
    }
}
