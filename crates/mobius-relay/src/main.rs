use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderValue, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use core_domain::validate_public_feed_url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tower_http::set_header::SetResponseHeaderLayer;

const MAX_REGISTERED_PODS: usize = 5_000;
const POD_ONLINE_SECS: u64 = 24 * 60 * 60;

#[derive(Clone, Serialize, Deserialize)]
pub struct PodEntry {
    pub endpoint_hint: String,
    pub owner_token_hash: [u8; 32],
    pub last_seen_unix: u64,
}

#[derive(Clone, Default)]
pub struct RelayState {
    pub pods: Arc<RwLock<HashMap<String, PodEntry>>>,
    pub store_path: Option<PathBuf>,
    pub rate_limits: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

impl RelayState {
    pub fn open(store_path: Option<PathBuf>) -> Self {
        let pods = store_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<HashMap<String, PodEntry>>(&s).ok())
            .unwrap_or_default();
        Self {
            pods: Arc::new(RwLock::new(pods)),
            store_path,
            rate_limits: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn persist(&self, map: &HashMap<String, PodEntry>) {
        if let Some(ref p) = self.store_path {
            if let Ok(json) = serde_json::to_string(map) {
                let _ = std::fs::write(p, json);
            }
        }
    }

    fn check_rate(&self, key: &str, max_per_min: u32) -> bool {
        let Ok(mut map) = self.rate_limits.lock() else {
            return false;
        };
        let now = Instant::now();
        if map.len() > 2048 {
            map.retain(|_, (_, t)| now.duration_since(*t) < Duration::from_secs(60));
        }
        let entry = map.entry(key.to_string()).or_insert((0, now));
        if now.duration_since(entry.1) >= Duration::from_secs(60) {
            *entry = (1, now);
            return true;
        }
        if entry.0 >= max_per_min {
            return false;
        }
        entry.0 += 1;
        true
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterPodReq {
    pub slug: String,
    pub endpoint_hint: String,
    pub pod_token: String,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_valid_slug(slug: &str) -> bool {
    (3..=40).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
}

fn hash_token(token: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"mobius-relay-pod-v1:");
    h.update(token.as_bytes());
    h.finalize().into()
}

pub fn build_router(state: RelayState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/tunnel/register", post(register_pod))
        .route("/r/:slug", get(resolve_slug))
        .layer(DefaultBodyLimit::max(8 * 1024))
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "service": "mobius-relay",
        "domain": "mobiusrelay.org",
        "stores_endpoint_hint": true
    }))
}

async fn register_pod(
    State(state): State<RelayState>,
    Json(req): Json<RegisterPodReq>,
) -> impl IntoResponse {
    let slug = req.slug.trim().to_ascii_lowercase();
    if !is_valid_slug(&slug) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slug (use 3-40 lowercase letters, digits, hyphens)" })),
        );
    }
    if req.pod_token.trim().len() < 16 {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "pod_token (>= 16 chars) required to claim or update a slug" })),
        );
    }
    if validate_public_feed_url(&req.endpoint_hint).is_err() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "endpoint_hint must be a valid public https:// URL" })),
        );
    }

    let token_hash = hash_token(req.pod_token.trim());
    let rate_key = format!("reg:{:x}", u64::from_be_bytes(token_hash[..8].try_into().unwrap_or([0; 8])));
    if !state.check_rate(&rate_key, 20) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "Registration rate limit exceeded" })),
        );
    }

    let mut map = state.pods.write().unwrap_or_else(|p| p.into_inner());
    // Ownership is durable: expiry marks a pod offline on resolve, never releases a claimed slug
    if let Some(existing) = map.get(&slug) {
        if existing.owner_token_hash != token_hash {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "Slug is already claimed by another pod key" })),
            );
        }
    } else if map.len() >= MAX_REGISTERED_PODS {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Relay registry at capacity" })),
        );
    }

    map.insert(
        slug.clone(),
        PodEntry {
            endpoint_hint: req.endpoint_hint.trim().to_string(),
            owner_token_hash: token_hash,
            last_seen_unix: now_unix(),
        },
    );
    state.persist(&map);
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "registered": slug,
            "stores_endpoint_hint": true
        })),
    )
}

async fn resolve_slug(
    State(state): State<RelayState>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    if !is_valid_slug(&slug) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slug" })),
        );
    }
    let map = state.pods.read().unwrap_or_else(|p| p.into_inner());
    match map.get(&slug) {
        Some(entry) => {
            let age = now_unix().saturating_sub(entry.last_seen_unix);
            let status = if age < POD_ONLINE_SECS {
                "online"
            } else {
                "offline"
            };
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "slug": slug,
                    "status": status,
                    "last_seen_unix": entry.last_seen_unix,
                    "route": entry.endpoint_hint
                })),
            )
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "slug": slug, "status": "not_registered" })),
        ),
    }
}

#[tokio::main]
async fn main() {
    let store_path = std::env::var("RELAY_STORE_PATH").ok().map(PathBuf::from);
    let app = build_router(RelayState::open(store_path));
    let addr: SocketAddr = "127.0.0.1:8791".parse().unwrap();
    println!("mobius-relay listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_returns_noindex_and_honest_metadata() {
        let app = build_router(RelayState::default());
        let res = app
            .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers().get("x-robots-tag").unwrap(),
            "noindex, nofollow"
        );
        let body = String::from_utf8(
            axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!body.contains("\"zero_knowledge\":true"));
        assert!(body.contains("\"stores_endpoint_hint\":true"));
    }

    #[tokio::test]
    async fn register_rejects_hijack_and_persists_ownership_across_restart() {
        let store = std::env::temp_dir().join(format!("relay_test_{}.json", now_unix()));
        let app = build_router(RelayState::open(Some(store.clone())));

        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tunnel/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"slug":"hempstead-ny","endpoint_hint":"javascript:alert(1)","pod_token":"secret-pod-token-12345"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let ok = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tunnel/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"slug":"hempstead-ny","endpoint_hint":"https://pod.example.org","pod_token":"secret-pod-token-12345"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);

        // Simulate relay restart from disk: attacker still cannot hijack slug
        let app2 = build_router(RelayState::open(Some(store.clone())));
        let hijack = app2
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/tunnel/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"slug":"hempstead-ny","endpoint_hint":"https://evil.example.org","pod_token":"attacker-token-999999"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hijack.status(), StatusCode::FORBIDDEN);
        let _ = std::fs::remove_file(&store);
    }
}
