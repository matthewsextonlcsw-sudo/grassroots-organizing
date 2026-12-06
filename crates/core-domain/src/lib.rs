use std::net::IpAddr;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2_lite_hash::fnv1a64;
use thiserror::Error;
use url::{Host, Url};

mod sha2_lite_hash {
    /// Deterministic 64-bit FNV-1a hash for Canary phrasing index selection.
    pub fn fnv1a64(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }
}

/// Errors enforcing domain invariants across all grassroots organizing workflows.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("501(c)(3) charity mode cannot target political candidates or party committees")]
    CharityCandidateTargetForbidden,
    #[error("Mobius twist requires non-empty field: {0}")]
    MissingTwistField(&'static str),
    #[error("Workload must be between 1 and 3")]
    InvalidWorkload,
    #[error("Readiness must be between 1 and 5")]
    InvalidReadiness,
    #[error("Cannot promote or demote to invalid trust ring")]
    InvalidTrustRing,
    #[error("Invalid evidence stage (must be 1..=5)")]
    InvalidEvidenceStage,
    #[error("Public safety feed URL must be a valid public https:// URL")]
    InvalidPublicFeedUrl,
    #[error("501(c)(3) charity mode cannot use candidate electioneering language")]
    CharityElectioneeringTextForbidden,
    #[error("Only an active loop can be closed")]
    LoopAlreadyClosed,
    #[error("Invalid date format (expected YYYY-MM-DD)")]
    InvalidDateFormat,
}

/// Organization tax/legal operating mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OrgMode {
    Charity501c3,
    Advocacy501c4,
    Coalition,
    PoliticalClub,
}

/// Target decision-maker category.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    PublicBoard,
    AgencyCommission,
    SchoolBoard,
    PrivateCompany,
    BallotMeasure,
    Candidate,
    PartyCommittee,
}

/// Enforces the hard 501(c)(3) nonpartisan boundary on target categories.
pub fn validate_target_for_mode(mode: OrgMode, kind: TargetKind) -> Result<(), DomainError> {
    if mode == OrgMode::Charity501c3
        && matches!(kind, TargetKind::Candidate | TargetKind::PartyCommittee)
    {
        return Err(DomainError::CharityCandidateTargetForbidden);
    }
    Ok(())
}

/// Screens campaign/loop free text in 501(c)(3) mode for explicit candidate electioneering phrases.
/// Normalizes punctuation/tabs/newlines to single spaces so variants like "Elect: Bob" are caught.
pub fn validate_c3_text_nonpartisan(mode: OrgMode, text: &str) -> Result<(), DomainError> {
    if mode != OrgMode::Charity501c3 {
        return Ok(());
    }
    let normalized: String = text
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let padded = format!(" {normalized} ");
    const BLOCKED_PHRASES: [&str; 8] = [
        " elect ",
        " re-elect ",
        " reelect ",
        " defeat ",
        " vote for ",
        " vote against ",
        " endorse ",
        " candidate ",
    ];
    if BLOCKED_PHRASES.iter().any(|p| padded.contains(p)) {
        return Err(DomainError::CharityElectioneeringTextForbidden);
    }
    Ok(())
}

/// Trust Ring levels (1 = Open Web QR, 2 = Vouched Volunteer, 3 = Native Core, 4 = Steward).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "u8", into = "u8")]
pub enum TrustRing {
    Ring1Public = 1,
    Ring2Vouched = 2,
    Ring3Core = 3,
    Ring4Steward = 4,
}

impl From<TrustRing> for u8 {
    fn from(r: TrustRing) -> Self {
        r as u8
    }
}

impl TryFrom<u8> for TrustRing {
    type Error = DomainError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(TrustRing::Ring1Public),
            2 => Ok(TrustRing::Ring2Vouched),
            3 => Ok(TrustRing::Ring3Core),
            4 => Ok(TrustRing::Ring4Steward),
            _ => Err(DomainError::InvalidTrustRing),
        }
    }
}

