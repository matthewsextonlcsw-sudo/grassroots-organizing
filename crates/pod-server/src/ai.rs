use core_domain::{LocalPack, MobiusLoop, OrgMode, PersonStewardView, Stance, TrustRing, WalkRoute};
use serde::{Deserialize, Serialize};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiSide {
    Volunteer,
    Organizer,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AiTask {
    CoachTestimony,
    PracticeObjection,
    PlainLanguageCheck,
    AnalyzeOnTheFence,
    DraftRailroadOrTwist,
    DraftGrantNarrative,
}

impl AiTask {
    /// Server-enforced minimum Trust Ring per task (never bypassed by setting `side: volunteer`).
    pub fn min_ring(&self) -> TrustRing {
        match self {
            AiTask::CoachTestimony
            | AiTask::PracticeObjection
            | AiTask::PlainLanguageCheck => TrustRing::Ring2Vouched,
            AiTask::AnalyzeOnTheFence
            | AiTask::DraftRailroadOrTwist
            | AiTask::DraftGrantNarrative => TrustRing::Ring3Core,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AiResponse {
    pub side: AiSide,
    pub task: AiTask,
    pub engine: String,
    pub headline: String,
    pub reply: String,
    pub bullets: Vec<String>,
    pub privacy_note: String,
}

/// Best-effort redactor stripping emails and phone numbers (including spaced, dotted, and parenthesized formats).
pub fn redact_pii(text: &str) -> String {
    // Pass 1: redact multi-token phone patterns like "516 555 0199" or "(516) 555-0199"
    let chars: Vec<char> = text.chars().collect();
    let mut pass1 = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() || chars[i] == '(' || chars[i] == '+' {
            let start = i;
            let mut j = i;
            let mut digits = 0usize;
            while j < chars.len()
                && (chars[j].is_ascii_digit()
                    || matches!(chars[j], '-' | '.' | ' ' | '(' | ')' | '+'))
            {
                if chars[j].is_ascii_digit() {
                    digits += 1;
                }
                j += 1;
            }
            if digits >= 7 {
                // Trim trailing spaces so we don't eat following separator
                while j > start && chars[j - 1] == ' ' {
                    j -= 1;
                }
                pass1.push_str("[REDACTED-PHONE]");
                i = j;
                continue;
            }
        }
        pass1.push(chars[i]);
        i += 1;
    }

    // Pass 2: redact email-like tokens
    let mut out = String::with_capacity(pass1.len());
    for word in pass1.split_whitespace() {
        let stripped = word.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '<' | '>' | '"' | '\''));
        if let Some((local, domain)) = stripped.split_once('@') {
            if !local.is_empty() && domain.contains('.') {
                out.push_str("[REDACTED-EMAIL] ");
                continue;
            }
        }
        out.push_str(word);
        out.push(' ');
    }
    out.trim_end().to_string()
}

pub struct AiContext<'a> {
    pub pack: &'a LocalPack,
    pub loops: &'a [MobiusLoop],
    pub people: &'a [PersonStewardView],
    pub routes: &'a [WalkRoute],
    pub testimonies_logged: usize,
}

/// Run the small privacy-first local AI coach (optional loopback-only LOCAL_AI_URL, instant offline Rust fallback).
pub async fn run_ai_coach(
    side: AiSide,
    task: AiTask,
    prompt: &str,
    ctx: AiContext<'_>,
) -> AiResponse {
    let clean_prompt = redact_pii(prompt);
    let offline = build_offline_response(side, task, &clean_prompt, &ctx);

    if let Ok(url) = std::env::var("LOCAL_AI_URL") {
        let clean_ctx = redact_pii(&offline.reply);
        if let Some(llm_text) = try_local_llm(&url, side, task, &clean_prompt, &clean_ctx).await {
            return AiResponse {
                engine: "local-llm".to_string(),
                reply: llm_text,
                privacy_note: "Loopback local LLM (127.0.0.1) • Best-effort PII redaction applied"
                    .to_string(),
                ..offline
            };
        }
    }

    offline
}

