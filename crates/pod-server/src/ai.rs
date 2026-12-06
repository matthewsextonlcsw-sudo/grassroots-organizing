use core_domain::{LocalPack, MobiusLoop, OrgMode, PersonStewardView, Stance, WalkRoute};
use serde::{Deserialize, Serialize};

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

/// Strip emails and phone numbers from any prompt before sending to a local LLM or coaching engine.
pub fn redact_pii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if word.contains('@') && word.contains('.') {
            out.push_str("[REDACTED-EMAIL] ");
        } else {
            let digits: usize = word.chars().filter(|c| c.is_ascii_digit()).count();
            if digits >= 7 {
                out.push_str("[REDACTED-PHONE] ");
            } else {
                out.push_str(word);
                out.push(' ');
            }
        }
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

/// Run the small privacy-first local AI coach (optional LOCAL_AI_URL, instant offline Rust fallback).
pub async fn run_ai_coach(
    side: AiSide,
    task: AiTask,
    prompt: &str,
    ctx: AiContext<'_>,
) -> AiResponse {
    let clean_prompt = redact_pii(prompt);
    let offline = build_offline_response(side, task, &clean_prompt, &ctx);

    if let Ok(url) = std::env::var("LOCAL_AI_URL") {
        if let Some(llm_text) = try_local_llm(&url, side, task, &clean_prompt, &offline.reply).await {
            return AiResponse {
                engine: "local-llm".to_string(),
                reply: llm_text,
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
    let target_name = target.map(|t| t.name.as_str()).unwrap_or("the local decision board");
    let limit_secs = target.map(|t| t.speech_limit_secs).unwrap_or(180);
    let max_words = ((limit_secs as f32 / 60.0) * 130.0).round() as usize;

    let fence_people = people.iter().filter(|p| p.stance == Stance::OnTheFence).count();
    let with_us = people.iter().filter(|p| p.stance == Stance::WithUs).count();
    let fence_stops: Vec<String> = routes
        .iter()
        .flat_map(|r| r.stops.iter())
        .filter(|s| s.stance == Stance::OnTheFence)
        .map(|s| format!("#{} {} ({})", s.order, s.label, s.notes))
        .collect();

    match task {
        AiTask::CoachTestimony => {
            let words = clean_prompt.split_whitespace().count();
            let mut bullets = Vec::new();
            if words == 0 {
                bullets.push("Paste your 3-part draft first so I can time it and sharpen your ask.".into());
            } else {
                let est_secs = ((words as f32 / 130.0) * 60.0).round() as u32;
                bullets.push(format!(
                    "Length check: {} words (~{}s spoken). {} allows {}s (~{} words max).",
                    words, est_secs, target_name, limit_secs, max_words
                ));
                if words > max_words {
                    bullets.push("Cut filler intro lines — jump straight to your neighborhood + what you saw.".into());
                } else {
                    bullets.push("Great pacing — you have room for one specific local example without rushing.".into());
                }
            }
            let lower = clean_prompt.to_lowercase();
            if !lower.contains("please") && !lower.contains("vote") && !lower.contains("support") && !lower.contains("ask") {
                bullets.push("Missing a clear vote ask at the end — finish with: 'Please vote YES / put this on next month's agenda.'".into());
            } else {
                bullets.push("Clear ask detected — keep that last sentence punchy before the timer turns red.".into());
            }
            bullets.push("Keep it in your own natural voice — officials tune out copy-pasted scripts.".into());

            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: format!("Testimony Coach ({} limit: {}s)", target_name, limit_secs),
                reply: format!(
                    "Here is a quick human tune-up for your {} speech (never sent to any cloud server):",
                    target_name
                ),
                bullets,
                privacy_note: "Zero cloud PII • Draft stays on your device/pod".into(),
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
                privacy_note: "Zero cloud PII • Offline rehearsal mode".into(),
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
                privacy_note: "Zero cloud PII • Offline Rust Coach".into(),
            }
        }
        AiTask::AnalyzeOnTheFence => {
            let mut bullets = vec![
                format!("Current tally: {} With Us • {} On-the-Fence people waiting for warm follow-up.", with_us, fence_people),
            ];
            if fence_stops.is_empty() {
                bullets.push("Walk map stops: 0 On-the-Fence stops left — great coverage! Run Optimize Walk to add new turf.".into());
            } else {
                bullets.push(format!("Priority Walk Stops to revisit tomorrow: {}", fence_stops.join(" | ")));
            }
            bullets.push("Rule: Assign 1 volunteer per 3 On-the-Fence follow-ups within 48 hours; never batch-spam them.".into());
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Tomorrow's On-the-Fence Battle Plan (Ring 3/4 Only)".into(),
                reply: "Anonymized persuasion priorities based on your local pod's live Scantron tags:".into(),
                bullets,
                privacy_note: "Zero PII sent out • Ring 3/4 Organizer Mode".into(),
            }
        }
        AiTask::DraftRailroadOrTwist => {
            let active = loops.iter().find(|l| l.status == "active");
            let loop_name = active.map(|l| l.title.as_str()).unwrap_or("Active Campaign Loop");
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
                    format!("1-Sentence Ask: \"Show up at {} ({}) and deliver a 2–3 min comment asking for a public delay / NO vote.\"", target_name, target.map(|t| t.location.as_str()).unwrap_or("Town Hall")),
                    "Twist Next-Owner Prompt: Assign 1 speaker lead + 1 ride coordinator + 1 person to check the next morning's minutes.".into(),
                    "Post with the Ring 1 banner clearly checked so no Ring 3 tactics leak.".into(),
                ],
                privacy_note: "Zero cloud PII • Ring 3/4 Organizer Mode".into(),
            }
        }
        AiTask::DraftGrantNarrative => {
            let closed = loops.iter().filter(|l| l.status == "closed").count();
            let hours: f32 = people.iter().map(|p| p.hours_logged).sum();
            let tax_clause = if pack.org_mode == OrgMode::Charity501c3 && !pack.ein_verified {
                "Note: Do NOT claim 501(c)(3) tax-deductibility in this narrative until EIN verification is marked true."
            } else {
                "Compliance note: Safe for nonpartisan funder/board updates."
            };
            AiResponse {
                side,
                task,
                engine: "offline-rust-coach".into(),
                headline: "Zero-Fluff Funder & Board Impact Paragraph".into(),
                reply: format!(
                    "In {}, {} engaged {} community participants logging {:.1} verified hours, delivering {} public testimonies, and completing {} full Mobius action loops toward {}.",
                    pack.place,
                    pack.name,
                    people.len(),
                    hours,
                    testimonies_logged,
                    closed,
                    pack.sample_campaigns.first().map(|c| c.goal_sentence.as_str()).unwrap_or("local policy change")
                ),
                bullets: vec![
                    "Only human-logged pod counts are included — zero invented projections.".into(),
                    tax_clause.into(),
                ],
                privacy_note: "Zero minor PII • Anonymized pod counts only".into(),
            }
        }
    }
}

