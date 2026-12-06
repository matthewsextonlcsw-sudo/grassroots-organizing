mod ai;
mod db;
mod ui;

use std::{fs, net::SocketAddr, path::Path};

use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use core_domain::{
    validate_target_for_mode, LocalPack, MobiusTwistInput, PersonPublicView, PulseCheckin,
    StagingArea, Stance, TargetKind,
};
use db::PodDb;
use pdf_kit::{
    render_action_sheet_html, render_bilingual_qr_flyer_html, render_impact_report_html,
    render_walk_map_sheet_html, ImpactMetrics,
};
use serde::Deserialize;

fn load_packs_from_dir(dir: &str) -> Vec<LocalPack> {
    let mut out = Vec::new();
    let order = ["hempstead-ny.json", "la-seals-demo.json", "club-demo.json"];
    for file in order {
        let p = Path::new(dir).join(file);
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(pack) = serde_json::from_str::<LocalPack>(&raw) {
                out.push(pack);
            }
        }
    }
    out
}

pub fn build_router(db: PodDb) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/manifest.json", get(serve_manifest))
        .route("/sw.js", get(serve_sw))
        .route("/health", get(health))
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
        .route("/api/backup/split-key", post(split_key_backup))
        .route("/api/ring3/briefs", get(get_ring3_briefs))
        .route("/print/action-sheet", get(print_action_sheet))
        .route("/print/flyer", get(print_flyer))
        .route("/print/walk-map", get(print_walk_map))
        .route("/print/impact-report", get(print_impact_report))
        .with_state(db)
}

async fn serve_index() -> impl IntoResponse {
    Html(ui::INDEX_HTML)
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

#[derive(Deserialize)]
struct StateQuery {
    ring: Option<u8>,
}

async fn get_state(State(db): State<PodDb>, Query(q): Query<StateQuery>) -> impl IntoResponse {
    let ring = q.ring.unwrap_or(4);
    let mut pack = db.active_pack().unwrap();
    if ring < 3 || pack.anonymous_mode {
        pack.sample_people.clear();
        if ring < 3 {
            pack.sample_briefs.clear();
        }
    }
    let campaigns = db.list_campaigns().unwrap_or_default();
    let loops = db.list_loops().unwrap_or_default();
    let people_steward = db.list_people_steward().unwrap_or_default();
    let people_json: serde_json::Value = if ring >= 3 && !pack.anonymous_mode {
        serde_json::to_value(&people_steward).unwrap()
    } else {
        let redacted: Vec<PersonPublicView> = people_steward
            .iter()
            .map(|p| p.redact_for_outer_ring())
            .collect();
        serde_json::to_value(&redacted).unwrap()
    };
    let walk_routes = db.list_walk_routes().unwrap_or_default();
    let staging_areas = db.list_staging_areas().unwrap_or_default();
    let activity_notes = db.list_active_notes().unwrap_or_default();
    let pods = db.list_pods().unwrap_or_default();
    let marketing_channels = db.list_marketing_channels().unwrap_or_default();
    let ab_pitches = db.list_ab_pitches().unwrap_or_default();
    let leader_huddle = if ring >= 3 {
        db.list_leader_messages().unwrap_or_default()
    } else {
        vec![]
    };
    let pulses = db.list_pulses().unwrap_or_default();
    let briefs = if ring >= 3 {
        db.list_ring3_briefs_for_viewer("steward-demo").unwrap_or_default()
    } else {
        vec![]
    };
    let audit = if ring >= 4 {
        db.list_audit_log().unwrap_or_default()
    } else {
        vec![]
    };

    Json(serde_json::json!({
        "pack": pack,
        "campaigns": campaigns,
        "loops": loops,
        "people": people_json,
        "walk_routes": walk_routes,
        "staging_areas": staging_areas,
        "activity_notes": activity_notes,
        "pods": pods,
        "marketing_channels": marketing_channels,
        "ab_pitches": ab_pitches,
        "leader_huddle": leader_huddle,
        "pulses": pulses,
        "ring3_briefs": briefs,
        "audit_log": audit
    }))
}

#[derive(Deserialize)]
struct SwitchPackReq {
    pack_id: String,
}

async fn switch_pack(State(db): State<PodDb>, Json(req): Json<SwitchPackReq>) -> impl IntoResponse {
    if let Some(pack) = db.packs.iter().find(|p| p.id == req.pack_id).cloned() {
        let _ = db.load_pack(&pack);
        (StatusCode::OK, Json(serde_json::json!({ "switched_to": pack.id })))
    } else {
        (StatusCode::NOT_FOUND, Json(serde_json::json!({ "error": "Pack not found" })))
    }
}

#[derive(Deserialize)]
struct AnonymousModeReq {
    enabled: bool,
}

async fn set_anonymous_mode(
    State(db): State<PodDb>,
    Json(req): Json<AnonymousModeReq>,
) -> impl IntoResponse {
    let pack = db.set_anonymous_mode(req.enabled).unwrap();
    Json(serde_json::json!({ "anonymous_mode": pack.anonymous_mode }))
}

#[derive(Deserialize)]
struct AddPublicFeedReq {
    label: String,
    kind: String,
    url: String,
}

async fn add_public_safety_feed(
    State(db): State<PodDb>,
    Json(req): Json<AddPublicFeedReq>,
) -> impl IntoResponse {
    if let Err(e) = core_domain::validate_public_feed_url(&req.url) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        );
    }
    let feed = db
        .add_public_safety_feed(&req.label, &req.kind, &req.url)
        .unwrap();
    (StatusCode::OK, Json(serde_json::to_value(feed).unwrap()))
}