fn build_offline_response(
    side: AiSide,
    task: AiTask,
    clean_prompt: &str,
    ctx: &AiContext<'_>,
) -> AiResponse {
    let pack = ctx.pack;
    let loops = ctx.loops;
    let people = ctx.people;
    let routes = ctx.routes;
    let testimonies_logged = ctx.testimonies_logged;
    let target = pack.targets.first();
    let target_name = target
        .map(|t| t.name.as_str())
        .unwrap_or("the local decision board");
    let limit_secs = target.map(|t| t.speech_limit_secs).unwrap_or(180);
    let max_words = ((limit_secs as f32 / 60.0) * 130.0).round() as usize;

    let fence_people = people
        .iter()
        .filter(|p| p.stance == Stance::OnTheFence)
        .count();
    let with_us = people.iter().filter(|p| p.stance == Stance::WithUs).count();
    // Counts and stop numbers only — never include street addresses or free-text notes in AI context.
    let fence_stops: Vec<String> = routes
        .iter()
        .flat_map(|r| r.stops.iter())
        .filter(|s| s.stance == Stance::OnTheFence)
        .map(|s| format!("Stop #{}", s.order))
        .collect();

    match task {
        AiTask::CoachTestimony => {
            let words = clean_prompt.split_whitespace().count();
            let mut bullets = Vec::new();
            if words == 0 {
                bullets.push(
                    "Paste your 3-part draft first so I can time it and sharpen your ask.".into(),
                );
            } else {
                let est_secs = ((words as f32 / 130.0) * 60.0).round() as u32;
                bullets.push(format!(
                    "Length check: {} words (~{}s spoken). {} allows {}s (~{} words max).",
                    words, est_secs, target_name, limit_secs, max_words
                ));
                if words > max_words {
                    bullets.push(
                        "Cut filler intro lines — jump straight to your neighborhood + what you saw."
                            .into(),
                    );
                } else {
                    bullets.push(
                        "Great pacing — you have room for one specific local example without rushing."
                            .into(),
                    );
                }
            }
            let lower = clean_prompt.to_lowercase();
            if !lower.contains("please")
                && !lower.contains("vote")
                && !lower.contains("support")
                && !lower.contains("ask")
            {
                bullets.push("Missing a clear vote ask at the end — finish with: 'Please vote YES / put this on next month's agenda.'".into());
            } else {
                bullets.push(
                    "Clear ask detected — keep that last sentence punchy before the timer turns red."
                        .into(),
                );
            }
            bullets.push(
                "Keep it in your own natural voice — officials tune out copy-pasted scripts.".into(),
            );

            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: format!("Testimony Coach ({} limit: {}s)", target_name, limit_secs),
                reply: format!(
                    "Here is a quick human tune-up for your {} speech (processed offline on this pod):",
                    target_name
                ),
                bullets,
                privacy_note: "Offline Rust coach on pod • No contact fields included".into(),
            }
        }
        AiTask::PracticeObjection => {
            let topic = if clean_prompt.is_empty() {
                pack.sample_campaigns
                    .first()
                    .map(|c| c.title.as_str())
                    .unwrap_or("our local campaign")
            } else {
                clean_prompt
            };
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Tough Neighbor / Shop Manager Rehearsal".into(),
                reply: format!(
                    "Skeptical pushback on '{}': \"Look, I'm busy and these meetings never change anything — why should I care or put up a flyer?\"",
                    topic
                ),
                bullets: vec![
                    "Calm Response 1 (Respect their time): \"Totally fair — that's why we're focused on one concrete decision with a real date, not endless meetings.\"".into(),
                    "Calm Response 2 (Micro-ask): \"You don't have to come to a hearing. Just scan our 10-second QR or tell us if you're With Us / On the Fence so we keep you posted.\"".into(),
                    "Remember: If they're a Hard No, thank them politely, tag Hard No, and move to the next stop.".into(),
                ],
                privacy_note: "Offline Rust coach on pod • No contact fields included".into(),
            }
        }
        AiTask::PlainLanguageCheck => {
            let sample = if clean_prompt.is_empty() {
                "Explain our local action in plain everyday words."
            } else {
                clean_prompt
            };
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Plain-English & Multilingual Flyer Check".into(),
                reply: format!(
                    "Short version for a flyer or 15-second door pitch (languages in this pack: {}):",
                    pack.languages.join(", ")
                ),
                bullets: vec![
                    format!("Lead with the concrete change: \"{}\"", sample),
                    "Swap policy jargon ('municipal redistricting / coastal buffer') for everyday words ('fair neighborhood maps / protecting baby seals on our beach').".into(),
                    "Put ONE date, ONE time, and the QR/paper phone line at the bottom.".into(),
                ],
                privacy_note: "Offline Rust coach on pod • No contact fields included".into(),
            }
        }
        AiTask::AnalyzeOnTheFence => {
            let mut bullets = vec![format!(
                "Current tally: {} With Us • {} On-the-Fence people waiting for warm follow-up.",
                with_us, fence_people
            )];
            if fence_stops.is_empty() {
                bullets.push("Walk map stops: 0 On-the-Fence stops left — great coverage! Run Optimize Walk to add new turf.".into());
            } else {
                bullets.push(format!(
                    "Priority Walk Stops to revisit tomorrow (numbers only): {}",
                    fence_stops.join(", ")
                ));
            }
            bullets.push("Rule: Assign 1 volunteer per 3 On-the-Fence follow-ups within 48 hours; never batch-spam them.".into());
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Tomorrow's On-the-Fence Battle Plan (Ring 3/4 Only)".into(),
                reply: "Anonymized persuasion priorities based on your local pod's live Scantron counts:"
                    .into(),
                bullets,
                privacy_note: "Offline Rust coach • Counts only (no contacts or addresses)".into(),
            }
        }
        AiTask::DraftRailroadOrTwist => {
            let active = loops.iter().find(|l| l.status == "active");
            let loop_name = active
                .map(|l| l.title.as_str())
                .unwrap_or("Active Campaign Loop");
            let note = if clean_prompt.is_empty() {
                "Surprise board vote added to agenda"
            } else {
                clean_prompt
            };
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Rapid 24h Railroad Alert & Möbius Twist Draft".into(),
                reply: format!("Drafted from '{}' for {}:", note, loop_name),
                bullets: vec![
                    format!(
                        "1-Sentence Ask: \"Show up at {} ({}) and deliver a 2–3 min comment asking for a public delay / NO vote.\"",
                        target_name,
                        target.map(|t| t.location.as_str()).unwrap_or("Town Hall")
                    ),
                    "Twist Next-Owner Prompt: Assign 1 speaker lead + 1 ride coordinator + 1 person to check the next morning's minutes.".into(),
                    "Post with the Ring 1 banner clearly checked so no Ring 3 tactics leak.".into(),
                ],
                privacy_note: "Offline Rust coach • Ring 3/4 Organizer Mode".into(),
            }
        }
        AiTask::DraftGrantNarrative => {
            let closed = loops.iter().filter(|l| l.status == "closed").count();
            let hours: f32 = people.iter().map(|p| p.hours_logged).sum();
            let tax_clause = match (pack.org_mode, pack.ein_verified) {
                (OrgMode::Charity501c3, true) => {
                    "Compliance note: 501(c)(3) nonpartisan mode (steward-recorded EIN on file). Still review before citing tax-deductibility."
                }
                (OrgMode::Charity501c3, false) => {
                    "Note: Do NOT claim 501(c)(3) tax-deductibility in this narrative until IRS EIN verification is recorded."
                }
                _ => {
                    "Tax notice: This organization is not in 501(c)(3) mode. This draft is not a tax receipt and contributions are not tax-deductible."
                }
            };
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Zero-Fluff Funder & Board Impact Paragraph".into(),
                reply: format!(
                    "In {}, {} engaged {} community participants logging {:.1} hours, delivering {} public testimonies, and completing {} full Mobius action loops toward {}.",
                    pack.place,
                    pack.name,
                    people.len(),
                    hours,
                    testimonies_logged,
                    closed,
                    pack.sample_campaigns
                        .first()
                        .map(|c| c.goal_sentence.as_str())
                        .unwrap_or("local policy change")
                ),
                bullets: vec![
                    "Only logged pod counts are included — zero invented projections.".into(),
                    tax_clause.into(),
                ],
                privacy_note: "Offline Rust coach • Anonymized pod counts only".into(),
            }
        }
    }
}

