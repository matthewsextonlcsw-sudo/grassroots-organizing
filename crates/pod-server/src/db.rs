use std::sync::{Arc, Mutex};

use chrono::{Duration, Utc};
use core_domain::{
    close_loop_and_spawn_next, optimize_walk_stops, CampaignSeed, EvidenceStage, LocalPack,
    LoopRhythm, MobiusLoop, MobiusTwistInput, OrgPod, PersonStewardView, PublicSafetyFeed,
    PulseCheckin, Ring3Brief, StagingArea, Stance, TargetKind, TrustRing, WalkRoute, WalkStop,
};
use crypto_vault::{decrypt_field, encrypt_field, generate_master_key, split_master_key_2_of_3};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderMessage {
    pub id: String,
    pub sender: String,
    pub sender_role: String,
    pub pod_name: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketingChannel {
    pub id: String,
    pub label: String,
    pub code: String,
    pub scans: u32,
    pub referrals: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbPitch {
    pub id: String,
    pub variant: String,
    pub headline: String,
    pub tries: u32,
    pub converted: u32,
}

#[derive(Clone)]
pub struct PodDb {
    pub conn: Arc<Mutex<Connection>>,
    pub master_key: [u8; 32],
    pub packs: Vec<LocalPack>,
}

impl PodDb {
    /// Open SQLite database (or `:memory:` for tests), initialize schema, and seed default pack if empty.
    pub fn open(db_path: &str, packs: Vec<LocalPack>) -> rusqlite::Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;",
        )?;
        let master_key = generate_master_key();
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            master_key,
            packs,
        };
        db.init_schema()?;
        let has_org: i64 = {
            let c = db.conn.lock().unwrap();
            c.query_row("SELECT COUNT(*) FROM org_state", [], |r| r.get(0))?
        };
        if has_org == 0 && !db.packs.is_empty() {
            let first = db.packs[0].clone();
            db.load_pack(&first)?;
        }
        Ok(db)
    }

    fn init_schema(&self) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS org_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                pack_id TEXT NOT NULL,
                pack_json TEXT NOT NULL,
                testimonies_logged INTEGER NOT NULL DEFAULT 0,
                export_approvals INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS campaigns (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                place TEXT NOT NULL,
                target_name TEXT NOT NULL,
                target_kind TEXT NOT NULL,
                goal_sentence TEXT NOT NULL,
                shared_coalition_id TEXT
            );
            CREATE TABLE IF NOT EXISTS mobius_loops (
                id TEXT PRIMARY KEY,
                campaign_id TEXT NOT NULL,
                loop_number INTEGER NOT NULL,
                title TEXT NOT NULL,
                rhythm TEXT NOT NULL,
                action_date TEXT NOT NULL,
                ask TEXT NOT NULL,
                owner TEXT NOT NULL,
                backup TEXT NOT NULL,
                evidence_stage INTEGER NOT NULL,
                status TEXT NOT NULL,
                twist_asked TEXT,
                twist_response TEXT,
                twist_learned TEXT,
                next_check_date TEXT
            );
            CREATE TABLE IF NOT EXISTS people (
                id TEXT PRIMARY KEY,
                handle_or_name TEXT NOT NULL,
                contact_enc TEXT NOT NULL,
                trust_ring INTEGER NOT NULL,
                vouched_by TEXT NOT NULL,
                stance TEXT NOT NULL,
                district TEXT NOT NULL,
                hours_logged REAL NOT NULL DEFAULT 0,
                rest_mode INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS invites (
                code TEXT PRIMARY KEY,
                target_ring INTEGER NOT NULL,
                created_by TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                used INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS walk_routes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS walk_stops (
                id TEXT PRIMARY KEY,
                route_id TEXT NOT NULL,
                stop_order INTEGER NOT NULL,
                label TEXT NOT NULL,
                address TEXT NOT NULL,
                lat REAL NOT NULL,
                lng REAL NOT NULL,
                stance TEXT NOT NULL,
                notes TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ring3_briefs (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                body_enc TEXT NOT NULL,
                canary_slot TEXT NOT NULL,
                canary_variants_json TEXT NOT NULL,
                hold_to_view INTEGER NOT NULL,
                expires_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS pulse_checkins (
                id TEXT PRIMARY KEY,
                person_handle TEXT NOT NULL,
                workload INTEGER NOT NULL,
                readiness INTEGER NOT NULL,
                rest_switch INTEGER NOT NULL,
                need_backup INTEGER NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS rsvps (
                id TEXT PRIMARY KEY,
                person_handle TEXT NOT NULL,
                role_tag TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                event_type TEXT NOT NULL,
                detail TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS staging_areas (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                address TEXT NOT NULL,
                lat REAL NOT NULL,
                lng REAL NOT NULL,
                hours TEXT NOT NULL,
                supplies TEXT NOT NULL,
                captain TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS activity_notes (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL,
                message TEXT NOT NULL,
                author TEXT NOT NULL,
                lat REAL,
                lng REAL,
                active INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS org_pods (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                focus_area TEXT NOT NULL,
                lead TEXT NOT NULL,
                hosting_mode TEXT NOT NULL,
                status TEXT NOT NULL,
                member_count INTEGER NOT NULL DEFAULT 1,
                members_json TEXT NOT NULL DEFAULT '[]'
            );
            CREATE TABLE IF NOT EXISTS leader_huddle (
                id TEXT PRIMARY KEY,
                sender TEXT NOT NULL,
                sender_role TEXT NOT NULL,
                pod_name TEXT NOT NULL,
                body_enc TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS marketing_channels (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                code TEXT NOT NULL,
                scans INTEGER NOT NULL DEFAULT 0,
                referrals INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS ab_pitches (
                id TEXT PRIMARY KEY,
                variant TEXT NOT NULL,
                headline TEXT NOT NULL,
                tries INTEGER NOT NULL DEFAULT 0,
                converted INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        let _ = c.execute(
            "ALTER TABLE org_pods ADD COLUMN members_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        Ok(())
    }

    /// Replace active workspace state with a selected LocalPack (live pack switcher).
    pub fn load_pack(&self, pack: &LocalPack) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute_batch(
            "DELETE FROM org_state;
             DELETE FROM campaigns;
             DELETE FROM mobius_loops;
             DELETE FROM people;
             DELETE FROM invites;
             DELETE FROM walk_routes;
             DELETE FROM walk_stops;
             DELETE FROM ring3_briefs;
             DELETE FROM pulse_checkins;
             DELETE FROM rsvps;
             DELETE FROM audit_log;
             DELETE FROM staging_areas;
             DELETE FROM activity_notes;
             DELETE FROM org_pods;
             DELETE FROM leader_huddle;
             DELETE FROM marketing_channels;
             DELETE FROM ab_pitches;",
        )?;

        let pack_json = serde_json::to_string(pack).unwrap_or_default();
        c.execute(
            "INSERT INTO org_state (id, pack_id, pack_json, testimonies_logged, export_approvals) VALUES (1, ?1, ?2, 1, 0)",
            params![pack.id, pack_json],
        )?;

        for camp in &pack.sample_campaigns {
            let tkind = serde_json::to_string(&camp.target_kind).unwrap_or_else(|_| "\"public_board\"".into());
            c.execute(
                "INSERT INTO campaigns (id, title, place, target_name, target_kind, goal_sentence, shared_coalition_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![camp.id, camp.title, camp.place, camp.target_name, tkind.trim_matches('"'), camp.goal_sentence, camp.shared_coalition_id],
            )?;
            let rhythm = serde_json::to_string(&camp.active_loop_rhythm).unwrap_or_else(|_| "\"steady\"".into());
            c.execute(
                "INSERT INTO mobius_loops (id, campaign_id, loop_number, title, rhythm, action_date, ask, owner, backup, evidence_stage, status)
                 VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'active')",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    camp.id,
                    camp.active_loop_title,
                    rhythm.trim_matches('"'),
                    camp.active_loop_date,
                    camp.active_ask,
                    camp.owner,
                    camp.backup,
                    camp.evidence_stage as u8,
                ],
            )?;
        }

        for p in &pack.sample_people {
            let enc = encrypt_field(&self.master_key, &p.contact_info).unwrap_or_default();
            let stance = serde_json::to_string(&p.stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
            c.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    p.id,
                    p.handle_or_name,
                    enc,
                    p.trust_ring as u8,
                    p.vouched_by,
                    stance.trim_matches('"'),
                    p.district,
                    p.hours_logged,
                    p.rest_mode as i32
                ],
            )?;
        }

        for r in &pack.sample_walk_routes {
            c.execute(
                "INSERT INTO walk_routes (id, title, description) VALUES (?1, ?2, ?3)",
                params![r.id, r.title, r.description],
            )?;
            for s in &r.stops {
                let stance = serde_json::to_string(&s.stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
                c.execute(
                    "INSERT INTO walk_stops (id, route_id, stop_order, label, address, lat, lng, stance, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![s.id, r.id, s.order, s.label, s.address, s.lat, s.lng, stance.trim_matches('"'), s.notes],
                )?;
            }
        }

        for b in &pack.sample_briefs {
            let enc = encrypt_field(&self.master_key, &b.body_template).unwrap_or_default();
            let exp = (Utc::now() + Duration::hours(b.expires_hours)).to_rfc3339();
            let vars = serde_json::to_string(&b.canary_variants).unwrap_or_else(|_| "[]".into());
            c.execute(
                "INSERT INTO ring3_briefs (id, title, body_enc, canary_slot, canary_variants_json, hold_to_view, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![b.id, b.title, enc, b.canary_slot, vars, b.hold_to_view as i32, exp],
            )?;
        }

        for sa in &pack.staging_areas {
            c.execute(
                "INSERT INTO staging_areas (id, name, address, lat, lng, hours, supplies, captain)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![sa.id, sa.name, sa.address, sa.lat, sa.lng, sa.hours, sa.supplies, sa.captain],
            )?;
        }

        for pod in &pack.pods {
            let members_json = serde_json::to_string(&pod.members).unwrap_or_else(|_| "[]".into());
            let count = if pod.members.is_empty() {
                pod.member_count
            } else {
                pod.members.len() as u32
            };
            c.execute(
                "INSERT INTO org_pods (id, name, focus_area, lead, hosting_mode, status, member_count, members_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![pod.id, pod.name, pod.focus_area, pod.lead, pod.hosting_mode, pod.status, count, members_json],
            )?;
        }

        let org_msg_enc = encrypt_field(
            &self.master_key,
            "Pod Leaders: please confirm table & walk-sheet counts before 5:30 PM.",
        )
        .unwrap_or_default();
        c.execute(
            "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at)
             VALUES (?1, ?2, 'Org Leader', 'All Pods', ?3, ?4)",
            params![uuid::Uuid::new_v4().to_string(), pack.verified_by, org_msg_enc, Utc::now().to_rfc3339()],
        )?;
        if let Some(first_pod) = pack.pods.first() {
            let pod_msg_enc = encrypt_field(
                &self.master_key,
                "Walk sheets printed and staging supplies ready. Backup speakers confirmed.",
            )
            .unwrap_or_default();
            c.execute(
                "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at)
                 VALUES (?1, ?2, 'Pod Leader', ?3, ?4, ?5)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    first_pod.lead,
                    first_pod.name,
                    pod_msg_enc,
                    Utc::now().to_rfc3339()
                ],
            )?;
        }

        let channels = [
            ("ch-door", "Door Flyer QR", "door-flyer", 12, 3),
            ("ch-lib", "Library Table QR", "library-table", 14, 5),
            ("ch-cafe", "Coffee Shop Poster", "coffee-poster", 6, 2),
            ("ch-social", "Social Bio Link", "social-bio", 4, 1),
        ];
        for (id, label, code, scans, refs) in channels {
            c.execute(
                "INSERT INTO marketing_channels (id, label, code, scans, referrals) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, label, code, scans, refs],
            )?;
        }
        let pitches = [
            ("pitch-a", "A", "Protect Our Neighborhood Voice — 3 Minutes at the Mic", 18, 11),
            ("pitch-b", "B", "Hold the Board to a Clear Public Vote Date", 16, 7),
        ];
        for (id, var, hl, tries, conv) in pitches {
            c.execute(
                "INSERT INTO ab_pitches (id, variant, headline, tries, converted) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, var, hl, tries, conv],
            )?;
        }

        let (note_cat, note_msg, note_lat, note_lng) = if pack.id == "la-seals-demo" {
            ("parking", "PCH north lot near Will Rogers is packed — carpool or stage at Pier South Canopy.", 34.0180, -118.5010)
        } else if pack.id == "club-demo" {
            ("traffic", "Road work on Oak Ave between 2nd & 3rd — walk from Main St Coffee HQ.", 40.7429, -73.6435)
        } else {
            ("traffic", "Heavy traffic on Hempstead Tpke near Meacham Ave — use back entrance parking at Elmont Library.", 40.7045, -73.6940)
        };
        c.execute(
            "INSERT INTO activity_notes (id, category, message, author, lat, lng, active, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
            params![uuid::Uuid::new_v4().to_string(), note_cat, note_msg, pack.verified_by, note_lat, note_lng, Utc::now().to_rfc3339()],
        )?;

        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('pack_loaded', ?1, ?2)",
            params![format!("Loaded Local Pack: {}", pack.name), Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn active_pack(&self) -> rusqlite::Result<LocalPack> {
        let c = self.conn.lock().unwrap();
        let json: String = c.query_row("SELECT pack_json FROM org_state WHERE id = 1", [], |r| r.get(0))?;
        Ok(serde_json::from_str(&json).expect("valid pack json"))
    }

    /// Toggle 100% Anonymous / Zero-PII Mode for the active organization.
    pub fn set_anonymous_mode(&self, enabled: bool) -> rusqlite::Result<LocalPack> {
        let mut pack = self.active_pack()?;
        pack.anonymous_mode = enabled;
        let pack_json = serde_json::to_string(&pack).expect("serialize pack");
        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE org_state SET pack_json = ?1 WHERE id = 1",
            params![pack_json],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ANONYMOUS_MODE_UPDATED', ?1, ?2)",
            params![
                format!("Org anonymous_mode set to {}", enabled),
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(pack)
    }

    /// Add an official public safety / 511 traffic / OEM feed to the active pack.
    pub fn add_public_safety_feed(
        &self,
        label: &str,
        kind: &str,
        url: &str,
    ) -> rusqlite::Result<PublicSafetyFeed> {
        let mut pack = self.active_pack()?;
        let feed = PublicSafetyFeed {
            id: uuid::Uuid::new_v4().to_string(),
            label: label.trim().to_string(),
            kind: kind.trim().to_string(),
            url: url.trim().to_string(),
        };
        pack.public_safety_feeds.push(feed.clone());
        let pack_json = serde_json::to_string(&pack).expect("serialize pack");
        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE org_state SET pack_json = ?1 WHERE id = 1",
            params![pack_json],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PUBLIC_SAFETY_FEED_ADDED', ?1, ?2)",
            params![format!("Added public feed {} ({})", feed.label, feed.url), Utc::now().to_rfc3339()],
        )?;
        Ok(feed)
    }

    pub fn list_pods(&self) -> rusqlite::Result<Vec<OrgPod>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, name, focus_area, lead, hosting_mode, status, member_count, members_json FROM org_pods ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let mj: String = r.get(7)?;
            let members: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
            Ok(OrgPod {
                id: r.get(0)?,
                name: r.get(1)?,
                focus_area: r.get(2)?,
                lead: r.get(3)?,
                hosting_mode: r.get(4)?,
                status: r.get(5)?,
                member_count: r.get(6)?,
                members,
            })
        })?;
        rows.collect()
    }

    pub fn add_pod(
        &self,
        name: &str,
        focus_area: &str,
        lead: &str,
        hosting_mode: &str,
        status: &str,
    ) -> rusqlite::Result<OrgPod> {
        let lead_trim = lead.trim().to_string();
        let members = if lead_trim.is_empty() {
            vec![]
        } else {
            vec![lead_trim.clone()]
        };
        let member_count = members.len() as u32;
        let members_json = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
        let pod = OrgPod {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.trim().to_string(),
            focus_area: focus_area.trim().to_string(),
            lead: lead_trim,
            hosting_mode: hosting_mode.trim().to_string(),
            status: status.trim().to_string(),
            member_count,
            members,
        };
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO org_pods (id, name, focus_area, lead, hosting_mode, status, member_count, members_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![pod.id, pod.name, pod.focus_area, pod.lead, pod.hosting_mode, pod.status, pod.member_count, members_json],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_CREATED', ?1, ?2)",
            params![format!("Created pod {} (Lead: {})", pod.name, pod.lead), Utc::now().to_rfc3339()],
        )?;
        Ok(pod)
    }

    pub fn add_pod_member(&self, pod_id: &str, member: &str) -> rusqlite::Result<OrgPod> {
        let m_trim = member.trim();
        {
            let c = self.conn.lock().unwrap();
            let mj: String = c.query_row(
                "SELECT members_json FROM org_pods WHERE id = ?1",
                params![pod_id],
                |r| r.get(0),
            )?;
            let mut members: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
            if !m_trim.is_empty() && !members.iter().any(|x| x == m_trim) {
                members.push(m_trim.to_string());
            }
            let next_mj = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
            c.execute(
                "UPDATE org_pods SET members_json = ?1, member_count = ?2 WHERE id = ?3",
                params![next_mj, members.len() as u32, pod_id],
            )?;
            c.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_MEMBER_UPDATED', ?1, ?2)",
                params![format!("Added {} to pod {}", m_trim, pod_id), Utc::now().to_rfc3339()],
            )?;
        }
        Ok(self.list_pods()?.into_iter().find(|p| p.id == pod_id).unwrap())
    }

    pub fn remove_pod_member(&self, pod_id: &str, member: &str) -> rusqlite::Result<OrgPod> {
        let m_trim = member.trim();
        {
            let c = self.conn.lock().unwrap();
            let mj: String = c.query_row(
                "SELECT members_json FROM org_pods WHERE id = ?1",
                params![pod_id],
                |r| r.get(0),
            )?;
            let mut members: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
            members.retain(|x| x != m_trim);
            let next_mj = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
            c.execute(
                "UPDATE org_pods SET members_json = ?1, member_count = ?2 WHERE id = ?3",
                params![next_mj, members.len() as u32, pod_id],
            )?;
            c.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_MEMBER_UPDATED', ?1, ?2)",
                params![format!("Removed {} from pod {}", m_trim, pod_id), Utc::now().to_rfc3339()],
            )?;
        }
        Ok(self.list_pods()?.into_iter().find(|p| p.id == pod_id).unwrap())
    }

    pub fn list_leader_messages(&self) -> rusqlite::Result<Vec<LeaderMessage>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, sender, sender_role, pod_name, body_enc, created_at FROM leader_huddle ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let enc: String = r.get(4)?;
            let body = decrypt_field(&self.master_key, &enc).unwrap_or_else(|_| "[Encrypted]".into());
            Ok(LeaderMessage {
                id: r.get(0)?,
                sender: r.get(1)?,
                sender_role: r.get(2)?,
                pod_name: r.get(3)?,
                body,
                created_at: r.get(5)?,
            })
        })?;
        rows.collect()
    }

    pub fn add_leader_message(
        &self,
        sender: &str,
        sender_role: &str,
        pod_name: &str,
        body: &str,
    ) -> rusqlite::Result<LeaderMessage> {
        let msg = LeaderMessage {
            id: uuid::Uuid::new_v4().to_string(),
            sender: sender.trim().to_string(),
            sender_role: sender_role.trim().to_string(),
            pod_name: pod_name.trim().to_string(),
            body: body.trim().to_string(),
            created_at: Utc::now().to_rfc3339(),
        };
        let enc = encrypt_field(&self.master_key, &msg.body).unwrap_or_default();
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![msg.id, msg.sender, msg.sender_role, msg.pod_name, enc, msg.created_at],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('LEADER_HUDDLE_MSG', ?1, ?2)",
            params![format!("{} ({}) posted to Leaders-Only Huddle", msg.sender, msg.sender_role), Utc::now().to_rfc3339()],
        )?;
        Ok(msg)
    }

    pub fn list_campaigns(&self) -> rusqlite::Result<Vec<CampaignSeed>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, title, place, target_name, target_kind, goal_sentence, shared_coalition_id
             FROM campaigns ORDER BY rowid DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let tk_s: String = r.get(4)?;
            let target_kind = match tk_s.as_str() {
                "agency_commission" => TargetKind::AgencyCommission,
                "school_board" => TargetKind::SchoolBoard,
                "private_company" => TargetKind::PrivateCompany,
                "ballot_measure" => TargetKind::BallotMeasure,
                "candidate" => TargetKind::Candidate,
                "party_committee" => TargetKind::PartyCommittee,
                _ => TargetKind::PublicBoard,
            };
            Ok(CampaignSeed {
                id: r.get(0)?,
                title: r.get(1)?,
                place: r.get(2)?,
                target_name: r.get(3)?,
                target_kind,
                goal_sentence: r.get(5)?,
                shared_coalition_id: r.get(6)?,
                active_loop_title: "Active Campaign Loop".into(),
                active_loop_rhythm: LoopRhythm::Steady,
                active_loop_date: "2026-12-19".into(),
                active_ask: "Show up and put a clear date on the record.".into(),
                owner: "Org Steward".into(),
                backup: "Backup Mentor".into(),
                evidence_stage: EvidenceStage::Submitted,
            })
        })?;
        rows.collect()
    }

    pub fn add_campaign(
        &self,
        title: &str,
        place: &str,
        target_name: &str,
        target_kind: TargetKind,
        goal_sentence: &str,
        anonymous_locked: bool,
    ) -> rusqlite::Result<CampaignSeed> {
        let id = uuid::Uuid::new_v4().to_string();
        let tk_s = serde_json::to_string(&target_kind).unwrap_or_else(|_| "\"public_board\"".into());
        let shared = if anonymous_locked {
            Some("anon_locked".to_string())
        } else {
            None
        };
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO campaigns (id, title, place, target_name, target_kind, goal_sentence, shared_coalition_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, title.trim(), place.trim(), target_name.trim(), tk_s.trim_matches('"'), goal_sentence.trim(), shared],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('CAMPAIGN_CREATED', ?1, ?2)",
            params![format!("Created campaign {} (anon_locked={})", title.trim(), anonymous_locked), Utc::now().to_rfc3339()],
        )?;
        Ok(CampaignSeed {
            id,
            title: title.trim().to_string(),
            place: place.trim().to_string(),
            target_name: target_name.trim().to_string(),
            target_kind,
            goal_sentence: goal_sentence.trim().to_string(),
            shared_coalition_id: shared,
            active_loop_title: "Loop #1".into(),
            active_loop_rhythm: LoopRhythm::Steady,
            active_loop_date: "2026-12-19".into(),
            active_ask: goal_sentence.trim().to_string(),
            owner: "Org Steward".into(),
            backup: "Backup Mentor".into(),
            evidence_stage: EvidenceStage::Rehearsal,
        })
    }

    pub fn list_marketing_channels(&self) -> rusqlite::Result<Vec<MarketingChannel>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, label, code, scans, referrals FROM marketing_channels ORDER BY scans DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(MarketingChannel {
                id: r.get(0)?,
                label: r.get(1)?,
                code: r.get(2)?,
                scans: r.get(3)?,
                referrals: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn record_channel_hit(&self, id: &str, is_referral: bool) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        if is_referral {
            c.execute("UPDATE marketing_channels SET referrals = referrals + 1 WHERE id = ?1", params![id])?;
        } else {
            c.execute("UPDATE marketing_channels SET scans = scans + 1 WHERE id = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn list_ab_pitches(&self) -> rusqlite::Result<Vec<AbPitch>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, variant, headline, tries, converted FROM ab_pitches ORDER BY variant ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AbPitch {
                id: r.get(0)?,
                variant: r.get(1)?,
                headline: r.get(2)?,
                tries: r.get(3)?,
                converted: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn record_pitch_result(&self, id: &str, converted: bool) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        if converted {
            c.execute(
                "UPDATE ab_pitches SET tries = tries + 1, converted = converted + 1 WHERE id = ?1",
                params![id],
            )?;
        } else {
            c.execute("UPDATE ab_pitches SET tries = tries + 1 WHERE id = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn list_loops(&self) -> rusqlite::Result<Vec<MobiusLoop>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, campaign_id, loop_number, title, rhythm, action_date, ask, owner, backup, evidence_stage, status, twist_asked, twist_response, twist_learned, next_check_date
             FROM mobius_loops ORDER BY loop_number DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let rhythm_s: String = r.get(4)?;
            let rhythm = match rhythm_s.as_str() {
                "railroad_urgent" => LoopRhythm::RailroadUrgent,
                "enforcement_watch" => LoopRhythm::EnforcementWatch,
                _ => LoopRhythm::Steady,
            };
            let stage_u: u8 = r.get(9)?;
            Ok(MobiusLoop {
                id: r.get(0)?,
                campaign_id: r.get(1)?,
                loop_number: r.get(2)?,
                title: r.get(3)?,
                rhythm,
                action_date: r.get(5)?,
                ask: r.get(6)?,
                owner: r.get(7)?,
                backup: r.get(8)?,
                evidence_stage: EvidenceStage::try_from(stage_u).unwrap_or(EvidenceStage::Rehearsal),
                status: r.get(10)?,
                twist_asked: r.get(11)?,
                twist_response: r.get(12)?,
                twist_learned: r.get(13)?,
                next_check_date: r.get(14)?,
            })
        })?;
        rows.collect()
    }

    pub fn list_people_steward(&self) -> rusqlite::Result<Vec<PersonStewardView>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode FROM people ORDER BY trust_ring DESC, handle_or_name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let enc: String = r.get(2)?;
            let contact = decrypt_field(&self.master_key, &enc).ok();
            let ring_u: u8 = r.get(3)?;
            let stance_s: String = r.get(5)?;
            let stance = match stance_s.as_str() {
                "with_us" => Stance::WithUs,
                "hard_no" => Stance::HardNo,
                _ => Stance::OnTheFence,
            };
            let rest_i: i32 = r.get(8)?;
            Ok(PersonStewardView {
                id: r.get(0)?,
                handle_or_name: r.get(1)?,
                contact_info: contact,
                trust_ring: TrustRing::try_from(ring_u).unwrap_or(TrustRing::Ring1Public),
                vouched_by: r.get(4)?,
                stance,
                district: r.get(6)?,
                hours_logged: r.get(7)?,
                rest_mode: rest_i != 0,
            })
        })?;
        rows.collect()
    }

    pub fn list_walk_routes(&self) -> rusqlite::Result<Vec<WalkRoute>> {
        let c = self.conn.lock().unwrap();
        let mut r_stmt = c.prepare("SELECT id, title, description FROM walk_routes")?;
        let routes: Vec<(String, String, String)> = r_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;

        let mut out = Vec::with_capacity(routes.len());
        for (id, title, description) in routes {
            let mut s_stmt = c.prepare(
                "SELECT id, stop_order, label, address, lat, lng, stance, notes FROM walk_stops WHERE route_id = ?1 ORDER BY stop_order ASC",
            )?;
            let stops = s_stmt
                .query_map(params![id], |r| {
                    let stance_s: String = r.get(6)?;
                    let stance = match stance_s.as_str() {
                        "with_us" => Stance::WithUs,
                        "hard_no" => Stance::HardNo,
                        _ => Stance::OnTheFence,
                    };
                    Ok(WalkStop {
                        id: r.get(0)?,
                        order: r.get(1)?,
                        label: r.get(2)?,
                        address: r.get(3)?,
                        lat: r.get(4)?,
                        lng: r.get(5)?,
                        stance,
                        notes: r.get(7)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            out.push(WalkRoute { id, title, description, stops });
        }
        Ok(out)
    }

    pub fn add_checkin(
        &self,
        handle: &str,
        contact: &str,
        district: &str,
        stance: Stance,
        role_tag: &str,
    ) -> rusqlite::Result<String> {
        let anon_mode = self.active_pack().map(|p| p.anonymous_mode).unwrap_or(false);
        let safe_contact = if anon_mode { "" } else { contact };
        let safe_handle = if anon_mode && (handle.trim().is_empty() || handle.contains('@')) {
            let seed = Utc::now().timestamp_nanos_opt().unwrap_or(42) as u64;
            core_domain::generate_anonymous_codename(seed)
        } else {
            handle.to_string()
        };

        let c = self.conn.lock().unwrap();
        let pid = uuid::Uuid::new_v4().to_string();
        let enc = encrypt_field(&self.master_key, safe_contact).unwrap_or_default();
        let stance_s = serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
        c.execute(
            "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
             VALUES (?1, ?2, ?3, 1, 'Self-QR', ?4, ?5, 1.0, 0)",
            params![pid, safe_handle, enc, stance_s.trim_matches('"'), district],
        )?;
        c.execute(
            "INSERT INTO rsvps (id, person_handle, role_tag, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![uuid::Uuid::new_v4().to_string(), safe_handle, role_tag, Utc::now().to_rfc3339()],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('qr_checkin', ?1, ?2)",
            params![format!("Ring 1 check-in: {} ({})", safe_handle, role_tag), Utc::now().to_rfc3339()],
        )?;
        Ok(pid)
    }

    pub fn update_person_stance(&self, person_id: &str, stance: Stance) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        let stance_s = serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
        c.execute(
            "UPDATE people SET stance = ?1 WHERE id = ?2",
            params![stance_s.trim_matches('"'), person_id],
        )?;
        Ok(())
    }

    pub fn update_person_ring(&self, person_id: &str, new_ring: u8, actor: &str) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE people SET trust_ring = ?1 WHERE id = ?2",
            params![new_ring.clamp(1, 4), person_id],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ring_change', ?1, ?2)",
            params![format!("{} set member {} to Ring {}", actor, person_id, new_ring), Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn add_walk_stop(
        &self,
        route_id: &str,
        label: &str,
        address: &str,
        lat: f64,
        lng: f64,
        notes: &str,
    ) -> rusqlite::Result<WalkStop> {
        let c = self.conn.lock().unwrap();
        let max_order: u32 = c
            .query_row(
                "SELECT COALESCE(MAX(stop_order), 0) FROM walk_stops WHERE route_id = ?1",
                params![route_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let id = uuid::Uuid::new_v4().to_string();
        let order = max_order + 1;
        c.execute(
            "INSERT INTO walk_stops (id, route_id, stop_order, label, address, lat, lng, stance, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'on_the_fence', ?8)",
            params![id, route_id, order, label, address, lat, lng, notes],
        )?;
        Ok(WalkStop {
            id,
            order,
            label: label.to_string(),
            address: address.to_string(),
            lat,
            lng,
            stance: Stance::OnTheFence,
            notes: notes.to_string(),
        })
    }

    pub fn update_walk_stop_stance(&self, stop_id: &str, stance: Stance) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        let stance_s = serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
        c.execute(
            "UPDATE walk_stops SET stance = ?1 WHERE id = ?2",
            params![stance_s.trim_matches('"'), stop_id],
        )?;
        Ok(())
    }

    pub fn launch_railroad_loop(&self, title: &str, ask: &str, owner: &str) -> rusqlite::Result<MobiusLoop> {
        let camps = self.list_campaigns()?;
        let camp_id = camps
            .first()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "default".into());
        let c = self.conn.lock().unwrap();
        let max_num: u32 = c
            .query_row("SELECT COALESCE(MAX(loop_number), 0) FROM mobius_loops", [], |r| r.get(0))
            .unwrap_or(0);
        let next = MobiusLoop {
            id: uuid::Uuid::new_v4().to_string(),
            campaign_id: camp_id,
            loop_number: max_num + 1,
            title: title.to_string(),
            rhythm: LoopRhythm::RailroadUrgent,
            action_date: (Utc::now() + Duration::hours(24)).format("%Y-%m-%d").to_string(),
            ask: ask.to_string(),
            owner: owner.to_string(),
            backup: "Steward On-Call".to_string(),
            evidence_stage: EvidenceStage::Submitted,
            status: "active".to_string(),
            twist_asked: None,
            twist_response: None,
            twist_learned: None,
            next_check_date: None,
        };
        c.execute(
            "INSERT INTO mobius_loops (id, campaign_id, loop_number, title, rhythm, action_date, ask, owner, backup, evidence_stage, status)
             VALUES (?1, ?2, ?3, ?4, 'railroad_urgent', ?5, ?6, ?7, ?8, ?9, 'active')",
            params![
                next.id,
                next.campaign_id,
                next.loop_number,
                next.title,
                next.action_date,
                next.ask,
                next.owner,
                next.backup,
                next.evidence_stage as u8
            ],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('railroad_alert', ?1, ?2)",
            params![format!("Urgent 24h Railroad Loop launched: {}", next.title), Utc::now().to_rfc3339()],
        )?;
        Ok(next)
    }

    pub fn twist_close_loop(&self, loop_id: &str, input: &MobiusTwistInput) -> Result<MobiusLoop, String> {
        let mut loops = self.list_loops().map_err(|e| e.to_string())?;
        let current = loops
            .iter_mut()
            .find(|l| l.id == loop_id)
            .ok_or_else(|| "Loop not found".to_string())?;
        let next = close_loop_and_spawn_next(current, input, Utc::now()).map_err(|e| e.to_string())?;

        let c = self.conn.lock().unwrap();
        c.execute(
            "UPDATE mobius_loops SET status = 'closed', evidence_stage = ?1, twist_asked = ?2, twist_response = ?3, twist_learned = ?4, next_check_date = ?5 WHERE id = ?6",
            params![
                current.evidence_stage as u8,
                current.twist_asked,
                current.twist_response,
                current.twist_learned,
                current.next_check_date,
                current.id
            ],
        ).map_err(|e| e.to_string())?;

        let rhythm_s = serde_json::to_string(&next.rhythm).unwrap_or_else(|_| "\"steady\"".into());
        c.execute(
            "INSERT INTO mobius_loops (id, campaign_id, loop_number, title, rhythm, action_date, ask, owner, backup, evidence_stage, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'active')",
            params![
                next.id,
                next.campaign_id,
                next.loop_number,
                next.title,
                rhythm_s.trim_matches('"'),
                next.action_date,
                next.ask,
                next.owner,
                next.backup,
                next.evidence_stage as u8
            ],
        ).map_err(|e| e.to_string())?;
        Ok(next)
    }

    pub fn create_single_use_invite(&self, target_ring: u8, created_by: &str) -> rusqlite::Result<(String, String)> {
        let code = format!("VOUCH-{}", uuid::Uuid::new_v4().to_string()[..8].to_uppercase());
        let exp = (Utc::now() + Duration::minutes(10)).to_rfc3339();
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO invites (code, target_ring, created_by, expires_at, used) VALUES (?1, ?2, ?3, ?4, 0)",
            params![code, target_ring.clamp(2, 4), created_by, exp],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('invite_created', ?1, ?2)",
            params![format!("10-min single-use invite {} for Ring {} by {}", code, target_ring, created_by), Utc::now().to_rfc3339()],
        )?;
        Ok((code, exp))
    }

    pub fn add_pulse(&self, pulse: &PulseCheckin) -> Result<(), String> {
        pulse.validate().map_err(|e| e.to_string())?;
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO pulse_checkins (id, person_handle, workload, readiness, rest_switch, need_backup, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                pulse.id,
                pulse.person_handle,
                pulse.workload,
                pulse.readiness,
                pulse.rest_switch as i32,
                pulse.need_backup as i32,
                pulse.created_at
            ],
        ).map_err(|e| e.to_string())?;
        if pulse.rest_switch {
            let _ = c.execute(
                "UPDATE people SET rest_mode = 1 WHERE handle_or_name = ?1",
                params![pulse.person_handle],
            );
        }
        Ok(())
    }

    pub fn list_pulses(&self) -> rusqlite::Result<Vec<PulseCheckin>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, person_handle, workload, readiness, rest_switch, need_backup, created_at FROM pulse_checkins ORDER BY created_at DESC LIMIT 20",
        )?;
        let rows = stmt.query_map([], |r| {
            let rs: i32 = r.get(4)?;
            let nb: i32 = r.get(5)?;
            Ok(PulseCheckin {
                id: r.get(0)?,
                person_handle: r.get(1)?,
                workload: r.get(2)?,
                readiness: r.get(3)?,
                rest_switch: rs != 0,
                need_backup: nb != 0,
                created_at: r.get(6)?,
            })
        })?;
        rows.collect()
    }

    pub fn log_testimony(&self, speaker: &str) -> rusqlite::Result<usize> {
        let c = self.conn.lock().unwrap();
        c.execute("UPDATE org_state SET testimonies_logged = testimonies_logged + 1 WHERE id = 1", [])?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('testimony_logged', ?1, ?2)",
            params![format!("Public testimony logged by {}", speaker), Utc::now().to_rfc3339()],
        )?;
        let count: usize = c.query_row("SELECT testimonies_logged FROM org_state WHERE id = 1", [], |r| r.get(0))?;
        Ok(count)
    }

    pub fn testimonies_count(&self) -> rusqlite::Result<usize> {
        let c = self.conn.lock().unwrap();
        c.query_row("SELECT testimonies_logged FROM org_state WHERE id = 1", [], |r| r.get(0))
    }

    pub fn request_export_approval(&self, steward_name: &str) -> rusqlite::Result<(usize, bool)> {
        let c = self.conn.lock().unwrap();
        c.execute("UPDATE org_state SET export_approvals = export_approvals + 1 WHERE id = 1", [])?;
        let count: usize = c.query_row("SELECT export_approvals FROM org_state WHERE id = 1", [], |r| r.get(0))?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('export_approval', ?1, ?2)",
            params![format!("Steward {} tapped approve export ({}/2)", steward_name, count.min(2)), Utc::now().to_rfc3339()],
        )?;
        let unlocked = count >= 2;
        if unlocked {
            c.execute("UPDATE org_state SET export_approvals = 0 WHERE id = 1", [])?;
        }
        Ok((count.min(2), unlocked))
    }

    pub fn list_ring3_briefs_for_viewer(&self, viewer: &str) -> rusqlite::Result<Vec<serde_json::Value>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare("SELECT id, title, body_enc, canary_slot, canary_variants_json, hold_to_view, expires_at FROM ring3_briefs")?;
        let rows = stmt.query_map([], |r| {
            let enc: String = r.get(2)?;
            let body_template = decrypt_field(&self.master_key, &enc).unwrap_or_default();
            let vars_json: String = r.get(4)?;
            let variants: Vec<String> = serde_json::from_str(&vars_json).unwrap_or_default();
            let hold: i32 = r.get(5)?;
            let brief = Ring3Brief {
                id: r.get(0)?,
                title: r.get(1)?,
                body_template,
                canary_slot: r.get(3)?,
                canary_variants: variants,
                hold_to_view: hold != 0,
                expires_at: r.get(6)?,
            };
            let (rendered, canary_used) = brief.render_for_viewer(viewer);
            Ok(serde_json::json!({
                "id": brief.id,
                "title": brief.title,
                "rendered_body": rendered,
                "canary_variant": canary_used,
                "watermark": format!("CONFIDENTIAL • {} • {}", viewer, Utc::now().format("%Y-%m-%d %H:%M UTC")),
                "hold_to_view": brief.hold_to_view,
                "expires_at": brief.expires_at,
                "native_enforcement": "Android: FLAG_SECURE blackout | iOS: userDidTakeScreenshotNotification quiet 2-Steward alert"
            }))
        })?;
        rows.collect()
    }

    pub fn list_audit_log(&self) -> rusqlite::Result<Vec<serde_json::Value>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare("SELECT id, event_type, detail, created_at FROM audit_log ORDER BY id DESC LIMIT 25")?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "event_type": r.get::<_, String>(1)?,
                "detail": r.get::<_, String>(2)?,
                "created_at": r.get::<_, String>(3)?
            }))
        })?;
        rows.collect()
    }

    pub fn generate_split_key_shares(&self) -> Vec<String> {
        split_master_key_2_of_3(&self.master_key)
    }

    pub fn list_staging_areas(&self) -> rusqlite::Result<Vec<StagingArea>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare("SELECT id, name, address, lat, lng, hours, supplies, captain FROM staging_areas")?;
        let rows = stmt.query_map([], |r| {
            Ok(StagingArea {
                id: r.get(0)?,
                name: r.get(1)?,
                address: r.get(2)?,
                lat: r.get(3)?,
                lng: r.get(4)?,
                hours: r.get(5)?,
                supplies: r.get(6)?,
                captain: r.get(7)?,
            })
        })?;
        rows.collect()
    }

    pub fn add_staging_area(&self, sa: StagingArea) -> rusqlite::Result<StagingArea> {
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO staging_areas (id, name, address, lat, lng, hours, supplies, captain)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![sa.id, sa.name, sa.address, sa.lat, sa.lng, sa.hours, sa.supplies, sa.captain],
        )?;
        Ok(sa)
    }

    pub fn optimize_walk_route(&self, route_id: &str) -> rusqlite::Result<Vec<WalkStop>> {
        let routes = self.list_walk_routes()?;
        let target = routes
            .into_iter()
            .find(|r| r.id == route_id)
            .map(|r| optimize_walk_stops(&r.stops))
            .unwrap_or_default();
        let c = self.conn.lock().unwrap();
        for s in &target {
            c.execute(
                "UPDATE walk_stops SET stop_order = ?1 WHERE id = ?2 AND route_id = ?3",
                params![s.order, s.id, route_id],
            )?;
        }
        Ok(target)
    }

    pub fn reorder_walk_stop(&self, route_id: &str, stop_id: &str, delta: i32) -> rusqlite::Result<()> {
        let routes = self.list_walk_routes()?;
        let mut stops = routes
            .into_iter()
            .find(|r| r.id == route_id)
            .map(|r| r.stops)
            .unwrap_or_default();
        if let Some(pos) = stops.iter().position(|s| s.id == stop_id) {
            let new_pos = (pos as i32 + delta).clamp(0, (stops.len() as i32) - 1) as usize;
            if new_pos != pos {
                let item = stops.remove(pos);
                stops.insert(new_pos, item);
                let c = self.conn.lock().unwrap();
                for (i, s) in stops.iter().enumerate() {
                    c.execute(
                        "UPDATE walk_stops SET stop_order = ?1 WHERE id = ?2",
                        params![(i + 1) as u32, s.id],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn list_active_notes(&self) -> rusqlite::Result<Vec<serde_json::Value>> {
        let c = self.conn.lock().unwrap();
        let mut stmt = c.prepare(
            "SELECT id, category, message, author, lat, lng, created_at FROM activity_notes WHERE active = 1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "category": r.get::<_, String>(1)?,
                "message": r.get::<_, String>(2)?,
                "author": r.get::<_, String>(3)?,
                "lat": r.get::<_, Option<f64>>(4)?,
                "lng": r.get::<_, Option<f64>>(5)?,
                "created_at": r.get::<_, String>(6)?,
            }))
        })?;
        rows.collect()
    }

    pub fn add_activity_note(
        &self,
        category: &str,
        message: &str,
        author: &str,
        lat: Option<f64>,
        lng: Option<f64>,
    ) -> rusqlite::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let c = self.conn.lock().unwrap();
        c.execute(
            "INSERT INTO activity_notes (id, category, message, author, lat, lng, active, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
            params![id, category, message, author, lat, lng, Utc::now().to_rfc3339()],
        )?;
        c.execute(
            "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('activity_note', ?1, ?2)",
            params![format!("[{}] {} ({})", category, message, author), Utc::now().to_rfc3339()],
        )?;
        Ok(id)
    }

    pub fn resolve_activity_note(&self, note_id: &str) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap();
        c.execute("UPDATE activity_notes SET active = 0 WHERE id = ?1", params![note_id])?;
        Ok(())
    }
}