#[derive(Deserialize)]
struct CreatePodReq {
    name: String,
    focus_area: String,
    lead: String,
    hosting_mode: String,
    status: String,
}

async fn create_pod(State(db): State<PodDb>, Json(req): Json<CreatePodReq>) -> impl IntoResponse {
    let pod = db
        .add_pod(&req.name, &req.focus_area, &req.lead, &req.hosting_mode, &req.status)
        .unwrap();
    Json(serde_json::to_value(pod).unwrap())
}

#[derive(Deserialize)]
struct PodMemberReq {
    member: String,
}

async fn add_pod_member(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PodMemberReq>,
) -> impl IntoResponse {
    let pod = db.add_pod_member(&id, &req.member).unwrap();
    Json(serde_json::to_value(pod).unwrap())
}

async fn remove_pod_member(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PodMemberReq>,
) -> impl IntoResponse {
    let pod = db.remove_pod_member(&id, &req.member).unwrap();
    Json(serde_json::to_value(pod).unwrap())
}

#[derive(Deserialize)]
struct LeaderHuddleReq {
    sender: String,
    sender_role: String,
    pod_name: String,
    body: String,
    ring: u8,
}

async fn post_leader_huddle(
    State(db): State<PodDb>,
    Json(req): Json<LeaderHuddleReq>,
) -> impl IntoResponse {
    if req.ring < 3 {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Leaders-Only Huddle requires Ring 3 Pod Leader or Ring 4 Org Leader." })),
        );
    }
    let msg = db
        .add_leader_message(&req.sender, &req.sender_role, &req.pod_name, &req.body)
        .unwrap();
    (StatusCode::OK, Json(serde_json::to_value(msg).unwrap()))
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
    State(db): State<PodDb>,
    Json(req): Json<CreateCampaignReq>,
) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    if let Err(e) = validate_target_for_mode(pack.org_mode, req.target_kind) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        );
    }
    let camp = db
        .add_campaign(
            &req.title,
            &pack.place,
            &req.target_name,
            req.target_kind,
            &req.goal_sentence,
            req.anonymous_locked,
        )
        .unwrap();
    (StatusCode::OK, Json(serde_json::to_value(camp).unwrap()))
}

#[derive(Deserialize)]
struct ChannelHitReq {
    is_referral: bool,
}