/// Parse `LOCAL_AI_URL` and permit ONLY loopback hosts (`127.0.0.1`, `localhost`, `[::1]`) over `http://`.
pub fn parse_loopback_ai_host_port(base_url: &str) -> Option<String> {
    let parsed = Url::parse(base_url.trim()).ok()?;
    if parsed.scheme() != "http" || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host_str = match parsed.host()? {
        Host::Ipv4(v4) if v4.is_loopback() => v4.to_string(),
        Host::Ipv6(v6) if v6.is_loopback() => format!("[{v6}]"),
        Host::Domain(d) if d.eq_ignore_ascii_case("localhost") => "127.0.0.1".to_string(),
        _ => return None,
    };
    let port = parsed.port().unwrap_or(80);
    Some(format!("{host_str}:{port}"))
}

/// Optional local OpenAI-compatible LLM hook (loopback-only: e.g. http://127.0.0.1:8099).
async fn try_local_llm(
    base_url: &str,
    side: AiSide,
    task: AiTask,
    clean_prompt: &str,
    fallback_context: &str,
) -> Option<String> {
    let host_port = parse_loopback_ai_host_port(base_url)?;

    let sys = format!(
        "You are a concise, plain-English grassroots coach ({:?} / {:?}). Never invent stats. Keep it under 90 words.",
        side, task
    );
    let user_msg = format!("Context: {}\nUser input: {}", fallback_context, clean_prompt);
    let body = serde_json::json!({
        "model": "local-qwen4",
        "messages": [
            {"role": "system", "content": sys},
            {"role": "user", "content": user_msg}
        ],
        "max_tokens": 180,
        "temperature": 0.4
    })
    .to_string();

    let req = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {host_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );

    let fut = async {
        let mut stream = tokio::net::TcpStream::connect(&host_port).await.ok()?;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        stream.write_all(req.as_bytes()).await.ok()?;
        let mut buf = Vec::new();
        // Cap response read to 64 KiB
        stream.take(65_536).read_to_end(&mut buf).await.ok()?;
        let raw = String::from_utf8_lossy(&buf);
        let (_, json_part) = raw.split_once("\r\n\r\n")?;
        let val: serde_json::Value = serde_json::from_str(json_part).ok()?;
        val.get("choices")?
            .get(0)?
            .get("message")?
            .get("content")?
            .as_str()
            .map(|s| s.trim().to_string())
    };

    tokio::time::timeout(std::time::Duration::from_secs(3), fut)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pii_redactor_strips_emails_and_various_phone_formats() {
        let cleaned = redact_pii(
            "Call me at 516-555-0199 or (516) 555 0144 or 516.555.0123 or email alex@example.org about District 2",
        );
        assert!(!cleaned.contains("516-555-0199"));
        assert!(!cleaned.contains("0144"));
        assert!(!cleaned.contains("0123"));
        assert!(!cleaned.contains("alex@example.org"));
        assert!(cleaned.contains("[REDACTED-PHONE]"));
        assert!(cleaned.contains("[REDACTED-EMAIL]"));
    }

    #[test]
    fn local_ai_url_is_loopback_only() {
        assert_eq!(
            parse_loopback_ai_host_port("http://127.0.0.1:8099"),
            Some("127.0.0.1:8099".to_string())
        );
        assert_eq!(
            parse_loopback_ai_host_port("http://localhost:11434/v1"),
            Some("127.0.0.1:11434".to_string())
        );
        assert!(parse_loopback_ai_host_port("http://example.com:80").is_none());
        assert!(parse_loopback_ai_host_port("https://api.openai.com").is_none());
        assert!(parse_loopback_ai_host_port("http://192.168.1.50:8099").is_none());
    }

    #[tokio::test]
    async fn offline_coach_works_for_both_volunteer_and_organizer() {
        let pack: LocalPack =
            serde_json::from_str(include_str!("../../../packs/hempstead-ny.json")).unwrap();
        let vol = run_ai_coach(
            AiSide::Volunteer,
            AiTask::CoachTestimony,
            "Hi I live in Elmont and saw our neighborhood split across districts. Please vote yes.",
            AiContext {
                pack: &pack,
                loops: &[],
                people: &[],
                routes: &pack.sample_walk_routes,
                testimonies_logged: 2,
            },
        )
        .await;
        assert_eq!(vol.engine, "offline-rust-coach");
        assert!(!vol.bullets.is_empty());

        let org = run_ai_coach(
            AiSide::Organizer,
            AiTask::DraftGrantNarrative,
            "",
            AiContext {
                pack: &pack,
                loops: &[],
                people: &[],
                routes: &pack.sample_walk_routes,
                testimonies_logged: 3,
            },
        )
        .await;
        assert_eq!(org.side, AiSide::Organizer);
        assert!(org.reply.contains("3 public testimonies"));

        // Political club pack must NEVER get the nonpartisan-safe sentence
        let club: LocalPack =
            serde_json::from_str(include_str!("../../../packs/club-demo.json")).unwrap();
        let club_org = run_ai_coach(
            AiSide::Organizer,
            AiTask::DraftGrantNarrative,
            "",
            AiContext {
                pack: &club,
                loops: &[],
                people: &[],
                routes: &club.sample_walk_routes,
                testimonies_logged: 0,
            },
        )
        .await;
        assert!(club_org
            .bullets
            .iter()
            .any(|b| b.contains("not tax-deductible")));
    }
}
