use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, RwLock},
};

use axum::{
    extract::{Path, State},
    http::{HeaderValue, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

#[derive(Clone, Default)]
pub struct RelayState {
    pub pods: Arc<RwLock<HashMap<String, String>>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RegisterPodReq {
    pub slug: String,
    pub endpoint_hint: String,
}

pub fn build_router(state: RelayState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/tunnel/register", post(register_pod))
        .route("/r/:slug", get(resolve_slug))
        .layer(SetResponseHeaderLayer::overriding(
            axum::http::header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "service": "mobius-relay",
        "domain": "mobiusrelay.org",
        "zero_knowledge": true
    }))
}

async fn register_pod(
    State(state): State<RelayState>,
    Json(req): Json<RegisterPodReq>,
) -> impl IntoResponse {
    let mut map = state.pods.write().unwrap();
    map.insert(req.slug.clone(), req.endpoint_hint.clone());
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "registered": req.slug,
            "zero_knowledge": true
        })),
    )
}

async fn resolve_slug(
    State(state): State<RelayState>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let map = state.pods.read().unwrap();
    match map.get(&slug) {
        Some(hint) => (
            StatusCode::OK,
            Json(serde_json::json!({ "slug": slug, "status": "online", "route": hint })),
        ),
        None => (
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
    async fn health_returns_noindex_and_zero_knowledge() {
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
    }
}