/// Bloomberg / Bradley Tusk daily Scantron persuasion stance.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    WithUs,
    OnTheFence,
    HardNo,
}

/// Two-speed Mobius Loop rhythm + post-win Enforcement Watch.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LoopRhythm {
    Steady,
    RailroadUrgent,
    EnforcementWatch,
}

/// 5-stage evidence discipline so rehearsal or a vote is never confused with enforcement.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(try_from = "u8", into = "u8")]
pub enum EvidenceStage {
    Rehearsal = 1,
    Submitted = 2,
    Acknowledged = 3,
    OfficialVote = 4,
    EnforcedInRealLife = 5,
}

impl From<EvidenceStage> for u8 {
    fn from(s: EvidenceStage) -> Self {
        s as u8
    }
}

impl TryFrom<u8> for EvidenceStage {
    type Error = DomainError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(EvidenceStage::Rehearsal),
            2 => Ok(EvidenceStage::Submitted),
            3 => Ok(EvidenceStage::Acknowledged),
            4 => Ok(EvidenceStage::OfficialVote),
            5 => Ok(EvidenceStage::EnforcedInRealLife),
            _ => Err(DomainError::InvalidEvidenceStage),
        }
    }
}

/// A field staging area / HQ where volunteers pick up supplies and return sheets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagingArea {
    pub id: String,
    pub name: String,
    pub address: String,
    pub lat: f64,
    pub lng: f64,
    pub hours: String,
    pub supplies: String,
    pub captain: String,
}

/// A district, coastal zone, or precinct marker on the interactive map.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistrictZone {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub lat: f64,
    pub lng: f64,
    pub radius_meters: u32,
}

/// Decision-maker target inside a Local Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalTarget {
    pub id: String,
    pub name: String,
    pub kind: TargetKind,
    pub meeting_schedule: String,
    pub location: String,
    pub lat: f64,
    pub lng: f64,
    pub speaking_rules: String,
    pub speech_limit_secs: u32,
}

/// Verified local partner / community resource.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedAlly {
    pub name: String,
    pub role: String,
    pub location: String,
}

/// Numbered stop on a dummy-proof Arrow Walk Map.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkStop {
    pub id: String,
    pub order: u32,
    pub label: String,
    pub address: String,
    pub lat: f64,
    pub lng: f64,
    pub stance: Stance,
    pub notes: String,
}

/// A walk route with static/interactive map stops.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalkRoute {
    pub id: String,
    pub title: String,
    pub description: String,
    pub stops: Vec<WalkStop>,
}

/// Sample campaign seeded from a Local Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignSeed {
    pub id: String,
    pub title: String,
    pub place: String,
    pub target_name: String,
    pub target_kind: TargetKind,
    pub goal_sentence: String,
    pub shared_coalition_id: Option<String>,
    pub active_loop_title: String,
    pub active_loop_rhythm: LoopRhythm,
    pub active_loop_date: String,
    pub active_ask: String,
    pub owner: String,
    pub backup: String,
    pub evidence_stage: EvidenceStage,
}

/// Sample person seeded from a Local Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonSeed {
    pub id: String,
    pub handle_or_name: String,
    pub contact_info: String,
    pub trust_ring: TrustRing,
    pub vouched_by: String,
    pub stance: Stance,
    pub district: String,
    pub hours_logged: f32,
    pub rest_mode: bool,
}

/// Sample Ring 3 brief seeded from a Local Pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ring3BriefSeed {
    pub id: String,
    pub title: String,
    pub body_template: String,
    pub canary_slot: String,
    pub canary_variants: Vec<String>,
    pub hold_to_view: bool,
    pub expires_hours: i64,
}

/// Official public safety, 511 traffic, or NWS weather alert feed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicSafetyFeed {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub url: String,
}

/// An isolated organizing pod / working group within an organization.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrgPod {
    pub id: String,
    pub name: String,
    pub focus_area: String,
    pub lead: String,
    pub hosting_mode: String,
    pub status: String,
    pub member_count: u32,
    #[serde(default)]
    pub members: Vec<String>,
}

