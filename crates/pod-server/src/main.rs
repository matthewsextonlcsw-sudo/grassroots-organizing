mod ai;
mod db;
mod ui;

use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use axum::{
    async_trait,
    extract::{DefaultBodyLimit, FromRequestParts, Path as AxumPath, Query, Request, State},
    http::{
        header::{self, HeaderName, HeaderValue},
        request::Parts,
        Method, StatusCode,
    },
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use core_domain::{
    validate_c3_text_nonpartisan, validate_public_feed_url, validate_target_for_mode, LocalPack,
    MobiusTwistInput, PersonPublicView, PulseCheckin, StagingArea, Stance, TargetKind, TrustRing,
};
use db::{AuthSession, PodDb};
use pdf_kit::{
    render_action_sheet_html, render_bilingual_qr_flyer_html, render_impact_report_html,
    render_petition_packet_html, render_walk_map_sheet_html, ImpactMetrics, PetitionPacketRow,
};
use serde::{Deserialize, Serialize};
use tower_http::set_header::SetResponseHeaderLayer;

pub const SESSION_COOKIE: &str = "pod_session";
const NEWS_CACHE_TTL: Duration = Duration::from_secs(300);

type NewsCache = Arc<RwLock<Option<(Instant, Vec<NewsItem>)>>>;

#[derive(Clone)]
pub struct AppState {
    pub db: PodDb,
    pub demo_mode: bool,
    pub news_cache: NewsCache,
    pub rate_limits: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

impl AppState {
    pub fn new(db: PodDb, demo_mode: bool) -> Self {
        Self {
            db,
            demo_mode,
            news_cache: Arc::new(RwLock::new(None)),
            rate_limits: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn check_rate_limit(&self, bucket: &str, client: &str, max_per_min: u32) -> Result<(), AppError> {
        let Ok(mut map) = self.rate_limits.lock() else {
            return Err(AppError::Internal("Rate limiter lock poisoned".into()));
        };
        let now = Instant::now();
        if map.len() >= 4096 {
            map.retain(|_, (_, started)| now.duration_since(*started) < Duration::from_secs(60));
            if map.len() >= 4096 {
                return Err(AppError::TooManyRequests(
                    "Rate limiter at capacity; please retry shortly",
                ));
            }
        }
        let key = format!("{bucket}|{client}");
        let entry = map.entry(key).or_insert((0, now));
        if now.duration_since(entry.1) >= Duration::from_secs(60) {
            *entry = (1, now);
            return Ok(());
        }
        if entry.0 >= max_per_min {
            return Err(AppError::TooManyRequests(
                "Rate limit exceeded; please wait a moment",
            ));
        }
        entry.0 += 1;
        Ok(())
    }
}

pub fn demo_mode_allowed(
    requested: bool,
    bind: &SocketAddr,
    allowed_host_env: Option<&str>,
) -> Result<bool, String> {
    if !requested {
        return Ok(false);
    }
    if !bind.ip().is_loopback() {
        return Err("GRASSROOTS_DEMO_MODE refuses to start on a non-loopback address".into());
    }
    if allowed_host_env.is_some_and(|h| !h.trim().is_empty()) {
        return Err(
            "GRASSROOTS_DEMO_MODE cannot be combined with GRASSROOTS_ALLOWED_HOST".into(),
        );
    }
    Ok(true)
}

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Unauthorized(&'static str),
    Forbidden(&'static str),
    NotFound(&'static str),
    TooManyRequests(&'static str),
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m.to_string()),
            AppError::Forbidden(m) => (StatusCode::FORBIDDEN, m.to_string()),
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m.to_string()),
            AppError::TooManyRequests(m) => (StatusCode::TOO_MANY_REQUESTS, m.to_string()),
            AppError::Internal(detail) => {
                eprintln!("[pod-server] internal error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_string(),
                )
            }
        };
        (status, Json(serde_json::json!({ "error": msg }))).into_response()
    }
}

fn extract_cookie(parts: &Parts, name: &str) -> Option<String> {
    parts
        .headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(k, v)| k.trim() == name && !v.trim().is_empty())
        .map(|(_, v)| v.trim().to_string())
}

fn build_session_cookie(token: &str, clear: bool) -> String {
    // Secure by default; plain HTTP form only when explicitly running local HTTP dev
    let local_http = std::env::var("GRASSROOTS_LOCAL_HTTP").is_ok_and(|v| v == "1");
    let sec_flag = if local_http { "" } else { "; Secure" };
    if clear {
        format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{sec_flag}")
    } else {
        format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=43200{sec_flag}")
    }
}

fn client_key_from_headers(headers: &axum::http::HeaderMap) -> String {
    if let Some(xff) = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return xff.to_string();
    }
    if let Some(xri) = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return xri.to_string();
    }
    "local".to_string()
}

/// Optional authenticated session (None = unauthenticated Ring 1 visitor).
pub struct OptionalSession(pub Option<AuthSession>);

#[async_trait]
impl FromRequestParts<AppState> for OptionalSession {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Some(token) = extract_cookie(parts, SESSION_COOKIE) else {
            return Ok(OptionalSession(None));
        };
        let sess = state
            .db
            .session_for_token(&token)
            .map_err(AppError::Internal)?;
        Ok(OptionalSession(sess))
    }
}

/// Enforces an authenticated session with at least `N` Trust Ring.
pub struct MinRing<const N: u8>(pub AuthSession);

#[async_trait]
impl<const N: u8> FromRequestParts<AppState> for MinRing<N> {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let OptionalSession(opt) = OptionalSession::from_request_parts(parts, state).await?;
        let sess = opt.ok_or(AppError::Unauthorized("Sign-in session required"))?;
        if (sess.ring as u8) < N {
            return Err(AppError::Forbidden("Insufficient trust ring for this action"));
        }
        Ok(MinRing(sess))
    }
}

fn is_allowed_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() {
        return true; // Allow unit tests that omit Host header
    }
    let host_only = if h.starts_with('[') {
        h.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        h.split(':').next().unwrap_or("")
    };
    if matches!(host_only, "127.0.0.1" | "localhost" | "::1") {
        return true;
    }
    if let Ok(extra) = std::env::var("GRASSROOTS_ALLOWED_HOST") {
        if host_only.eq_ignore_ascii_case(extra.trim()) {
            return true;
        }
    }
    false
}

fn is_allowed_origin(origin: &str, req_host: Option<&str>) -> bool {
    let o = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    let Some((scheme, host_port)) = o.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    if let Some(h) = req_host {
        if !h.is_empty() {
            return host_port.eq_ignore_ascii_case(h.trim());
        }
    }
    matches!(host_port, "127.0.0.1:8790" | "localhost:8790" | "[::1]:8790")
}

async fn host_origin_guard(req: Request, next: Next) -> Response {
    let req_host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    if let Some(ref host) = req_host {
        if !is_allowed_host(host) {
            return (
                StatusCode::MISDIRECTED_REQUEST,
                Json(serde_json::json!({ "error": "Unknown Host header rejected" })),
            )
                .into_response();
        }
    }
    if req.method() != Method::GET && req.method() != Method::HEAD {
        if let Some(origin) = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
        {
            if !is_allowed_origin(origin, req_host.as_deref()) {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "error": "Cross-site request blocked" })),
                )
                    .into_response();
            }
        }
    }
    next.run(req).await
}

fn validate_len(field: &str, value: &str, max_chars: usize) -> Result<(), AppError> {
    if value.chars().count() > max_chars {
        return Err(AppError::BadRequest(format!(
            "{field} exceeds maximum length of {max_chars} characters"
        )));
    }
    Ok(())
}

fn load_packs_from_dir(dir: &str) -> Vec<LocalPack> {
    let mut out = Vec::new();
    let order = ["hempstead-ny.json", "la-seals-demo.json", "club-demo.json"];
    for file in order {
        let p = Path::new(dir).join(file);
        if let Ok(raw) = std::fs::read_to_string(&p) {
            if let Ok(pack) = serde_json::from_str::<LocalPack>(&raw) {
                out.push(pack);
            }
        }
    }
    out
}

pub fn build_router(db: PodDb) -> Router {
    build_router_with_mode(db, false)
}

pub fn build_router_with_mode(db: PodDb, demo_mode: bool) -> Router {
    const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https://tile.openstreetmap.org; connect-src 'self' https://api.weather.gov https://router.project-osrm.org; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

    let state = AppState::new(db, demo_mode);
    Router::new()
        .route("/", get(serve_index))
        .route("/checkin", get(serve_index))
        .route("/join", get(serve_index))
        .route("/app.js", get(serve_app_js))
        .route("/print.js", get(serve_print_js))
        .route("/manifest.json", get(serve_manifest))
        .route("/sw.js", get(serve_sw))
        .route("/health", get(health))
        .route("/api/auth/redeem-invite", post(redeem_invite))
        .route("/api/auth/logout", post(logout))
        .route("/api/account/delete", post(delete_my_account))
        .route("/api/auth/demo-ring", post(demo_switch_ring))
        .route("/api/state", get(get_state))
        .route("/api/pack/switch", post(switch_pack))
        .route("/api/org/anonymous-mode", post(set_anonymous_mode))
        .route("/api/public-alerts/feeds", post(add_public_safety_feed))
        .route("/api/pods", post(create_pod))
        .route("/api/pods/:id/members", post(add_pod_member))
        .route("/api/pods/:id/members/remove", post(remove_pod_member))
        .route("/api/leader-huddle", post(post_leader_huddle))
        .route("/api/campaigns", post(create_campaign))
        .route("/api/marketing/channels/:id/hit", post(hit_channel))
        .route("/api/marketing/pitches/:id/record", post(record_pitch))
        .route("/api/news-radar", get(news_radar))
        .route("/api/checkin", post(checkin))
        .route("/api/people/:id/stance", post(update_stance))
        .route("/api/people/:id/ring", post(update_ring))
        .route("/api/invites", post(create_invite))
        .route("/api/loops/railroad", post(launch_railroad))
        .route("/api/loops/:id/twist", post(twist_loop))
        .route("/api/walk-routes/:id/stops", post(add_walk_stop))
        .route(
            "/api/walk-routes/:route_id/stops/:stop_id/stance",
            post(update_walk_stop_stance),
        )
        .route("/api/walk-routes/:id/optimize", post(optimize_walk_route))
        .route(
            "/api/walk-routes/:route_id/stops/:stop_id/move",
            post(move_walk_stop),
        )
        .route("/api/staging-areas", post(add_staging_area))
        .route("/api/activity-notes", post(add_activity_note))
        .route("/api/activity-notes/:id/resolve", post(resolve_activity_note))
        .route("/api/ai/assist", post(ai_assist))
        .route("/api/pulse", post(submit_pulse))
        .route("/api/testimony/log", post(log_testimony))
        .route("/api/export/request", post(request_export))
        .route("/api/export/download", get(download_export))
        .route("/api/people/import-batch", post(import_people_batch))
        .route("/api/zk/setup", post(zk_setup))
        .route("/api/zk/device-key", post(zk_register_device_key))
        .route("/api/zk/wrap-for-member", post(zk_wrap_for_member))
        .route("/api/zk/my-wrap", get(zk_my_wrap))
        .route("/api/zk/rotate-request", post(zk_rotate_request))
        .route("/api/zk/rotate-commit", post(zk_rotate_commit))
        .route("/api/petitions", post(create_petition))
        .route("/api/petitions/:id/sign", post(sign_petition))
        .route("/api/events", post(create_event))
        .route("/api/shifts/:shift_id/rsvp", post(rsvp_shift))
        .route("/api/shifts/rsvps/:rsvp_id/attend", post(attend_shift_rsvp))
        .route("/api/shifts/:shift_id/ics", get(download_shift_ics))
        .route("/api/sender-configs", post(save_sender_config))
        .route("/api/announcements", get(list_announcements).post(create_announcement))
        .route("/feed/announcements.xml", get(announcements_rss))
        .route("/api/broadcasts/dispatch", post(dispatch_broadcast))
        .route("/u/:token", get(unsubscribe_page))
        .route("/api/unsubscribe/:token", post(unsubscribe_api))
        .route("/p/:slug", get(public_petition_page))
        .route("/e/:id", get(public_event_page))
        .route("/rsvp/cancel/:token", get(cancel_rsvp_page))
        .route("/api/shifts/rsvps/cancel/:token", post(cancel_rsvp_api))
        .route("/public-action.js", get(serve_public_action_js))
        .route("/api/ladders", post(create_ladder))
        .route("/api/ladders/due", get(get_due_ladders))
        .route("/api/ladders/queue/:id/advance", post(advance_ladder_queue))
        .route("/api/scripts", post(create_script))
        .route("/api/turf/packets", get(list_turf_packets).post(assign_turf_packet))
        .route("/api/turf/packets/:id/log", post(log_turf_outreach))
        .route("/api/coalitions", post(create_coalition))
        .route("/api/coalitions/:id/checkin", post(coalition_checkin))
        .route("/api/coalitions/:id/sync-count", post(sync_coalition_count))
        .route("/c/:id", get(public_coalition_page))
        .route("/api/pledges", post(upsert_pledge_goal))
        .route("/api/pledges/:id/add", post(add_pledge_amount))
        .route("/api/voter-file/import", post(import_voter_file))
        .route("/api/voter-file/lookup", post(lookup_voter_file))
        .route("/api/sms/inbound", post(sms_inbound_webhook))
        .route("/api/sms/inbox", get(get_sms_inbox))
        .route("/api/sms/reply", post(reply_sms_inbox))
        .route("/print/petition-packet/:id", get(print_petition_packet))
        .route("/api/backup/split-key", post(issue_my_share))
        .route("/api/backup/my-share", post(issue_my_share))
        .route("/api/backup/recover-verify", post(verify_recovery_backup))
        .route("/api/ring3/briefs", get(get_ring3_briefs).post(create_ring3_brief))
        .route("/print/action-sheet", get(print_action_sheet))
        .route("/print/flyer", get(print_flyer))
        .route("/print/walk-map", get(print_walk_map))
        .route("/print/impact-report", get(print_impact_report))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(middleware::from_fn(host_origin_guard))
        .with_state(state)
}

async fn serve_index() -> impl IntoResponse {
    Html(ui::INDEX_HTML)
}

async fn serve_app_js() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/javascript; charset=utf-8")], ui::APP_JS)
}

async fn serve_print_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        "document.addEventListener('DOMContentLoaded',function(){var b=document.getElementById('printSheetBtn');if(b)b.addEventListener('click',function(){window.print();});});",
    )
}

async fn serve_manifest() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/json")], ui::MANIFEST_JSON)
}

async fn serve_sw() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "application/javascript")], ui::SW_JS)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok", "service": "pod-server", "version": "0.1.0" }))
}

// ---------- Auth Endpoints ----------

#[derive(Deserialize)]
struct RedeemInviteReq {
    token: String,
    handle: String,
    district: String,
}