async fn hit_channel(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<ChannelHitReq>,
) -> impl IntoResponse {
    let _ = db.record_channel_hit(&id, req.is_referral);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct PitchRecordReq {
    converted: bool,
}

async fn record_pitch(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PitchRecordReq>,
) -> impl IntoResponse {
    let _ = db.record_pitch_result(&id, req.converted);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(serde::Serialize)]
struct NewsItem {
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

fn decode_xml_entities(s: &str) -> String {
    s.replace("<![CDATA[", "")
        .replace("]]>", "")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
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
        if !title.is_empty() && !link.is_empty() {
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

async fn news_radar(
    State(db): State<PodDb>,
    Query(q): Query<NewsRadarQuery>,
) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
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

    // 1. Pack-aware local civic radar items
    items.push(NewsItem {
        title: format!("{}: Upcoming {} public comment & agenda watch", pack.place, target_name),
        link: "https://news.google.com/search?q=".to_string() + &pack.place.replace(' ', "+"),
        published: "Local Watch".into(),
        source: format!("{} Civic Desk", pack.place),
        scope: "local".into(),
        source_type: "local_civic_brief".into(),
        ai_takeaway: format!(
            "Why it matters: Connects directly to \"{}\". Suggested push: invite 3 neighbors to sign the speaker list and stick to a clear 3-minute ask.",
            first_camp
        ),
    });

    // 2. Live National RSS scan (NPR News) with graceful offline fallback
    if scope_filter != "local" {
        if let Ok(out) = std::process::Command::new("curl")
            .args(["-sfL", "--max-time", "3", "https://feeds.npr.org/1001/rss.xml"])
            .output()
        {
            if out.status.success() {
                let xml = String::from_utf8_lossy(&out.stdout);
                let mut parsed = parse_rss_items(&xml, "NPR National News", "national");
                live_rss_count = parsed.len();
                for it in &mut parsed {
                    it.ai_takeaway = format!(
                        "Why it matters: National policy context for {}. Nonpartisan frame: ask how {} can protect local residents without mentioning candidates.",
                        pack.place, target_name
                    );
                }
                items.extend(parsed);
            }
        }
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

    Json(serde_json::json!({
        "items": items,
        "live_rss_count": live_rss_count,
        "pack_place": pack.place
    }))
}

#[derive(Deserialize)]
struct CheckinReq {
    handle: String,
    contact: String,
    district: String,
    stance: Stance,
    role_tag: String,
}

async fn checkin(State(db): State<PodDb>, Json(req): Json<CheckinReq>) -> impl IntoResponse {
    let id = db
        .add_checkin(&req.handle, &req.contact, &req.district, req.stance, &req.role_tag)
        .unwrap();
    Json(serde_json::json!({ "id": id, "trust_ring": 1 }))
}

#[derive(Deserialize)]
struct StanceReq {
    stance: Stance,
}

async fn update_stance(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<StanceReq>,
) -> impl IntoResponse {
    let _ = db.update_person_stance(&id, req.stance);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct RingReq {
    new_ring: u8,
    actor: String,
}

async fn update_ring(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<RingReq>,
) -> impl IntoResponse {
    let _ = db.update_person_ring(&id, req.new_ring, &req.actor);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct InviteReq {
    target_ring: u8,
    created_by: String,
}

async fn create_invite(State(db): State<PodDb>, Json(req): Json<InviteReq>) -> impl IntoResponse {
    let (code, expires_at) = db
        .create_single_use_invite(req.target_ring, &req.created_by)
        .unwrap();
    Json(serde_json::json!({ "code": code, "expires_at": expires_at }))
}

#[derive(Deserialize)]
struct RailroadReq {
    title: String,
    ask: String,
    owner: String,
}

async fn launch_railroad(State(db): State<PodDb>, Json(req): Json<RailroadReq>) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    if let Some(c) = pack.sample_campaigns.first() {
        if let Err(e) = validate_target_for_mode(pack.org_mode, c.target_kind) {
            return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() })));
        }
    }
    let next = db.launch_railroad_loop(&req.title, &req.ask, &req.owner).unwrap();
    (StatusCode::OK, Json(serde_json::to_value(next).unwrap()))
}

async fn twist_loop(
    State(db): State<PodDb>,
    AxumPath(id): AxumPath<String>,
    Json(input): Json<MobiusTwistInput>,
) -> impl IntoResponse {
    match db.twist_close_loop(&id, &input) {
        Ok(next) => (StatusCode::OK, Json(serde_json::to_value(next).unwrap())),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e }))),
    }
}

#[derive(Deserialize)]
struct AddStopReq {
    label: String,
    address: String,
    lat: f64,
    lng: f64,
    notes: String,
}

async fn add_walk_stop(
    State(db): State<PodDb>,
    AxumPath(route_id): AxumPath<String>,
    Json(req): Json<AddStopReq>,
) -> impl IntoResponse {
    let stop = db
        .add_walk_stop(&route_id, &req.label, &req.address, req.lat, req.lng, &req.notes)
        .unwrap();
    Json(serde_json::to_value(stop).unwrap())
}

async fn update_walk_stop_stance(
    State(db): State<PodDb>,
    AxumPath((_route_id, stop_id)): AxumPath<(String, String)>,
    Json(req): Json<StanceReq>,
) -> impl IntoResponse {
    let _ = db.update_walk_stop_stance(&stop_id, req.stance);
    Json(serde_json::json!({ "ok": true }))
}