/// Returns true only if `ip` is a globally routable public IP address.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00
                || (seg0 & 0xffc0) == 0xfe80
                || (seg0 == 0x0064 && v6.segments()[1] == 0xff9b))
        }
    }
}

/// Validate that a user-submitted public safety feed URL is a public https:// DNS URL
/// with no embedded credentials, no private/reserved hosts, and no HTML/attribute breakouts.
pub fn validate_public_feed_url(url: &str) -> Result<(), DomainError> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.len() > 300
        || trimmed.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '"' | '\'' | '<' | '>' | '`' | '{' | '}' | '\\')
        })
    {
        return Err(DomainError::InvalidPublicFeedUrl);
    }
    let parsed = Url::parse(trimmed).map_err(|_| DomainError::InvalidPublicFeedUrl)?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some_and(|p| p != 443)
    {
        return Err(DomainError::InvalidPublicFeedUrl);
    }
    // Reject curl globbing brackets anywhere in path, query, or fragment
    if parsed.path().contains('[')
        || parsed.path().contains(']')
        || parsed.query().is_some_and(|q| q.contains('[') || q.contains(']'))
        || parsed.fragment().is_some_and(|f| f.contains('[') || f.contains(']'))
    {
        return Err(DomainError::InvalidPublicFeedUrl);
    }
    match parsed.host() {
        Some(Host::Domain(d)) => {
            let dl = d.trim_end_matches('.').to_ascii_lowercase();
            if dl.is_empty()
                || !dl.contains('.')
                || dl == "localhost"
                || dl.ends_with(".localhost")
                || dl.ends_with(".local")
                || dl.ends_with(".internal")
            {
                return Err(DomainError::InvalidPublicFeedUrl);
            }
            Ok(())
        }
        Some(Host::Ipv4(_)) | Some(Host::Ipv6(_)) | None => Err(DomainError::InvalidPublicFeedUrl),
    }
}

/// Swappable Local Pack (zero hard-coded towns in Rust).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPack {
    pub id: String,
    pub name: String,
    pub place: String,
    pub tagline: String,
    pub org_mode: OrgMode,
    #[serde(default)]
    pub anonymous_mode: bool,
    pub youth_mode: bool,
    pub civic_credit_enabled: bool,
    pub languages: Vec<String>,
    pub donate_url: String,
    pub ein_verified: bool,
    pub map_center_lat: f64,
    pub map_center_lng: f64,
    pub map_zoom: u8,
    pub last_verified_at: String,
    pub verified_by: String,
    pub targets: Vec<LocalTarget>,
    pub districts: Vec<DistrictZone>,
    #[serde(default)]
    pub staging_areas: Vec<StagingArea>,
    #[serde(default)]
    pub public_safety_feeds: Vec<PublicSafetyFeed>,
    #[serde(default)]
    pub pods: Vec<OrgPod>,
    pub verified_allies: Vec<VerifiedAlly>,
    pub sample_campaigns: Vec<CampaignSeed>,
    pub sample_walk_routes: Vec<WalkRoute>,
    pub sample_people: Vec<PersonSeed>,
    pub sample_briefs: Vec<Ring3BriefSeed>,
}

/// Redacted person view for Ring 1 / Ring 2 (contact_info is never serialized).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonPublicView {
    pub id: String,
    pub handle_or_name: String,
    pub trust_ring: TrustRing,
    pub stance: Stance,
    pub district: String,
    pub hours_logged: f32,
    pub rest_mode: bool,
}

/// Steward/Core person view (includes decrypted contact_info only for Ring 3/4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonStewardView {
    pub id: String,
    pub handle_or_name: String,
    pub contact_info: Option<String>,
    pub trust_ring: TrustRing,
    pub vouched_by: String,
    pub stance: Stance,
    pub district: String,
    pub hours_logged: f32,
    pub rest_mode: bool,
}