/// Optional local OpenAI-compatible LLM hook (only used if LOCAL_AI_URL is explicitly set, e.g. http://127.0.0.1:8099).
async fn try_local_llm(
    base_url: &str,
    side: AiSide,
    task: AiTask,
    clean_prompt: &str,
    fallback_context: &str,
) -> Option<String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let host_port = trimmed
        .strip_prefix("http://")
        .unwrap_or(trimmed)
        .split('/')
        .next()?;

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
        let mut stream = tokio::net::TcpStream::connect(host_port).await.ok()?;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        stream.write_all(req.as_bytes()).await.ok()?;
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.ok()?;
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
    fn pii_redactor_strips_emails_and_phones() {
        let cleaned = redact_pii("Call me at 516-555-0199 or email alex@example.org about District 2");
        assert!(!cleaned.contains("516-555-0199"));
        assert!(!cleaned.contains("alex@example.org"));
        assert!(cleaned.contains("[REDACTED-PHONE]"));
        assert!(cleaned.contains("[REDACTED-EMAIL]"));
    }

    #[tokio::test]
    async fn offline_coach_works_for_both_volunteer_and_organizer() {
        let pack: LocalPack = serde_json::from_str(include_str!("../../../packs/hempstead-ny.json")).unwrap();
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
    }
}