async fn optimize_walk_route(
    State(db): State<PodDb>,
    AxumPath(route_id): AxumPath<String>,
) -> impl IntoResponse {
    let stops = db.optimize_walk_route(&route_id).unwrap_or_default();
    Json(serde_json::json!({ "ok": true, "stops": stops }))
}

#[derive(Deserialize)]
struct MoveStopReq {
    delta: i32,
}

async fn move_walk_stop(
    State(db): State<PodDb>,
    AxumPath((route_id, stop_id)): AxumPath<(String, String)>,
    Json(req): Json<MoveStopReq>,
) -> impl IntoResponse {
    let _ = db.reorder_walk_stop(&route_id, &stop_id, req.delta);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct AddStagingReq {
    name: String,
    address: String,
    lat: f64,
    lng: f64,
    hours: String,
    supplies: String,
    captain: String,
}

async fn add_staging_area(
    State(db): State<PodDb>,
    Json(req): Json<AddStagingReq>,
) -> impl IntoResponse {
    let sa = StagingArea {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        address: req.address,
        lat: req.lat,
        lng: req.lng,
        hours: req.hours,
        supplies: req.supplies,
        captain: req.captain,
    };
    let saved = db.add_staging_area(sa).unwrap();
    Json(serde_json::to_value(saved).unwrap())
}

#[derive(Deserialize)]
struct AddNoteReq {
    category: String,
    message: String,
    author: String,
    lat: Option<f64>,
    lng: Option<f64>,
    ring: Option<u8>,
}

async fn add_activity_note(
    State(db): State<PodDb>,
    Json(req): Json<AddNoteReq>,
) -> impl IntoResponse {
    if req.ring.unwrap_or(2) < 2 {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Ring 2+ vouched organizer required to post live field notes" })),
        );
    }
    if req.message.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Message cannot be empty" })),
        );
    }
    let id = db
        .add_activity_note(&req.category, req.message.trim(), &req.author, req.lat, req.lng)
        .unwrap();
    (StatusCode::OK, Json(serde_json::json!({ "id": id })))
}

async fn resolve_activity_note(
    State(db): State<PodDb>,
    AxumPath(note_id): AxumPath<String>,
) -> impl IntoResponse {
    let _ = db.resolve_activity_note(&note_id);
    Json(serde_json::json!({ "ok": true }))
}

#[derive(Deserialize)]
struct AiAssistReq {
    side: ai::AiSide,
    task: ai::AiTask,
    prompt: String,
    ring: Option<u8>,
}

async fn ai_assist(State(db): State<PodDb>, Json(req): Json<AiAssistReq>) -> impl IntoResponse {
    let ring = req.ring.unwrap_or(1);
    if req.side == ai::AiSide::Organizer && ring < 3 {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Organizer AI Ops Assistant requires Ring 3 or Ring 4 access" })),
        );
    }
    let pack = db.active_pack().unwrap();
    let loops = db.list_loops().unwrap_or_default();
    let people = db.list_people_steward().unwrap_or_default();
    let routes = db.list_walk_routes().unwrap_or_default();
    let testimonies = db.testimonies_count().unwrap_or(0);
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
    (StatusCode::OK, Json(serde_json::to_value(resp).unwrap()))
}

#[derive(Deserialize)]
struct PulseReq {
    person_handle: String,
    workload: u8,
    readiness: u8,
    rest_switch: bool,
    need_backup: bool,
}

async fn submit_pulse(State(db): State<PodDb>, Json(req): Json<PulseReq>) -> impl IntoResponse {
    let p = PulseCheckin {
        id: uuid::Uuid::new_v4().to_string(),
        person_handle: req.person_handle,
        workload: req.workload,
        readiness: req.readiness,
        rest_switch: req.rest_switch,
        need_backup: req.need_backup,
        created_at: Utc::now().to_rfc3339(),
    };
    match db.add_pulse(&p) {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "ok": true }))),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e }))),
    }
}

#[derive(Deserialize)]
struct TestimonyReq {
    speaker: String,
}

async fn log_testimony(State(db): State<PodDb>, Json(req): Json<TestimonyReq>) -> impl IntoResponse {
    let count = db.log_testimony(&req.speaker).unwrap_or(1);
    Json(serde_json::json!({ "testimonies_logged": count }))
}

#[derive(Deserialize)]
struct ExportReq {
    steward_name: String,
}