impl PersonStewardView {
    /// Convert to Ring 1/2 safe public view, stripping contact_info and vouched_by.
    pub fn redact_for_outer_ring(&self) -> PersonPublicView {
        PersonPublicView {
            id: self.id.clone(),
            handle_or_name: self.handle_or_name.clone(),
            trust_ring: self.trust_ring,
            stance: self.stance,
            district: self.district.clone(),
            hours_logged: self.hours_logged,
            rest_mode: self.rest_mode,
        }
    }
}

/// Mobius Loop record persisted in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobiusLoop {
    pub id: String,
    pub campaign_id: String,
    pub loop_number: u32,
    pub title: String,
    pub rhythm: LoopRhythm,
    pub action_date: String,
    pub ask: String,
    pub owner: String,
    pub backup: String,
    pub evidence_stage: EvidenceStage,
    pub status: String,
    pub twist_asked: Option<String>,
    pub twist_response: Option<String>,
    pub twist_learned: Option<String>,
    pub next_check_date: Option<String>,
}

/// Required input for the Mobius Twist Gate before any loop can close.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobiusTwistInput {
    pub asked: String,
    pub target_response: String,
    pub learned: String,
    pub next_title: String,
    pub next_owner: String,
    pub next_backup: String,
    pub next_check_date: String,
    pub evidence_stage: EvidenceStage,
}

/// Enforces the Mobius Twist Gate: closes loop N and spawns loop N+1 (or 90-day Enforcement Watch).
pub fn close_loop_and_spawn_next(
    current: &mut MobiusLoop,
    input: &MobiusTwistInput,
    now: DateTime<Utc>,
) -> Result<MobiusLoop, DomainError> {
    if current.status != "active" {
        return Err(DomainError::LoopAlreadyClosed);
    }
    if input.asked.trim().is_empty() {
        return Err(DomainError::MissingTwistField("asked"));
    }
    if input.target_response.trim().is_empty() {
        return Err(DomainError::MissingTwistField("target_response"));
    }
    if input.learned.trim().is_empty() {
        return Err(DomainError::MissingTwistField("learned"));
    }
    if input.next_owner.trim().is_empty() {
        return Err(DomainError::MissingTwistField("next_owner"));
    }
    if input.next_check_date.trim().is_empty() {
        return Err(DomainError::MissingTwistField("next_check_date"));
    }
    if NaiveDate::parse_from_str(input.next_check_date.trim(), "%Y-%m-%d").is_err() {
        return Err(DomainError::InvalidDateFormat);
    }

    current.status = "closed".to_string();
    current.evidence_stage = input.evidence_stage;
    current.twist_asked = Some(input.asked.trim().to_string());
    current.twist_response = Some(input.target_response.trim().to_string());
    current.twist_learned = Some(input.learned.trim().to_string());
    current.next_check_date = Some(input.next_check_date.trim().to_string());

    let is_win_watch = input.evidence_stage == EvidenceStage::OfficialVote;
    let next_rhythm = if is_win_watch {
        LoopRhythm::EnforcementWatch
    } else {
        LoopRhythm::Steady
    };

    let next_date = if is_win_watch {
        (now + Duration::days(90)).format("%Y-%m-%d").to_string()
    } else {
        input.next_check_date.trim().to_string()
    };

    let next_title = if is_win_watch && input.next_title.trim().is_empty() {
        format!("90-Day Enforcement Watch: {}", current.title)
    } else if input.next_title.trim().is_empty() {
        format!("Loop #{}: Follow-Up", current.loop_number + 1)
    } else {
        input.next_title.trim().to_string()
    };

    Ok(MobiusLoop {
        id: uuid::Uuid::new_v4().to_string(),
        campaign_id: current.campaign_id.clone(),
        loop_number: current.loop_number + 1,
        title: next_title,
        rhythm: next_rhythm,
        action_date: next_date,
        ask: format!("Verify & advance: {}", input.learned.trim()),
        owner: input.next_owner.trim().to_string(),
        backup: if input.next_backup.trim().is_empty() {
            current.backup.clone()
        } else {
            input.next_backup.trim().to_string()
        },
        evidence_stage: input.evidence_stage,
        status: "active".to_string(),
        twist_asked: None,
        twist_response: None,
        twist_learned: None,
        next_check_date: None,
    })
}