async fn redeem_invite(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<RedeemInviteReq>,
) -> Result<Response, AppError> {
    let client = client_key_from_headers(&headers);
    state.check_rate_limit("redeem_invite", &client, 15)?;
    validate_len("handle", &req.handle, 64)?;
    validate_len("district", &req.district, 64)?;
    let (session_token, ring) = state
        .db
        .redeem_invite(&req.token, &req.handle, &req.district)
        .map_err(AppError::BadRequest)?;
    let cookie = build_session_cookie(&session_token, false);
    let mut resp = Json(serde_json::json!({ "ok": true, "trust_ring": ring as u8 })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

async fn logout(State(state): State<AppState>, req: Request) -> Result<Response, AppError> {
    if let Some(raw_cookie) = req.headers().get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for pair in raw_cookie.split(';') {
            if let Some((k, v)) = pair.trim().split_once('=') {
                if k.trim() == SESSION_COOKIE {
                    let _ = state.db.revoke_session(v.trim());
                }
            }
        }
    }
    let cookie = build_session_cookie("", true);
    let mut resp = Json(serde_json::json!({ "ok": true })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

async fn delete_my_account(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
) -> Result<Response, AppError> {
    state
        .db
        .delete_self_account(&s.person_id)
        .map_err(AppError::Internal)?;
    let cookie = build_session_cookie("", true);
    let mut resp = Json(serde_json::json!({ "ok": true, "deleted": true })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct DemoRingReq {
    ring: u8,
}

/// Only active when server is explicitly started in local `GRASSROOTS_DEMO_MODE=1`.
async fn demo_switch_ring(
    State(state): State<AppState>,
    Json(req): Json<DemoRingReq>,
) -> Result<Response, AppError> {
    if !state.demo_mode {
        return Err(AppError::Forbidden(
            "Demo ring switching is disabled outside local demo mode",
        ));
    }
    let ring = TrustRing::try_from(req.ring)
        .map_err(|_| AppError::BadRequest("Invalid trust ring (1..=4)".to_string()))?;
    let token = state
        .db
        .create_demo_session_for_ring(ring)
        .map_err(AppError::Internal)?;
    let cookie = build_session_cookie(&token, false);
    let mut resp = Json(serde_json::json!({ "ok": true, "trust_ring": ring as u8 })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

// ---------- State (Strictly Server-Enforced Ring) ----------

/// Minimal public pack payload for unauthenticated / Ring 1 visitors
/// (zero pods, zero staging areas, zero walk routes, zero ally street addresses, zero verified_by).
#[derive(Serialize)]
struct PublicPack<'a> {
    id: &'a str,
    name: &'a str,
    place: &'a str,
    tagline: &'a str,
    anonymous_mode: bool,
    youth_mode: bool,
    languages: &'a [String],
    donate_url: &'a str,
    map_center_lat: f64,
    map_center_lng: f64,
    map_zoom: u8,
    districts: &'a [core_domain::DistrictZone],
    targets: &'a [core_domain::LocalTarget],
    public_safety_feeds: &'a [core_domain::PublicSafetyFeed],
    verified_allies: Vec<serde_json::Value>,
}

fn public_note_line(category: &str) -> &'static str {
    match category {
        "traffic" => "Active local traffic / transit advisory (sign in to view details).",
        "parking" => "Active parking / staging advisory (sign in to view details).",
        "weather" => "Active weather / safety advisory (sign in to view details).",
        "venue" => "Active venue / entrance update (sign in to view details).",
        _ => "Active field update (sign in to view details).",
    }
}

async fn get_state(
    State(state): State<AppState>,
    OptionalSession(sess): OptionalSession,
) -> Result<Json<serde_json::Value>, AppError> {
    let ring: u8 = sess.as_ref().map(|s| s.ring as u8).unwrap_or(1);
    let mut pack = state.db.active_pack().map_err(AppError::Internal)?;
    pack.sample_people.clear();
    pack.sample_briefs.clear();
    pack.sample_walk_routes.clear();
    pack.staging_areas.clear();
    pack.sample_campaigns.clear();
    pack.pods.clear();

    let campaigns = state.db.list_campaigns().map_err(|e| AppError::Internal(e.to_string()))?;
    let mut activity_notes = state
        .db
        .list_active_notes()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let zk_summary = state.db.zk_state_summary().map_err(AppError::Internal)?;

    // Unauthenticated / Ring 1 receives minimal PublicPack only — zero people, zero streets, zero free-text notes, zero pods, zero vault.
    if ring < 2 {
        let public_pack = PublicPack {
            id: &pack.id,
            name: &pack.name,
            place: &pack.place,
            tagline: &pack.tagline,
            anonymous_mode: pack.anonymous_mode,
            youth_mode: pack.youth_mode,
            languages: &pack.languages,
            donate_url: &pack.donate_url,
            map_center_lat: pack.map_center_lat,
            map_center_lng: pack.map_center_lng,
            map_zoom: pack.map_zoom,
            districts: &pack.districts,
            targets: &pack.targets,
            public_safety_feeds: &pack.public_safety_feeds,
            verified_allies: pack
                .verified_allies
                .iter()
                .map(|a| serde_json::json!({ "name": a.name, "role": a.role, "location": "" }))
                .collect(),
        };
        let public_notes: Vec<serde_json::Value> = activity_notes
            .into_iter()
            .map(|n| {
                let cat = n["category"].as_str().unwrap_or("general");
                serde_json::json!({
                    "id": n["id"],
                    "category": cat,
                    "message": public_note_line(cat),
                    "author": "Field Alert",
                    "created_at": n["created_at"]
                })
            })
            .collect();
        return Ok(Json(serde_json::json!({
            "session": { "authenticated": sess.is_some(), "trust_ring": ring, "demo_mode": state.demo_mode },
            "zk": zk_summary,
            "pack": public_pack,
            "campaigns": campaigns,
            "loops": [],
            "people": [],
            "walk_routes": [],
            "staging_areas": [],
            "activity_notes": public_notes,
            "pods": [],
            "marketing_channels": [],
            "ab_pitches": [],
            "leader_huddle": [],
            "pulses": [],
            "ring3_briefs": [],
            "audit_log": [],
            "petitions": state.db.list_petitions(false).map_err(AppError::Internal)?,
            "events": state.db.list_events(false).map_err(AppError::Internal)?,
            "announcements": state.db.list_announcements(1).map_err(AppError::Internal)?,
            "coalitions": state.db.list_coalitions().map_err(AppError::Internal)?,
            "pledge_goals": state.db.list_pledge_goals().map_err(AppError::Internal)?
        })));
    }

    let loops = state
        .db
        .list_loops()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let people_steward = state
        .db
        .list_people_steward()
        .map_err(AppError::Internal)?;
    let show_contacts = ring >= 3 && !pack.anonymous_mode && !pack.youth_mode;
    let zk_envelopes = if ring >= 3 {
        state
            .db
            .list_people_zk_envelopes()
            .map_err(AppError::Internal)?
    } else {
        HashMap::new()
    };
    let people_json: serde_json::Value = if show_contacts {
        let enriched: Vec<serde_json::Value> = people_steward
            .iter()
            .map(|p| {
                let mut v = serde_json::to_value(p).unwrap_or(serde_json::Value::Null);
                if let (Some(obj), Some(env)) = (v.as_object_mut(), zk_envelopes.get(&p.id)) {
                    obj.insert("zk_envelope".to_string(), serde_json::Value::String(env.clone()));
                }
                v
            })
            .collect();
        serde_json::Value::Array(enriched)
    } else {
        let redacted: Vec<PersonPublicView> = people_steward
            .iter()
            .map(|p| p.redact_for_outer_ring())
            .collect();
        serde_json::to_value(&redacted).map_err(|e| AppError::Internal(e.to_string()))?
    };

    let mut walk_routes = state
        .db
        .list_walk_routes()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut staging_areas = state
        .db
        .list_staging_areas()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if (pack.anonymous_mode || pack.youth_mode) && ring < 3 {
        for r in &mut walk_routes {
            for s in &mut r.stops {
                s.label = format!("Stop #{}", s.order);
                s.address = "[Redacted]".to_string();
                s.lat = pack.map_center_lat;
                s.lng = pack.map_center_lng;
                s.notes = String::new();
            }
        }
        for sa in &mut staging_areas {
            sa.name = "Local Staging Area (Ring 3+ for exact location)".to_string();
            sa.address = "[Redacted]".to_string();
            sa.lat = pack.map_center_lat;
            sa.lng = pack.map_center_lng;
            sa.captain = "Staging Captain".to_string();
        }
        for a in &mut pack.verified_allies {
            a.location = String::new();
        }
        for n in &mut activity_notes {
            if let Some(obj) = n.as_object_mut() {
                obj.insert("lat".to_string(), serde_json::Value::Null);
                obj.insert("lng".to_string(), serde_json::Value::Null);
            }
        }
    }

    let pods = if ring >= 3 {
        state
            .db
            .list_pods()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };
    let marketing_channels = if ring >= 3 {
        state
            .db
            .list_marketing_channels()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };
    let ab_pitches = if ring >= 3 {
        state
            .db
            .list_ab_pitches()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };
    let leader_huddle = if ring >= 3 {
        state
            .db
            .list_leader_messages()
            .map_err(AppError::Internal)?
    } else {
        vec![]
    };
    let pulses = if ring >= 3 {
        state
            .db
            .list_pulses()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };
    let viewer_id = sess
        .as_ref()
        .map(|s| s.person_id.as_str())
        .unwrap_or("anonymous");
    let briefs = if ring >= 3 {
        state
            .db
            .list_ring3_briefs_for_viewer(viewer_id)
            .map_err(AppError::Internal)?
    } else {
        vec![]
    };
    let audit = if ring >= 4 {
        state
            .db
            .list_audit_log()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };

    let zk_members = if ring >= 4 {
        state
            .db
            .list_zk_member_statuses()
            .map_err(AppError::Internal)?
    } else {
        vec![]
    };

    let walk_stop_zk = if ring >= 3 {
        state
            .db
            .list_walk_stop_zk_envelopes()
            .map_err(AppError::Internal)?
    } else {
        HashMap::new()
    };
    let walk_routes_json: serde_json::Value = {
        let mut routes_arr = Vec::with_capacity(walk_routes.len());
        for r in &walk_routes {
            let mut rv = serde_json::to_value(r).unwrap_or(serde_json::Value::Null);
            if ring >= 3 {
                if let Some(stops_arr) = rv.get_mut("stops").and_then(|v| v.as_array_mut()) {
                    for sv in stops_arr {
                        if let Some(sid) = sv.get("id").and_then(|v| v.as_str()).map(String::from) {
                            if let (Some(obj), Some(env)) = (sv.as_object_mut(), walk_stop_zk.get(&sid)) {
                                obj.insert("zk_envelope".to_string(), serde_json::Value::String(env.clone()));
                            }
                        }
                    }
                }
            }
            routes_arr.push(rv);
        }
        serde_json::Value::Array(routes_arr)
    };
    let staging_zk = if ring >= 3 {
        state
            .db
            .list_staging_area_zk_envelopes()
            .map_err(AppError::Internal)?
    } else {
        HashMap::new()
    };
    let staging_json: serde_json::Value = {
        let enriched: Vec<serde_json::Value> = staging_areas
            .iter()
            .map(|sa| {
                let mut v = serde_json::to_value(sa).unwrap_or(serde_json::Value::Null);
                if ring >= 3 {
                    if let (Some(obj), Some(env)) = (v.as_object_mut(), staging_zk.get(&sa.id)) {
                        obj.insert("zk_envelope".to_string(), serde_json::Value::String(env.clone()));
                    }
                }
                v
            })
            .collect();
        serde_json::Value::Array(enriched)
    };
    let pods_json: serde_json::Value = if ring >= 3 {
        let pod_zk = state
            .db
            .list_pod_zk_envelopes()
            .map_err(AppError::Internal)?;
        let enriched: Vec<serde_json::Value> = pods
            .iter()
            .map(|pod| {
                let mut v = serde_json::to_value(pod).unwrap_or(serde_json::Value::Null);
                if let (Some(obj), Some(env)) = (v.as_object_mut(), pod_zk.get(&pod.id)) {
                    obj.insert("zk_envelope".to_string(), serde_json::Value::String(env.clone()));
                }
                v
            })
            .collect();
        serde_json::Value::Array(enriched)
    } else {
        serde_json::Value::Array(vec![])
    };

    Ok(Json(serde_json::json!({
        "session": {
            "authenticated": true,
            "trust_ring": ring,
            "person_id": sess.as_ref().map(|s| s.person_id.as_str()).unwrap_or(""),
            "handle": sess.as_ref().map(|s| s.handle.as_str()).unwrap_or(""),
            "demo_mode": state.demo_mode
        },
        "zk": zk_summary,
        "zk_members": zk_members,
        "pack": pack,
        "campaigns": campaigns,
        "loops": loops,
        "people": people_json,
        "walk_routes": walk_routes_json,
        "staging_areas": staging_json,
        "activity_notes": activity_notes,
        "pods": pods_json,
        "marketing_channels": marketing_channels,
        "ab_pitches": ab_pitches,
        "leader_huddle": leader_huddle,
        "pulses": pulses,
        "ring3_briefs": briefs,
        "audit_log": audit,
        "petitions": state.db.list_petitions(ring >= 3).map_err(AppError::Internal)?,
        "events": state.db.list_events(ring >= 2).map_err(AppError::Internal)?,
        "announcements": state.db.list_announcements(ring).map_err(AppError::Internal)?,
        "sender_configs": if ring >= 3 { state.db.list_sender_configs().map_err(AppError::Internal)? } else { vec![] },
        "broadcasts": if ring >= 3 { state.db.list_broadcasts().map_err(AppError::Internal)? } else { vec![] },
        "opted_out_person_ids": if ring >= 3 { state.db.list_opted_out_person_ids().map_err(AppError::Internal)? } else { vec![] },
        "ladders": if ring >= 3 { state.db.list_ladders().map_err(AppError::Internal)? } else { vec![] },
        "ladder_due": if ring >= 3 { state.db.list_due_ladder_items().map_err(AppError::Internal)? } else { vec![] },
        "canvass_scripts": if ring >= 2 { state.db.list_canvass_scripts().map_err(AppError::Internal)? } else { vec![] },
        "turf_packets": if ring >= 2 { state.db.list_turf_packets_for_member(sess.as_ref().map(|s| s.person_id.as_str()).unwrap_or(""), ring).map_err(AppError::Internal)? } else { vec![] },
        "coalitions": state.db.list_coalitions().map_err(AppError::Internal)?,
        "pledge_goals": state.db.list_pledge_goals().map_err(AppError::Internal)?
    })))
}

// ---------- Steward / Org Controls ----------

#[derive(Deserialize)]
struct SwitchPackReq {
    pack_id: String,
}

async fn switch_pack(
    State(state): State<AppState>,
    MinRing(_s): MinRing<4>,
    Json(req): Json<SwitchPackReq>,
) -> Result<Response, AppError> {
    if !state.demo_mode {
        return Err(AppError::Forbidden(
            "Pack switching is disabled outside demo mode",
        ));
    }
    let Some(pack) = state.db.packs.iter().find(|p| p.id == req.pack_id).cloned() else {
        return Err(AppError::NotFound("Pack not found"));
    };
    state.db.load_pack(&pack).map_err(AppError::BadRequest)?;
    // Issue a fresh Ring 4 session for the newly loaded pack so demo stays signed in
    let token = state
        .db
        .create_demo_session_for_ring(TrustRing::Ring4Steward)
        .map_err(AppError::Internal)?;
    let cookie = build_session_cookie(&token, false);
    let mut resp = Json(serde_json::json!({ "switched_to": pack.id })).into_response();
    if let Ok(val) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, val);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct AnonymousModeReq {
    enabled: bool,
}

async fn set_anonymous_mode(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<AnonymousModeReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let pack = state
        .db
        .set_anonymous_mode(req.enabled, &s.person_id)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "anonymous_mode": pack.anonymous_mode })))
}

#[derive(Deserialize)]
struct AddPublicFeedReq {
    label: String,
    kind: String,
    url: String,
}

async fn add_public_safety_feed(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    Json(req): Json<AddPublicFeedReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("label", &req.label, 120)?;
    validate_len("kind", &req.kind, 40)?;
    validate_public_feed_url(&req.url).map_err(|e| AppError::BadRequest(e.to_string()))?;
    let feed = state
        .db
        .add_public_safety_feed(&req.label, &req.kind, &req.url)
        .map_err(AppError::Internal)?;
    Ok(Json(
        serde_json::to_value(feed).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct CreatePodReq {
    #[serde(default)]
    id: Option<String>,
    name: String,
    focus_area: String,
    #[serde(default)]
    lead: String,
    hosting_mode: String,
    status: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn create_pod(
    State(state): State<AppState>,
    MinRing(_s): MinRing<4>,
    Json(req): Json<CreatePodReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("name", &req.name, 100)?;
    validate_len("focus_area", &req.focus_area, 150)?;
    validate_len("lead", &req.lead, 64)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let pod = state
        .db
        .add_pod_with_zk(
            req.id.as_deref(),
            &req.name,
            &req.focus_area,
            &req.lead,
            &req.hosting_mode,
            &req.status,
            req.zk_envelope.as_deref(),
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(pod).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct PodMemberReq {
    #[serde(default)]
    member: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn add_pod_member(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PodMemberReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("member", &req.member, 64)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let pod = state
        .db
        .add_pod_member_with_zk(&id, &req.member, req.zk_envelope.as_deref())
        .map_err(AppError::BadRequest)?
        .ok_or(AppError::NotFound("Pod not found"))?;
    Ok(Json(
        serde_json::to_value(pod).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

async fn remove_pod_member(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PodMemberReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("member", &req.member, 64)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let pod = state
        .db
        .remove_pod_member_with_zk(&id, &req.member, req.zk_envelope.as_deref())
        .map_err(AppError::BadRequest)?
        .ok_or(AppError::NotFound("Pod not found"))?;
    Ok(Json(
        serde_json::to_value(pod).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct LeaderHuddleReq {
    #[serde(default)]
    msg_id: Option<String>,
    #[serde(default)]
    pod_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn post_leader_huddle(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<LeaderHuddleReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let body = req.body.trim();
    if body.is_empty() && req.zk_envelope.is_none() {
        return Err(AppError::BadRequest("Message body cannot be empty".into()));
    }
    validate_len("body", body, 2000)?;
    validate_len("pod_name", &req.pod_name, 80)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let role = if s.ring == TrustRing::Ring4Steward {
        "Org Leader"
    } else {
        "Pod Leader"
    };
    let pod = if req.pod_name.trim().is_empty() {
        "All Pods"
    } else {
        req.pod_name.trim()
    };
    let msg = state
        .db
        .add_leader_message_with_zk(
            req.msg_id.as_deref(),
            &s.handle,
            role,
            pod,
            body,
            req.zk_envelope.as_deref(),
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(msg).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct CreateCampaignReq {
    title: String,
    target_name: String,
    target_kind: TargetKind,
    goal_sentence: String,
    anonymous_locked: bool,
}

async fn create_campaign(
    State(state): State<AppState>,
    MinRing(_s): MinRing<4>,
    Json(req): Json<CreateCampaignReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 150)?;
    validate_len("target_name", &req.target_name, 150)?;
    validate_len("goal_sentence", &req.goal_sentence, 500)?;
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    validate_target_for_mode(pack.org_mode, req.target_kind)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    validate_c3_text_nonpartisan(pack.org_mode, &req.title)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    validate_c3_text_nonpartisan(pack.org_mode, &req.target_name)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    validate_c3_text_nonpartisan(pack.org_mode, &req.goal_sentence)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    let camp = state
        .db
        .add_campaign(
            &req.title,
            &pack.place,
            &req.target_name,
            req.target_kind,
            &req.goal_sentence,
            req.anonymous_locked,
        )
        .map_err(AppError::Internal)?;
    Ok(Json(
        serde_json::to_value(camp).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct ChannelHitReq {
    is_referral: bool,
}

async fn hit_channel(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ChannelHitReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .record_channel_hit(&id, req.is_referral)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct PitchRecordReq {
    converted: bool,
}

async fn record_pitch(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PitchRecordReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .record_pitch_result(&id, req.converted)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------- News Radar (Non-blocking, Cached, Hardened RSS) ----------

#[derive(Clone, Serialize)]
pub struct NewsItem {
    title: String,
    link: String,
    published: String,
    source: String,
    scope: String,
    source_type: String,
    ai_takeaway: String,
}

#[derive(Deserialize)]
struct NewsRadarQuery {
    scope: Option<String>,
    q: Option<String>,
}

/// Decode XML entities in a single pass (`&amp;` last to prevent double-decoding).
fn decode_xml_entities(s: &str) -> String {
    s.replace("<![CDATA[", "")
        .replace("]]>", "")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

fn extract_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(decode_xml_entities(&block[start..end]))
}

fn parse_rss_items(xml: &str, source_label: &str, scope: &str) -> Vec<NewsItem> {
    let mut items = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item>") {
        let after_start = &rest[start + 6..];
        let Some(end) = after_start.find("</item>") else {
            break;
        };
        let block = &after_start[..end];
        let title = extract_tag(block, "title").unwrap_or_default();
        let link = extract_tag(block, "link").unwrap_or_default();
        let published = extract_tag(block, "pubDate").unwrap_or_else(|| "Today".into());
        // Only accept public https:// links from external RSS
        if !title.is_empty() && validate_public_feed_url(&link).is_ok() {
            items.push(NewsItem {
                title,
                link,
                published,
                source: source_label.to_string(),
                scope: scope.to_string(),
                source_type: "live_rss".to_string(),
                ai_takeaway: String::new(),
            });
        }
        rest = &after_start[end + 7..];
        if items.len() >= 6 {
            break;
        }
    }
    items
}

async fn fetch_cached_national_rss(state: &AppState) -> Vec<NewsItem> {
    {
        let cache = state.news_cache.read().unwrap_or_else(|p| p.into_inner());
        if let Some((ts, ref cached)) = *cache {
            if Instant::now().duration_since(ts) < NEWS_CACHE_TTL {
                return cached.clone();
            }
        }
    }
    // Offload blocking curl to Tokio's blocking thread pool with strict HTTPS-only & size limits
    let fetched = tokio::task::spawn_blocking(|| {
        let curl_bin = if Path::new("/usr/bin/curl").exists() {
            "/usr/bin/curl"
        } else {
            "curl"
        };
        let out = std::process::Command::new(curl_bin)
            .env_remove("POD_MASTER_KEY_B64")
            .args([
                "-q",
                "-sf",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-redirs",
                "2",
                "--max-filesize",
                "524288",
                "--globoff",
                "--max-time",
                "3",
                "https://feeds.npr.org/1001/rss.xml",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let xml = String::from_utf8_lossy(&out.stdout);
        Some(parse_rss_items(&xml, "NPR National News", "national"))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();

    let mut cache = state.news_cache.write().unwrap_or_else(|p| p.into_inner());
    *cache = Some((Instant::now(), fetched.clone()));
    fetched
}

async fn news_radar(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    Query(q): Query<NewsRadarQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    state.check_rate_limit("news_radar", &s.person_id, 30)?;
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let scope_filter = q.scope.as_deref().unwrap_or("all");
    let topic_q = q.q.as_deref().unwrap_or("").trim().to_lowercase();
    let target_name = pack
        .targets
        .first()
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "local board".into());
    let first_camp = pack
        .sample_campaigns
        .first()
        .map(|c| c.title.clone())
        .unwrap_or_else(|| pack.name.clone());

    let mut items: Vec<NewsItem> = Vec::new();
    let mut live_rss_count = 0usize;

    items.push(NewsItem {
        title: format!(
            "{}: Upcoming {} public comment & agenda watch",
            pack.place, target_name
        ),
        link: "https://news.google.com/search?q=".to_string() + &pack.place.replace(' ', "+"),
        published: "Local Watch".into(),
        source: format!("{} Civic Desk", pack.place),
        scope: "local".into(),
        source_type: "local_civic_brief".into(),
        ai_takeaway: format!(
            "Why it matters: Connects directly to {}. Suggested push: invite 3 neighbors to sign the speaker list and stick to a clear 3-minute ask.",
            first_camp
        ),
    });

    if scope_filter != "local" {
        let mut parsed = fetch_cached_national_rss(&state).await;
        live_rss_count = parsed.len();
        for it in &mut parsed {
            it.ai_takeaway = format!(
                "Why it matters: National policy context for {}. Nonpartisan frame: ask how {} can protect local residents without mentioning candidates.",
                pack.place, target_name
            );
        }
        items.extend(parsed);
    }

    if scope_filter == "local" {
        items.retain(|i| i.scope == "local");
    } else if scope_filter == "national" {
        items.retain(|i| i.scope == "national");
    }
    if !topic_q.is_empty() {
        items.retain(|i| {
            i.title.to_lowercase().contains(&topic_q)
                || i.ai_takeaway.to_lowercase().contains(&topic_q)
        });
    }

    Ok(Json(serde_json::json!({
        "items": items,
        "live_rss_count": live_rss_count,
        "pack_place": pack.place
    })))
}

// ---------- Check-In & People ----------

#[derive(Deserialize)]
struct CheckinReq {
    #[serde(default)]
    person_id: Option<String>,
    #[serde(default)]
    handle: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    district: String,
    stance: Stance,
    #[serde(default)]
    role_tag: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn checkin(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<CheckinReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let client = client_key_from_headers(&headers);
    state.check_rate_limit("checkin", &client, 30)?;
    validate_len("handle", &req.handle, 64)?;
    validate_len("contact", &req.contact, 120)?;
    validate_len("district", &req.district, 64)?;
    validate_len("role_tag", &req.role_tag, 32)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 4096)?;
    }

    let (id, stored_handle) = state
        .db
        .add_checkin_with_zk(
            req.person_id.as_deref(),
            &req.handle,
            &req.contact,
            &req.district,
            req.stance,
            &req.role_tag,
            req.zk_envelope.as_deref(),
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({
        "id": id,
        "handle": stored_handle,
        "trust_ring": 1
    })))
}

#[derive(Deserialize)]
struct StanceReq {
    stance: Stance,
}

async fn update_stance(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<StanceReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .update_person_stance(&id, req.stance)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RingReq {
    new_ring: u8,
}

async fn update_ring(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<RingReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let target_ring = TrustRing::try_from(req.new_ring)
        .map_err(|_| AppError::BadRequest("Invalid trust ring (must be 1..=4)".into()))?;
    state
        .db
        .update_person_ring(&id, target_ring, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct InviteReq {
    target_ring: u8,
}

async fn create_invite(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    Json(req): Json<InviteReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let target_ring = TrustRing::try_from(req.target_ring)
        .map_err(|_| AppError::BadRequest("Invalid target ring (2..=4)".into()))?;
    if target_ring < TrustRing::Ring2Vouched {
        return Err(AppError::BadRequest("Invite target ring must be 2..=4".into()));
    }
    let (code, expires_at) = state
        .db
        .create_single_use_invite(target_ring, &s.person_id, s.ring)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "code": code, "expires_at": expires_at })))
}

// ---------- Loops, Walks, Staging, Notes ----------

#[derive(Deserialize)]
struct RailroadReq {
    title: String,
    ask: String,
    #[serde(default)]
    owner: String,
}

async fn launch_railroad(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<RailroadReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 150)?;
    validate_len("ask", &req.ask, 500)?;
    let owner = if req.owner.trim().is_empty() {
        s.handle.as_str()
    } else {
        req.owner.trim()
    };
    let next = state
        .db
        .launch_railroad_loop(&req.title, &req.ask, owner)
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(next).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

async fn twist_loop(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    AxumPath(id): AxumPath<String>,
    Json(input): Json<MobiusTwistInput>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("asked", &input.asked, 500)?;
    validate_len("target_response", &input.target_response, 500)?;
    validate_len("learned", &input.learned, 500)?;
    let next = state
        .db
        .twist_close_loop(&id, &input)
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(next).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct AddStopReq {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    label: String,
    #[serde(default)]
    address: String,
    lat: f64,
    lng: f64,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn add_walk_stop(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(route_id): AxumPath<String>,
    Json(req): Json<AddStopReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("label", &req.label, 120)?;
    validate_len("address", &req.address, 200)?;
    validate_len("notes", &req.notes, 500)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let stop = state
        .db
        .add_walk_stop_with_zk(
            &route_id,
            req.id.as_deref(),
            &req.label,
            &req.address,
            req.lat,
            req.lng,
            &req.notes,
            req.zk_envelope.as_deref(),
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(stop).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

async fn update_walk_stop_stance(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath((_route_id, stop_id)): AxumPath<(String, String)>,
    Json(req): Json<StanceReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .update_walk_stop_stance(&stop_id, req.stance)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn optimize_walk_route(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(route_id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let stops = state
        .db
        .optimize_walk_route(&route_id)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "ok": true, "stops": stops })))
}

#[derive(Deserialize)]
struct MoveStopReq {
    delta: i32,
}

async fn move_walk_stop(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath((route_id, stop_id)): AxumPath<(String, String)>,
    Json(req): Json<MoveStopReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .reorder_walk_stop(&route_id, &stop_id, req.delta)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct AddStagingReq {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: String,
    lat: f64,
    lng: f64,
    hours: String,
    #[serde(default)]
    supplies: String,
    #[serde(default)]
    captain: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn add_staging_area(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<AddStagingReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("name", &req.name, 120)?;
    validate_len("address", &req.address, 200)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let sa_id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty() && v.len() <= 64)
        .map(String::from)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let sa = StagingArea {
        id: sa_id,
        name: req.name.trim().to_string(),
        address: req.address.trim().to_string(),
        lat: req.lat,
        lng: req.lng,
        hours: req.hours.trim().to_string(),
        supplies: req.supplies.trim().to_string(),
        captain: if req.captain.trim().is_empty() {
            s.handle
        } else {
            req.captain.trim().to_string()
        },
    };
    let saved = state
        .db
        .add_staging_area_with_zk(sa, req.zk_envelope.as_deref())
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(saved).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct AddNoteReq {
    #[serde(default)]
    id: Option<String>,
    category: String,
    #[serde(default)]
    message: String,
    lat: Option<f64>,
    lng: Option<f64>,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn add_activity_note(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    Json(req): Json<AddNoteReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let msg = req.message.trim();
    if msg.is_empty() && req.zk_envelope.is_none() {
        return Err(AppError::BadRequest("Message cannot be empty".into()));
    }
    validate_len("category", &req.category, 32)?;
    validate_len("message", msg, 500)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let id = state
        .db
        .add_activity_note_with_zk(
            req.id.as_deref(),
            &req.category,
            msg,
            &s.handle,
            req.lat,
            req.lng,
            &s.person_id,
            req.zk_envelope.as_deref(),
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

async fn resolve_activity_note(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    AxumPath(note_id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .resolve_activity_note(&note_id)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

// ---------- AI Coach (Task-Level Ring Enforcement + Youth Mode Guard) ----------

#[derive(Deserialize)]
struct AiAssistReq {
    side: ai::AiSide,
    task: ai::AiTask,
    prompt: String,
}

async fn ai_assist(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    Json(req): Json<AiAssistReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state.check_rate_limit("ai_assist", &s.person_id, 30)?;
    validate_len("prompt", &req.prompt, 2000)?;

    // Enforce minimum ring per task (cannot bypass by passing side: volunteer)
    let required = req.task.min_ring();
    if s.ring < required || (req.side == ai::AiSide::Organizer && s.ring < TrustRing::Ring3Core) {
        return Err(AppError::Forbidden(
            "Organizer AI tasks require Ring 3 Core or Ring 4 Steward session",
        ));
    }

    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    if pack.youth_mode && s.ring < TrustRing::Ring3Core && !req.prompt.trim().is_empty() {
        return Err(AppError::Forbidden(
            "Youth Mode disables free-text AI prompts for Ring 1/2 accounts",
        ));
    }

    let loops = state
        .db
        .list_loops()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let people = if s.ring >= TrustRing::Ring3Core {
        state.db.list_people_steward().map_err(AppError::Internal)?
    } else {
        vec![]
    };
    let routes = if s.ring >= TrustRing::Ring3Core {
        state
            .db
            .list_walk_routes()
            .map_err(|e| AppError::Internal(e.to_string()))?
    } else {
        vec![]
    };
    let testimonies = state
        .db
        .testimonies_count()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let resp = ai::run_ai_coach(
        req.side,
        req.task,
        &req.prompt,
        ai::AiContext {
            pack: &pack,
            loops: &loops,
            people: &people,
            routes: &routes,
            testimonies_logged: testimonies,
        },
    )
    .await;
    Ok(Json(
        serde_json::to_value(resp).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

// ---------- Pulse, Testimony, Export, Split-Key, Ring 3 Briefs ----------

#[derive(Deserialize)]
struct PulseReq {
    workload: u8,
    readiness: u8,
    rest_switch: bool,
    need_backup: bool,
}

async fn submit_pulse(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    Json(req): Json<PulseReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let p = PulseCheckin {
        id: uuid::Uuid::new_v4().to_string(),
        person_handle: s.handle,
        workload: req.workload,
        readiness: req.readiness,
        rest_switch: req.rest_switch,
        need_backup: req.need_backup,
        created_at: Utc::now().to_rfc3339(),
    };
    state
        .db
        .add_pulse(&p, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn log_testimony(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
) -> Result<Json<serde_json::Value>, AppError> {
    let count = state
        .db
        .log_testimony(&s.person_id)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "testimonies_logged": count })))
}

async fn request_export(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (approvals, unlocked, download_token) = state
        .db
        .request_export_approval(&s.person_id)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({
        "approvals": approvals,
        "unlocked": unlocked,
        "download_token": download_token
    })))
}

#[derive(Deserialize)]
struct ExportDownloadQuery {
    token: String,
}

async fn download_export(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Query(q): Query<ExportDownloadQuery>,
) -> Result<Response, AppError> {
    let bundle = state
        .db
        .consume_export_grant_and_build_bundle(&s.person_id, &q.token)
        .map_err(AppError::BadRequest)?;
    let body = serde_json::to_string_pretty(&bundle).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut resp = (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        body,
    )
        .into_response();
    let filename = format!(
        "attachment; filename=\"grassroots-pod-export-{}.json\"",
        Utc::now().format("%Y-%m-%d")
    );
    if let Ok(val) = HeaderValue::from_str(&filename) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, val);
    }
    Ok(resp)
}

#[derive(Deserialize)]
struct ImportPeopleBatchReq {
    rows: Vec<db::ImportPersonRow>,
}

async fn import_people_batch(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ImportPeopleBatchReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state.check_rate_limit("import_people", &s.person_id, 20)?;
    let count = state
        .db
        .import_people_batch(&s.person_id, &req.rows)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true, "imported": count })))
}

#[derive(Deserialize)]
struct ZkSetupReq {
    org_pk: String,
    device_pk: String,
    wrapped_org_sk: String,
}

async fn zk_setup(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ZkSetupReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("org_pk", &req.org_pk, 256)?;
    validate_len("device_pk", &req.device_pk, 256)?;
    validate_len("wrapped_org_sk", &req.wrapped_org_sk, 2048)?;
    let summary = state
        .db
        .setup_zk_org(&s.person_id, &req.org_pk, &req.device_pk, &req.wrapped_org_sk)
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(summary).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

#[derive(Deserialize)]
struct ZkDeviceKeyReq {
    device_pk: String,
}

async fn zk_register_device_key(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<ZkDeviceKeyReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("device_pk", &req.device_pk, 256)?;
    state
        .db
        .register_zk_device_key(&s.person_id, &req.device_pk)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ZkWrapMemberReq {
    target_person_id: String,
    wrapped_org_sk: String,
}

async fn zk_wrap_for_member(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ZkWrapMemberReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("target_person_id", &req.target_person_id, 64)?;
    validate_len("wrapped_org_sk", &req.wrapped_org_sk, 2048)?;
    state
        .db
        .wrap_zk_for_member(&s.person_id, &req.target_person_id, &req.wrapped_org_sk)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn zk_my_wrap(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
) -> Result<Json<serde_json::Value>, AppError> {
    let payload = state
        .db
        .get_my_zk_wrap(&s.person_id)
        .map_err(AppError::Internal)?;
    Ok(Json(payload))
}

#[derive(Deserialize)]
struct ZkRotateRequestReq {
    new_org_pk: String,
}

async fn zk_rotate_request(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ZkRotateRequestReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("new_org_pk", &req.new_org_pk, 256)?;
    let out = state
        .db
        .request_zk_key_rotation(&s.person_id, &req.new_org_pk)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ZkRotateWrapEntry {
    person_id: String,
    wrapped_org_sk: String,
}

#[derive(Deserialize)]
struct ZkRotateCommitReq {
    new_org_pk: String,
    wraps: Vec<ZkRotateWrapEntry>,
}

async fn zk_rotate_commit(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ZkRotateCommitReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("new_org_pk", &req.new_org_pk, 256)?;
    let pairs: Vec<(String, String)> = req
        .wraps
        .into_iter()
        .take(50)
        .map(|w| (w.person_id, w.wrapped_org_sk))
        .collect();
    let summary = state
        .db
        .commit_zk_key_rotation(&s.person_id, &req.new_org_pk, &pairs)
        .map_err(AppError::BadRequest)?;
    Ok(Json(
        serde_json::to_value(summary).map_err(|e| AppError::Internal(e.to_string()))?,
    ))
}

// ---------- Phase 1: Petitions, Write-to-Board, Events, Shifts & Zero-PII .ics ----------

#[derive(Deserialize)]
struct CreatePetitionReq {
    title: String,
    target_name: String,
    #[serde(default)]
    target_email: String,
    demand_body: String,
    #[serde(default = "default_goal")]
    goal_signatures: u32,
    #[serde(default)]
    letter_mode: bool,
}

fn default_goal() -> u32 {
    100
}

async fn create_petition(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<CreatePetitionReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    if req.title.trim().is_empty() || req.demand_body.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Petition title and demand cannot be empty".into(),
        ));
    }
    validate_len("title", &req.title, 160)?;
    validate_len("target_name", &req.target_name, 140)?;
    validate_len("target_email", &req.target_email, 140)?;
    validate_len("demand_body", &req.demand_body, 2000)?;
    let pet = state
        .db
        .create_petition(
            &req.title,
            &req.target_name,
            &req.target_email,
            &req.demand_body,
            req.goal_signatures,
            req.letter_mode,
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(pet))
}

#[derive(Deserialize)]
struct SignPetitionReq {
    #[serde(default)]
    sig_id: Option<String>,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    zip_or_district: String,
    #[serde(default)]
    comment_text: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    zk_envelope: Option<String>,
    #[serde(default)]
    dedup_hash: Option<String>,
}

async fn sign_petition(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    AxumPath(petition_id): AxumPath<String>,
    Json(req): Json<SignPetitionReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let client = client_key_from_headers(&headers);
    state.check_rate_limit("petition_sign", &client, 30)?;
    validate_len("display_name", &req.display_name, 80)?;
    validate_len("zip_or_district", &req.zip_or_district, 64)?;
    validate_len("comment_text", &req.comment_text, 1000)?;
    validate_len("contact", &req.contact, 120)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 4096)?;
    }
    if let Some(ref dh) = req.dedup_hash {
        validate_len("dedup_hash", dh, 128)?;
    }
    let out = state
        .db
        .sign_petition_with_dedup(
            &petition_id,
            req.sig_id.as_deref(),
            &req.display_name,
            &req.zip_or_district,
            &req.comment_text,
            &req.contact,
            req.zk_envelope.as_deref(),
            req.dedup_hash.as_deref(),
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn print_petition_packet(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    AxumPath(petition_id): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let pets = state.db.list_petitions(true).map_err(AppError::Internal)?;
    let Some(pet) = pets.into_iter().find(|p| p["id"] == petition_id) else {
        return Err(AppError::NotFound("Petition not found"));
    };
    let rows: Vec<PetitionPacketRow> = pet["signatures"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|s| PetitionPacketRow {
                    display_name: s["display_name"].as_str().unwrap_or("Supporter").to_string(),
                    zip_or_district: s["zip_or_district"].as_str().unwrap_or("").to_string(),
                    comment_text: s["comment_text"].as_str().unwrap_or("").to_string(),
                    signed_at: s["created_at"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(10)
                        .collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    let total = pet["signature_count"].as_u64().unwrap_or(rows.len() as u64) as usize;
    Ok(Html(render_petition_packet_html(
        &pack,
        pet["title"].as_str().unwrap_or("Petition"),
        pet["target_name"].as_str().unwrap_or("Decision Board"),
        pet["demand_body"].as_str().unwrap_or(""),
        total,
        &rows,
    )))
}

#[derive(Deserialize)]
struct ShiftInput {
    label: String,
    start_time: String,
    end_time: String,
    #[serde(default = "default_shift_cap")]
    capacity: u32,
}

fn default_shift_cap() -> u32 {
    15
}

#[derive(Deserialize)]
struct CreateEventReq {
    #[serde(default)]
    id: Option<String>,
    title: String,
    #[serde(default)]
    description: String,
    event_date: String,
    neighborhood: String,
    #[serde(default)]
    exact_address: String,
    #[serde(default)]
    exact_address_zk: Option<String>,
    shifts: Vec<ShiftInput>,
}

async fn create_event(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<CreateEventReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    if req.title.trim().is_empty() {
        return Err(AppError::BadRequest("Event title cannot be empty".into()));
    }
    validate_len("title", &req.title, 160)?;
    validate_len("description", &req.description, 1500)?;
    validate_len("neighborhood", &req.neighborhood, 120)?;
    validate_len("exact_address", &req.exact_address, 200)?;
    if let Some(ref env) = req.exact_address_zk {
        validate_len("exact_address_zk", env, 4096)?;
    }
    let shifts: Vec<(String, String, String, u32)> = req
        .shifts
        .into_iter()
        .take(12)
        .map(|sh| (sh.label, sh.start_time, sh.end_time, sh.capacity))
        .collect();
    let ev = state
        .db
        .create_event_with_shifts_zk(
            req.id.as_deref(),
            &req.title,
            &req.description,
            &req.event_date,
            &req.neighborhood,
            &req.exact_address,
            req.exact_address_zk.as_deref(),
            &shifts,
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(ev))
}

// ---------- Milestone 2: BYO-Sender Broadcasts, Zero-PII Feed & Opaque Unsubscribe ----------

#[derive(Deserialize)]
struct SaveSenderConfigReq {
    #[serde(default)]
    id: Option<String>,
    provider: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    config_json: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn save_sender_config(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<SaveSenderConfigReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("provider", &req.provider, 32)?;
    validate_len("label", &req.label, 80)?;
    validate_len("config_json", &req.config_json, 4096)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    let out = state
        .db
        .save_sender_config(
            req.id.as_deref(),
            &req.provider,
            &req.label,
            &req.config_json,
            req.zk_envelope.as_deref(),
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct CreateAnnouncementReq {
    title: String,
    body: String,
    #[serde(default = "default_ann_ring")]
    audience_ring: u8,
}

fn default_ann_ring() -> u8 {
    1
}

async fn list_announcements(
    State(state): State<AppState>,
    OptionalSession(sess): OptionalSession,
) -> Result<Json<serde_json::Value>, AppError> {
    let ring = sess.map(|s| s.ring as u8).unwrap_or(1);
    let items = state
        .db
        .list_announcements(ring)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "announcements": items })))
}

async fn create_announcement(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<CreateAnnouncementReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    if req.title.trim().is_empty() || req.body.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Announcement title and body cannot be empty".into(),
        ));
    }
    validate_len("title", &req.title, 160)?;
    validate_len("body", &req.body, 2000)?;
    let item = state
        .db
        .create_announcement(&req.title, &req.body, req.audience_ring, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(item))
}

async fn announcements_rss(State(state): State<AppState>) -> Result<Response, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let items = state.db.list_announcements(1).map_err(AppError::Internal)?;
    let esc_xml = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    };
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\">\n<channel>\n<title>{}</title>\n<description>Zero-PII Public Announcements</description>\n",
        esc_xml(&pack.name)
    );
    for it in items {
        let title = it["title"].as_str().unwrap_or("");
        let body = it["body"].as_str().unwrap_or("");
        let id = it["id"].as_str().unwrap_or("");
        let created = it["created_at"].as_str().unwrap_or("");
        xml.push_str(&format!(
            "<item><title>{}</title><description>{}</description><guid isPermaLink=\"false\">{}</guid><pubDate>{}</pubDate></item>\n",
            esc_xml(title),
            esc_xml(body),
            esc_xml(id),
            esc_xml(created)
        ));
    }
    xml.push_str("</channel>\n</rss>\n");
    Ok((
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        xml,
    )
        .into_response())
}

#[derive(Deserialize)]
struct BroadcastRecipient {
    person_id: String,
    destination: String,
}

#[derive(Deserialize)]
struct DispatchBroadcastReq {
    channel: String,
    provider: String,
    subject: String,
    body: String,
    #[serde(default)]
    segment_label: String,
    #[serde(default)]
    dry_run: bool,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    account_sid: String,
    #[serde(default)]
    from_addr: String,
    #[serde(default)]
    recipients: Vec<BroadcastRecipient>,
}

fn is_valid_twilio_sid(sid: &str) -> bool {
    sid.len() == 34 && sid.starts_with("AC") && sid[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

async fn send_via_byo_provider(
    provider: &str,
    api_key: &str,
    account_sid: &str,
    from_addr: &str,
    to_addr: &str,
    subject: &str,
    body_text: &str,
) -> Result<(), String> {
    let prov = provider.to_string();
    let key = zeroize::Zeroizing::new(api_key.trim().to_string());
    let sid = account_sid.trim().to_string();
    let from = from_addr.trim().to_string();
    let to = to_addr.trim().to_string();
    let subj = subject.trim().to_string();
    let body = body_text.to_string();

    tokio::task::spawn_blocking(move || {
        let curl_bin = if Path::new("/usr/bin/curl").exists() {
            "/usr/bin/curl"
        } else {
            "curl"
        };
        let (url, cfg_lines, payload) = match prov.as_str() {
            "resend" => {
                let json = serde_json::json!({
                    "from": from,
                    "to": [to],
                    "subject": subj,
                    "text": body
                })
                .to_string();
                let cfg = format!(
                    "header = \"Authorization: Bearer {}\"\nheader = \"Content-Type: application/json\"\n",
                    key.as_str().replace('"', "")
                );
                ("https://api.resend.com/emails".to_string(), cfg, json)
            }
            "postmark" => {
                let json = serde_json::json!({
                    "From": from,
                    "To": to,
                    "Subject": subj,
                    "TextBody": body
                })
                .to_string();
                let cfg = format!(
                    "header = \"X-Postmark-Server-Token: {}\"\nheader = \"Content-Type: application/json\"\n",
                    key.as_str().replace('"', "")
                );
                ("https://api.postmarkapp.com/email".to_string(), cfg, json)
            }
            "twilio" => {
                if !is_valid_twilio_sid(&sid) {
                    return Err("Invalid Twilio Account SID".to_string());
                }
                let url = format!(
                    "https://api.twilio.com/2010-04-01/Accounts/{sid}/Messages.json"
                );
                let form = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("From", &from)
                    .append_pair("To", &to)
                    .append_pair("Body", &body)
                    .finish();
                let cfg = format!("user = \"{}:{}\"\n", sid, key.as_str().replace('"', ""));
                (url, cfg, form)
            }
            _ => return Err("Unsupported sender provider".to_string()),
        };

        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new(curl_bin)
            .args(["-sS", "--fail-with-body", "--max-time", "10", "--config", "-", "--data-binary", "@-", &url])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to invoke curl: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let combined = format!("{cfg_lines}data = {}\n", serde_json::to_string(&payload).unwrap_or_default());
            let _ = stdin.write_all(combined.as_bytes());
        }
        let output = child.wait_with_output().map_err(|e| format!("curl wait failed: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!("Provider HTTP error (status {})", output.status.code().unwrap_or(-1)))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn dispatch_broadcast(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<DispatchBroadcastReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    state.check_rate_limit("broadcast_dispatch", &s.person_id, 20)?;
    let channel = req.channel.trim().to_ascii_lowercase();
    let provider = req.provider.trim().to_ascii_lowercase();
    if !matches!(channel.as_str(), "email" | "sms" | "announcement") {
        return Err(AppError::BadRequest(
            "Channel must be email, sms, or announcement".into(),
        ));
    }
    if req.subject.trim().is_empty() || req.body.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Broadcast subject and body cannot be empty".into(),
        ));
    }
    validate_len("subject", &req.subject, 180)?;
    validate_len("body", &req.body, 4000)?;
    validate_len("segment_label", &req.segment_label, 120)?;

    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    core_domain::validate_c3_text_nonpartisan(pack.org_mode, &req.subject)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    core_domain::validate_c3_text_nonpartisan(pack.org_mode, &req.body)
        .map_err(|e| AppError::BadRequest(e.to_string()))?;

    if (pack.anonymous_mode || pack.youth_mode) && channel != "announcement" {
        return Err(AppError::BadRequest(
            "Anonymous/Youth Mode only permits Zero-PII Announcements (email and SMS are disabled)".into(),
        ));
    }

    if channel == "announcement" {
        let ann = state
            .db
            .create_announcement(&req.subject, &req.body, 1, &s.person_id)
            .map_err(AppError::BadRequest)?;
        let summary = state
            .db
            .record_broadcast(
                "announcement",
                "zero_pii_feed",
                &req.subject,
                if req.segment_label.trim().is_empty() { "All Public" } else { &req.segment_label },
                0,
                1,
                0,
                false,
                &s.person_id,
            )
            .map_err(AppError::Internal)?;
        return Ok(Json(serde_json::json!({
            "ok": true,
            "announcement": ann,
            "broadcast": summary
        })));
    }

    if !matches!(provider.as_str(), "resend" | "postmark" | "twilio") {
        return Err(AppError::BadRequest(
            "Provider must be resend, postmark, or twilio for email/sms".into(),
        ));
    }
    if !req.dry_run && (req.api_key.trim().is_empty() || req.from_addr.trim().is_empty()) {
        return Err(AppError::BadRequest(
            "Your own sender API key and From address/number are required to send live".into(),
        ));
    }

    let opted_out: std::collections::HashSet<String> = state
        .db
        .list_opted_out_person_ids()
        .map_err(AppError::Internal)?
        .into_iter()
        .collect();

    let mut eligible = Vec::new();
    let mut skipped_opted_out = 0u32;
    for r in req.recipients.into_iter().take(500) {
        if opted_out.contains(&r.person_id) {
            skipped_opted_out += 1;
            continue;
        }
        if !r.destination.trim().is_empty() {
            eligible.push(r);
        }
    }

    let mut sample_unsub_path = String::new();
    let mut sent_count = 0u32;
    let mut failed_count = 0u32;
    for r in &eligible {
        let tok = state
            .db
            .ensure_unsub_token(&r.person_id)
            .map_err(AppError::Internal)?;
        let unsub_path = format!("/u/{tok}");
        if sample_unsub_path.is_empty() {
            sample_unsub_path = unsub_path.clone();
        }
        if !req.dry_run {
            let full_body = format!("{}\n\n---\nUnsubscribe / STOP: {}", req.body.trim(), unsub_path);
            match send_via_byo_provider(
                &provider,
                &req.api_key,
                &req.account_sid,
                &req.from_addr,
                &r.destination,
                &req.subject,
                &full_body,
            )
            .await
            {
                Ok(()) => sent_count += 1,
                Err(_) => failed_count += 1,
            }
        }
    }

    let summary = state
        .db
        .record_broadcast(
            &channel,
            &provider,
            &req.subject,
            &req.segment_label,
            eligible.len() as u32,
            sent_count,
            failed_count,
            req.dry_run,
            &s.person_id,
        )
        .map_err(AppError::Internal)?;

    Ok(Json(serde_json::json!({
        "ok": true,
        "dry_run": req.dry_run,
        "eligible_count": eligible.len(),
        "skipped_opted_out": skipped_opted_out,
        "sent_count": sent_count,
        "failed_count": failed_count,
        "sample_unsub_path": sample_unsub_path,
        "broadcast": summary
    })))
}

async fn unsubscribe_page(
    State(state): State<AppState>,
    AxumPath(token): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let ok = state
        .db
        .opt_out_by_token(&token)
        .map_err(AppError::Internal)?;
    let msg = if ok {
        "You are unsubscribed. This pod has marked your opaque ID as opted out—your email or phone was never pooled."
    } else {
        "Invalid or expired unsubscribe link."
    };
    Ok(Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>Unsubscribe</title><style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:540px;margin:48px auto;padding:0 20px;line-height:1.5;color:#111}}div.card{{border:1px solid #d1d5db;border-radius:12px;padding:22px;background:#f9fafb}}</style></head><body><div class='card'><h2>Unsubscribe Status</h2><p>{msg}</p></div></body></html>"
    )))
}

async fn unsubscribe_api(
    State(state): State<AppState>,
    AxumPath(token): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let ok = state
        .db
        .opt_out_by_token(&token)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "opted_out": ok })))
}

#[derive(Deserialize)]
struct ShiftRsvpReq {
    #[serde(default)]
    rsvp_id: Option<String>,
    #[serde(default)]
    display_handle: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    zk_envelope: Option<String>,
    #[serde(default)]
    allow_waitlist: bool,
}

async fn rsvp_shift(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    AxumPath(shift_id): AxumPath<String>,
    Json(req): Json<ShiftRsvpReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let client = client_key_from_headers(&headers);
    state.check_rate_limit("shift_rsvp", &client, 30)?;
    validate_len("display_handle", &req.display_handle, 80)?;
    validate_len("contact", &req.contact, 120)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 4096)?;
    }
    let out = state
        .db
        .rsvp_for_shift_with_waitlist(
            &shift_id,
            req.rsvp_id.as_deref(),
            &req.display_handle,
            &req.contact,
            req.zk_envelope.as_deref(),
            req.allow_waitlist,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

// ---------- Milestone 3: Public Petition & Event Pages, Waitlist & Opaque Self-Cancel ----------

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

async fn public_petition_page(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let Some(pet) = state.db.get_petition_by_slug(&slug).map_err(AppError::Internal)? else {
        return Err(AppError::NotFound("Petition not found"));
    };
    let pid = pet["id"].as_str().unwrap_or("");
    let title = pet["title"].as_str().unwrap_or("Petition");
    let target = pet["target_name"].as_str().unwrap_or("Decision Board");
    let target_email = pet["target_email"].as_str().unwrap_or("");
    let demand = pet["demand_body"].as_str().unwrap_or("");
    let goal = pet["goal_signatures"].as_u64().unwrap_or(100).max(1);
    let count = pet["signature_count"].as_u64().unwrap_or(0);
    let pct = ((count * 100) / goal).min(100);
    let letter_mode = pet["letter_mode"].as_bool().unwrap_or(false);
    let anon_or_youth = pack.anonymous_mode || pack.youth_mode;
    let org_pk = pet["zk_org_pk"].as_str().unwrap_or("");

    let mailto_block = if letter_mode && !target_email.is_empty() {
        let mailto_href = format!(
            "mailto:{}?subject={}&body={}",
            url::form_urlencoded::byte_serialize(target_email.as_bytes()).collect::<String>(),
            url::form_urlencoded::byte_serialize(title.as_bytes()).collect::<String>(),
            url::form_urlencoded::byte_serialize(
                format!("{demand}\n\n[Add 1 sentence in your own voice about why this matters to your block!]").as_bytes()
            ).collect::<String>(),
        );
        format!(
            "<div style='margin:12px 0;display:flex;gap:8px;flex-wrap:wrap;'><a class='btn sec' href='{}'>Write to the Board (Your Email)</a><button class='btn soft' id='copyLetterBtn' type='button'>Copy Letter Text</button></div>",
            esc_html(&mailto_href)
        )
    } else {
        String::new()
    };

    let contact_field = if anon_or_youth {
        "<p class='small'>Anonymous / Youth Mode active: email &amp; phone are never collected.</p>"
    } else {
        "<label>Optional Email or Phone (sealed to Steward key only)</label><input id='pubContact' placeholder='Optional — never shared or sold' />"
    };

    let html_page = format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{}</title><style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:660px;margin:28px auto;padding:0 16px;background:#f6f7f9;color:#141923;line-height:1.5}}div.card{{background:#fff;border:1px solid #d9e0ea;border-radius:14px;padding:22px;margin-bottom:16px}}h1{{margin:0 0 8px;font-size:25px}}label{{display:block;font-size:13px;font-weight:700;margin:10px 0 4px}}input,textarea{{width:100%;padding:10px;border:1px solid #cbd5e1;border-radius:8px;font-size:16px;box-sizing:border-box}}.btn{{display:inline-block;padding:11px 16px;border-radius:10px;border:none;background:#14532d;color:#fff;font-weight:700;font-size:15px;cursor:pointer;text-decoration:none}}.btn.sec{{background:#1d4ed8}}.btn.soft{{background:#e2e8f0;color:#141923}}.small{{font-size:14px;color:#525e70}}</style></head><body><div class='card'><div class='small'>{} &bull; Zero-Data Organizing Pod</div><h1>{}</h1><p class='small'>Target: <strong>{}</strong> &bull; <strong id='sigCount'>{}</strong> / {} signatures ({}%)</p><div style='height:9px;background:#e2e8f0;border-radius:999px;overflow:hidden;margin:8px 0;'><div style='height:100%;width:{}%;background:#14532d;'></div></div><p id='demandBody'>{}</p>{}</div><div class='card' id='pubPetitionBox' data-pid='{}' data-orgpk='{}' data-anon='{}'><h2>Add Your Name</h2><label>Your Name (or leave blank for anonymous codename)</label><input id='pubName' placeholder='Optional' /><label>Neighborhood or ZIP</label><input id='pubZip' placeholder='e.g. 11003 or District 2' /><label>1 Personal Sentence (optional)</label><textarea id='pubComment' rows='2' placeholder='Why this matters to your block...'></textarea>{}<button class='btn' id='pubSignBtn' style='margin-top:12px;width:100%;'>Sign Petition</button><div id='pubSignMsg' class='small' style='margin-top:10px;'></div><div id='bring3Box' style='display:none;margin-top:12px;padding:12px;background:#dcfce7;border-radius:10px;'><strong>Thank you! Bring 3 Friends:</strong><p class='small' style='margin:4px 0;'>Share this link directly with 3 neighbors (zero tracking links):</p><button class='btn soft' id='copyShareBtn' type='button'>Copy Share Link</button></div></div><script src='/public-action.js'></script></body></html>",
        esc_html(title),
        esc_html(&pack.name),
        esc_html(title),
        esc_html(target),
        count,
        goal,
        pct,
        pct,
        esc_html(demand),
        mailto_block,
        esc_html(pid),
        esc_html(org_pk),
        if anon_or_youth { "1" } else { "0" },
        contact_field,
    );
    Ok(Html(html_page))
}

async fn public_event_page(
    State(state): State<AppState>,
    AxumPath(event_id): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let Some(ev) = state.db.get_event_public(&event_id).map_err(AppError::Internal)? else {
        return Err(AppError::NotFound("Event not found"));
    };
    let title = ev["title"].as_str().unwrap_or("Event");
    let desc = ev["description"].as_str().unwrap_or("");
    let date = ev["event_date"].as_str().unwrap_or("");
    let neighborhood = ev["neighborhood"].as_str().unwrap_or("");
    let org_pk = ev["zk_org_pk"].as_str().unwrap_or("");
    let anon_or_youth = pack.anonymous_mode || pack.youth_mode;

    let mut shifts_html = String::new();
    if let Some(arr) = ev["shifts"].as_array() {
        for sh in arr {
            let sid = sh["id"].as_str().unwrap_or("");
            let lbl = sh["label"].as_str().unwrap_or("Shift");
            let st = sh["start_time"].as_str().unwrap_or("");
            let en = sh["end_time"].as_str().unwrap_or("");
            let cap = sh["capacity"].as_u64().unwrap_or(15);
            let spots = sh["spots_left"].as_u64().unwrap_or(0);
            let wait = sh["waitlist_count"].as_u64().unwrap_or(0);
            let ics = sh["ics_url"].as_str().unwrap_or("");
            let btn_lbl = if spots > 0 { "RSVP This Shift" } else { "Join Waitlist" };
            shifts_html.push_str(&format!(
                "<div style='border:1px solid #d9e0ea;border-radius:10px;padding:12px;margin:8px 0;'><strong>{}</strong> ({}–{})<div class='small'>{}/{} spots left &bull; {} waitlisted</div><div style='margin-top:8px;display:flex;gap:8px;flex-wrap:wrap;'><button class='btn ev-rsvp-btn' data-sid='{}'>{}</button><a class='btn soft' href='{}'>Add Reminder (.ics)</a></div></div>",
                esc_html(lbl),
                esc_html(st),
                esc_html(en),
                spots,
                cap,
                wait,
                esc_html(sid),
                btn_lbl,
                esc_html(ics),
            ));
        }
    }

    let contact_field = if anon_or_youth {
        "<p class='small'>Anonymous / Youth Mode active: no email or phone collected. Use the .ics file for 24h &amp; 2h device alarms.</p>"
    } else {
        "<label>Optional Email or Phone (for organizer updates only)</label><input id='evContact' placeholder='Optional' />"
    };

    let html_page = format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{}</title><style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:660px;margin:28px auto;padding:0 16px;background:#f6f7f9;color:#141923;line-height:1.5}}div.card{{background:#fff;border:1px solid #d9e0ea;border-radius:14px;padding:22px;margin-bottom:16px}}h1{{margin:0 0 8px;font-size:25px}}label{{display:block;font-size:13px;font-weight:700;margin:10px 0 4px}}input{{width:100%;padding:10px;border:1px solid #cbd5e1;border-radius:8px;font-size:16px;box-sizing:border-box}}.btn{{display:inline-block;padding:10px 14px;border-radius:10px;border:none;background:#14532d;color:#fff;font-weight:700;font-size:15px;cursor:pointer;text-decoration:none}}.btn.soft{{background:#e2e8f0;color:#141923}}.small{{font-size:14px;color:#525e70}}</style></head><body><div class='card'><div class='small'>{} &bull; Zero-Data Event</div><h1>{}</h1><p class='small'><strong>{}</strong> &bull; {}</p><p>{}</p></div><div class='card' id='pubEventBox' data-orgpk='{}' data-anon='{}'><h2>Your Info</h2><label>Your Name or Handle</label><input id='evHandle' placeholder='Optional (blank = anonymous codename)' />{}<h2 style='margin-top:16px;'>Pick a Shift</h2>{}<div id='evRsvpMsg' class='small' style='margin-top:10px;'></div><div id='evBring3Box' style='display:none;margin-top:12px;padding:12px;background:#dcfce7;border-radius:10px;'><strong>You're In! Bring 3 Friends:</strong><p class='small' style='margin:4px 0;'>Share this event directly with 3 neighbors:</p><button class='btn soft' id='copyEvShareBtn' type='button'>Copy Event Link</button></div></div><script src='/public-action.js'></script></body></html>",
        esc_html(title),
        esc_html(&pack.name),
        esc_html(title),
        esc_html(date),
        esc_html(neighborhood),
        esc_html(desc),
        esc_html(org_pk),
        if anon_or_youth { "1" } else { "0" },
        contact_field,
        shifts_html,
    );
    Ok(Html(html_page))
}

async fn cancel_rsvp_page(
    State(state): State<AppState>,
    AxumPath(token): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let out = state
        .db
        .cancel_shift_rsvp_by_token(&token)
        .map_err(AppError::Internal)?;
    let ok = out["canceled"].as_bool().unwrap_or(false);
    let promoted = out["promoted_waitlist"].as_bool().unwrap_or(false);
    let msg = if ok && promoted {
        "Your shift RSVP has been canceled, and the next waitlisted volunteer was automatically promoted to confirmed."
    } else if ok {
        "Your shift RSVP has been canceled."
    } else {
        "Invalid or already-canceled RSVP link."
    };
    Ok(Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>Shift Cancel</title><style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:540px;margin:48px auto;padding:0 20px;line-height:1.5;color:#111}}div.card{{border:1px solid #d1d5db;border-radius:12px;padding:22px;background:#f9fafb}}</style></head><body><div class='card'><h2>Shift RSVP Status</h2><p>{msg}</p></div></body></html>"
    )))
}

async fn cancel_rsvp_api(
    State(state): State<AppState>,
    AxumPath(token): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let out = state
        .db
        .cancel_shift_rsvp_by_token(&token)
        .map_err(AppError::Internal)?;
    Ok(Json(out))
}

async fn serve_public_action_js() -> impl IntoResponse {
    const JS: &str = r#"(function(){
async function sha256Hex(str){
  if(!window.crypto||!window.crypto.subtle) return '';
  const buf=await crypto.subtle.digest('SHA-256', new TextEncoder().encode(str));
  return Array.from(new Uint8Array(buf)).map(b=>b.toString(16).padStart(2,'0')).join('');
}
function b64uToBytes(s){s=s.replace(/-/g,'+').replace(/_/g,'/');while(s.length%4)s+='=';const b=atob(s);const a=new Uint8Array(b.length);for(let i=0;i<b.length;i++)a[i]=b.charCodeAt(i);return a;}
function bytesToB64u(a){let s='';for(let i=0;i<a.length;i++)s+=String.fromCharCode(a[i]);return btoa(s).replace(/\+/g,'-').replace(/\//g,'_').replace(/=+$/,'');}
async function zkSeal(orgPkB64u, aad, pt){
  const recBytes=b64uToBytes(orgPkB64u);
  const recKey=await crypto.subtle.importKey('raw',recBytes,{name:'ECDH',namedCurve:'P-256'},false,[]);
  const eph=await crypto.subtle.generateKey({name:'ECDH',namedCurve:'P-256'},true,['deriveBits']);
  const ephBytes=new Uint8Array(await crypto.subtle.exportKey('raw',eph.publicKey));
  const shared=await crypto.subtle.deriveBits({name:'ECDH',public:recKey},eph.privateKey,256);
  const salt=new Uint8Array(ephBytes.length+recBytes.length);salt.set(ephBytes,0);salt.set(recBytes,ephBytes.length);
  const hkdfKey=await crypto.subtle.importKey('raw',shared,'HKDF',false,['deriveKey']);
  const aesKey=await crypto.subtle.deriveKey({name:'HKDF',hash:'SHA-256',salt,info:new TextEncoder().encode('grassroots-zk-v3|'+aad)},hkdfKey,{name:'AES-GCM',length:256},false,['encrypt']);
  const iv=crypto.getRandomValues(new Uint8Array(12));
  const ct=new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:new TextEncoder().encode(aad)},aesKey,new TextEncoder().encode(pt)));
  return 'v3.'+bytesToB64u(ephBytes)+'.'+bytesToB64u(iv)+'.'+bytesToB64u(ct);
}
const copyLetter=document.getElementById('copyLetterBtn');
if(copyLetter){copyLetter.addEventListener('click',async()=>{try{await navigator.clipboard.writeText(document.getElementById('demandBody').textContent);copyLetter.textContent='Copied!';}catch{}});}
const petBox=document.getElementById('pubPetitionBox');
if(petBox){
  const signBtn=document.getElementById('pubSignBtn');
  signBtn.addEventListener('click',async()=>{
    const pid=petBox.dataset.pid, orgPk=petBox.dataset.orgpk, anon=petBox.dataset.anon==='1';
    const name=document.getElementById('pubName').value.trim();
    const zip=document.getElementById('pubZip').value.trim();
    const comment=document.getElementById('pubComment').value.trim();
    const contactEl=document.getElementById('pubContact');
    const contact=(!anon&&contactEl)?contactEl.value.trim():'';
    const dedupSource=(contact||name||'anon').toLowerCase()+'|'+zip.toLowerCase();
    const dedupHash=dedupSource==='anon|'? '' : await sha256Hex(pid+'|'+dedupSource);
    let body={display_name:name,zip_or_district:zip,comment_text:comment,contact,dedup_hash:dedupHash||undefined};
    if(orgPk&&window.crypto&&window.crypto.subtle){
      const sigId=crypto.randomUUID?crypto.randomUUID():('sig-'+Date.now());
      const env=await zkSeal(orgPk,'petition_sig.zk|'+sigId,JSON.stringify({name,zip,comment,contact}));
      body={sig_id:sigId,display_name:'',zip_or_district:'',comment_text:'',contact:'',zk_envelope:env,dedup_hash:dedupHash||undefined};
    }
    const r=await fetch('/api/petitions/'+encodeURIComponent(pid)+'/sign',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)});
    const j=await r.json();
    const msg=document.getElementById('pubSignMsg');
    if(!r.ok){msg.textContent=j.error||'Could not sign.';return;}
    document.getElementById('sigCount').textContent=String(j.total_signatures);
    msg.textContent='Signed! Total signatures: '+j.total_signatures;
    document.getElementById('bring3Box').style.display='block';
  });
  const shareBtn=document.getElementById('copyShareBtn');
  if(shareBtn){shareBtn.addEventListener('click',async()=>{try{await navigator.clipboard.writeText(location.href);shareBtn.textContent='Copied!';}catch{}});}
}
const evBox=document.getElementById('pubEventBox');
if(evBox){
  document.querySelectorAll('.ev-rsvp-btn').forEach(btn=>{
    btn.addEventListener('click',async()=>{
      const sid=btn.dataset.sid, orgPk=evBox.dataset.orgpk, anon=evBox.dataset.anon==='1';
      const handle=document.getElementById('evHandle').value.trim();
      const contactEl=document.getElementById('evContact');
      const contact=(!anon&&contactEl)?contactEl.value.trim():'';
      let body={display_handle:handle,contact,allow_waitlist:true};
      if(orgPk&&window.crypto&&window.crypto.subtle){
        const rsvpId=crypto.randomUUID?crypto.randomUUID():('rsvp-'+Date.now());
        const env=await zkSeal(orgPk,'shift_rsvp.zk|'+rsvpId,JSON.stringify({handle,contact}));
        body={rsvp_id:rsvpId,display_handle:'',contact:'',zk_envelope:env,allow_waitlist:true};
      }
      const r=await fetch('/api/shifts/'+encodeURIComponent(sid)+'/rsvp',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)});
      const j=await r.json();
      const msg=document.getElementById('evRsvpMsg');
      if(!r.ok){msg.textContent=j.error||'Could not RSVP.';return;}
      msg.textContent=(j.status==='waitlist'?'Added to waitlist! ':'RSVP confirmed! ')+'Save your self-cancel link: '+location.origin+j.cancel_url;
      document.getElementById('evBring3Box').style.display='block';
    });
  });
  const evShare=document.getElementById('copyEvShareBtn');
  if(evShare){evShare.addEventListener('click',async()=>{try{await navigator.clipboard.writeText(location.href);evShare.textContent='Copied!';}catch{}});}
}
})();"#;
    ([(header::CONTENT_TYPE, "application/javascript; charset=utf-8")], JS)
}

// ---------- Milestone 4: Automated Follow-Up Ladders ----------

#[derive(Deserialize)]
struct LadderStepInput {
    #[serde(default)]
    delay_hours: u32,
    prompt: String,
}

#[derive(Deserialize)]
struct CreateLadderReq {
    name: String,
    trigger_event: String,
    steps: Vec<LadderStepInput>,
}

async fn create_ladder(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<CreateLadderReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("name", &req.name, 120)?;
    let steps: Vec<(u32, String)> = req
        .steps
        .into_iter()
        .take(10)
        .map(|st| (st.delay_hours, st.prompt))
        .collect();
    let out = state
        .db
        .create_ladder(&req.name, &req.trigger_event, &steps, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn get_due_ladders(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
) -> Result<Json<serde_json::Value>, AppError> {
    let items = state.db.list_due_ladder_items().map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "due": items })))
}

async fn advance_ladder_queue(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    AxumPath(queue_id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let out = state
        .db
        .advance_ladder_item(&queue_id, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

// ---------- Milestone 5: P2P Phonebank, Canvass Scripts & Turf Cutting ----------

#[derive(Deserialize)]
struct CreateScriptReq {
    title: String,
    nodes: serde_json::Value,
}

async fn create_script(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<CreateScriptReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 140)?;
    let out = state
        .db
        .create_canvass_script(&req.title, &req.nodes, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct AssignTurfReq {
    title: String,
    script_id: String,
    assigned_person_id: String,
    packet_zk_envelope: String,
    #[serde(default)]
    stop_count: u32,
    #[serde(default = "default_turf_hours")]
    expires_hours: i64,
}

fn default_turf_hours() -> i64 {
    24
}

async fn assign_turf_packet(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<AssignTurfReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 140)?;
    validate_len("packet_zk_envelope", &req.packet_zk_envelope, 16384)?;
    let out = state
        .db
        .assign_turf_packet(
            &req.title,
            &req.script_id,
            &req.assigned_person_id,
            &req.packet_zk_envelope,
            req.stop_count,
            req.expires_hours,
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn list_turf_packets(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
) -> Result<Json<serde_json::Value>, AppError> {
    let packets = state
        .db
        .list_turf_packets_for_member(&s.person_id, s.ring as u8)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "packets": packets })))
}

#[derive(Deserialize)]
struct LogOutreachReq {
    target_ref: String,
    channel: String,
    disposition: String,
    #[serde(default)]
    notes_zk: Option<String>,
}

async fn log_turf_outreach(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
    AxumPath(packet_id): AxumPath<String>,
    Json(req): Json<LogOutreachReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("target_ref", &req.target_ref, 80)?;
    validate_len("channel", &req.channel, 24)?;
    if let Some(ref env) = req.notes_zk {
        validate_len("notes_zk", env, 4096)?;
    }
    let out = state
        .db
        .log_outreach_disposition(
            &packet_id,
            &req.target_ref,
            &req.channel,
            &req.disposition,
            req.notes_zk.as_deref(),
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

// ---------- Milestone 6: Zero-Merge Coalition Collaboration ----------

#[derive(Deserialize)]
struct CreateCoalitionReq {
    title: String,
    #[serde(default)]
    description: String,
    local_org_label: String,
    partner_org_label: String,
    partner_org_pk: String,
    partner_pod_url: String,
}

async fn create_coalition(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<CreateCoalitionReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 160)?;
    validate_len("description", &req.description, 1000)?;
    let out = state
        .db
        .create_coalition(
            &req.title,
            &req.description,
            &req.local_org_label,
            &req.partner_org_label,
            &req.partner_org_pk,
            &req.partner_pod_url,
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct CoalitionCheckinReq {
    choice: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn coalition_checkin(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CoalitionCheckinReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let client = client_key_from_headers(&headers);
    state.check_rate_limit("coalition_checkin", &client, 30)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 4096)?;
    }
    let out = state
        .db
        .record_coalition_checkin(&id, &req.choice, req.zk_envelope.as_deref())
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct SyncCoalitionCountReq {
    partner_count: u32,
}

async fn sync_coalition_count(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SyncCoalitionCountReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let out = state
        .db
        .sync_coalition_partner_count(&id, req.partner_count, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn public_coalition_page(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Html<String>, AppError> {
    let coalitions = state.db.list_coalitions().map_err(AppError::Internal)?;
    let Some(co) = coalitions.into_iter().find(|c| c["id"] == id) else {
        return Err(AppError::NotFound("Coalition event not found"));
    };
    let title = co["title"].as_str().unwrap_or("Coalition Action");
    let desc = co["description"].as_str().unwrap_or("");
    let local_lbl = co["local_org_label"].as_str().unwrap_or("Host Org");
    let partner_lbl = co["partner_org_label"].as_str().unwrap_or("Partner Org");
    let combined = co["combined_count"].as_u64().unwrap_or(0);
    Ok(Html(format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{}</title><style>body{{font-family:system-ui,-apple-system,sans-serif;max-width:640px;margin:28px auto;padding:0 16px;background:#f6f7f9;color:#141923;line-height:1.5}}div.card{{background:#fff;border:1px solid #d9e0ea;border-radius:14px;padding:22px;margin-bottom:16px}}h1{{margin:0 0 8px;font-size:24px}}.small{{font-size:14px;color:#525e70}}.pill{{display:inline-block;background:#dcfce7;color:#14532d;padding:4px 10px;border-radius:999px;font-size:13px;font-weight:700}}</style></head><body><div class='card'><span class='pill'>Zero-Merge Coalition</span><h1>{}</h1><p>{}</p><p class='small'>Combined RSVP Headcount: <strong>{}</strong> (member lists are NEVER merged or shared)</p><hr/><h3>Who do you want to hear from?</h3><ul><li><strong>{}</strong> (encrypted only to host pod)</li><li><strong>{}</strong> (routed only to partner pod)</li><li><strong>Anonymous</strong> (zero contact info)</li></ul></div></body></html>",
        esc_html(title),
        esc_html(title),
        esc_html(desc),
        combined,
        esc_html(local_lbl),
        esc_html(partner_lbl),
    )))
}

// ---------- Milestone 7: Zero-Cut Fundraising Pledge Tracker ----------

#[derive(Deserialize)]
struct UpsertPledgeReq {
    #[serde(default)]
    id: Option<String>,
    title: String,
    goal_cents: u64,
    #[serde(default)]
    donate_url: String,
}

async fn upsert_pledge_goal(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<UpsertPledgeReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 140)?;
    validate_len("donate_url", &req.donate_url, 300)?;
    let out = state
        .db
        .upsert_pledge_goal(req.id.as_deref(), &req.title, req.goal_cents, &req.donate_url, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct AddPledgeReq {
    add_cents: u64,
}

async fn add_pledge_amount(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<AddPledgeReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let out = state
        .db
        .log_pledge_amount(&id, req.add_cents, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

// ---------- Milestone 8: BYO County Voter File Local Lookup & 2-Way ZK SMS Inbox ----------

#[derive(Deserialize)]
struct VoterFileRowInput {
    lookup_hash: String,
    precinct: String,
    district: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

#[derive(Deserialize)]
struct ImportVoterFileReq {
    rows: Vec<VoterFileRowInput>,
}

async fn import_voter_file(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<ImportVoterFileReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let tuples: Vec<(String, String, String, Option<String>)> = req
        .rows
        .into_iter()
        .take(2000)
        .map(|r| (r.lookup_hash, r.precinct, r.district, r.zk_envelope))
        .collect();
    let count = state
        .db
        .import_voter_file_batch(&tuples, &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true, "imported": count })))
}

#[derive(Deserialize)]
struct LookupVoterReq {
    lookup_hash: String,
}

async fn lookup_voter_file(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
    Json(req): Json<LookupVoterReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("lookup_hash", &req.lookup_hash, 128)?;
    let matches = state
        .db
        .lookup_voter_file_hash(&req.lookup_hash)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "matches": matches })))
}

#[derive(Deserialize)]
struct SmsInboundReq {
    thread_hash: String,
    body: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn sms_inbound_webhook(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<SmsInboundReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let authorized = if let Ok(secret) = std::env::var("POD_SMS_WEBHOOK_SECRET") {
        let provided = headers
            .get("x-pod-webhook-secret")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        !secret.is_empty() && provided == secret
    } else {
        false
    };
    if !authorized {
        // Fallback: allow authenticated Ring 3+ session
        let Some(token) = headers
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .and_then(|c| c.split(';').find_map(|p| p.trim().strip_prefix("pod_session=")))
        else {
            return Err(AppError::Unauthorized("Valid webhook secret or Ring 3 session required"));
        };
        let sess = state
            .db
            .session_for_token(token)
            .map_err(AppError::Internal)?
            .ok_or(AppError::Unauthorized("Invalid session"))?;
        if (sess.ring as u8) < 3 {
            return Err(AppError::Forbidden("Ring 3+ required"));
        }
    }
    validate_len("thread_hash", &req.thread_hash, 128)?;
    validate_len("body", &req.body, 1600)?;
    let out = state
        .db
        .ingest_sms_inbox_message("inbound", &req.thread_hash, &req.body, req.zk_envelope.as_deref(), "webhook")
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn get_sms_inbox(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
) -> Result<Json<serde_json::Value>, AppError> {
    let msgs = state.db.list_sms_inbox().map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "messages": msgs })))
}

#[derive(Deserialize)]
struct SmsReplyReq {
    thread_hash: String,
    body: String,
    #[serde(default)]
    zk_envelope: Option<String>,
}

async fn reply_sms_inbox(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
    Json(req): Json<SmsReplyReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("thread_hash", &req.thread_hash, 128)?;
    validate_len("body", &req.body, 1600)?;
    let out = state
        .db
        .ingest_sms_inbox_message("outbound", &req.thread_hash, &req.body, req.zk_envelope.as_deref(), &s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

async fn attend_shift_rsvp(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
    AxumPath(rsvp_id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    state
        .db
        .mark_shift_rsvp_attended(&rsvp_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({ "ok": true, "attended": true })))
}

async fn download_shift_ics(
    State(state): State<AppState>,
    AxumPath(shift_id): AxumPath<String>,
) -> Result<Response, AppError> {
    let (filename, ics) = state
        .db
        .build_shift_ics(&shift_id)
        .map_err(|_| AppError::NotFound("Shift not found"))?;
    let mut resp = (
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")],
        ics,
    )
        .into_response();
    if let Ok(val) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, val);
    }
    Ok(resp)
}

async fn issue_my_share(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (share_index, share) = state
        .db
        .issue_my_share(&s.person_id)
        .map_err(AppError::BadRequest)?;
    Ok(Json(serde_json::json!({
        "threshold": 2,
        "total": 3,
        "share_index": share_index,
        "share": share
    })))
}

#[derive(Deserialize)]
struct RecoverVerifyReq {
    shares: Vec<String>,
}

async fn verify_recovery_backup(
    State(state): State<AppState>,
    MinRing(_s): MinRing<4>,
    Json(req): Json<RecoverVerifyReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let matched = state
        .db
        .verify_recovery_shares(&req.shares)
        .map_err(AppError::BadRequest)?;
    if !matched {
        return Err(AppError::BadRequest(
            "Recovered key did not match database key_check".into(),
        ));
    }
    Ok(Json(serde_json::json!({ "verified": true })))
}

async fn get_ring3_briefs(
    State(state): State<AppState>,
    MinRing(s): MinRing<3>,
) -> Result<Json<serde_json::Value>, AppError> {
    let briefs = state
        .db
        .list_ring3_briefs_for_viewer(&s.person_id)
        .map_err(AppError::Internal)?;
    Ok(Json(serde_json::json!({ "briefs": briefs })))
}

#[derive(Deserialize)]
struct CreateRing3BriefReq {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body_template: String,
    #[serde(default)]
    canary_slot: String,
    #[serde(default)]
    canary_variants: Vec<String>,
    #[serde(default)]
    hold_to_view: bool,
    #[serde(default = "default_brief_hours")]
    expires_hours: i64,
    #[serde(default)]
    zk_envelope: Option<String>,
}

fn default_brief_hours() -> i64 {
    48
}

async fn create_ring3_brief(
    State(state): State<AppState>,
    MinRing(s): MinRing<4>,
    Json(req): Json<CreateRing3BriefReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    validate_len("title", &req.title, 160)?;
    validate_len("body_template", &req.body_template, 4000)?;
    if let Some(ref env) = req.zk_envelope {
        validate_len("zk_envelope", env, 8192)?;
    }
    if req.body_template.trim().is_empty() && req.zk_envelope.is_none() {
        return Err(AppError::BadRequest("Brief body cannot be empty".into()));
    }
    let out = state
        .db
        .create_ring3_brief(
            req.id.as_deref(),
            &req.title,
            &req.body_template,
            &req.canary_slot,
            &req.canary_variants,
            req.hold_to_view,
            req.expires_hours,
            req.zk_envelope.as_deref(),
            &s.person_id,
        )
        .map_err(AppError::BadRequest)?;
    Ok(Json(out))
}

// ---------- Printable Sheets (Zero [0] Panics, Honest Metrics) ----------

async fn print_action_sheet(
    State(state): State<AppState>,
    MinRing(_s): MinRing<2>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let campaigns = state
        .db
        .list_campaigns()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let camp = campaigns
        .first()
        .ok_or(AppError::NotFound("No campaign found for action sheet"))?;
    let loops = state
        .db
        .list_loops()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let active = loops
        .first()
        .ok_or(AppError::NotFound("No active loop found for action sheet"))?;
    Ok(Html(render_action_sheet_html(&pack, camp, active)))
}

async fn print_flyer(State(state): State<AppState>) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let campaigns = state
        .db
        .list_campaigns()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let camp = campaigns
        .first()
        .ok_or(AppError::NotFound("No campaign found for flyer"))?;
    let url = format!("https://{}.mobiusrelay.org/checkin", pack.id);
    Ok(Html(render_bilingual_qr_flyer_html(&pack, camp, &url)))
}

async fn print_walk_map(
    State(state): State<AppState>,
    MinRing(s): MinRing<2>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let mut routes = state
        .db
        .list_walk_routes()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut staging = state
        .db
        .list_staging_areas()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    if (pack.anonymous_mode || pack.youth_mode) && s.ring < TrustRing::Ring3Core {
        for r in &mut routes {
            for stop in &mut r.stops {
                stop.label = format!("Stop #{}", stop.order);
                stop.address = "[Redacted]".to_string();
                stop.lat = pack.map_center_lat;
                stop.lng = pack.map_center_lng;
                stop.notes = String::new();
            }
        }
        for sa in &mut staging {
            sa.name = "Local Staging Area (Ring 3+ for exact location)".to_string();
            sa.address = "[Redacted]".to_string();
            sa.lat = pack.map_center_lat;
            sa.lng = pack.map_center_lng;
            sa.captain = "Staging Captain".to_string();
        }
    }
    let route = routes
        .first()
        .ok_or(AppError::NotFound("No walk route configured yet"))?;
    Ok(Html(render_walk_map_sheet_html(&pack, route, &staging)))
}

async fn print_impact_report(
    State(state): State<AppState>,
    MinRing(_s): MinRing<3>,
) -> Result<Html<String>, AppError> {
    let pack = state.db.active_pack().map_err(AppError::Internal)?;
    let people = state.db.list_people_steward().map_err(AppError::Internal)?;
    let loops = state
        .db
        .list_loops()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let pulses = state
        .db
        .list_pulses()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let avg_readiness = if pulses.is_empty() {
        None
    } else {
        Some(pulses.iter().map(|p| p.readiness as f32).sum::<f32>() / pulses.len() as f32)
    };
    let testimonies_logged = state
        .db
        .testimonies_count()
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let metrics = ImpactMetrics {
        total_participants: people.len(),
        repeat_participants: people.iter().filter(|p| p.hours_logged > 0.0).count(),
        total_hours: people.iter().map(|p| p.hours_logged).sum(),
        testimonies_logged,
        loops_completed: loops.iter().filter(|l| l.status == "closed").count(),
        avg_readiness,
        on_the_fence_count: people
            .iter()
            .filter(|p| p.stance == Stance::OnTheFence)
            .count(),
    };
    Ok(Html(render_impact_report_html(&pack, &metrics)))
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data_dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".to_string()));
    let db_path = data_dir.join("grassroots.db");
    let key_path = data_dir.join("master.key");

    // Offline CLI recovery: `pod-server recover-key <share1> <share2>`
    if args.get(1).map(String::as_str) == Some("recover-key") {
        let shares: Vec<String> = args.iter().skip(2).cloned().collect();
        match PodDb::recover_key_file(&db_path, &key_path, &shares) {
            Ok(()) => {
                println!("Master key recovered and written (mode 0600) to {}", key_path.display());
                return;
            }
            Err(e) => {
                eprintln!("Recovery failed: {e}");
                std::process::exit(1);
            }
        }
    }

    let addr: SocketAddr = "127.0.0.1:8790".parse().expect("valid bind addr");
    let requested_demo = std::env::var("GRASSROOTS_DEMO_MODE").is_ok_and(|v| v == "1");
    let allowed_host_env = std::env::var("GRASSROOTS_ALLOWED_HOST").ok();
    let demo_mode = match demo_mode_allowed(requested_demo, &addr, allowed_host_env.as_deref()) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("Startup blocked: {e}");
            std::process::exit(1);
        }
    };

    let packs_dir = std::env::var("PACKS_DIR").unwrap_or_else(|_| "packs".to_string());
    let packs = load_packs_from_dir(&packs_dir);
    let zk_mode = std::env::var("POD_ZK_MODE").is_ok_and(|v| v == "1");
    let db = if zk_mode {
        let signing_key_path = data_dir.join("session_signing.key");
        match PodDb::open_file_zk(&db_path, &signing_key_path, packs) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Startup blocked: {e}");
                std::process::exit(1);
            }
        }
    } else {
        match PodDb::open_file(&db_path, &key_path, packs) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("Startup blocked: {e}");
                std::process::exit(1);
            }
        }
    };

    if !demo_mode {
        if let Ok(Some(bootstrap_code)) = db.bootstrap_invite_if_needed() {
            println!("First steward bootstrap invite (valid 10 min, single-use): {bootstrap_code}");
        }
    }

    let app = build_router_with_mode(db, demo_mode);
    println!(
        "Grassroots Organizing pod-server listening on http://{addr} (demo_mode={demo_mode})"
    );
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind tcp listener");
    axum::serve(listener, app).await.expect("serve axum");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn test_db() -> PodDb {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        assert_eq!(packs.len(), 3);
        PodDb::open(":memory:", packs).unwrap()
    }

    fn cookie_for(db: &PodDb, ring: TrustRing) -> String {
        let tok = db.create_demo_session_for_ring(ring).unwrap();
        format!("{SESSION_COOKIE}={tok}")
    }

    #[tokio::test]
    async fn unauthenticated_state_is_ring1_and_ignores_query_ring() {
        let db = test_db();
        let app = build_router(db);

        let r = app
            .oneshot(
                Request::builder()
                    .uri("/api/state?ring=4")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        // Verify security headers are present
        assert_eq!(r.headers().get("x-frame-options").unwrap(), "DENY");
        assert_eq!(r.headers().get("x-content-type-options").unwrap(), "nosniff");
        assert!(r.headers().get("content-security-policy").is_some());

        let text = String::from_utf8(
            axum::body::to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!text.contains("fromprotesttopolicy@gmail.com"));
        assert!(!text.contains("516-555-0188"));
        assert!(!text.contains("Pod Leaders: please confirm"));
        assert!(!text.contains("Town Board Speaker Order"));
        assert!(!text.contains("pack_loaded"));
        // Ring 1 PublicPack must not leak staging streets, walk notes, or free-text field note streets
        assert!(!text.contains("700 Hempstead Tpke"));
        assert!(!text.contains("evening youth coordinator"));
        assert!(!text.contains("Meacham Ave"));
    }

    #[tokio::test]
    async fn privileged_routes_reject_unauthenticated_and_low_ring() {
        let db = test_db();
        let r2_cookie = cookie_for(&db, TrustRing::Ring2Vouched);
        let app = build_router(db);

        // Unauthenticated split-key & ring3 briefs & leader huddle must return 401
        for (method, uri, body) in [
            ("POST", "/api/backup/split-key", "{}"),
            ("GET", "/api/ring3/briefs", ""),
            ("POST", "/api/leader-huddle", r#"{"body":"Probe","pod_name":"All"}"#),
            ("POST", "/api/org/anonymous-mode", r#"{"enabled":true}"#),
            ("POST", "/api/pack/switch", r#"{"pack_id":"club-demo"}"#),
        ] {
            let mut req = Request::builder().method(method).uri(uri);
            if method == "POST" {
                req = req.header("content-type", "application/json");
            }
            let res = app
                .clone()
                .oneshot(req.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{method} {uri} must require auth");
        }

        // Ring 2 session cannot post to leader huddle or call organizer AI task (even with side=volunteer)
        let r2_huddle = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/leader-huddle")
                    .header("cookie", &r2_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"body":"Sneak in","pod_name":"All"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2_huddle.status(), StatusCode::FORBIDDEN);

        let r2_ai_bypass = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/ai/assist")
                    .header("cookie", &r2_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"side":"volunteer","task":"analyze_on_the_fence","prompt":""}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2_ai_bypass.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn master_key_persists_across_restart_and_fails_closed_if_missing() {
        let tmp = std::env::temp_dir().join(format!("grassroots_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("pod.db");
        let key_path = tmp.join("master.key");
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));

        // First boot: creates 0600 keyfile and encrypts pack people/briefs/huddle
        {
            let db = PodDb::open_file(&db_path, &key_path, packs.clone()).unwrap();
            let people = db.list_people_steward().unwrap();
            assert!(people
                .iter()
                .any(|p| p.contact_info.as_deref() == Some("fromprotesttopolicy@gmail.com")));
        }

        // Second boot: reloads same keyfile, issues 1 share each to 2 distinct stewards, and verifies them
        let (s1, s2);
        {
            let db = PodDb::open_file(&db_path, &key_path, packs.clone()).unwrap();
            let people = db.list_people_steward().unwrap();
            assert!(people
                .iter()
                .any(|p| p.contact_info.as_deref() == Some("fromprotesttopolicy@gmail.com")));
            let (idx1, sh1) = db.issue_my_share("steward-1").unwrap();
            assert_eq!(idx1, 1);
            // Same steward requesting a second share MUST fail
            assert!(db.issue_my_share("steward-1").is_err());
            let (idx2, sh2) = db.issue_my_share("steward-2").unwrap();
            assert_eq!(idx2, 2);
            s1 = sh1;
            s2 = sh2;
            assert!(db.verify_recovery_shares(&[s1.clone(), s2.clone()]).unwrap());
        }

        // Third boot with missing keyfile MUST fail closed
        std::fs::remove_file(&key_path).unwrap();
        assert!(PodDb::open_file(&db_path, &key_path, packs.clone()).is_err());

        // Offline recover-key rebuilds master.key from the 2 steward shares and DB reopens cleanly!
        PodDb::recover_key_file(&db_path, &key_path, &[s1, s2]).unwrap();
        {
            let db = PodDb::open_file(&db_path, &key_path, packs).unwrap();
            let people = db.list_people_steward().unwrap();
            assert!(people
                .iter()
                .any(|p| p.contact_info.as_deref() == Some("fromprotesttopolicy@gmail.com")));
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn anonymous_mode_purges_pii_and_rejects_contacts() {
        let db = test_db();
        let r4_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db);

        let toggle = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/org/anonymous-mode")
                    .header("cookie", &r4_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"enabled":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(toggle.status(), StatusCode::OK);

        // Contact in anonymous mode must be rejected (400)
        let bad_ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Maria Lopez","contact":"516-555-9999","district":"District 1","stance":"with_us","role_tag":"in"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_ci.status(), StatusCode::BAD_REQUEST);

        // Empty contact succeeds and replaces real name with server codename
        let ok_ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Maria Lopez","contact":"","district":"District 1","stance":"with_us","role_tag":"in"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_ci.status(), StatusCode::OK);

        let r4 = app
            .oneshot(
                Request::builder()
                    .uri("/api/state")
                    .header("cookie", &r4_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let text = String::from_utf8(
            axum::body::to_bytes(r4.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(text.contains("\"anonymous_mode\":true"));
        assert!(!text.contains("Maria Lopez"));
        assert!(!text.contains("fromprotesttopolicy@gmail.com"));
    }

    #[tokio::test]
    async fn two_steward_export_requires_two_distinct_stewards() {
        let db = test_db();
        // Add a second Ring 4 steward
        let s1 = db.create_demo_session_for_ring(TrustRing::Ring4Steward).unwrap();
        let s2_pid = "steward-2";
        {
            let c = db.conn.lock().unwrap();
            c.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, 'Steward-2', '', 4, 'Founder', 'with_us', 'District 1', 0.0, 0)",
                rusqlite::params![s2_pid],
            )
            .unwrap();
        }
        let s2 = db.create_session_for_person(s2_pid).unwrap();
        let app = build_router(db);

        // Same steward tapping twice stays at 1/2 (unlocked: false)
        for _ in 0..2 {
            let res = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri("/api/export/request")
                        .header("cookie", format!("{SESSION_COOKIE}={s1}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            let txt = String::from_utf8(
                axum::body::to_bytes(res.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert!(txt.contains("\"approvals\":1"));
            assert!(txt.contains("\"unlocked\":false"));
        }

        // Second distinct steward unlocks it
        let res2 = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/request")
                    .header("cookie", format!("{SESSION_COOKIE}={s2}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let txt2 = String::from_utf8(
            axum::body::to_bytes(res2.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(txt2.contains("\"unlocked\":true"));
    }

    #[tokio::test]
    async fn unknown_pod_and_bad_host_and_c3_text_are_handled_without_panic() {
        let db = test_db();
        let r3_cookie = cookie_for(&db, TrustRing::Ring3Core);
        let r4_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db);

        // Unknown pod ID returns 404 (no panic!)
        let missing = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pods/does-not-exist/members")
                    .header("cookie", &r3_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"member":"Sam"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        // DNS rebinding Host header rejected
        let bad_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header("host", "evil.example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_host.status(), StatusCode::MISDIRECTED_REQUEST);

        // 501(c)(3) free-text candidate electioneering blocked even when target_kind is public_board
        let c3_text = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/campaigns")
                    .header("cookie", &r4_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"title":"Elect Bob Smith","target_name":"Town Board","target_kind":"public_board","goal_sentence":"Vote for Bob","anonymous_locked":false}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(c3_text.status(), StatusCode::BAD_REQUEST);

        // Youth mode pack rejects minor phone/email on check-in
        let youth_ci = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Student-1","contact":"516-555-0199","district":"District 1","stance":"with_us","role_tag":"in"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(youth_ci.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn signed_invite_redeem_and_single_use_and_ring3_brief_security() {
        let db = test_db();
        let r3_cookie = cookie_for(&db, TrustRing::Ring3Core);
        let app = build_router(db);

        // Mint Ring 3 invite
        let inv = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/invites")
                    .header("cookie", &r3_cookie)
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"target_ring":3}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(inv.status(), StatusCode::OK);
        let inv_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(inv.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        let code = inv_json["code"].as_str().unwrap();

        // Redeem once -> 200 + Set-Cookie
        let red1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/redeem-invite")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "token": code,
                            "handle": "NewCore",
                            "district": "District 2"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(red1.status(), StatusCode::OK);
        let new_cookie = red1
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        // Replay same invite -> 400
        let red2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/redeem-invite")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "token": code,
                            "handle": "Replay",
                            "district": "District 2"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(red2.status(), StatusCode::BAD_REQUEST);

        // Ring 3 briefs do NOT leak canary_variant or fake native_enforcement
        let briefs = app
            .oneshot(
                Request::builder()
                    .uri("/api/ring3/briefs")
                    .header("cookie", &new_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(briefs.status(), StatusCode::OK);
        let txt = String::from_utf8(
            axum::body::to_bytes(briefs.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(!txt.contains("canary_variant"));
        assert!(!txt.contains("native_enforcement"));
    }

    #[tokio::test]
    async fn rss_entity_decoding_and_https_link_validation() {
        let sample_rss = r#"<rss><channel>
            <item><title><![CDATA[Town Zoning &amp;lt;script&amp;gt; &amp; Housing]]></title><link>https://example.org/news1</link><pubDate>Fri, 05 Dec 2026</pubDate></item>
            <item><title>Bad Link</title><link>javascript:alert(1)</link><pubDate>Today</pubDate></item>
        </channel></rss>"#;
        let parsed = parse_rss_items(sample_rss, "Test Feed", "national");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Town Zoning &lt;script&gt; & Housing");
    }

    #[tokio::test]
    async fn ui_has_no_inline_handlers_checkin_route_exists_and_body_cap_enforced() {
        assert!(!ui::INDEX_HTML.contains("onclick="));
        assert!(!ui::INDEX_HTML.contains("<script>"));
        assert!(ui::INDEX_HTML.contains(r#"<script src="/app.js" defer></script>"#));

        let db = test_db();
        let app = build_router(db);

        let ci_page = app
            .clone()
            .oneshot(Request::builder().uri("/checkin").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(ci_page.status(), StatusCode::OK);

        let app_js = app
            .clone()
            .oneshot(Request::builder().uri("/app.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(app_js.status(), StatusCode::OK);

        // Oversized body (> 32 KiB) must be rejected with 413
        let huge = "a".repeat(40_000);
        let over = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(format!(
                        r#"{{"handle":"{huge}","contact":"","district":"D1","stance":"with_us","role_tag":"in"}}"#
                    )))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(over.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn run2_fixes_bootstrap_demo_fence_youth_codename_cookie_and_no_501c3_ui() {
        // 1. UI contains zero 501(c)(3) / EIN / Face ID / Paper Recovery Pass claims
        assert!(!ui::INDEX_HTML.contains("501(c)(3)"));
        assert!(!ui::INDEX_HTML.contains("Face ID"));
        assert!(!ui::INDEX_HTML.contains("Paper Recovery Pass"));
        assert!(!ui::APP_JS.contains("501(c)(3)"));
        assert!(!ui::APP_JS.contains("EIN Verified"));

        // 2. Demo mode fence refuses non-loopback or public host
        let lan: SocketAddr = "0.0.0.0:8790".parse().unwrap();
        let lo: SocketAddr = "127.0.0.1:8790".parse().unwrap();
        assert!(demo_mode_allowed(true, &lan, None).is_err());
        assert!(demo_mode_allowed(true, &lo, Some("org.example.org")).is_err());
        assert!(demo_mode_allowed(true, &lo, None).unwrap());
        assert!(!demo_mode_allowed(false, &lan, Some("org.example.org")).unwrap());

        // 3. First-run console bootstrap invite redeems to Ring 4, then no second bootstrap invite is issued
        let db = test_db();
        let boot_token = db.bootstrap_invite_if_needed().unwrap().unwrap();
        let (sess_tok, ring) = db.redeem_invite(&boot_token, "Real Child Name", "District 1").unwrap();
        assert_eq!(ring, TrustRing::Ring4Steward);
        assert!(db.bootstrap_invite_if_needed().unwrap().is_none());
        // Youth mode pack must NOT store typed name on invite redeem either
        let people = db.list_people_steward().unwrap();
        assert!(!people.iter().any(|p| p.handle_or_name == "Real Child Name"));

        // 4. Malformed valueless cookie before pod_session does NOT hide the valid session
        let app = build_router(db);
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/ring3/briefs")
                    .header("cookie", format!("flagonly; {SESSION_COOKIE}={sess_tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // 5. Youth mode rejects even the old magic "parent-consent-on-file" contact string
        let magic = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Alex","contact":"parent-consent-on-file","district":"D1","stance":"with_us","role_tag":"in"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(magic.status(), StatusCode::BAD_REQUEST);

        // 6. Demo ring endpoint returns 403 when demo_mode is false
        let demo_off = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/demo-ring")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"ring":4}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(demo_off.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn youth_and_anon_ring2_redacts_coords_labels_allies_and_student_handles() {
        let db = test_db();
        let cookie = cookie_for(&db, TrustRing::Ring2Vouched);
        let app = build_router(db);

        let state_res = app
            .oneshot(
                Request::builder()
                    .uri("/api/state")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(state_res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(state_res.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();

        assert!(!text.contains("Maya-11thGrade"));
        assert!(!text.contains("Devon-ElmontHS"));
        assert!(!text.contains("parent-consent-on-file"));
        assert!(!text.contains("700 Hempstead Tpke"));
        assert!(!text.contains("Elmont Memorial Library"));
        assert!(!text.contains("40.7037"));
        assert!(!text.contains("-73.7042"));
    }

    #[tokio::test]
    async fn self_delete_account_revokes_session_and_removes_person() {
        let db = test_db();
        let cookie = cookie_for(&db, TrustRing::Ring2Vouched);
        let app = build_router(db);

        let del = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/account/delete")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(del.status(), StatusCode::OK);

        // Deleted session cookie is no longer authenticated (reverts to Ring 1)
        let after = app
            .oneshot(
                Request::builder()
                    .uri("/api/state")
                    .header(header::COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(after.status(), StatusCode::OK);
        let body = axum::body::to_bytes(after.into_body(), usize::MAX)
            .await
            .unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(parsed["session"]["authenticated"], false);
        assert_eq!(parsed["session"]["trust_ring"], 1);
    }

    #[tokio::test]
    async fn phase0_zk_managed_pod_never_writes_master_key_or_plaintext_to_sqlite() {
        let dir = std::env::temp_dir().join(format!("gr_zk_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("grassroots.db");
        let signing_path = dir.join("session_signing.key");
        let master_path = dir.join("master.key");
        let mut packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        // Use non-youth adult org pack (la-seals-demo) so contact envelopes are returned to Ring 4 Stewards
        packs.rotate_left(1);

        let db = PodDb::open_file_zk(&db_path, &signing_path, packs).unwrap();
        assert!(!master_path.exists(), "ZK managed pod must NEVER create master.key");
        assert!(signing_path.exists(), "session_signing.key should exist");

        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db.clone());

        // Client generates org keypair + steward device keypair locally
        let org = crypto_vault::zk_generate_keypair();
        let dev = crypto_vault::zk_generate_keypair();
        let wrapped = crypto_vault::zk_wrap_org_secret_for_device(
            &dev.public_key_b64u,
            "demo-ring-4",
            &org.secret_key_bytes,
        )
        .unwrap();

        // 1) Initialize ZK org padlock
        let setup_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/setup")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "org_pk": org.public_key_b64u,
                            "device_pk": dev.public_key_b64u,
                            "wrapped_org_sk": wrapped
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(setup_res.status(), StatusCode::OK);

        // 2) Hostile overwrite of org_pk must be rejected
        let overwrite = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/setup")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "org_pk": org.public_key_b64u,
                            "device_pk": dev.public_key_b64u,
                            "wrapped_org_sk": wrapped
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(overwrite.status(), StatusCode::BAD_REQUEST);

        // 3) Plaintext check-in without zk_envelope must fail closed in ZK mode
        let bad_ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Elena Vance","contact":"516-555-8821","district":"D2","stance":"with_us","role_tag":"attend"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_ci.status(), StatusCode::BAD_REQUEST);

        // 4) Client-sealed check-in + CSV import + Leader Huddle post
        let ci_pid = "zk-person-1";
        let ci_env = crypto_vault::zk_seal_envelope(
            &org.public_key_b64u,
            &format!("people.zk|{ci_pid}"),
            r#"{"handle":"Elena Vance","contact":"elena.vance@example.org","district":"District 2"}"#,
        )
        .unwrap();
        let ok_ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "person_id": ci_pid,
                            "stance": "with_us",
                            "role_tag": "speak",
                            "zk_envelope": ci_env
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_ci.status(), StatusCode::OK);

        let imp_pid = "zk-import-1";
        let imp_env = crypto_vault::zk_seal_envelope(
            &org.public_key_b64u,
            &format!("people.zk|{imp_pid}"),
            r#"{"handle":"Marcus Chen","contact":"516-555-8821","district":"District 4"}"#,
        )
        .unwrap();
        let imp_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/people/import-batch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "rows": [{
                                "id": imp_pid,
                                "stance": "on_the_fence",
                                "zk_envelope": imp_env
                            }]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(imp_res.status(), StatusCode::OK);

        let hud_id = "zk-huddle-1";
        let hud_env = crypto_vault::zk_seal_envelope(
            &org.public_key_b64u,
            &format!("leader_huddle.zk|{hud_id}"),
            "Secret board count is 4-3",
        )
        .unwrap();
        let hud_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/leader-huddle")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "msg_id": hud_id,
                            "pod_name": "All Pods",
                            "zk_envelope": hud_env
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hud_res.status(), StatusCode::OK);

        // 5) Flush SQLite WAL and scan raw disk bytes: ZERO plaintext PII may exist on disk!
        {
            let c = db.conn.lock().unwrap();
            let _ = c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        }
        let raw_db = std::fs::read(&db_path).unwrap();
        let raw_lossy = String::from_utf8_lossy(&raw_db);
        for forbidden in [
            "Elena Vance",
            "elena.vance@example.org",
            "Marcus Chen",
            "516-555-8821",
            "Secret board count is 4-3",
        ] {
            assert!(
                !raw_lossy.contains(forbidden),
                "Plaintext leaked into SQLite on disk: {forbidden}"
            );
        }

        // 6) Steward can decrypt envelopes returned by /api/state using org_sk
        let st = app
            .oneshot(
                Request::builder()
                    .uri("/api/state")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let st_json: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(st.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(st_json["zk"]["zk_mode"], true);
        assert_eq!(st_json["zk"]["initialized"], true);
        let p_row = st_json["people"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == ci_pid)
            .unwrap();
        let decrypted = crypto_vault::zk_open_envelope(
            &org.secret_key_bytes,
            &format!("people.zk|{ci_pid}"),
            p_row["zk_envelope"].as_str().unwrap(),
        )
        .unwrap();
        assert!(decrypted.contains("Elena Vance"));
        assert!(decrypted.contains("elena.vance@example.org"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn phase0_two_steward_export_downloads_once_and_blocks_replay() {
        let db = test_db();
        let s1_tok = db.create_demo_session_for_ring(TrustRing::Ring4Steward).unwrap();
        let (inv, _) = db
            .create_single_use_invite(TrustRing::Ring4Steward, "demo-ring-4", TrustRing::Ring4Steward)
            .unwrap();
        let (s2_tok, _) = db.redeem_invite(&inv, "Steward-Two", "District 1").unwrap();
        let c1 = format!("{SESSION_COOKIE}={s1_tok}");
        let c2 = format!("{SESSION_COOKIE}={s2_tok}");
        let app = build_router(db);

        // Steward 1 approves (1/2, no token yet)
        let r1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/request")
                    .header(header::COOKIE, &c1)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let j1: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(r1.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(j1["unlocked"], false);
        assert!(j1["download_token"].is_null());

        // Steward 2 approves (2/2 -> single-use download_token issued)
        let r2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/export/request")
                    .header(header::COOKIE, &c2)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let j2: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(r2.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(j2["unlocked"], true);
        let dl_tok = j2["download_token"].as_str().unwrap().to_string();

        // Wrong steward cannot use Steward 2's download token
        let wrong = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/export/download?token={dl_tok}"))
                    .header(header::COOKIE, &c1)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(wrong.status(), StatusCode::BAD_REQUEST);

        // Steward 2 downloads bundle once -> 200 OK + attachment header + full JSON
        let ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/export/download?token={dl_tok}"))
                    .header(header::COOKIE, &c2)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
        assert!(ok
            .headers()
            .get(header::CONTENT_DISPOSITION)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("grassroots-pod-export-"));
        let bundle: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(ok.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(bundle["export_version"], 1);
        assert!(bundle["people"].is_array());
        assert!(bundle["campaigns"].is_array());

        // Replay of the same token must fail (burned)
        let replay = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/export/download?token={dl_tok}"))
                    .header(header::COOKIE, &c2)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn phase0_csv_import_enforces_youth_and_anonymous_mode_refusal() {
        let db = test_db(); // default pack has youth_mode = true
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db);

        // Youth mode must refuse importing contact PII
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/people/import-batch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"rows":[{"handle_or_name":"Alex","contact":"alex@example.org","district":"D1","stance":"with_us"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        // Contact-free row in Youth mode succeeds (and gets anonymous codename)
        let ok = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/people/import-batch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"rows":[{"handle_or_name":"Alex","contact":"","district":"D1","stance":"with_us"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn phase1_petitions_c3_guard_zk_signing_and_clerk_packet() {
        let db = test_db(); // Hempstead 501(c)(3) + youth_mode
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db);

        // 1) 501(c)(3) mode must reject partisan candidate language in petition title/demand
        let partisan = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/petitions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Vote for Jane Doe","target_name":"Town Board","demand_body":"Elect Jane Doe","goal_signatures":100,"letter_mode":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(partisan.status(), StatusCode::BAD_REQUEST);

        // 2) Nonpartisan petition succeeds
        let created = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/petitions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Clean Water Testing Transparency","target_name":"Town Board","target_email":"clerk@town.example.gov","demand_body":"Publish monthly school water lead reports.","goal_signatures":150,"letter_mode":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::OK);
        let pet_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(created.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let pet_id = pet_json["id"].as_str().unwrap().to_string();

        // 3) Youth mode refuses contact info on petition signing
        let bad_sign = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/petitions/{pet_id}/sign"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"display_name":"Sam","zip_or_district":"11550","comment_text":"Please pass this","contact":"sam@example.org"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_sign.status(), StatusCode::BAD_REQUEST);

        // 4) Zero-PII signing succeeds and increments count
        let ok_sign = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/petitions/{pet_id}/sign"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"display_name":"Sam","zip_or_district":"11550","comment_text":"Our school needs clean water.","contact":""}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_sign.status(), StatusCode::OK);
        let sign_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(ok_sign.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(sign_json["total_signatures"], 1);
        // Youth mode replaces real name with nature codename
        assert_ne!(sign_json["display_name"].as_str().unwrap(), "Sam");

        // 5) Printable Clerk Packet renders cleanly for Ring 3+
        let pkt = app
            .oneshot(
                Request::builder()
                    .uri(format!("/print/petition-packet/{pet_id}"))
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pkt.status(), StatusCode::OK);
        let html = String::from_utf8(
            axum::body::to_bytes(pkt.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(html.contains("Clean Water Testing Transparency"));
        assert!(html.contains("Our school needs clean water."));
    }

    #[tokio::test]
    async fn phase1_events_shifts_capacity_door_checkoff_and_zero_pii_ics_reminders() {
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db);

        // 1) Create event with a 1-spot shift to test capacity enforcement
        let ev_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/events")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Saturday Canvass","description":"Talk with neighbors","event_date":"2026-12-19","neighborhood":"Elmont","exact_address":"700 Hempstead Tpke","shifts":[{"label":"Morning Walk","start_time":"10:00","end_time":"12:00","capacity":1}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ev_res.status(), StatusCode::OK);
        let ev_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(ev_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let shift_id = ev_json["shifts"][0]["id"].as_str().unwrap().to_string();

        // 2) First RSVP fills the 1-spot shift
        let r1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/shifts/{shift_id}/rsvp"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_handle":"","contact":""}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::OK);
        let r1_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(r1.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(r1_json["spots_left"], 0);
        let rsvp_id = r1_json["id"].as_str().unwrap().to_string();

        // 3) Second RSVP rejected because shift is full
        let r2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/shifts/{shift_id}/rsvp"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_handle":"","contact":""}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::BAD_REQUEST);

        // 4) Door check-off marks volunteer as attended
        let att = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/shifts/rsvps/{rsvp_id}/attend"))
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(att.status(), StatusCode::OK);

        // 5) Zero-PII .ics calendar download includes 24h & 2h VALARMs and redacts exact address in Youth Mode
        let ics_res = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/shifts/{shift_id}/ics"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ics_res.status(), StatusCode::OK);
        let ics = String::from_utf8(
            axum::body::to_bytes(ics_res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(ics.contains("BEGIN:VCALENDAR"));
        assert!(ics.contains("TRIGGER:-P1D"));
        assert!(ics.contains("TRIGGER:-PT2H"));
        assert!(ics.contains("LOCATION:Elmont"));
        assert!(!ics.contains("700 Hempstead Tpke"));
    }

    #[tokio::test]
    async fn milestone1_closes_all_zk_leaks_and_rotates_org_key() {
        let dir = std::env::temp_dir().join(format!("gr_m1_test_{}", uuid::Uuid::new_v4()));
        let db_path = dir.join("pod.db");
        let signing_path = dir.join("session_signing.key");
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = db::PodDb::open_file_zk(&db_path, &signing_path, packs).unwrap();
        let app = build_router(db.clone());

        let steward1_id = "steward-m1-a";
        let steward2_id = "steward-m1-b";
        db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, 'Steward-A', '', 4, 'boot', 'with_us', 'D1', 0, 0)",
                rusqlite::params![steward1_id],
            ).map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, 'Steward-B', '', 4, 'boot', 'with_us', 'D1', 0, 0)",
                rusqlite::params![steward2_id],
            ).map_err(|e| e.to_string())?;
            Ok(())
        })
        .unwrap();
        let c1 = format!("pod_session={}", db.create_session_for_person(steward1_id).unwrap());
        let c2 = format!("pod_session={}", db.create_session_for_person(steward2_id).unwrap());

        let org_kp = crypto_vault::zk_generate_keypair();
        let dev1 = crypto_vault::zk_generate_keypair();
        let wrap1 = crypto_vault::zk_wrap_org_secret_for_device(
            &dev1.public_key_b64u,
            steward1_id,
            &org_kp.secret_key_bytes,
        )
        .unwrap();
        let setup_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/setup")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(
                        serde_json::json!({
                            "org_pk": org_kp.public_key_b64u,
                            "device_pk": dev1.public_key_b64u,
                            "wrapped_org_sk": wrap1
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(setup_res.status(), StatusCode::OK);

        // 1) Plaintext writes to ring3_briefs, staging_areas, org_pods, activity_notes, and events.exact_address must fail closed
        for (uri, body) in [
            ("/api/ring3/briefs", r#"{"title":"Secret","body_template":"Meet at 10pm"}"#),
            ("/api/staging-areas", r#"{"name":"HQ","address":"123 Secret St","lat":40.7,"lng":-73.6,"hours":"9-5","supplies":"flyers"}"#),
            ("/api/pods", r#"{"name":"Pod1","focus_area":"Water","lead":"Maria","hosting_mode":"managed","status":"active"}"#),
            ("/api/activity-notes", r#"{"category":"safety","message":"Police at corner"}"#),
            ("/api/events", r#"{"title":"Canvass","description":"Doors","event_date":"2026-12-20","neighborhood":"Elmont","exact_address":"99 Main St","shifts":[{"label":"AM","start_time":"10:00","end_time":"12:00","capacity":10}]}"#),
        ] {
            let bad = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header("content-type", "application/json")
                        .header(header::COOKIE, &c1)
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(bad.status(), StatusCode::BAD_REQUEST, "expected 400 for plaintext {uri}");
        }

        // 2) Client-sealed writes succeed and store zero plaintext in SQLite
        let brief_id = "brief-zk-1";
        let brief_env = crypto_vault::zk_seal_envelope(
            &org_kp.public_key_b64u,
            &format!("ring3_briefs.zk|{brief_id}"),
            r#"{"title":"Hearing Tactics","body":"Meet at rear door"}"#,
        )
        .unwrap();
        let br_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/ring3/briefs")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(
                        serde_json::json!({ "id": brief_id, "zk_envelope": brief_env }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(br_res.status(), StatusCode::OK);

        let briefs_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/ring3/briefs")
                    .header(header::COOKIE, &c1)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(briefs_get.status(), StatusCode::OK);
        let briefs_body = String::from_utf8(
            axum::body::to_bytes(briefs_get.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(briefs_body.contains("v3."));
        assert!(!briefs_body.contains("rear door"));

        // 3) Pulse check-in in ZK mode scrubs person_handle to opaque person_id
        let pulse_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pulse")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(r#"{"workload":2,"readiness":4,"rest_switch":false,"need_backup":false}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pulse_res.status(), StatusCode::OK);
        let pulses = db.list_pulses().unwrap();
        assert_eq!(pulses[0].person_handle, steward1_id);

        // 4) 2-Steward key rotation: 1 Steward cannot commit; 2 Stewards can
        let new_org = crypto_vault::zk_generate_keypair();
        let new_wrap1 = crypto_vault::zk_wrap_org_secret_for_device(
            &dev1.public_key_b64u,
            steward1_id,
            &new_org.secret_key_bytes,
        )
        .unwrap();
        let req1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/rotate-request")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(
                        serde_json::json!({ "new_org_pk": new_org.public_key_b64u }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(req1.status(), StatusCode::OK);

        let early_commit = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/rotate-commit")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(
                        serde_json::json!({
                            "new_org_pk": new_org.public_key_b64u,
                            "wraps": [{ "person_id": steward1_id, "wrapped_org_sk": new_wrap1 }]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(early_commit.status(), StatusCode::BAD_REQUEST);

        let req2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/rotate-request")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c2)
                    .body(Body::from(
                        serde_json::json!({ "new_org_pk": new_org.public_key_b64u }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(req2.status(), StatusCode::OK);

        let ok_commit = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zk/rotate-commit")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &c1)
                    .body(Body::from(
                        serde_json::json!({
                            "new_org_pk": new_org.public_key_b64u,
                            "wraps": [{ "person_id": steward1_id, "wrapped_org_sk": new_wrap1 }]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_commit.status(), StatusCode::OK);
        assert_eq!(db.zk_org_pk().unwrap().as_deref(), Some(new_org.public_key_b64u.as_str()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn milestone2_byo_broadcasts_zero_pii_feed_and_opaque_unsub() {
        // 1) Youth Mode (default hempstead-ny pack) blocks email/sms, allows Zero-PII announcements + RSS, and enforces 501(c)(3)
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db.clone());

        let blocked_email = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/broadcasts/dispatch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"channel":"email","provider":"resend","subject":"Hearing","body":"Show up at 6pm","dry_run":true,"recipients":[{"person_id":"p1","destination":"a@example.org"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked_email.status(), StatusCode::BAD_REQUEST);

        let blocked_c3 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/broadcasts/dispatch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"channel":"announcement","provider":"zero_pii_feed","subject":"Vote for Jane Doe","body":"Elect Jane Doe","dry_run":false,"recipients":[]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked_c3.status(), StatusCode::BAD_REQUEST);

        let ann_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/broadcasts/dispatch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"channel":"announcement","provider":"zero_pii_feed","subject":"Water Hearing Tonight","body":"Meet at Town Hall at 6 PM.","dry_run":false,"recipients":[]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ann_ok.status(), StatusCode::OK);

        let rss_res = app
            .oneshot(Request::builder().uri("/feed/announcements.xml").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(rss_res.status(), StatusCode::OK);
        let rss = String::from_utf8(
            axum::body::to_bytes(rss_res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(rss.contains("Water Hearing Tonight"));

        // 2) Adult ZK Managed Pod: plaintext sender config fails closed; ZK-sealed config succeeds; dry-run + opaque unsubscribe works with zero PII in SQLite
        let dir = std::env::temp_dir().join(format!("gr_m2_test_{}", uuid::Uuid::new_v4()));
        let db_path = dir.join("pod.db");
        let signing_path = dir.join("session_signing.key");
        let mut packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        packs.rotate_left(1); // la-seals-demo (non-youth)
        let zk_db = db::PodDb::open_file_zk(&db_path, &signing_path, packs).unwrap();
        let zk_app = build_router(zk_db.clone());
        zk_db
            .with_tx(|tx| {
                tx.execute(
                    "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                     VALUES ('stew-1', 'Steward-1', '', 4, 'boot', 'with_us', 'D1', 0, 0)",
                    [],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })
            .unwrap();
        let z_cookie = format!("pod_session={}", zk_db.create_session_for_person("stew-1").unwrap());
        let org_kp = crypto_vault::zk_generate_keypair();
        let dev_kp = crypto_vault::zk_generate_keypair();
        let wrap = crypto_vault::zk_wrap_org_secret_for_device(
            &dev_kp.public_key_b64u,
            "stew-1",
            &org_kp.secret_key_bytes,
        )
        .unwrap();
        zk_db
            .setup_zk_org("stew-1", &org_kp.public_key_b64u, &dev_kp.public_key_b64u, &wrap)
            .unwrap();

        let bad_cfg = zk_app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sender-configs")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &z_cookie)
                    .body(Body::from(r#"{"provider":"resend","label":"Main","config_json":"{\"api_key\":\"re_secret\"}"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_cfg.status(), StatusCode::BAD_REQUEST);

        let cfg_env = crypto_vault::zk_seal_envelope(
            &org_kp.public_key_b64u,
            "sender_configs.zk|sender-resend",
            r#"{"api_key":"re_secret_never_on_disk","from_addr":"team@example.org"}"#,
        )
        .unwrap();
        let ok_cfg = zk_app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sender-configs")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &z_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "id": "sender-resend",
                            "provider": "resend",
                            "label": "Resend",
                            "zk_envelope": cfg_env
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_cfg.status(), StatusCode::OK);

        let dry1 = zk_app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/broadcasts/dispatch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &z_cookie)
                    .body(Body::from(
                        r#"{"channel":"email","provider":"resend","subject":"Beach Clean","body":"Join us Saturday","segment_label":"All","dry_run":true,"recipients":[{"person_id":"sup-1","destination":"maria@example.org"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dry1.status(), StatusCode::OK);
        let dry1_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(dry1.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(dry1_json["eligible_count"], 1);
        let unsub_path = dry1_json["sample_unsub_path"].as_str().unwrap().to_string();
        assert!(unsub_path.starts_with("/u/"));

        // Verify zero recipient email or API key is stored in SQLite
        let raw_db = std::fs::read(&db_path).unwrap();
        let raw_str = String::from_utf8_lossy(&raw_db);
        assert!(!raw_str.contains("maria@example.org"));
        assert!(!raw_str.contains("re_secret_never_on_disk"));

        // Clicking /u/:token opts out sup-1
        let unsub_res = zk_app
            .clone()
            .oneshot(Request::builder().uri(&unsub_path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(unsub_res.status(), StatusCode::OK);

        let dry2 = zk_app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/broadcasts/dispatch")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &z_cookie)
                    .body(Body::from(
                        r#"{"channel":"email","provider":"resend","subject":"Beach Clean 2","body":"Join us Sunday","segment_label":"All","dry_run":true,"recipients":[{"person_id":"sup-1","destination":"maria@example.org"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(dry2.status(), StatusCode::OK);
        let dry2_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(dry2.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(dry2_json["eligible_count"], 0);
        assert_eq!(dry2_json["skipped_opted_out"], 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn milestone3_public_petition_event_pages_dedup_waitlist_and_self_cancel() {
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db.clone());

        // 1) Create a petition with letter_mode + check public /p/:slug page
        let pet_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/petitions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Fix School Water Filters","target_name":"School Board","target_email":"board@example.org","demand_body":"Install lead filters now.","goal_signatures":50,"letter_mode":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pet_res.status(), StatusCode::OK);
        let pet_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(pet_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let pet_id = pet_json["id"].as_str().unwrap();
        let slug = pet_json["slug"].as_str().unwrap();

        let p_page = app
            .clone()
            .oneshot(Request::builder().uri(format!("/p/{slug}")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(p_page.status(), StatusCode::OK);
        let p_html = String::from_utf8(
            axum::body::to_bytes(p_page.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(p_html.contains("Fix School Water Filters"));
        assert!(p_html.contains("Write to the Board"));
        assert!(!p_html.contains("501(c)(3)"));

        // 2) Blind-hash dedup blocks duplicate signing
        let sig1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/petitions/{pet_id}/sign"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_name":"Alex","zip_or_district":"11003","dedup_hash":"hash-abc-123"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sig1.status(), StatusCode::OK);

        let sig_dup = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/petitions/{pet_id}/sign"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_name":"Alex","zip_or_district":"11003","dedup_hash":"hash-abc-123"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sig_dup.status(), StatusCode::BAD_REQUEST);

        // 3) Create 1-spot event, check /e/:id, RSVP + waitlist, then self-cancel & verify auto-promotion
        let ev_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/events")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Library Table","description":"Collect signatures","event_date":"2026-12-22","neighborhood":"Elmont","exact_address":"","shifts":[{"label":"Morning","start_time":"10:00","end_time":"12:00","capacity":1}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ev_res.status(), StatusCode::OK);
        let ev_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(ev_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let ev_id = ev_json["id"].as_str().unwrap();
        let shift_id = ev_json["shifts"][0]["id"].as_str().unwrap();

        let e_page = app
            .clone()
            .oneshot(Request::builder().uri(format!("/e/{ev_id}")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(e_page.status(), StatusCode::OK);

        let r1 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/shifts/{shift_id}/rsvp"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_handle":"First","allow_waitlist":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::OK);
        let r1_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(r1.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(r1_json["status"], "confirmed");
        let cancel_url = r1_json["cancel_url"].as_str().unwrap().to_string();

        let r2 = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/shifts/{shift_id}/rsvp"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"display_handle":"Second","allow_waitlist":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2.status(), StatusCode::OK);
        let r2_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(r2.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(r2_json["status"], "waitlist");

        // Self-cancel first RSVP -> second waitlisted volunteer is promoted to confirmed
        let cancel_res = app
            .oneshot(Request::builder().uri(&cancel_url).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(cancel_res.status(), StatusCode::OK);
        let cancel_html = String::from_utf8(
            axum::body::to_bytes(cancel_res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(cancel_html.contains("automatically promoted"));
    }

    #[tokio::test]
    async fn milestone4_follow_up_ladders_auto_enroll_and_advance() {
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db.clone());

        let lad_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/ladders")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"name":"Bring 3 Friends","trigger_event":"qr_checkin","steps":[{"delay_hours":0,"prompt":"Thank them and ask to bring 3 friends"},{"delay_hours":48,"prompt":"Invite to Tuesday hearing"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(lad_res.status(), StatusCode::OK);

        // QR check-in auto-enrolls opaque person_id into step 0
        let ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"Maya","contact":"","district":"D1","stance":"with_us","role_tag":"volunteer"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ci.status(), StatusCode::OK);

        let due_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/ladders/due")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(due_res.status(), StatusCode::OK);
        let due_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(due_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let qid = due_json["due"][0]["id"].as_str().unwrap();

        let adv = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/ladders/queue/{qid}/advance"))
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(adv.status(), StatusCode::OK);
        let adv_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(adv.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(adv_json["step_index"], 1);
        assert_eq!(adv_json["status"], "due");
    }

    #[tokio::test]
    async fn milestone5_turf_packets_device_wrapped_and_scripts() {
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let ring2_cookie = cookie_for(&db, TrustRing::Ring2Vouched);
        let app = build_router(db.clone());

        let sc_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/scripts")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        r#"{"title":"Door Script","nodes":[{"id":"q1","text":"Support clean water?"}]}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sc_res.status(), StatusCode::OK);
        let sc_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(sc_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let script_id = sc_json["id"].as_str().unwrap();

        // Plaintext packet must be rejected; device-wrapped v3 envelope succeeds
        let vol_dev = crypto_vault::zk_generate_keypair();
        let env = crypto_vault::zk_seal_envelope(
            &vol_dev.public_key_b64u,
            "turf.zk|demo-ring-2",
            r#"{"stops":[{"addr":"10 Oak St"}]}"#,
        )
        .unwrap();
        let pk_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/turf/packets")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "title": "Elmont Block 4",
                            "script_id": script_id,
                            "assigned_person_id": "demo-ring-2",
                            "packet_zk_envelope": env,
                            "stop_count": 15,
                            "expires_hours": 24
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pk_res.status(), StatusCode::OK);
        let pk_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(pk_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let packet_id = pk_json["id"].as_str().unwrap();

        let vol_get = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/turf/packets")
                    .header(header::COOKIE, &ring2_cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vol_get.status(), StatusCode::OK);

        let log_res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/turf/packets/{packet_id}/log"))
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &ring2_cookie)
                    .body(Body::from(
                        r#"{"target_ref":"stop-1","channel":"door","disposition":"with_us"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(log_res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn milestone6_zero_merge_coalition_split_box_and_counts() {
        let db = test_db();
        let steward_cookie = cookie_for(&db, TrustRing::Ring4Steward);
        let app = build_router(db.clone());
        let partner_kp = crypto_vault::zk_generate_keypair();

        let co_res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/coalitions")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &steward_cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "title": "County Clean Water Rally",
                            "description": "Joint rally without merging member lists",
                            "local_org_label": "Elmont Clean Water",
                            "partner_org_label": "Nassau Civic Alliance",
                            "partner_org_pk": partner_kp.public_key_b64u,
                            "partner_pod_url": "https://partner.example.org"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(co_res.status(), StatusCode::OK);
        let co_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(co_res.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        let cid = co_json["id"].as_str().unwrap();

        let page = app
            .clone()
            .oneshot(Request::builder().uri(format!("/c/{cid}")).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(page.status(), StatusCode::OK);

        let ci = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/coalitions/{cid}/checkin"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"choice":"partner"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ci.status(), StatusCode::OK);
        let ci_json: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(ci.into_body(), usize::MAX).await.unwrap(),
        )
        .unwrap();
        assert_eq!(ci_json["partner_count"], 1);
        assert_eq!(ci_json["combined_count"], 1);
    }

    #[tokio::test]
    async fn milestone7_and_8_pledges_voter_lookup_and_zk_sms_inbox() {
        let dir = std::env::temp_dir().join(format!("gr_m78_test_{}", uuid::Uuid::new_v4()));
        let db_path = dir.join("pod.db");
        let signing_path = dir.join("session_signing.key");
        let mut packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        packs.rotate_left(1); // Adult non-youth pack
        let db = db::PodDb::open_file_zk(&db_path, &signing_path, packs).unwrap();
        let app = build_router(db.clone());
        db.with_tx(|tx| {
            tx.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES ('stew-78', 'Steward-78', '', 4, 'boot', 'with_us', 'D1', 0, 0)",
                [],
            ).map_err(|e| e.to_string())?;
            Ok(())
        }).unwrap();
        let cookie = format!("pod_session={}", db.create_session_for_person("stew-78").unwrap());
        let org_kp = crypto_vault::zk_generate_keypair();
        let dev_kp = crypto_vault::zk_generate_keypair();
        let wrap = crypto_vault::zk_wrap_org_secret_for_device(&dev_kp.public_key_b64u, "stew-78", &org_kp.secret_key_bytes).unwrap();
        db.setup_zk_org("stew-78", &org_kp.public_key_b64u, &dev_kp.public_key_b64u, &wrap).unwrap();

        // 1) Pledge goal + self-logged tally
        let pg = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pledges")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(r#"{"title":"Yard Signs","goal_cents":50000,"donate_url":"https://donate.example.org"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pg.status(), StatusCode::OK);
        let pg_json: serde_json::Value = serde_json::from_slice(&axum::body::to_bytes(pg.into_body(), usize::MAX).await.unwrap()).unwrap();
        let pid = pg_json["id"].as_str().unwrap();
        let add = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/pledges/{pid}/add"))
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(r#"{"add_cents":2500}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(add.status(), StatusCode::OK);

        // 2) Voter file import (ZK-sealed) + local hash lookup
        let vf_env = crypto_vault::zk_seal_envelope(&org_kp.public_key_b64u, "voter.zk|1", r#"{"name":"Jane"}"#).unwrap();
        let vf_imp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/voter-file/import")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(
                        serde_json::json!({
                            "rows": [{ "lookup_hash": "sha256-jane-11003", "precinct": "ED-14", "district": "D2", "zk_envelope": vf_env }]
                        }).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vf_imp.status(), StatusCode::OK);

        let vf_lkp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/voter-file/lookup")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(r#"{"lookup_hash":"sha256-jane-11003"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(vf_lkp.status(), StatusCode::OK);

        // 3) Inbound SMS auto-seals with org_pk so SQLite never stores plaintext
        let sms_in = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sms/inbound")
                    .header("content-type", "application/json")
                    .header(header::COOKIE, &cookie)
                    .body(Body::from(r#"{"thread_hash":"th-1","body":"Where do we park tonight?"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sms_in.status(), StatusCode::OK);
        let raw_db = std::fs::read(&db_path).unwrap();
        assert!(!String::from_utf8_lossy(&raw_db).contains("Where do we park tonight?"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