async fn request_export(State(db): State<PodDb>, Json(req): Json<ExportReq>) -> impl IntoResponse {
    let (approvals, unlocked) = db.request_export_approval(&req.steward_name).unwrap();
    Json(serde_json::json!({ "approvals": approvals, "unlocked": unlocked }))
}

async fn split_key_backup(State(db): State<PodDb>) -> impl IntoResponse {
    let shares = db.generate_split_key_shares();
    Json(serde_json::json!({ "threshold": 2, "total": 3, "shares": shares }))
}

async fn get_ring3_briefs(State(db): State<PodDb>) -> impl IntoResponse {
    let briefs = db.list_ring3_briefs_for_viewer("steward-demo").unwrap_or_default();
    Json(serde_json::json!({ "briefs": briefs }))
}

async fn print_action_sheet(State(db): State<PodDb>) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    let camp = &pack.sample_campaigns[0];
    let loops = db.list_loops().unwrap_or_default();
    let active = loops.first().unwrap();
    Html(render_action_sheet_html(&pack, camp, active))
}

async fn print_flyer(State(db): State<PodDb>) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    let camp = &pack.sample_campaigns[0];
    let url = format!("https://{}.mobiusrelay.org/checkin", pack.id);
    Html(render_bilingual_qr_flyer_html(&pack, camp, &url))
}

async fn print_walk_map(State(db): State<PodDb>) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    let routes = db.list_walk_routes().unwrap_or_default();
    let staging = db.list_staging_areas().unwrap_or_default();
    Html(render_walk_map_sheet_html(&pack, &routes[0], &staging))
}

async fn print_impact_report(State(db): State<PodDb>) -> impl IntoResponse {
    let pack = db.active_pack().unwrap();
    let people = db.list_people_steward().unwrap_or_default();
    let loops = db.list_loops().unwrap_or_default();
    let pulses = db.list_pulses().unwrap_or_default();
    let avg_readiness = if pulses.is_empty() {
        4.2
    } else {
        pulses.iter().map(|p| p.readiness as f32).sum::<f32>() / pulses.len() as f32
    };
    let metrics = ImpactMetrics {
        total_participants: people.len(),
        repeat_participants: people.iter().filter(|p| p.hours_logged > 0.0).count(),
        total_hours: people.iter().map(|p| p.hours_logged).sum(),
        testimonies_logged: db.testimonies_count().unwrap_or(1),
        loops_completed: loops.iter().filter(|l| l.status == "closed").count(),
        avg_readiness,
        on_the_fence_count: people.iter().filter(|p| p.stance == Stance::OnTheFence).count(),
    };
    Html(render_impact_report_html(&pack, &metrics))
}