/// Safe operational Workload & Confidence Pulse (zero free-text youth crisis trap).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PulseCheckin {
    pub id: String,
    pub person_handle: String,
    pub workload: u8,
    pub readiness: u8,
    pub rest_switch: bool,
    pub need_backup: bool,
    pub created_at: String,
}

impl PulseCheckin {
    /// Validate operational pulse bounds.
    pub fn validate(&self) -> Result<(), DomainError> {
        if !(1..=3).contains(&self.workload) {
            return Err(DomainError::InvalidWorkload);
        }
        if !(1..=5).contains(&self.readiness) {
            return Err(DomainError::InvalidReadiness);
        }
        Ok(())
    }
}

/// Ring 3 Brief with deterministic Canary Phrasing + diagonal watermark metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ring3Brief {
    pub id: String,
    pub title: String,
    pub body_template: String,
    pub canary_slot: String,
    pub canary_variants: Vec<String>,
    pub hold_to_view: bool,
    pub expires_at: String,
}

impl Ring3Brief {
    /// Render deterministic subtle Canary phrasing for a specific Ring 3 viewer.
    pub fn render_for_viewer(&self, viewer_id: &str) -> (String, String) {
        if self.canary_variants.is_empty() {
            return (self.body_template.clone(), "default".to_string());
        }
        let h = fnv1a64(format!("{}:{}", self.id, viewer_id).as_bytes());
        let idx = (h as usize) % self.canary_variants.len();
        let variant = &self.canary_variants[idx];
        let rendered = self.body_template.replace(&self.canary_slot, variant);
        (rendered, variant.clone())
    }
}

/// Great-circle distance in meters between two lat/lng coordinates.
pub fn haversine_meters(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    const R: f64 = 6_371_000.0;
    let d_lat = (lat2 - lat1).to_radians();
    let d_lng = (lng2 - lng1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lng / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    R * c
}

/// 8-point compass bearing label from point 1 to point 2.
pub fn compass_bearing_label(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> &'static str {
    let d_lng = (lng2 - lng1).to_radians();
    let y = d_lng.sin() * lat2.to_radians().cos();
    let x = lat1.to_radians().cos() * lat2.to_radians().sin()
        - lat1.to_radians().sin() * lat2.to_radians().cos() * d_lng.cos();
    let deg = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    const DIRS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let idx = (((deg + 22.5) / 45.0).floor() as usize) % 8;
    DIRS[idx]
}

/// Estimated walking minutes at ~80 meters/minute (minimum 1 min).
pub fn estimate_walk_minutes(meters: f64) -> u32 {
    ((meters / 80.0).round() as u32).max(1)
}

/// Nearest-neighbor walking route optimizer starting from Stop #1, re-numbering 1..=N.
pub fn optimize_walk_stops(stops: &[WalkStop]) -> Vec<WalkStop> {
    if stops.len() <= 2 {
        return stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let mut cloned = s.clone();
                cloned.order = (i + 1) as u32;
                cloned
            })
            .collect();
    }

    let mut remaining: Vec<WalkStop> = stops.to_vec();
    remaining.sort_by_key(|s| s.order);
    let mut ordered = Vec::with_capacity(remaining.len());
    let mut current = remaining.remove(0);
    current.order = 1;
    ordered.push(current.clone());

    while !remaining.is_empty() {
        let mut best_idx = 0usize;
        let mut best_dist = f64::INFINITY;
        for (i, cand) in remaining.iter().enumerate() {
            let d = haversine_meters(current.lat, current.lng, cand.lat, cand.lng);
            if d < best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        let mut next = remaining.remove(best_idx);
        next.order = (ordered.len() + 1) as u32;
        current = next.clone();
        ordered.push(next);
    }
    ordered
}

