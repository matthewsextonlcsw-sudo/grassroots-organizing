use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, RwLock},
    time::{Duration, Instant},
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
const POD_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone)]
pub struct PodEntry {
    pub endpoint_hint: String,
    pub owner_token_hash: [u8; 32],
    pub updated_at: Instant,
}

#[derive(Clone, Default)]
pub struct RelayState {
    pub pods: Arc<RwLock<HashMap<String, PodEntry>>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterPodReq {
    pub slug: String,
    pub endpoint_hint: String,
    pub pod_token: String,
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
    let mut map = state.pods.write().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    map.retain(|_, v| now.duration_since(v.updated_at) < POD_TTL);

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
            updated_at: now,
        },
    );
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
        Some(entry) if Instant::now().duration_since(entry.updated_at) < POD_TTL => (
            StatusCode::OK,
            Json(serde_json::json!({
                "slug": slug,
                "status": "online",
                "route": entry.endpoint_hint
            })),
        ),
        _ => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "slug": slug, "status": "not_registered" })),
        ),
    }
}

#[tokio::main]
async fn main() {
    let app = build_router(RelayState::default());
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
    async fn register_rejects_hijack_and_invalid_endpoints() {
        let app = build_router(RelayState::default());

        // Reject javascript: or private endpoint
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

        // First claim succeeds
        let ok = app
            .clone()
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

        // Different token cannot hijack existing slug
        let hijack = app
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
    }
}