#[tokio::main]
async fn main() {
    let packs_dir = if Path::new("packs").exists() {
        "packs"
    } else {
        "/Volumes/AI Projects/GrassrootsCheck/packs"
    };
    let packs = load_packs_from_dir(packs_dir);
    let _ = fs::create_dir_all("data");
    let db = PodDb::open("data/grassroots.db", packs).expect("open sqlite pod db");

    let app = build_router(db);
    let addr: SocketAddr = "127.0.0.1:8790".parse().unwrap();
    println!("Grassroots Organizing pod-server listening on http://{addr}");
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
    async fn health_and_ring_redaction_work_end_to_end() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        assert_eq!(packs.len(), 3);
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let h = app
            .clone()
            .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(h.status(), StatusCode::OK);

        // Ring 1 public view must NOT expose encrypted steward email
        let r1 = app
            .oneshot(
                Request::builder()
                    .uri("/api/state?ring=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r1.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(r1.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(!text.contains("fromprotesttopolicy@gmail.com"));
        assert!(!text.contains("516-555-0188"));
    }

    #[tokio::test]
    async fn anonymous_mode_strips_contacts_and_refuses_pii() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let toggle = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/org/anonymous-mode")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"enabled":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(toggle.status(), StatusCode::OK);

        let ci = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/checkin")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"handle":"real@example.com","contact":"516-555-9999","district":"District 1","stance":"with_us","role_tag":"in"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ci.status(), StatusCode::OK);

        let r4 = app
            .oneshot(
                Request::builder()
                    .uri("/api/state?ring=4")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r4.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(r4.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("\"anonymous_mode\":true"));
        assert!(!text.contains("516-555-9999"));
        assert!(!text.contains("real@example.com"));
        assert!(!text.contains("fromprotesttopolicy@gmail.com"));
    }

    #[tokio::test]
    async fn public_safety_feed_validates_https_and_persists() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/public-alerts/feeds")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"label":"Bad Local","kind":"traffic_511","url":"http://127.0.0.1/feed"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let good = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/public-alerts/feeds")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"label":"511NY Custom","kind":"traffic_511","url":"https://511ny.org/custom"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(good.status(), StatusCode::OK);

        let state = app
            .oneshot(
                Request::builder()
                    .uri("/api/state?ring=1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(state.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("511NY Custom"));
    }

    #[tokio::test]
    async fn org_pods_list_and_create_work() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let created = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pods")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"name":"Freeport Youth Pod","focus_area":"Library Flyers","lead":"Sam","hosting_mode":"Self-Hosted Free","status":"active"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created.status(), StatusCode::OK);

        let state = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/state?ring=3")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(state.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("Elmont Youth Civic Lab Pod"));
        assert!(text.contains("Freeport Youth Pod"));

        let add_mem = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pods/pod-elmont/members")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"member":"Jordan-Test"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(add_mem.status(), StatusCode::OK);
        let add_bytes = axum::body::to_bytes(add_mem.into_body(), usize::MAX).await.unwrap();
        assert!(String::from_utf8(add_bytes.to_vec()).unwrap().contains("Jordan-Test"));

        let rem_mem = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/pods/pod-elmont/members/remove")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"member":"Jordan-Test"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(rem_mem.status(), StatusCode::OK);
        let rem_bytes = axum::body::to_bytes(rem_mem.into_body(), usize::MAX).await.unwrap();
        assert!(!String::from_utf8(rem_bytes.to_vec()).unwrap().contains("Jordan-Test"));
    }

    #[tokio::test]
    async fn leader_huddle_is_ring3_plus_only() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let r2_post = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/leader-huddle")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"sender":"Anon","sender_role":"Volunteer","pod_name":"All","body":"Probe","ring":2}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r2_post.status(), StatusCode::FORBIDDEN);

        let r3_post = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/leader-huddle")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"sender":"Joan S.","sender_role":"Pod Leader","pod_name":"Elmont Pod","body":"Secret staging backup plan","ring":3}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r3_post.status(), StatusCode::OK);

        let r2_state = app
            .clone()
            .oneshot(Request::builder().uri("/api/state?ring=2").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let r2_text = String::from_utf8(axum::body::to_bytes(r2_state.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
        assert!(!r2_text.contains("Secret staging backup plan"));

        let r3_state = app
            .oneshot(Request::builder().uri("/api/state?ring=3").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let r3_text = String::from_utf8(axum::body::to_bytes(r3_state.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
        assert!(r3_text.contains("Secret staging backup plan"));
    }

    #[tokio::test]
    async fn campaigns_and_marketing_enforce_501c3_and_track_hits() {
        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let blocked = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/campaigns")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"title":"Elect Bob","target_name":"Bob","target_kind":"candidate","goal_sentence":"Win","anonymous_locked":false}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::BAD_REQUEST);

        let ok_camp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/campaigns")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"title":"Clean Crosswalks","target_name":"Town Board","target_kind":"public_board","goal_sentence":"Add 4 crosswalks","anonymous_locked":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_camp.status(), StatusCode::OK);

        let hit = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/marketing/channels/ch-lib/hit")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"is_referral":false}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(hit.status(), StatusCode::OK);

        let pitch = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/marketing/pitches/pitch-a/record")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"converted":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pitch.status(), StatusCode::OK);

        let state = app
            .oneshot(Request::builder().uri("/api/state?ring=3").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let text = String::from_utf8(axum::body::to_bytes(state.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
        assert!(text.contains("Clean Crosswalks"));
    }

    #[tokio::test]
    async fn news_radar_parses_rss_and_returns_takeaways() {
        let sample_rss = r#"<rss><channel>
            <item><title><![CDATA[Town Zoning &amp; Housing Update]]></title><link>https://example.org/news1</link><pubDate>Fri, 05 Dec 2026</pubDate></item>
        </channel></rss>"#;
        let parsed = parse_rss_items(sample_rss, "Test Feed", "national");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title, "Town Zoning & Housing Update");

        let packs = load_packs_from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs"));
        let db = PodDb::open(":memory:", packs).unwrap();
        let app = build_router(db);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/news-radar?scope=local")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let text = String::from_utf8(axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
        assert!(text.contains("Why it matters:"));
    }
}