/// Generate a nature-word + 3-digit anonymous codename (e.g. "Oak-482").
/// Uses 30 words × 900 numbers = 27,000 combinations from independent bits of `seed`.
pub fn generate_anonymous_codename(seed: u64) -> String {
    const WORDS: [&str; 30] = [
        "Oak", "Cedar", "Maple", "Pine", "Birch", "River", "Harbor", "Meadow", "Brook", "Linden",
        "Willow", "Alder", "Aspen", "Cypress", "Elm", "Fern", "Glade", "Hazel", "Juniper", "Laurel",
        "Moss", "Orchard", "Poplar", "Ridge", "Sage", "Spruce", "Sycamore", "Timber", "Valley", "Wren",
    ];
    let word = WORDS[((seed >> 16) as usize) % WORDS.len()];
    let num = (seed % 900) + 100;
    format!("{word}-{num}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charity_501c3_rejects_candidate_and_party_targets() {
        assert_eq!(
            validate_target_for_mode(OrgMode::Charity501c3, TargetKind::Candidate),
            Err(DomainError::CharityCandidateTargetForbidden)
        );
        assert_eq!(
            validate_target_for_mode(OrgMode::Charity501c3, TargetKind::PartyCommittee),
            Err(DomainError::CharityCandidateTargetForbidden)
        );
        assert!(validate_target_for_mode(OrgMode::Charity501c3, TargetKind::PublicBoard).is_ok());
        assert!(validate_target_for_mode(OrgMode::PoliticalClub, TargetKind::Candidate).is_ok());
    }

    #[test]
    fn mobius_twist_gate_requires_fields_and_spawns_90_day_watch_on_vote() {
        let mut loop1 = MobiusLoop {
            id: "l1".into(),
            campaign_id: "c1".into(),
            loop_number: 1,
            title: "Town Board Hearing".into(),
            rhythm: LoopRhythm::Steady,
            action_date: "2026-12-10".into(),
            ask: "Adopt resolution".into(),
            owner: "Maya".into(),
            backup: "Jordan".into(),
            evidence_stage: EvidenceStage::Submitted,
            status: "active".into(),
            twist_asked: None,
            twist_response: None,
            twist_learned: None,
            next_check_date: None,
        };

        let bad = MobiusTwistInput {
            asked: "".into(),
            target_response: "Passed 6-0".into(),
            learned: "Need to watch implementation".into(),
            next_title: "".into(),
            next_owner: "Jordan".into(),
            next_backup: "".into(),
            next_check_date: "2027-01-10".into(),
            evidence_stage: EvidenceStage::OfficialVote,
        };
        assert_eq!(
            close_loop_and_spawn_next(&mut loop1, &bad, Utc::now()).unwrap_err(),
            DomainError::MissingTwistField("asked")
        );

        let good = MobiusTwistInput {
            asked: "Adopt resolution".into(),
            ..bad
        };
        let next = close_loop_and_spawn_next(&mut loop1, &good, Utc::now()).unwrap();
        assert_eq!(loop1.status, "closed");
        assert_eq!(next.loop_number, 2);
        assert_eq!(next.rhythm, LoopRhythm::EnforcementWatch);
        assert!(next.title.contains("90-Day Enforcement Watch"));
    }

    #[test]
    fn outer_ring_redacts_contact_info() {
        let steward_view = PersonStewardView {
            id: "p1".into(),
            handle_or_name: "Volunteer-7".into(),
            contact_info: Some("516-555-0199".into()),
            trust_ring: TrustRing::Ring2Vouched,
            vouched_by: "Dr. Tammie".into(),
            stance: Stance::OnTheFence,
            district: "District 1".into(),
            hours_logged: 4.5,
            rest_mode: false,
        };
        let pub_json = serde_json::to_string(&steward_view.redact_for_outer_ring()).unwrap();
        assert!(!pub_json.contains("516-555-0199"));
        assert!(!pub_json.contains("Dr. Tammie"));
    }

    #[test]
    fn canary_variant_is_deterministic_per_viewer() {
        let brief = Ring3Brief {
            id: "b1".into(),
            title: "Testimony Order".into(),
            body_template: "Meet at {{DOOR}} at 6:30 PM.".into(),
            canary_slot: "{{DOOR}}".into(),
            canary_variants: vec![
                "the main pavilion".into(),
                "the east entrance".into(),
                "the front steps".into(),
            ],
            hold_to_view: true,
            expires_at: "2026-12-12T00:00:00Z".into(),
        };
        let (a1, v1) = brief.render_for_viewer("steward-alex");
        let (a2, v2) = brief.render_for_viewer("steward-alex");
        assert_eq!(a1, a2);
        assert_eq!(v1, v2);
        assert!(!a1.contains("{{DOOR}}"));
    }

    #[test]
    fn optimize_walk_stops_shortens_zigzag_and_computes_bearing() {
        let stops = vec![
            WalkStop {
                id: "1".into(),
                order: 1,
                label: "Start".into(),
                address: "A".into(),
                lat: 40.7000,
                lng: -73.7000,
                stance: Stance::WithUs,
                notes: "".into(),
            },
            WalkStop {
                id: "2".into(),
                order: 2,
                label: "Far East".into(),
                address: "B".into(),
                lat: 40.7000,
                lng: -73.6500,
                stance: Stance::OnTheFence,
                notes: "".into(),
            },
            WalkStop {
                id: "3".into(),
                order: 3,
                label: "Close East".into(),
                address: "C".into(),
                lat: 40.7000,
                lng: -73.6900,
                stance: Stance::OnTheFence,
                notes: "".into(),
            },
        ];
        let opt = optimize_walk_stops(&stops);
        assert_eq!(opt[0].id, "1");
        assert_eq!(opt[1].id, "3");
        assert_eq!(opt[2].id, "2");
        assert_eq!(opt[1].order, 2);
        assert_eq!(opt[2].order, 3);
        assert_eq!(compass_bearing_label(40.7000, -73.7000, 40.7000, -73.6500), "E");
        assert!(estimate_walk_minutes(haversine_meters(40.7, -73.7, 40.7, -73.69)) >= 5);
    }

    #[test]
    fn anonymous_codename_and_pack_default_work() {
        let code = generate_anonymous_codename(12345);
        assert!(code.contains('-'));
        assert!(code.len() >= 6);
        let sample = include_str!("../../../packs/hempstead-ny.json");
        let pack: LocalPack = serde_json::from_str(sample).unwrap();
        assert!(!pack.anonymous_mode);
    }

    #[test]
    fn validate_public_feed_url_blocks_http_private_userinfo_ipv6_and_xss_chars() {
        assert!(validate_public_feed_url("https://511ny.org").is_ok());
        assert!(validate_public_feed_url("https://10.example.org/feed").is_ok());
        assert!(validate_public_feed_url("http://511ny.org").is_err());
        assert!(validate_public_feed_url("https://localhost:8080/feed").is_err());
        assert!(validate_public_feed_url("https://127.0.0.1/feed").is_err());
        assert!(validate_public_feed_url("https://192.168.1.10/feed").is_err());
        assert!(validate_public_feed_url("https://172.16.0.1/feed").is_err());
        assert!(validate_public_feed_url("https://100.64.0.1/feed").is_err());
        assert!(validate_public_feed_url("https://0.0.0.0/feed").is_err());
        assert!(validate_public_feed_url("https://[::1]/feed").is_err());
        assert!(validate_public_feed_url("https://[::ffff:127.0.0.1]/feed").is_err());
        assert!(validate_public_feed_url("https://[fe80::1]/feed").is_err());
        assert!(validate_public_feed_url("https://ok@127.0.0.1/feed").is_err());
        assert!(validate_public_feed_url("https://user:pass@example.com/feed").is_err());
        assert!(validate_public_feed_url("https://2130706433/feed").is_err());
        assert!(validate_public_feed_url("https://evil.com/\"onclick=\"x").is_err());
        assert!(validate_public_feed_url("https://example.com/[1-10]").is_err());
    }
}
