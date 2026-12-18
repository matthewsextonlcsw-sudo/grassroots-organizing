use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64URL, Engine as _};
use chrono::{Duration, Utc};
use core_domain::{
    close_loop_and_spawn_next, generate_anonymous_codename, optimize_walk_stops,
    validate_c3_text_nonpartisan, validate_target_for_mode, CampaignSeed, EvidenceStage, LocalPack,
    LoopRhythm, MobiusLoop, MobiusTwistInput, OrgPod, PersonStewardView, PublicSafetyFeed,
    PulseCheckin, Ring3Brief, StagingArea, Stance, TargetKind, TrustRing, WalkRoute, WalkStop,
};
use crypto_vault::{
    canary_variant_index, decrypt_field_aad, encrypt_field_aad, generate_master_key,
    is_valid_zk_envelope_format, load_or_create_master_key, new_share_slopes, recover_master_key,
    share_for_index, sign_token, verify_token, zk_validate_public_key,
};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Debug, Clone)]
pub struct AuthSession {
    pub session_id: String,
    pub person_id: String,
    pub handle: String,
    pub ring: TrustRing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderMessage {
    pub id: String,
    pub sender: String,
    pub sender_role: String,
    pub pod_name: String,
    pub body: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zk_envelope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPersonRow {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub handle_or_name: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub district: String,
    pub stance: Stance,
    #[serde(default)]
    pub zk_envelope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZkMemberKeyStatus {
    pub person_id: String,
    pub handle_or_name: String,
    pub trust_ring: u8,
    pub device_pk: Option<String>,
    pub has_wrap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZkStateSummary {
    pub zk_mode: bool,
    pub initialized: bool,
    pub org_pk: Option<String>,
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
    master_key: Arc<Zeroizing<[u8; 32]>>,
    pub packs: Vec<LocalPack>,
    pub zk_mode: bool,
}

fn sha256_bytes(input: &str) -> Vec<u8> {
    Sha256::digest(input.as_bytes()).to_vec()
}

fn random_token_b64() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    B64URL.encode(bytes)
}

fn random_u64() -> u64 {
    let mut b = [0u8; 8];
    OsRng.fill_bytes(&mut b);
    u64::from_le_bytes(b)
}

fn sanitize_pack_for_storage(pack: &LocalPack) -> LocalPack {
    let mut clean = pack.clone();
    // Never duplicate people, briefs, walk routes, staging areas, pods, or campaigns into org_state.pack_json
    // (all live in their own ring-gated SQLite tables).
    clean.sample_people.clear();
    clean.sample_briefs.clear();
    clean.sample_walk_routes.clear();
    clean.staging_areas.clear();
    clean.sample_campaigns.clear();
    clean.pods.clear();
    clean
}

/// Generate a codename not currently held by any row in `people`.
pub fn unique_codename(tx: &Transaction<'_>) -> Result<String, String> {
    for _ in 0..64 {
        let name = generate_anonymous_codename(random_u64());
        let taken: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM people WHERE handle_or_name = ?1",
                params![name],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if taken == 0 {
            return Ok(name);
        }
    }
    Err("No unique codename available".to_string())
}

impl PodDb {
    /// Open an in-memory or ephemeral SQLite database (for tests).
    pub fn open(db_path: &str, packs: Vec<LocalPack>) -> Result<Self, String> {
        let key = Arc::new(Zeroizing::new(generate_master_key()));
        Self::open_with_key_mode(db_path, key, packs, false)
    }

    /// Open an in-memory or ephemeral SQLite database in strict Zero-Knowledge Managed Pod mode.
    /// In ZK mode, the server never encrypts or decrypts org member data (keys live only on Steward devices).
    pub fn open_zk(db_path: &str, packs: Vec<LocalPack>) -> Result<Self, String> {
        let signing_key = Arc::new(Zeroizing::new(generate_master_key()));
        Self::open_with_key_mode(db_path, signing_key, packs, true)
    }

    /// Open a file-backed SQLite database in Zero-Knowledge Managed Pod mode (`POD_ZK_MODE=1`).
    /// Never creates or loads `master.key`; uses a separate `session_signing.key` strictly for HMAC invites.
    pub fn open_file_zk(
        db_path: &Path,
        signing_key_path: &Path,
        packs: Vec<LocalPack>,
    ) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
                }
            }
        }
        let db_str = db_path
            .to_str()
            .ok_or_else(|| "Invalid database path".to_string())?;
        let signing_key = Arc::new(
            load_or_create_master_key(signing_key_path, false)
                .map_err(|e| format!("Session signing key error: {e}"))?,
        );
        let db = Self::open_with_key_mode(db_str, signing_key, packs, true)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(db)
    }

    /// Open a file-backed SQLite database with a persistent 0600 master key and key-check verification.
    pub fn open_file(
        db_path: &Path,
        key_path: &Path,
        packs: Vec<LocalPack>,
    ) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
                }
            }
        }
        let db_str = db_path
            .to_str()
            .ok_or_else(|| "Invalid database path".to_string())?;

        // Check if existing DB already has org_state rows before loading/creating master key
        let has_existing_org = if db_path.exists() {
            let probe = Connection::open(db_path).map_err(|e| e.to_string())?;
            let count: i64 = probe
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='org_state'",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if count > 0 {
                probe
                    .query_row("SELECT COUNT(*) FROM org_state", [], |r| r.get(0))
                    .unwrap_or(0)
                    > 0
            } else {
                false
            }
        } else {
            false
        };

        let key = Arc::new(
            load_or_create_master_key(key_path, has_existing_org)
                .map_err(|e| format!("Master key error: {e}"))?,
        );
        let db = Self::open_with_key(db_str, key, packs)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(db_path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(db)
    }

    pub fn open_with_key(
        db_path: &str,
        master_key: Arc<Zeroizing<[u8; 32]>>,
        packs: Vec<LocalPack>,
    ) -> Result<Self, String> {
        Self::open_with_key_mode(db_path, master_key, packs, false)
    }

    pub fn open_with_key_mode(
        db_path: &str,
        master_key: Arc<Zeroizing<[u8; 32]>>,
        packs: Vec<LocalPack>,
        zk_mode: bool,
    ) -> Result<Self, String> {
        let conn = Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|e| e.to_string())?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            master_key,
            packs,
            zk_mode,
        };
        db.init_schema().map_err(|e| e.to_string())?;

        let (has_org, existing_kcv): (i64, Option<String>) = {
            let c = db.conn.lock().unwrap_or_else(|p| p.into_inner());
            let cnt: i64 = c
                .query_row("SELECT COUNT(*) FROM org_state", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            let kcv: Option<String> = if cnt > 0 {
                c.query_row(
                    "SELECT key_check FROM org_state WHERE id = 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .flatten()
            } else {
                None
            };
            (cnt, kcv)
        };

        if has_org > 0 {
            if !zk_mode {
                let kcv = existing_kcv
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        "Database predates key storage (missing key_check); start with a fresh DATA_DIR"
                            .to_string()
                    })?;
                let pt = decrypt_field_aad(&db.master_key, "org_state.key_check|1", &kcv).map_err(
                    |_| "Master key does not match existing database key_check".to_string(),
                )?;
                if pt != "kcv-v1" {
                    return Err("Master key verification value mismatch".to_string());
                }
            }
        } else if !db.packs.is_empty() {
            let first = db.packs[0].clone();
            db.load_pack(&first)?;
        }

        Ok(db)
    }

    pub fn with_tx<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let tx = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let out = f(&tx)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(out)
    }

    fn init_schema(&self) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS org_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                pack_id TEXT NOT NULL,
                pack_json TEXT NOT NULL,
                testimonies_logged INTEGER NOT NULL DEFAULT 0,
                export_approvals INTEGER NOT NULL DEFAULT 0,
                key_check TEXT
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
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                person_id TEXT NOT NULL,
                token_hash BLOB NOT NULL UNIQUE,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                revoked_at TEXT
            );
            CREATE TABLE IF NOT EXISTS invites (
                code TEXT PRIMARY KEY,
                code_hash BLOB,
                target_ring INTEGER NOT NULL,
                created_by TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                used INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS export_approvals (
                request_id TEXT NOT NULL,
                steward_person_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (request_id, steward_person_id)
            );
            CREATE TABLE IF NOT EXISTS key_ceremony (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                slopes_enc TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS key_share_grants (
                steward_person_id TEXT PRIMARY KEY,
                share_index INTEGER NOT NULL UNIQUE,
                issued_at TEXT NOT NULL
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
            );
            CREATE TABLE IF NOT EXISTS zk_device_keys (
                person_id TEXT PRIMARY KEY,
                device_pk TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS zk_key_wraps (
                person_id TEXT PRIMARY KEY,
                wrapped_org_sk TEXT NOT NULL,
                wrapped_by TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS export_grants (
                token_hash BLOB PRIMARY KEY,
                steward_person_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                expires_at TEXT NOT NULL,
                used INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS petitions (
                id TEXT PRIMARY KEY,
                slug TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                target_name TEXT NOT NULL,
                target_email TEXT NOT NULL DEFAULT '',
                demand_body TEXT NOT NULL,
                goal_signatures INTEGER NOT NULL DEFAULT 100,
                letter_mode INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'active',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS petition_signatures (
                id TEXT PRIMARY KEY,
                petition_id TEXT NOT NULL,
                display_name TEXT NOT NULL,
                zip_or_district TEXT NOT NULL,
                comment_text TEXT NOT NULL DEFAULT '',
                contact_enc TEXT NOT NULL DEFAULT '',
                zk_envelope TEXT,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS events (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                event_date TEXT NOT NULL,
                neighborhood TEXT NOT NULL,
                exact_address TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'active',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS event_shifts (
                id TEXT PRIMARY KEY,
                event_id TEXT NOT NULL,
                label TEXT NOT NULL,
                start_time TEXT NOT NULL,
                end_time TEXT NOT NULL,
                capacity INTEGER NOT NULL DEFAULT 15
            );
            CREATE TABLE IF NOT EXISTS shift_rsvps (
                id TEXT PRIMARY KEY,
                shift_id TEXT NOT NULL,
                event_id TEXT NOT NULL,
                display_handle TEXT NOT NULL,
                contact_enc TEXT NOT NULL DEFAULT '',
                zk_envelope TEXT,
                attended INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS zk_rotation_approvals (
                new_org_pk TEXT NOT NULL,
                steward_person_id TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (new_org_pk, steward_person_id)
            );
            CREATE TABLE IF NOT EXISTS sender_configs (
                id TEXT PRIMARY KEY,
                provider TEXT NOT NULL,
                label TEXT NOT NULL,
                config_enc TEXT NOT NULL DEFAULT '',
                zk_envelope TEXT,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS announcements (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                audience_ring INTEGER NOT NULL DEFAULT 1,
                author_id TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS broadcasts (
                id TEXT PRIMARY KEY,
                channel TEXT NOT NULL,
                provider TEXT NOT NULL,
                subject TEXT NOT NULL,
                segment_label TEXT NOT NULL,
                recipient_count INTEGER NOT NULL DEFAULT 0,
                sent_count INTEGER NOT NULL DEFAULT 0,
                failed_count INTEGER NOT NULL DEFAULT 0,
                dry_run INTEGER NOT NULL DEFAULT 0,
                created_by TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS unsubscribes (
                person_id TEXT PRIMARY KEY,
                token_hash BLOB NOT NULL UNIQUE,
                opted_out INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ladders (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                trigger_event TEXT NOT NULL,
                steps_json TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ladder_queue (
                id TEXT PRIMARY KEY,
                ladder_id TEXT NOT NULL,
                person_id TEXT NOT NULL,
                step_index INTEGER NOT NULL DEFAULT 0,
                due_at TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'due',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS canvass_scripts (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                nodes_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS turf_packets (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                script_id TEXT NOT NULL,
                assigned_person_id TEXT NOT NULL,
                packet_zk_envelope TEXT NOT NULL,
                stop_count INTEGER NOT NULL DEFAULT 0,
                expires_at TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'active',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS outreach_logs (
                id TEXT PRIMARY KEY,
                packet_id TEXT NOT NULL,
                target_ref TEXT NOT NULL,
                channel TEXT NOT NULL,
                disposition TEXT NOT NULL,
                notes_zk TEXT,
                actor_id TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS coalitions (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                local_org_label TEXT NOT NULL,
                partner_org_label TEXT NOT NULL,
                partner_org_pk TEXT NOT NULL,
                partner_pod_url TEXT NOT NULL,
                local_count INTEGER NOT NULL DEFAULT 0,
                partner_count INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS coalition_checkins (
                id TEXT PRIMARY KEY,
                coalition_id TEXT NOT NULL,
                choice TEXT NOT NULL,
                zk_envelope TEXT,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS pledge_goals (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                goal_cents INTEGER NOT NULL,
                raised_cents INTEGER NOT NULL DEFAULT 0,
                pledge_count INTEGER NOT NULL DEFAULT 0,
                donate_url TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS voter_file_entries (
                id TEXT PRIMARY KEY,
                lookup_hash TEXT NOT NULL,
                precinct TEXT NOT NULL,
                district TEXT NOT NULL,
                zk_envelope TEXT,
                imported_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sms_inbox (
                id TEXT PRIMARY KEY,
                direction TEXT NOT NULL,
                thread_hash TEXT NOT NULL,
                body_enc TEXT NOT NULL DEFAULT '',
                zk_envelope TEXT,
                created_at TEXT NOT NULL
            );",
        )?;
        let _ = c.execute(
            "ALTER TABLE org_pods ADD COLUMN members_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        let _ = c.execute("ALTER TABLE org_state ADD COLUMN key_check TEXT", []);
        let _ = c.execute("ALTER TABLE org_state ADD COLUMN zk_org_pk TEXT", []);
        let _ = c.execute("ALTER TABLE invites ADD COLUMN code_hash BLOB", []);
        let _ = c.execute("ALTER TABLE people ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE walk_stops ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE staging_areas ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE org_pods ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE leader_huddle ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE ring3_briefs ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE activity_notes ADD COLUMN zk_envelope TEXT", []);
        let _ = c.execute("ALTER TABLE events ADD COLUMN exact_address_zk TEXT", []);
        let _ = c.execute("ALTER TABLE petition_signatures ADD COLUMN dedup_hash TEXT", []);
        let _ = c.execute("ALTER TABLE shift_rsvps ADD COLUMN status TEXT NOT NULL DEFAULT 'confirmed'", []);
        let _ = c.execute("ALTER TABLE shift_rsvps ADD COLUMN cancel_token_hash BLOB", []);
        Ok(())
    }

    /// Replace active workspace state with a selected LocalPack inside a single atomic transaction.
    pub fn load_pack(&self, pack: &LocalPack) -> Result<(), String> {
        // Validate 501(c)(3) guardrails across pack targets & campaigns before touching DB
        for t in &pack.targets {
            validate_target_for_mode(pack.org_mode, t.kind).map_err(|e| e.to_string())?;
        }
        for camp in &pack.sample_campaigns {
            validate_target_for_mode(pack.org_mode, camp.target_kind)
                .map_err(|e| e.to_string())?;
        }

        let kcv = if self.zk_mode {
            String::new()
        } else {
            encrypt_field_aad(&self.master_key, "org_state.key_check|1", "kcv-v1")
                .map_err(|e| e.to_string())?
        };
        let clean_pack = sanitize_pack_for_storage(pack);
        let pack_json = serde_json::to_string(&clean_pack).map_err(|e| e.to_string())?;

        self.with_tx(|tx| {
            tx.execute_batch(
                "DELETE FROM org_state;
                 DELETE FROM campaigns;
                 DELETE FROM mobius_loops;
                 DELETE FROM people;
                 DELETE FROM sessions;
                 DELETE FROM invites;
                 DELETE FROM export_approvals;
                 DELETE FROM walk_routes;
                 DELETE FROM walk_stops;
                 DELETE FROM ring3_briefs;
                 DELETE FROM pulse_checkins;
                 DELETE FROM rsvps;
                 DELETE FROM staging_areas;
                 DELETE FROM activity_notes;
                 DELETE FROM org_pods;
                 DELETE FROM leader_huddle;
                 DELETE FROM marketing_channels;
                 DELETE FROM ab_pitches;",
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO org_state (id, pack_id, pack_json, testimonies_logged, export_approvals, key_check)
                 VALUES (1, ?1, ?2, 0, 0, ?3)",
                params![pack.id, pack_json, kcv],
            )
            .map_err(|e| e.to_string())?;

            for camp in &pack.sample_campaigns {
                let tkind = serde_json::to_string(&camp.target_kind)
                    .unwrap_or_else(|_| "\"public_board\"".into());
                tx.execute(
                    "INSERT INTO campaigns (id, title, place, target_name, target_kind, goal_sentence, shared_coalition_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        camp.id,
                        camp.title,
                        camp.place,
                        camp.target_name,
                        tkind.trim_matches('"'),
                        camp.goal_sentence,
                        camp.shared_coalition_id
                    ],
                )
                .map_err(|e| e.to_string())?;
                let rhythm = serde_json::to_string(&camp.active_loop_rhythm)
                    .unwrap_or_else(|_| "\"steady\"".into());
                tx.execute(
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
                )
                .map_err(|e| e.to_string())?;
            }

            if !self.zk_mode {
            for p in &pack.sample_people {
                let aad = format!("people.contact_enc|{}", p.id);
                let enc = encrypt_field_aad(&self.master_key, &aad, &p.contact_info)
                    .map_err(|e| e.to_string())?;
                let stance = serde_json::to_string(&p.stance)
                    .unwrap_or_else(|_| "\"on_the_fence\"".into());
                tx.execute(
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
                )
                .map_err(|e| e.to_string())?;
            }
            }

            if !self.zk_mode {
            for r in &pack.sample_walk_routes {
                tx.execute(
                    "INSERT INTO walk_routes (id, title, description) VALUES (?1, ?2, ?3)",
                    params![r.id, r.title, r.description],
                )
                .map_err(|e| e.to_string())?;
                for s in &r.stops {
                    let stance = serde_json::to_string(&s.stance)
                        .unwrap_or_else(|_| "\"on_the_fence\"".into());
                    tx.execute(
                        "INSERT INTO walk_stops (id, route_id, stop_order, label, address, lat, lng, stance, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            s.id,
                            r.id,
                            s.order,
                            s.label,
                            s.address,
                            s.lat,
                            s.lng,
                            stance.trim_matches('"'),
                            s.notes
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            }

            if !self.zk_mode {
            for b in &pack.sample_briefs {
                let aad = format!("ring3_briefs.body_enc|{}", b.id);
                let enc = encrypt_field_aad(&self.master_key, &aad, &b.body_template)
                    .map_err(|e| e.to_string())?;
                let exp = (Utc::now() + Duration::hours(b.expires_hours)).to_rfc3339();
                let vars =
                    serde_json::to_string(&b.canary_variants).unwrap_or_else(|_| "[]".into());
                tx.execute(
                    "INSERT INTO ring3_briefs (id, title, body_enc, canary_slot, canary_variants_json, hold_to_view, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        b.id,
                        b.title,
                        enc,
                        b.canary_slot,
                        vars,
                        b.hold_to_view as i32,
                        exp
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            }

            if !self.zk_mode {
            for sa in &pack.staging_areas {
                tx.execute(
                    "INSERT INTO staging_areas (id, name, address, lat, lng, hours, supplies, captain)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        sa.id, sa.name, sa.address, sa.lat, sa.lng, sa.hours, sa.supplies,
                        sa.captain
                    ],
                )
                .map_err(|e| e.to_string())?;
            }

            for pod in &pack.pods {
                let members_json =
                    serde_json::to_string(&pod.members).unwrap_or_else(|_| "[]".into());
                let count = if pod.members.is_empty() {
                    pod.member_count
                } else {
                    pod.members.len() as u32
                };
                tx.execute(
                    "INSERT INTO org_pods (id, name, focus_area, lead, hosting_mode, status, member_count, members_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        pod.id,
                        pod.name,
                        pod.focus_area,
                        pod.lead,
                        pod.hosting_mode,
                        pod.status,
                        count,
                        members_json
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            }

            if !self.zk_mode {
            let org_msg_id = uuid::Uuid::new_v4().to_string();
            let org_msg_enc = encrypt_field_aad(
                &self.master_key,
                &format!("leader_huddle.body_enc|{org_msg_id}"),
                "Pod Leaders: please confirm table & walk-sheet counts before 5:30 PM.",
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at)
                 VALUES (?1, ?2, 'Org Leader', 'All Pods', ?3, ?4)",
                params![org_msg_id, pack.verified_by, org_msg_enc, Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;

            if let Some(first_pod) = pack.pods.first() {
                let pod_msg_id = uuid::Uuid::new_v4().to_string();
                let pod_msg_enc = encrypt_field_aad(
                    &self.master_key,
                    &format!("leader_huddle.body_enc|{pod_msg_id}"),
                    "Walk sheets printed and staging supplies ready. Backup speakers confirmed.",
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at)
                     VALUES (?1, ?2, 'Pod Leader', ?3, ?4, ?5)",
                    params![
                        pod_msg_id,
                        first_pod.lead,
                        first_pod.name,
                        pod_msg_enc,
                        Utc::now().to_rfc3339()
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            }

            let channels = [
                ("ch-door", "Door Flyer QR", "door-flyer", 0u32, 0u32),
                ("ch-lib", "Library Table QR", "library-table", 0, 0),
                ("ch-cafe", "Coffee Shop Poster", "coffee-poster", 0, 0),
                ("ch-social", "Social Bio Link", "social-bio", 0, 0),
            ];
            for (id, label, code, scans, refs) in channels {
                tx.execute(
                    "INSERT INTO marketing_channels (id, label, code, scans, referrals) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, label, code, scans, refs],
                )
                .map_err(|e| e.to_string())?;
            }
            let pitches = [
                (
                    "pitch-a",
                    "A",
                    "Protect Our Neighborhood Voice — 3 Minutes at the Mic",
                    0u32,
                    0u32,
                ),
                (
                    "pitch-b",
                    "B",
                    "Hold the Board to a Clear Public Vote Date",
                    0,
                    0,
                ),
            ];
            for (id, var, hl, tries, conv) in pitches {
                tx.execute(
                    "INSERT INTO ab_pitches (id, variant, headline, tries, converted) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, var, hl, tries, conv],
                )
                .map_err(|e| e.to_string())?;
            }

            if !self.zk_mode {
            let (note_cat, note_msg, note_lat, note_lng) = if pack.id == "la-seals-demo" {
                (
                    "parking",
                    "PCH north lot near Will Rogers is packed — carpool or stage at Pier South Canopy.",
                    34.0180,
                    -118.5010,
                )
            } else if pack.id == "club-demo" {
                (
                    "traffic",
                    "Road work on Oak Ave between 2nd & 3rd — walk from Main St Coffee HQ.",
                    40.7429,
                    -73.6435,
                )
            } else {
                (
                    "traffic",
                    "Heavy traffic on Hempstead Tpke near Meacham Ave — use back entrance parking at Elmont Library.",
                    40.7045,
                    -73.6940,
                )
            };
            tx.execute(
                "INSERT INTO activity_notes (id, category, message, author, lat, lng, active, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    note_cat,
                    note_msg,
                    pack.verified_by,
                    note_lat,
                    note_lng,
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            }

            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('pack_loaded', ?1, ?2)",
                params![format!("Loaded Local Pack: {}", pack.id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    // ---------- Server-side sessions ----------

    pub fn create_session_for_person(&self, person_id: &str) -> Result<String, String> {
        let raw_token = random_token_b64();
        let hash = sha256_bytes(&raw_token);
        let now = Utc::now();
        let exp = (now + Duration::hours(12)).to_rfc3339();
        let sid = uuid::Uuid::new_v4().to_string();

        self.with_tx(|tx| {
            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM people WHERE id = ?1",
                    params![person_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                return Err("Person not found".to_string());
            }
            tx.execute(
                "INSERT INTO sessions (id, person_id, token_hash, created_at, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![sid, person_id, hash, now.to_rfc3339(), exp],
            )
            .map_err(|e| e.to_string())?;
            Ok(raw_token)
        })
    }

    /// Issue one console bootstrap Ring 4 invite on first run when no session has ever been created.
    pub fn bootstrap_invite_if_needed(&self) -> Result<Option<String>, String> {
        let ever_signed_in: i64 = {
            let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
            c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
                .map_err(|e| e.to_string())?
        };
        if ever_signed_in > 0 {
            return Ok(None);
        }
        let (token, _exp) = self.create_single_use_invite(
            TrustRing::Ring4Steward,
            "console-bootstrap",
            TrustRing::Ring4Steward,
        )?;
        Ok(Some(token))
    }

    pub fn create_demo_session_for_ring(&self, ring: TrustRing) -> Result<String, String> {
        let ring_u = ring as u8;
        let pid = format!("demo-ring-{ring_u}");
        self.with_tx(|tx| {
            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM people WHERE id = ?1",
                    params![pid],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                let enc = encrypt_field_aad(
                    &self.master_key,
                    &format!("people.contact_enc|{pid}"),
                    "",
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                     VALUES (?1, ?2, ?3, ?4, 'Demo-Bootstrap', 'with_us', 'District 1', 0.0, 0)",
                    params![pid, format!("Demo-Ring{ring_u}"), enc, ring_u],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(())
        })?;
        self.create_session_for_person(&pid)
    }

    pub fn session_for_token(&self, raw_token: &str) -> Result<Option<AuthSession>, String> {
        let hash = sha256_bytes(raw_token);
        let now = Utc::now().to_rfc3339();
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.query_row(
            "SELECT s.id, p.id, p.handle_or_name, p.trust_ring
             FROM sessions s
             JOIN people p ON p.id = s.person_id
             WHERE s.token_hash = ?1 AND s.revoked_at IS NULL AND s.expires_at > ?2",
            params![hash, now],
            |r| {
                let ring_u: u8 = r.get(3)?;
                Ok(AuthSession {
                    session_id: r.get(0)?,
                    person_id: r.get(1)?,
                    handle: r.get(2)?,
                    ring: TrustRing::try_from(ring_u).unwrap_or(TrustRing::Ring1Public),
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    pub fn revoke_session(&self, raw_token: &str) -> Result<(), String> {
        let hash = sha256_bytes(raw_token);
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.execute(
            "UPDATE sessions SET revoked_at = ?1 WHERE token_hash = ?2",
            params![Utc::now().to_rfc3339(), hash],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Permanently deletes the signed-in user's sessions and person record (App Store 5.1.1(v)).
    pub fn delete_self_account(&self, person_id: &str) -> Result<(), String> {
        self.with_tx(|tx| {
            tx.execute("DELETE FROM sessions WHERE person_id = ?1", params![person_id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM people WHERE id = ?1", params![person_id])
                .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('account_self_deleted', 'member removed own pod account', ?1)",
                params![Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    // ---------- Org State & Pack ----------

    pub fn active_pack(&self) -> Result<LocalPack, String> {
        let json: String = {
            let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
            c.query_row("SELECT pack_json FROM org_state WHERE id = 1", [], |r| {
                r.get(0)
            })
            .map_err(|e| e.to_string())?
        };
        // Parse outside mutex lock so malformed JSON can never poison the mutex
        serde_json::from_str(&json).map_err(|e| format!("Corrupt org pack JSON: {e}"))
    }

    /// Toggle Anonymous Mode atomically; when enabling, scrubs contacts and old names across ALL tables,
    /// then checkpoints WAL & runs VACUUM so deleted plaintext does not linger in free pages.
    pub fn set_anonymous_mode(&self, enabled: bool, actor_id: &str) -> Result<LocalPack, String> {
        let pack = self.with_tx(|tx| {
            let json: String = tx
                .query_row("SELECT pack_json FROM org_state WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .map_err(|e| e.to_string())?;
            let mut pack: LocalPack = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            pack.anonymous_mode = enabled;
            let pack_json = serde_json::to_string(&pack).map_err(|e| e.to_string())?;

            tx.execute(
                "UPDATE org_state SET pack_json = ?1 WHERE id = 1",
                params![pack_json],
            )
            .map_err(|e| e.to_string())?;

            if enabled {
                let mut stmt = tx
                    .prepare("SELECT id, handle_or_name FROM people")
                    .map_err(|e| e.to_string())?;
                let rows: Vec<(String, String)> = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                drop(stmt);

                let mut rename_map: HashMap<String, String> = HashMap::new();
                for (pid, old_name) in rows {
                    let codename = unique_codename(tx)?;
                    let empty_enc = encrypt_field_aad(
                        &self.master_key,
                        &format!("people.contact_enc|{pid}"),
                        "",
                    )
                    .map_err(|e| e.to_string())?;
                    tx.execute(
                        "UPDATE people SET handle_or_name = ?1, contact_enc = ?2, vouched_by = 'Vouched' WHERE id = ?3",
                        params![codename, empty_enc, pid],
                    )
                    .map_err(|e| e.to_string())?;
                    rename_map.insert(old_name, codename);
                }

                // Remap org_pods lead & members to their new codenames (drop unknown names)
                let mut pstmt = tx
                    .prepare("SELECT id, lead, members_json FROM org_pods")
                    .map_err(|e| e.to_string())?;
                let pods: Vec<(String, String, String)> = pstmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(|e| e.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                drop(pstmt);

                for (pod_id, old_lead, mj) in pods {
                    let new_lead = rename_map
                        .get(&old_lead)
                        .cloned()
                        .unwrap_or_else(|| "Pod Leader".to_string());
                    let old_mems: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
                    let new_mems: Vec<String> = old_mems
                        .into_iter()
                        .filter_map(|m| rename_map.get(&m).cloned())
                        .collect();
                    let next_mj = serde_json::to_string(&new_mems).unwrap_or_else(|_| "[]".into());
                    tx.execute(
                        "UPDATE org_pods SET lead = ?1, members_json = ?2, member_count = ?3 WHERE id = ?4",
                        params![new_lead, next_mj, new_mems.len() as u32, pod_id],
                    )
                    .map_err(|e| e.to_string())?;
                }

                tx.execute_batch(
                    "UPDATE leader_huddle SET sender = sender_role;
                     UPDATE activity_notes SET author = 'Field Alert';
                     UPDATE staging_areas SET captain = 'Staging Captain';
                     UPDATE mobius_loops SET owner = 'Loop Owner', backup = 'Backup';
                     UPDATE pulse_checkins SET person_handle = 'Anonymous';
                     UPDATE rsvps SET person_handle = 'Anonymous';",
                )
                .map_err(|e| e.to_string())?;
            }

            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ANONYMOUS_MODE_UPDATED', ?1, ?2)",
                params![
                    format!("actor={} anonymous_mode={}", actor_id, enabled),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;

            Ok(pack)
        })?;

        if enabled {
            let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
            let _ = c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;");
        }
        Ok(pack)
    }

    /// Add an official public safety / 511 traffic / OEM feed to the active pack atomically.
    pub fn add_public_safety_feed(
        &self,
        label: &str,
        kind: &str,
        url: &str,
    ) -> Result<PublicSafetyFeed, String> {
        self.with_tx(|tx| {
            let json: String = tx
                .query_row("SELECT pack_json FROM org_state WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .map_err(|e| e.to_string())?;
            let mut pack: LocalPack = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            let feed = PublicSafetyFeed {
                id: uuid::Uuid::new_v4().to_string(),
                label: label.trim().to_string(),
                kind: kind.trim().to_string(),
                url: url.trim().to_string(),
            };
            pack.public_safety_feeds.push(feed.clone());
            let pack_json = serde_json::to_string(&pack).map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE org_state SET pack_json = ?1 WHERE id = 1",
                params![pack_json],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PUBLIC_SAFETY_FEED_ADDED', ?1, ?2)",
                params![format!("feed_id={}", feed.id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(feed)
        })
    }

    // ---------- Pods ----------

    pub fn list_pods(&self) -> rusqlite::Result<Vec<OrgPod>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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

    pub fn list_pod_zk_envelopes(&self) -> Result<HashMap<String, String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, zk_envelope FROM org_pods WHERE zk_envelope IS NOT NULL AND zk_envelope <> ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, env) = row.map_err(|e| e.to_string())?;
            map.insert(id, env);
        }
        Ok(map)
    }

    pub fn add_pod(
        &self,
        name: &str,
        focus_area: &str,
        lead: &str,
        hosting_mode: &str,
        status: &str,
    ) -> Result<OrgPod, String> {
        self.add_pod_with_zk(None, name, focus_area, lead, hosting_mode, status, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_pod_with_zk(
        &self,
        explicit_id: Option<&str>,
        name: &str,
        focus_area: &str,
        lead: &str,
        hosting_mode: &str,
        status: &str,
        zk_envelope: Option<&str>,
    ) -> Result<OrgPod, String> {
        let has_org_pk = self.zk_org_pk()?.is_some();
        let pod_id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (stored_lead, members, members_json, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            (
                "[ZK-ENCRYPTED]".to_string(),
                vec![],
                "[]".to_string(),
                Some(env.to_string()),
            )
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for pods".to_string(),
                );
            }
            let lead_trim = lead.trim().to_string();
            let members = if lead_trim.is_empty() {
                vec![]
            } else {
                vec![lead_trim.clone()]
            };
            let mj = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
            (lead_trim, members, mj, None)
        };
        let member_count = if stored_zk.is_some() {
            1
        } else {
            members.len() as u32
        };
        let pod = OrgPod {
            id: pod_id,
            name: name.trim().to_string(),
            focus_area: focus_area.trim().to_string(),
            lead: stored_lead,
            hosting_mode: hosting_mode.trim().to_string(),
            status: status.trim().to_string(),
            member_count,
            members,
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO org_pods (id, name, focus_area, lead, hosting_mode, status, member_count, members_json, zk_envelope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    pod.id,
                    pod.name,
                    pod.focus_area,
                    pod.lead,
                    pod.hosting_mode,
                    pod.status,
                    pod.member_count,
                    members_json,
                    stored_zk
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_CREATED', ?1, ?2)",
                params![format!("pod_id={}", pod.id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(pod)
        })
    }

    pub fn add_pod_member(&self, pod_id: &str, member: &str) -> Result<Option<OrgPod>, String> {
        self.add_pod_member_with_zk(pod_id, member, None)
    }

    pub fn add_pod_member_with_zk(
        &self,
        pod_id: &str,
        member: &str,
        zk_envelope: Option<&str>,
    ) -> Result<Option<OrgPod>, String> {
        let has_org_pk = self.zk_org_pk()?.is_some();
        if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
        } else if self.zk_mode && has_org_pk {
            return Err(
                "Zero-Knowledge mode requires client-encrypted zk_envelope for pod roster updates"
                    .to_string(),
            );
        }
        let m_trim = member.trim();
        self.with_tx(|tx| {
            let row: Option<(String, String, String, String, String, String, u32)> = tx
                .query_row(
                    "SELECT name, focus_area, lead, hosting_mode, status, members_json, member_count FROM org_pods WHERE id = ?1",
                    params![pod_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((name, focus_area, lead, hosting_mode, status, mj, old_count)) = row else {
                return Ok(None);
            };
            let (members, next_mj, count) = if zk_envelope.is_some() {
                (vec![], "[]".to_string(), old_count.saturating_add(1))
            } else {
                let mut members: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
                if !m_trim.is_empty() && !members.iter().any(|x| x == m_trim) {
                    members.push(m_trim.to_string());
                }
                let next_mj = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
                let count = members.len() as u32;
                (members, next_mj, count)
            };
            tx.execute(
                "UPDATE org_pods SET members_json = ?1, member_count = ?2, zk_envelope = COALESCE(?3, zk_envelope) WHERE id = ?4",
                params![next_mj, count, zk_envelope, pod_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_MEMBER_UPDATED', ?1, ?2)",
                params![format!("pod_id={} action=add", pod_id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(Some(OrgPod {
                id: pod_id.to_string(),
                name,
                focus_area,
                lead,
                hosting_mode,
                status,
                member_count: count,
                members,
            }))
        })
    }

    pub fn remove_pod_member(&self, pod_id: &str, member: &str) -> Result<Option<OrgPod>, String> {
        self.remove_pod_member_with_zk(pod_id, member, None)
    }

    pub fn remove_pod_member_with_zk(
        &self,
        pod_id: &str,
        member: &str,
        zk_envelope: Option<&str>,
    ) -> Result<Option<OrgPod>, String> {
        let has_org_pk = self.zk_org_pk()?.is_some();
        if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
        } else if self.zk_mode && has_org_pk {
            return Err(
                "Zero-Knowledge mode requires client-encrypted zk_envelope for pod roster updates"
                    .to_string(),
            );
        }
        let m_trim = member.trim();
        self.with_tx(|tx| {
            let row: Option<(String, String, String, String, String, String, u32)> = tx
                .query_row(
                    "SELECT name, focus_area, lead, hosting_mode, status, members_json, member_count FROM org_pods WHERE id = ?1",
                    params![pod_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((name, focus_area, lead, hosting_mode, status, mj, old_count)) = row else {
                return Ok(None);
            };
            let (members, next_mj, count) = if zk_envelope.is_some() {
                (vec![], "[]".to_string(), old_count.saturating_sub(1))
            } else {
                let mut members: Vec<String> = serde_json::from_str(&mj).unwrap_or_default();
                members.retain(|x| x != m_trim);
                let next_mj = serde_json::to_string(&members).unwrap_or_else(|_| "[]".into());
                let count = members.len() as u32;
                (members, next_mj, count)
            };
            tx.execute(
                "UPDATE org_pods SET members_json = ?1, member_count = ?2, zk_envelope = COALESCE(?3, zk_envelope) WHERE id = ?4",
                params![next_mj, count, zk_envelope, pod_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('POD_MEMBER_UPDATED', ?1, ?2)",
                params![format!("pod_id={} action=remove", pod_id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(Some(OrgPod {
                id: pod_id.to_string(),
                name,
                focus_area,
                lead,
                hosting_mode,
                status,
                member_count: count,
                members,
            }))
        })
    }

    // ---------- Leaders-Only Huddle ----------

    pub fn list_leader_messages(&self) -> Result<Vec<LeaderMessage>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, sender, sender_role, pod_name, body_enc, created_at, zk_envelope FROM leader_huddle ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let (id, sender, sender_role, pod_name, enc, created_at, zk_envelope) =
                row.map_err(|e| e.to_string())?;
            let body = if zk_envelope.is_some() {
                "[ZK-ENCRYPTED]".to_string()
            } else {
                let aad = format!("leader_huddle.body_enc|{id}");
                match decrypt_field_aad(&self.master_key, &aad, &enc) {
                    Ok(b) => b,
                    Err(_) => {
                        eprintln!("[pod-server] warning: failed to decrypt leader_huddle row id={id}");
                        "[Undecryptable row — check master.key]".to_string()
                    }
                }
            };
            out.push(LeaderMessage {
                id,
                sender,
                sender_role,
                pod_name,
                body,
                created_at,
                zk_envelope,
            });
        }
        Ok(out)
    }

    pub fn add_leader_message(
        &self,
        sender: &str,
        sender_role: &str,
        pod_name: &str,
        body: &str,
        actor_id: &str,
    ) -> Result<LeaderMessage, String> {
        self.add_leader_message_with_zk(None, sender, sender_role, pod_name, body, None, actor_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_leader_message_with_zk(
        &self,
        explicit_id: Option<&str>,
        sender: &str,
        sender_role: &str,
        pod_name: &str,
        body: &str,
        zk_envelope: Option<&str>,
        actor_id: &str,
    ) -> Result<LeaderMessage, String> {
        let id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (enc, clean_body, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid ZK envelope format".to_string());
            }
            (
                "[ZK-ENCRYPTED]".to_string(),
                "[ZK-ENCRYPTED]".to_string(),
                Some(env.to_string()),
            )
        } else {
            if self.zk_mode && self.zk_org_pk().ok().flatten().is_some() {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for leader huddle"
                        .to_string(),
                );
            }
            let aad = format!("leader_huddle.body_enc|{id}");
            let enc = encrypt_field_aad(&self.master_key, &aad, body.trim())
                .map_err(|e| e.to_string())?;
            (enc, body.trim().to_string(), None)
        };
        let msg = LeaderMessage {
            id: id.clone(),
            sender: if stored_zk.is_some() {
                sender_role.trim().to_string()
            } else {
                sender.trim().to_string()
            },
            sender_role: sender_role.trim().to_string(),
            pod_name: pod_name.trim().to_string(),
            body: clean_body,
            created_at: Utc::now().to_rfc3339(),
            zk_envelope: stored_zk.clone(),
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO leader_huddle (id, sender, sender_role, pod_name, body_enc, created_at, zk_envelope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    msg.id,
                    msg.sender,
                    msg.sender_role,
                    msg.pod_name,
                    enc,
                    msg.created_at,
                    stored_zk
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('LEADER_HUDDLE_MSG', ?1, ?2)",
                params![format!("actor={} msg_id={}", actor_id, msg.id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(msg)
        })
    }

    // ---------- Campaigns & Marketing ----------

    pub fn list_campaigns(&self) -> rusqlite::Result<Vec<CampaignSeed>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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
                active_loop_date: Utc::now().format("%Y-%m-%d").to_string(),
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
    ) -> Result<CampaignSeed, String> {
        let id = uuid::Uuid::new_v4().to_string();
        let tk_s =
            serde_json::to_string(&target_kind).unwrap_or_else(|_| "\"public_board\"".into());
        let shared = if anonymous_locked {
            Some("anon_locked".to_string())
        } else {
            None
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO campaigns (id, title, place, target_name, target_kind, goal_sentence, shared_coalition_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    title.trim(),
                    place.trim(),
                    target_name.trim(),
                    tk_s.trim_matches('"'),
                    goal_sentence.trim(),
                    shared
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('CAMPAIGN_CREATED', ?1, ?2)",
                params![format!("campaign_id={} anon_locked={}", id, anonymous_locked), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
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
                active_loop_date: Utc::now().format("%Y-%m-%d").to_string(),
                active_ask: goal_sentence.trim().to_string(),
                owner: "Org Steward".into(),
                backup: "Backup Mentor".into(),
                evidence_stage: EvidenceStage::Rehearsal,
            })
        })
    }

    pub fn list_marketing_channels(&self) -> rusqlite::Result<Vec<MarketingChannel>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        if is_referral {
            c.execute(
                "UPDATE marketing_channels SET referrals = referrals + 1 WHERE id = ?1",
                params![id],
            )?;
        } else {
            c.execute(
                "UPDATE marketing_channels SET scans = scans + 1 WHERE id = ?1",
                params![id],
            )?;
        }
        Ok(())
    }

    pub fn list_ab_pitches(&self) -> rusqlite::Result<Vec<AbPitch>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        if converted {
            c.execute(
                "UPDATE ab_pitches SET tries = tries + 1, converted = converted + 1 WHERE id = ?1",
                params![id],
            )?;
        } else {
            c.execute(
                "UPDATE ab_pitches SET tries = tries + 1 WHERE id = ?1",
                params![id],
            )?;
        }
        Ok(())
    }

    // ---------- Loops ----------

    pub fn list_loops(&self) -> rusqlite::Result<Vec<MobiusLoop>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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
                evidence_stage: EvidenceStage::try_from(stage_u)
                    .unwrap_or(EvidenceStage::Rehearsal),
                status: r.get(10)?,
                twist_asked: r.get(11)?,
                twist_response: r.get(12)?,
                twist_learned: r.get(13)?,
                next_check_date: r.get(14)?,
            })
        })?;
        rows.collect()
    }

    // ---------- People & Check-In ----------

    pub fn list_people_steward(&self) -> Result<Vec<PersonStewardView>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode FROM people ORDER BY trust_ring DESC, handle_or_name ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u8>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, f32>(7)?,
                    r.get::<_, i32>(8)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let (id, handle_or_name, enc, ring_u, vouched_by, stance_s, district, hours_logged, rest_i) =
                row.map_err(|e| e.to_string())?;
            let contact_info = if enc.is_empty() {
                None
            } else {
                let aad = format!("people.contact_enc|{id}");
                match decrypt_field_aad(&self.master_key, &aad, &enc) {
                    Ok(dec) if !dec.is_empty() => Some(dec),
                    Ok(_) => None,
                    Err(_) => {
                        eprintln!("[pod-server] warning: failed to decrypt contact for person id={id}");
                        None
                    }
                }
            };
            let stance = match stance_s.as_str() {
                "with_us" => Stance::WithUs,
                "hard_no" => Stance::HardNo,
                _ => Stance::OnTheFence,
            };
            out.push(PersonStewardView {
                id,
                handle_or_name,
                contact_info,
                trust_ring: TrustRing::try_from(ring_u).unwrap_or(TrustRing::Ring1Public),
                vouched_by,
                stance,
                district,
                hours_logged,
                rest_mode: rest_i != 0,
            });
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
    ) -> Result<(String, String), String> {
        // Fail closed if active_pack cannot be read
        let pack = self.active_pack()?;
        let contact_trim = contact.trim();

        if pack.anonymous_mode && !contact_trim.is_empty() {
            return Err(
                "Anonymous Mode does not accept phone numbers or email addresses".to_string(),
            );
        }
        if pack.youth_mode && !contact_trim.is_empty() {
            return Err(
                "Youth Mode prohibits collecting any contact info at check-in".to_string(),
            );
        }

        let safe_contact = if pack.anonymous_mode || pack.youth_mode {
            ""
        } else {
            contact_trim
        };

        let pid = uuid::Uuid::new_v4().to_string();
        let aad = format!("people.contact_enc|{pid}");
        let enc = encrypt_field_aad(&self.master_key, &aad, safe_contact)
            .map_err(|e| e.to_string())?;
        let stance_s =
            serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());

        self.with_tx(|tx| {
            let safe_handle = if pack.anonymous_mode || pack.youth_mode {
                // Always assign a unique server-generated codename in Anonymous or Youth Mode
                unique_codename(tx)?
            } else {
                let h = handle.trim();
                if h.is_empty() {
                    unique_codename(tx)?
                } else {
                    h.to_string()
                }
            };
            tx.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, ?2, ?3, 1, 'Self-QR', ?4, ?5, 0.0, 0)",
                params![
                    pid,
                    safe_handle,
                    enc,
                    stance_s.trim_matches('"'),
                    district.trim()
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO rsvps (id, person_handle, role_tag, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    uuid::Uuid::new_v4().to_string(),
                    if pack.anonymous_mode { "Anonymous" } else { &safe_handle },
                    role_tag.trim(),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            let audit_detail = if pack.anonymous_mode {
                "Ring 1 check-in".to_string()
            } else {
                format!("Ring 1 check-in person_id={pid}")
            };
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('qr_checkin', ?1, ?2)",
                params![audit_detail, Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok((pid, safe_handle))
        })
    }

    pub fn update_person_stance(&self, person_id: &str, stance: Stance) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let stance_s =
            serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
        c.execute(
            "UPDATE people SET stance = ?1 WHERE id = ?2",
            params![stance_s.trim_matches('"'), person_id],
        )?;
        Ok(())
    }

    pub fn update_person_ring(
        &self,
        person_id: &str,
        new_ring: TrustRing,
        actor_person_id: &str,
    ) -> Result<(), String> {
        if person_id == actor_person_id {
            return Err("Cannot change your own trust ring".to_string());
        }
        let ring_u = new_ring as u8;
        self.with_tx(|tx| {
            let updated = tx
                .execute(
                    "UPDATE people SET trust_ring = ?1 WHERE id = ?2",
                    params![ring_u, person_id],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                return Err("Person not found".to_string());
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ring_change', ?1, ?2)",
                params![
                    format!("actor={} target={} ring={}", actor_person_id, person_id, ring_u),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    // ---------- Walk Routes & Stops ----------

    pub fn list_walk_routes(&self) -> rusqlite::Result<Vec<WalkRoute>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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
            out.push(WalkRoute {
                id,
                title,
                description,
                stops,
            });
        }
        Ok(out)
    }

    pub fn list_walk_stop_zk_envelopes(&self) -> Result<HashMap<String, String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, zk_envelope FROM walk_stops WHERE zk_envelope IS NOT NULL AND zk_envelope <> ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, env) = row.map_err(|e| e.to_string())?;
            map.insert(id, env);
        }
        Ok(map)
    }

    pub fn add_walk_stop(
        &self,
        route_id: &str,
        label: &str,
        address: &str,
        lat: f64,
        lng: f64,
        notes: &str,
    ) -> Result<WalkStop, String> {
        self.add_walk_stop_with_zk(route_id, None, label, address, lat, lng, notes, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_walk_stop_with_zk(
        &self,
        route_id: &str,
        explicit_id: Option<&str>,
        label: &str,
        address: &str,
        lat: f64,
        lng: f64,
        notes: &str,
        zk_envelope: Option<&str>,
    ) -> Result<WalkStop, String> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
            return Err("Invalid latitude/longitude".to_string());
        }
        let has_org_pk = self.zk_org_pk()?.is_some();
        let stop_id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (stored_label, stored_addr, stored_notes, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            (
                "[ZK-ENCRYPTED]".to_string(),
                String::new(),
                String::new(),
                Some(env.to_string()),
            )
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for walk stops"
                        .to_string(),
                );
            }
            (
                label.trim().to_string(),
                address.trim().to_string(),
                notes.trim().to_string(),
                None,
            )
        };
        self.with_tx(|tx| {
            let count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM walk_stops WHERE route_id = ?1",
                    params![route_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if count >= 200 {
                return Err("Walk route stop limit (200) reached".to_string());
            }
            let max_order: u32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(stop_order), 0) FROM walk_stops WHERE route_id = ?1",
                    params![route_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let order = max_order + 1;
            tx.execute(
                "INSERT INTO walk_stops (id, route_id, stop_order, label, address, lat, lng, stance, notes, zk_envelope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'on_the_fence', ?8, ?9)",
                params![stop_id, route_id, order, stored_label, stored_addr, lat, lng, stored_notes, stored_zk],
            )
            .map_err(|e| e.to_string())?;
            Ok(WalkStop {
                id: stop_id,
                order,
                label: stored_label,
                address: stored_addr,
                lat,
                lng,
                stance: Stance::OnTheFence,
                notes: stored_notes,
            })
        })
    }

    pub fn update_walk_stop_stance(&self, stop_id: &str, stance: Stance) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let stance_s =
            serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
        c.execute(
            "UPDATE walk_stops SET stance = ?1 WHERE id = ?2",
            params![stance_s.trim_matches('"'), stop_id],
        )?;
        Ok(())
    }

    pub fn launch_railroad_loop(
        &self,
        title: &str,
        ask: &str,
        owner: &str,
    ) -> Result<MobiusLoop, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        validate_c3_text_nonpartisan(pack.org_mode, ask).map_err(|e| e.to_string())?;

        let camps = self.list_campaigns().map_err(|e| e.to_string())?;
        let camp_id = camps
            .first()
            .map(|c| c.id.clone())
            .unwrap_or_else(|| "default".into());

        self.with_tx(|tx| {
            let max_num: u32 = tx
                .query_row(
                    "SELECT COALESCE(MAX(loop_number), 0) FROM mobius_loops",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let next = MobiusLoop {
                id: uuid::Uuid::new_v4().to_string(),
                campaign_id: camp_id,
                loop_number: max_num + 1,
                title: title.trim().to_string(),
                rhythm: LoopRhythm::RailroadUrgent,
                action_date: (Utc::now() + Duration::hours(24))
                    .format("%Y-%m-%d")
                    .to_string(),
                ask: ask.trim().to_string(),
                owner: owner.trim().to_string(),
                backup: "Steward On-Call".to_string(),
                evidence_stage: EvidenceStage::Submitted,
                status: "active".to_string(),
                twist_asked: None,
                twist_response: None,
                twist_learned: None,
                next_check_date: None,
            };
            tx.execute(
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
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('railroad_alert', ?1, ?2)",
                params![format!("loop_id={}", next.id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(next)
        })
    }

    pub fn twist_close_loop(
        &self,
        loop_id: &str,
        input: &MobiusTwistInput,
    ) -> Result<MobiusLoop, String> {
        let mut loops = self.list_loops().map_err(|e| e.to_string())?;
        let current = loops
            .iter_mut()
            .find(|l| l.id == loop_id)
            .ok_or_else(|| "Loop not found".to_string())?;
        let next = close_loop_and_spawn_next(current, input, Utc::now())
            .map_err(|e| e.to_string())?;

        self.with_tx(|tx| {
            let changed = tx
                .execute(
                    "UPDATE mobius_loops SET status = 'closed', evidence_stage = ?1, twist_asked = ?2, twist_response = ?3, twist_learned = ?4, next_check_date = ?5 WHERE id = ?6 AND status = 'active'",
                    params![
                        current.evidence_stage as u8,
                        current.twist_asked,
                        current.twist_response,
                        current.twist_learned,
                        current.next_check_date,
                        current.id
                    ],
                )
                .map_err(|e| e.to_string())?;
            if changed == 0 {
                return Err("Loop is already closed".to_string());
            }

            let rhythm_s = serde_json::to_string(&next.rhythm)
                .unwrap_or_else(|_| "\"steady\"".into());
            tx.execute(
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
            )
            .map_err(|e| e.to_string())?;
            Ok(next)
        })
    }

    // ---------- Signed Single-Use Invites ----------

    pub fn create_single_use_invite(
        &self,
        target_ring: TrustRing,
        creator_person_id: &str,
        creator_ring: TrustRing,
    ) -> Result<(String, String), String> {
        if target_ring > creator_ring {
            return Err("Cannot mint an invite higher than your own trust ring".to_string());
        }
        let jti = uuid::Uuid::new_v4().to_string();
        let exp_dt = Utc::now() + Duration::minutes(10);
        let exp_unix = exp_dt.timestamp();
        let payload = format!("v1|{}|{}|exp={}", jti, target_ring as u8, exp_unix);
        let token = sign_token(&self.master_key, &payload).map_err(|e| e.to_string())?;
        let token_hash = sha256_bytes(&token);
        let exp_iso = exp_dt.to_rfc3339();

        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO invites (code, code_hash, target_ring, created_by, expires_at, used)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![jti, token_hash, target_ring as u8, creator_person_id, exp_iso],
            )
            .map_err(|e| e.to_string())?;
            // Log only the invite jti and creator_person_id — never the plaintext invite token
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('invite_created', ?1, ?2)",
                params![
                    format!("jti={} ring={} by={}", jti, target_ring as u8, creator_person_id),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok((token, exp_iso))
        })
    }

    pub fn redeem_invite(
        &self,
        token: &str,
        handle: &str,
        district: &str,
    ) -> Result<(String, TrustRing), String> {
        let payload = verify_token(&self.master_key, token)
            .map_err(|_| "Invalid or expired invite token".to_string())?;
        let parts: Vec<&str> = payload.split('|').collect();
        if parts.len() != 4 || parts[0] != "v1" {
            return Err("Malformed invite payload".to_string());
        }
        let jti = parts[1];
        let ring_u: u8 = parts[2]
            .parse()
            .map_err(|_| "Invalid invite ring".to_string())?;
        let ring = TrustRing::try_from(ring_u).map_err(|e| e.to_string())?;
        let token_hash = sha256_bytes(token);
        let now_iso = Utc::now().to_rfc3339();

        let pack = self.active_pack()?;
        let person_id = self.with_tx(|tx| {
            let updated = tx
                .execute(
                    "UPDATE invites SET used = 1 WHERE code = ?1 AND code_hash = ?2 AND used = 0 AND expires_at > ?3",
                    params![jti, token_hash, now_iso],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err("Invite already used or expired".to_string());
            }

            let pid = uuid::Uuid::new_v4().to_string();
            let safe_handle = if pack.anonymous_mode || pack.youth_mode || handle.trim().is_empty()
            {
                unique_codename(tx)?
            } else {
                handle.trim().to_string()
            };
            let safe_district = if pack.youth_mode {
                "Youth Pod".to_string()
            } else {
                district.trim().to_string()
            };
            let enc = encrypt_field_aad(
                &self.master_key,
                &format!("people.contact_enc|{pid}"),
                "",
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                 VALUES (?1, ?2, ?3, ?4, 'Signed-Invite', 'with_us', ?5, 0.0, 0)",
                params![pid, safe_handle, enc, ring_u, safe_district],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('invite_redeemed', ?1, ?2)",
                params![format!("jti={} person_id={} ring={}", jti, pid, ring_u), now_iso],
            )
            .map_err(|e| e.to_string())?;
            Ok(pid)
        })?;

        let session_token = self.create_session_for_person(&person_id)?;
        Ok((session_token, ring))
    }

    // ---------- Pulses & Testimony ----------

    pub fn add_pulse(&self, pulse: &PulseCheckin, person_id: &str) -> Result<(), String> {
        pulse.validate().map_err(|e| e.to_string())?;
        let stored_handle = if self.zk_mode {
            person_id
        } else {
            pulse.person_handle.as_str()
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO pulse_checkins (id, person_handle, workload, readiness, rest_switch, need_backup, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    pulse.id,
                    stored_handle,
                    pulse.workload,
                    pulse.readiness,
                    pulse.rest_switch as i32,
                    pulse.need_backup as i32,
                    pulse.created_at
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE people SET rest_mode = ?1 WHERE id = ?2",
                params![pulse.rest_switch as i32, person_id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_pulses(&self) -> rusqlite::Result<Vec<PulseCheckin>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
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

    pub fn log_testimony(&self, actor_person_id: &str) -> Result<usize, String> {
        self.with_tx(|tx| {
            tx.execute(
                "UPDATE org_state SET testimonies_logged = testimonies_logged + 1 WHERE id = 1",
                [],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('testimony_logged', ?1, ?2)",
                params![format!("actor={}", actor_person_id), Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            let count: usize = tx
                .query_row(
                    "SELECT testimonies_logged FROM org_state WHERE id = 1",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            Ok(count)
        })
    }

    pub fn testimonies_count(&self) -> rusqlite::Result<usize> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.query_row(
            "SELECT testimonies_logged FROM org_state WHERE id = 1",
            [],
            |r| r.get(0),
        )
    }

    // ---------- 2-Steward Distinct-Actor Export Approval ----------

    pub fn request_export_approval(
        &self,
        steward_person_id: &str,
    ) -> Result<(usize, bool, Option<String>), String> {
        let cutoff = (Utc::now() - Duration::minutes(15)).to_rfc3339();
        let now_dt = Utc::now();
        let now = now_dt.to_rfc3339();
        self.with_tx(|tx| {
            // Expire stale approvals older than 15 minutes
            tx.execute(
                "DELETE FROM export_approvals WHERE created_at < ?1",
                params![cutoff],
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT OR IGNORE INTO export_approvals (request_id, steward_person_id, created_at)
                 VALUES ('active', ?1, ?2)",
                params![steward_person_id, now],
            )
            .map_err(|e| e.to_string())?;

            let count: usize = tx
                .query_row(
                    "SELECT COUNT(DISTINCT steward_person_id) FROM export_approvals WHERE request_id = 'active'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('export_approval', ?1, ?2)",
                params![
                    format!("steward={} approvals={}/2", steward_person_id, count.min(2)),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            let unlocked = count >= 2;
            let download_token = if unlocked {
                tx.execute(
                    "DELETE FROM export_approvals WHERE request_id = 'active'",
                    [],
                )
                .map_err(|e| e.to_string())?;
                let raw_tok = random_token_b64();
                let tok_hash = sha256_bytes(&raw_tok);
                let exp = (now_dt + Duration::minutes(5)).to_rfc3339();
                tx.execute(
                    "INSERT INTO export_grants (token_hash, steward_person_id, created_at, expires_at, used)
                     VALUES (?1, ?2, ?3, ?4, 0)",
                    params![tok_hash, steward_person_id, now, exp],
                )
                .map_err(|e| e.to_string())?;
                Some(raw_tok)
            } else {
                None
            };
            Ok((count.min(2), unlocked, download_token))
        })
    }

    // ---------- Ring 3 Briefs (Expiry Enforced + Keyed Canary Hidden from Viewer) ----------

    #[allow(clippy::too_many_arguments)]
    pub fn create_ring3_brief(
        &self,
        explicit_id: Option<&str>,
        title: &str,
        body_template: &str,
        canary_slot: &str,
        canary_variants: &[String],
        hold_to_view: bool,
        expires_hours: i64,
        zk_envelope: Option<&str>,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let has_org_pk = self.zk_org_pk()?.is_some();
        let brief_id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let exp = (Utc::now() + Duration::hours(expires_hours.clamp(1, 720))).to_rfc3339();
        let vars_json = serde_json::to_string(canary_variants).unwrap_or_else(|_| "[]".into());
        let (stored_title, body_enc, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            ("[ZK-ENCRYPTED]".to_string(), String::new(), Some(env.to_string()))
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for Ring 3 briefs"
                        .to_string(),
                );
            }
            let aad = format!("ring3_briefs.body_enc|{brief_id}");
            let enc = encrypt_field_aad(&self.master_key, &aad, body_template)
                .map_err(|e| e.to_string())?;
            (title.trim().to_string(), enc, None)
        };
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO ring3_briefs (id, title, body_enc, canary_slot, canary_variants_json, hold_to_view, expires_at, zk_envelope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    brief_id,
                    stored_title,
                    body_enc,
                    canary_slot,
                    vars_json,
                    hold_to_view as i32,
                    exp,
                    stored_zk
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('RING3_BRIEF_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} brief_id={brief_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": brief_id,
                "title": stored_title,
                "hold_to_view": hold_to_view,
                "expires_at": exp,
                "zk_envelope": stored_zk
            }))
        })
    }

    pub fn list_ring3_briefs_for_viewer(
        &self,
        viewer_person_id: &str,
    ) -> Result<Vec<serde_json::Value>, String> {
        let now = Utc::now().to_rfc3339();
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, title, body_enc, canary_slot, canary_variants_json, hold_to_view, expires_at, zk_envelope
                 FROM ring3_briefs WHERE expires_at > ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![now], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i32>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let (id, title, enc, canary_slot, vars_json, hold, expires_at, zk_envelope) =
                row.map_err(|e| e.to_string())?;
            let watermark = format!(
                "CONFIDENTIAL • {} • {}",
                viewer_person_id,
                Utc::now().format("%Y-%m-%d %H:%M UTC")
            );
            if let Some(env) = zk_envelope.filter(|s| !s.is_empty()) {
                out.push(serde_json::json!({
                    "id": id,
                    "title": title,
                    "rendered_body": "",
                    "zk_envelope": env,
                    "watermark": watermark,
                    "hold_to_view": hold != 0,
                    "expires_at": expires_at
                }));
                continue;
            }
            let aad = format!("ring3_briefs.body_enc|{id}");
            let body_template = match decrypt_field_aad(&self.master_key, &aad, &enc) {
                Ok(b) => b,
                Err(_) => {
                    eprintln!("[pod-server] warning: failed to decrypt ring3_brief id={id}");
                    continue;
                }
            };
            let variants: Vec<String> = serde_json::from_str(&vars_json).unwrap_or_default();
            let brief = Ring3Brief {
                id: id.clone(),
                title,
                body_template,
                canary_slot,
                canary_variants: variants,
                hold_to_view: hold != 0,
                expires_at,
            };
            let rendered = if brief.canary_variants.is_empty() {
                brief.body_template.clone()
            } else {
                let idx = canary_variant_index(
                    &self.master_key,
                    &brief.id,
                    viewer_person_id,
                    brief.canary_variants.len(),
                );
                brief
                    .body_template
                    .replace(&brief.canary_slot, &brief.canary_variants[idx])
            };
            // Never return canary_variant or false native_enforcement claims in the viewer response
            out.push(serde_json::json!({
                "id": brief.id,
                "title": brief.title,
                "rendered_body": rendered,
                "watermark": watermark,
                "hold_to_view": brief.hold_to_view,
                "expires_at": brief.expires_at
            }));
        }
        Ok(out)
    }

    /// Security-focused audit feed (excludes noisy public `qr_checkin` rows so strangers cannot bury steward events).
    pub fn list_audit_log(&self) -> rusqlite::Result<Vec<serde_json::Value>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c.prepare(
            "SELECT id, event_type, detail, created_at FROM audit_log
             WHERE event_type <> 'qr_checkin'
             ORDER BY id DESC LIMIT 50",
        )?;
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

    /// Issue exactly ONE recovery share (index 1, 2, or 3) ONCE to the authenticated Ring 4 steward.
    pub fn issue_my_share(&self, steward_person_id: &str) -> Result<(u8, String), String> {
        self.with_tx(|tx| {
            let already: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM key_share_grants WHERE steward_person_id = ?1",
                    params![steward_person_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if already > 0 {
                return Err(
                    "Your recovery share was already issued once; each steward receives only one share"
                        .to_string(),
                );
            }

            let next_x: u8 = tx
                .query_row(
                    "SELECT COALESCE(MAX(share_index), 0) + 1 FROM key_share_grants",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if next_x > 3 {
                return Err("All 3 recovery shares have already been issued to stewards".to_string());
            }

            let existing_slopes: Option<String> = tx
                .query_row(
                    "SELECT slopes_enc FROM key_ceremony WHERE id = 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;

            let slopes: Zeroizing<[u8; 32]> = if let Some(enc) = existing_slopes {
                let b64 = decrypt_field_aad(&self.master_key, "key_ceremony.slopes_enc|1", &enc)
                    .map_err(|_| "Failed to decrypt key ceremony polynomial".to_string())?;
                let raw = B64URL
                    .decode(b64)
                    .map_err(|_| "Corrupt key ceremony data".to_string())?;
                let arr: [u8; 32] = raw
                    .try_into()
                    .map_err(|_| "Corrupt key ceremony length".to_string())?;
                Zeroizing::new(arr)
            } else {
                let s = new_share_slopes();
                let b64 = Zeroizing::new(B64URL.encode(*s));
                let enc = encrypt_field_aad(&self.master_key, "key_ceremony.slopes_enc|1", &b64)
                    .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO key_ceremony (id, slopes_enc, created_at) VALUES (1, ?1, ?2)",
                    params![enc, Utc::now().to_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
                s
            };

            let share = share_for_index(&self.master_key, &slopes, next_x)
                .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO key_share_grants (steward_person_id, share_index, issued_at) VALUES (?1, ?2, ?3)",
                params![steward_person_id, next_x, Utc::now().to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('KEY_SHARE_ISSUED', ?1, ?2)",
                params![
                    format!("steward={} share_index={}/3", steward_person_id, next_x),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok((next_x, share))
        })
    }

    /// Verify 2+ Shamir shares against this DB's stored `org_state.key_check` (key zeroized on drop).
    pub fn verify_recovery_shares(&self, shares: &[String]) -> Result<bool, String> {
        let recovered = Zeroizing::new(recover_master_key(shares).map_err(|e| e.to_string())?);
        let kcv: Option<String> = {
            let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
            c.query_row(
                "SELECT key_check FROM org_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .flatten()
        };
        let Some(kcv) = kcv else {
            return Err("No key_check value present in database".to_string());
        };
        let ok = decrypt_field_aad(&recovered, "org_state.key_check|1", &kcv)
            .map(|pt| pt == "kcv-v1")
            .unwrap_or(false);
        Ok(ok)
    }

    /// Offline recovery CLI helper: rebuild `master.key` (mode 0600) from 2+ shares after verifying `key_check`.
    pub fn recover_key_file(
        db_path: &Path,
        key_path: &Path,
        shares: &[String],
    ) -> Result<(), String> {
        if key_path.exists() {
            return Err("master.key already exists; move it aside before recovering".to_string());
        }
        let recovered = Zeroizing::new(recover_master_key(shares).map_err(|e| e.to_string())?);
        let conn = Connection::open_with_flags(
            db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| e.to_string())?;
        let kcv: Option<String> = conn
            .query_row("SELECT key_check FROM org_state WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?
            .flatten();
        let kcv = kcv
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Database has no key_check; cannot verify recovered key".to_string())?;
        let ok = decrypt_field_aad(&recovered, "org_state.key_check|1", &kcv)
            .map(|pt| pt == "kcv-v1")
            .unwrap_or(false);
        if !ok {
            return Err("These shares do not match this database's key_check".to_string());
        }
        #[cfg(unix)]
        let mut f = {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(key_path)
                .map_err(|e| e.to_string())?
        };
        #[cfg(not(unix))]
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(key_path)
            .map_err(|e| e.to_string())?;
        f.write_all(&*recovered).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    }

    // ---------- Staging Areas & Walk Optimization ----------

    pub fn list_staging_areas(&self) -> rusqlite::Result<Vec<StagingArea>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c.prepare(
            "SELECT id, name, address, lat, lng, hours, supplies, captain FROM staging_areas",
        )?;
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

    pub fn list_staging_area_zk_envelopes(&self) -> Result<HashMap<String, String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, zk_envelope FROM staging_areas WHERE zk_envelope IS NOT NULL AND zk_envelope <> ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, env) = row.map_err(|e| e.to_string())?;
            map.insert(id, env);
        }
        Ok(map)
    }

    pub fn add_staging_area(&self, sa: StagingArea) -> Result<StagingArea, String> {
        self.add_staging_area_with_zk(sa, None)
    }

    pub fn add_staging_area_with_zk(
        &self,
        sa: StagingArea,
        zk_envelope: Option<&str>,
    ) -> Result<StagingArea, String> {
        if !(-90.0..=90.0).contains(&sa.lat) || !(-180.0..=180.0).contains(&sa.lng) {
            return Err("Invalid latitude/longitude".to_string());
        }
        let has_org_pk = self.zk_org_pk()?.is_some();
        let (stored_sa, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            (
                StagingArea {
                    id: sa.id,
                    name: "[ZK-ENCRYPTED]".to_string(),
                    address: String::new(),
                    lat: sa.lat,
                    lng: sa.lng,
                    hours: sa.hours,
                    supplies: String::new(),
                    captain: String::new(),
                },
                Some(env.to_string()),
            )
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for staging areas"
                        .to_string(),
                );
            }
            (sa, None)
        };
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.execute(
            "INSERT INTO staging_areas (id, name, address, lat, lng, hours, supplies, captain, zk_envelope)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                stored_sa.id,
                stored_sa.name,
                stored_sa.address,
                stored_sa.lat,
                stored_sa.lng,
                stored_sa.hours,
                stored_sa.supplies,
                stored_sa.captain,
                stored_zk
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(stored_sa)
    }

    pub fn optimize_walk_route(&self, route_id: &str) -> Result<Vec<WalkStop>, String> {
        let routes = self.list_walk_routes().map_err(|e| e.to_string())?;
        let target = routes
            .into_iter()
            .find(|r| r.id == route_id)
            .map(|r| optimize_walk_stops(&r.stops))
            .unwrap_or_default();
        self.with_tx(|tx| {
            for s in &target {
                tx.execute(
                    "UPDATE walk_stops SET stop_order = ?1 WHERE id = ?2 AND route_id = ?3",
                    params![s.order, s.id, route_id],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(target)
        })
    }

    pub fn reorder_walk_stop(
        &self,
        route_id: &str,
        stop_id: &str,
        delta: i32,
    ) -> Result<(), String> {
        let clamped_delta = delta.clamp(-1, 1) as isize;
        let routes = self.list_walk_routes().map_err(|e| e.to_string())?;
        let mut stops = routes
            .into_iter()
            .find(|r| r.id == route_id)
            .map(|r| r.stops)
            .unwrap_or_default();
        if stops.is_empty() {
            return Ok(());
        }
        if let Some(pos) = stops.iter().position(|s| s.id == stop_id) {
            let max_idx = stops.len() - 1;
            let new_pos = pos.saturating_add_signed(clamped_delta).min(max_idx);
            if new_pos != pos {
                let item = stops.remove(pos);
                stops.insert(new_pos, item);
                self.with_tx(|tx| {
                    for (i, s) in stops.iter().enumerate() {
                        tx.execute(
                            "UPDATE walk_stops SET stop_order = ?1 WHERE id = ?2",
                            params![(i + 1) as u32, s.id],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                    Ok(())
                })?;
            }
        }
        Ok(())
    }

    // ---------- Activity Notes ----------

    pub fn list_active_notes(&self) -> rusqlite::Result<Vec<serde_json::Value>> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c.prepare(
            "SELECT id, category, message, author, lat, lng, created_at, zk_envelope FROM activity_notes WHERE active = 1 ORDER BY created_at DESC",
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
                "zk_envelope": r.get::<_, Option<String>>(7)?,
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
        actor_person_id: &str,
    ) -> Result<String, String> {
        self.add_activity_note_with_zk(None, category, message, author, lat, lng, actor_person_id, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_activity_note_with_zk(
        &self,
        explicit_id: Option<&str>,
        category: &str,
        message: &str,
        author: &str,
        lat: Option<f64>,
        lng: Option<f64>,
        actor_person_id: &str,
        zk_envelope: Option<&str>,
    ) -> Result<String, String> {
        let has_org_pk = self.zk_org_pk()?.is_some();
        let id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let (stored_msg, stored_author, stored_lat, stored_lng, stored_zk) =
            if let Some(env) = zk_envelope {
                if !is_valid_zk_envelope_format(env) {
                    return Err("Invalid v3 zk_envelope format".to_string());
                }
                (
                    "[ZK-ENCRYPTED]".to_string(),
                    "[ZK-ENCRYPTED]".to_string(),
                    None,
                    None,
                    Some(env.to_string()),
                )
            } else {
                if self.zk_mode && has_org_pk {
                    return Err(
                        "Zero-Knowledge mode requires client-encrypted zk_envelope for activity notes"
                            .to_string(),
                    );
                }
                (
                    message.trim().to_string(),
                    author.trim().to_string(),
                    lat,
                    lng,
                    None,
                )
            };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO activity_notes (id, category, message, author, lat, lng, active, created_at, zk_envelope)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
                params![
                    id,
                    category.trim(),
                    stored_msg,
                    stored_author,
                    stored_lat,
                    stored_lng,
                    Utc::now().to_rfc3339(),
                    stored_zk
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('activity_note', ?1, ?2)",
                params![
                    format!("actor={} note_id={} cat={}", actor_person_id, id, category.trim()),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(id)
        })
    }

    pub fn resolve_activity_note(&self, note_id: &str) -> rusqlite::Result<()> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.execute(
            "UPDATE activity_notes SET active = 0 WHERE id = ?1",
            params![note_id],
        )?;
        Ok(())
    }

    // ---------- Phase 0: Zero-Knowledge Managed Pod, Real Export & Encrypted CSV Import ----------

    /// Record a Steward's approval to rotate the organization's ZK public key (requires 2 distinct Stewards).
    pub fn request_zk_key_rotation(
        &self,
        steward_person_id: &str,
        new_org_pk: &str,
    ) -> Result<serde_json::Value, String> {
        zk_validate_public_key(new_org_pk)
            .map_err(|_| "Invalid P-256 uncompressed new_org_pk".to_string())?;
        let pk_trim = new_org_pk.trim();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT OR IGNORE INTO zk_rotation_approvals (new_org_pk, steward_person_id, created_at)
                 VALUES (?1, ?2, ?3)",
                params![pk_trim, steward_person_id, now],
            )
            .map_err(|e| e.to_string())?;
            let count: u32 = tx
                .query_row(
                    "SELECT COUNT(*) FROM zk_rotation_approvals WHERE new_org_pk = ?1",
                    params![pk_trim],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ZK_ROTATION_APPROVED', ?1, ?2)",
                params![format!("steward={steward_person_id} approvals={count}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "new_org_pk": pk_trim,
                "approvals": count,
                "ready": count >= 2
            }))
        })
    }

    /// Commit a 2-Steward approved org key rotation, replacing `org_pk` and all Steward/Core device wraps.
    pub fn commit_zk_key_rotation(
        &self,
        steward_person_id: &str,
        new_org_pk: &str,
        wraps: &[(String, String)],
    ) -> Result<ZkStateSummary, String> {
        zk_validate_public_key(new_org_pk)
            .map_err(|_| "Invalid P-256 uncompressed new_org_pk".to_string())?;
        if wraps.is_empty() {
            return Err("Rotation must include at least one wrapped_org_sk for an active Steward".to_string());
        }
        for (pid, env) in wraps {
            if pid.trim().is_empty() || !is_valid_zk_envelope_format(env) {
                return Err("Every rotation wrap must include a valid person_id and v3 envelope".to_string());
            }
        }
        let pk_trim = new_org_pk.trim();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let approvals: u32 = tx
                .query_row(
                    "SELECT COUNT(*) FROM zk_rotation_approvals WHERE new_org_pk = ?1",
                    params![pk_trim],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if approvals < 2 {
                return Err(format!(
                    "Key rotation requires 2 distinct Steward approvals (currently {approvals}/2)"
                ));
            }
            tx.execute(
                "UPDATE org_state SET zk_org_pk = ?1 WHERE id = 1",
                params![pk_trim],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM zk_key_wraps", [])
                .map_err(|e| e.to_string())?;
            for (pid, env) in wraps {
                tx.execute(
                    "INSERT OR REPLACE INTO zk_key_wraps (person_id, wrapped_org_sk, wrapped_by, updated_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![pid.trim(), env.trim(), steward_person_id, now],
                )
                .map_err(|e| e.to_string())?;
            }
            tx.execute(
                "DELETE FROM zk_rotation_approvals WHERE new_org_pk = ?1",
                params![pk_trim],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ZK_ORG_KEY_ROTATED', ?1, ?2)",
                params![format!("steward={steward_person_id} wraps={}", wraps.len()), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(ZkStateSummary {
                zk_mode: self.zk_mode,
                initialized: true,
                org_pk: Some(pk_trim.to_string()),
            })
        })
    }

    pub fn zk_org_pk(&self) -> Result<Option<String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        c.query_row("SELECT zk_org_pk FROM org_state WHERE id = 1", [], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()
        .map_err(|e| e.to_string())
        .map(|o| o.flatten().filter(|s| !s.is_empty()))
    }

    pub fn zk_state_summary(&self) -> Result<ZkStateSummary, String> {
        let org_pk = self.zk_org_pk()?;
        Ok(ZkStateSummary {
            zk_mode: self.zk_mode,
            initialized: org_pk.is_some(),
            org_pk,
        })
    }

    /// One-time client-side Zero-Knowledge Pod setup: registers public `org_pk` and Steward #1's device wrap.
    /// Server NEVER sees `org_sk` or Shamir shares.
    pub fn setup_zk_org(
        &self,
        steward_person_id: &str,
        org_pk: &str,
        steward_device_pk: &str,
        wrapped_org_sk: &str,
    ) -> Result<ZkStateSummary, String> {
        zk_validate_public_key(org_pk)
            .map_err(|_| "Invalid P-256 uncompressed org_pk".to_string())?;
        zk_validate_public_key(steward_device_pk)
            .map_err(|_| "Invalid P-256 uncompressed device_pk".to_string())?;
        if !is_valid_zk_envelope_format(wrapped_org_sk) {
            return Err("Invalid v3 wrapped_org_sk envelope".to_string());
        }
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let existing: Option<String> = tx
                .query_row("SELECT zk_org_pk FROM org_state WHERE id = 1", [], |r| {
                    r.get::<_, Option<String>>(0)
                })
                .optional()
                .map_err(|e| e.to_string())?
                .flatten()
                .filter(|s| !s.is_empty());
            if existing.is_some() {
                return Err(
                    "Zero-Knowledge org public key is already initialized and cannot be overwritten"
                        .to_string(),
                );
            }
            tx.execute(
                "UPDATE org_state SET zk_org_pk = ?1 WHERE id = 1",
                params![org_pk.trim()],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT OR REPLACE INTO zk_device_keys (person_id, device_pk, updated_at) VALUES (?1, ?2, ?3)",
                params![steward_person_id, steward_device_pk.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT OR REPLACE INTO zk_key_wraps (person_id, wrapped_org_sk, wrapped_by, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![steward_person_id, wrapped_org_sk.trim(), steward_person_id, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ZK_ORG_INITIALIZED', ?1, ?2)",
                params![format!("steward={steward_person_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(ZkStateSummary {
                zk_mode: self.zk_mode,
                initialized: true,
                org_pk: Some(org_pk.trim().to_string()),
            })
        })
    }

    /// Ring 3/4 member registers their browser/phone P-256 public key so a Steward can wrap `org_sk` for them.
    pub fn register_zk_device_key(
        &self,
        person_id: &str,
        device_pk: &str,
    ) -> Result<(), String> {
        zk_validate_public_key(device_pk)
            .map_err(|_| "Invalid P-256 uncompressed device_pk".to_string())?;
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT OR REPLACE INTO zk_device_keys (person_id, device_pk, updated_at) VALUES (?1, ?2, ?3)",
                params![person_id, device_pk.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ZK_DEVICE_KEY_REGISTERED', ?1, ?2)",
                params![format!("person={person_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Ring 4 Steward uploads an encrypted wrap of `org_sk` for another Ring 3/4 member's device.
    pub fn wrap_zk_for_member(
        &self,
        steward_person_id: &str,
        target_person_id: &str,
        wrapped_org_sk: &str,
    ) -> Result<(), String> {
        if !is_valid_zk_envelope_format(wrapped_org_sk) {
            return Err("Invalid v3 wrapped_org_sk envelope".to_string());
        }
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let target_ring: Option<u8> = tx
                .query_row(
                    "SELECT trust_ring FROM people WHERE id = ?1",
                    params![target_person_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            match target_ring {
                Some(r) if r >= 3 => {}
                Some(_) => {
                    return Err("Only Ring 3 Core or Ring 4 Stewards can receive an org key wrap".to_string());
                }
                None => return Err("Target member not found".to_string()),
            }
            tx.execute(
                "INSERT OR REPLACE INTO zk_key_wraps (person_id, wrapped_org_sk, wrapped_by, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![target_person_id, wrapped_org_sk.trim(), steward_person_id, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ZK_KEY_WRAPPED', ?1, ?2)",
                params![format!("steward={steward_person_id} target={target_person_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_zk_member_statuses(&self) -> Result<Vec<ZkMemberKeyStatus>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT p.id, p.handle_or_name, p.trust_ring, d.device_pk, w.person_id
                 FROM people p
                 LEFT JOIN zk_device_keys d ON d.person_id = p.id
                 LEFT JOIN zk_key_wraps w ON w.person_id = p.id
                 WHERE p.trust_ring >= 3
                 ORDER BY p.trust_ring DESC, p.handle_or_name ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let wrap_pid: Option<String> = r.get(4)?;
                Ok(ZkMemberKeyStatus {
                    person_id: r.get(0)?,
                    handle_or_name: r.get(1)?,
                    trust_ring: r.get(2)?,
                    device_pk: r.get(3)?,
                    has_wrap: wrap_pid.is_some(),
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn get_my_zk_wrap(&self, person_id: &str) -> Result<serde_json::Value, String> {
        let org_pk = self.zk_org_pk()?;
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let dev_pk: Option<String> = c
            .query_row(
                "SELECT device_pk FROM zk_device_keys WHERE person_id = ?1",
                params![person_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let wrapped: Option<String> = c
            .query_row(
                "SELECT wrapped_org_sk FROM zk_key_wraps WHERE person_id = ?1",
                params![person_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "zk_mode": self.zk_mode,
            "initialized": org_pk.is_some(),
            "org_pk": org_pk,
            "person_id": person_id,
            "has_device_key": dev_pk.is_some(),
            "wrapped_org_sk": wrapped
        }))
    }

    /// Returns a map of `person_id -> zk_envelope` for attaching opaque ZK blobs to Ring 3/4 state.
    pub fn list_people_zk_envelopes(&self) -> Result<HashMap<String, String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, zk_envelope FROM people WHERE zk_envelope IS NOT NULL AND zk_envelope <> ''")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        for row in rows {
            let (id, env) = row.map_err(|e| e.to_string())?;
            map.insert(id, env);
        }
        Ok(map)
    }

    /// Check-in supporting client-side sealed `zk_envelope` (required in `POD_ZK_MODE=1` once `org_pk` is initialized).
    #[allow(clippy::too_many_arguments)]
    pub fn add_checkin_with_zk(
        &self,
        explicit_pid: Option<&str>,
        handle: &str,
        contact: &str,
        district: &str,
        stance: Stance,
        role_tag: &str,
        zk_envelope: Option<&str>,
    ) -> Result<(String, String), String> {
        let pack = self.active_pack()?;
        let has_org_pk = self.zk_org_pk()?.is_some();

        if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            if (pack.anonymous_mode || pack.youth_mode) && !contact.trim().is_empty() {
                return Err(
                    "Anonymous/Youth Mode does not accept phone numbers or email addresses"
                        .to_string(),
                );
            }
            let pid = explicit_pid
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 64)
                .map(String::from)
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let stance_s =
                serde_json::to_string(&stance).unwrap_or_else(|_| "\"on_the_fence\"".into());
            let out = self.with_tx(|tx| {
                let stored_handle = if pack.anonymous_mode || pack.youth_mode {
                    unique_codename(tx)?
                } else {
                    "[ZK-ENCRYPTED]".to_string()
                };
                tx.execute(
                    "INSERT INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode, zk_envelope)
                     VALUES (?1, ?2, '', 1, 'Self-QR', ?3, '', 0.0, 0, ?4)",
                    params![pid, stored_handle, stance_s.trim_matches('"'), env],
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO rsvps (id, person_handle, role_tag, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        if pack.anonymous_mode || pack.youth_mode { &stored_handle } else { "[ZK-ENCRYPTED]" },
                        role_tag.trim(),
                        Utc::now().to_rfc3339()
                    ],
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('qr_checkin', 'Ring 1 ZK check-in', ?1)",
                    params![Utc::now().to_rfc3339()],
                )
                .map_err(|e| e.to_string())?;
                Ok((pid, stored_handle))
            })?;
            self.enroll_trigger_ladders("qr_checkin", &out.0);
            return Ok(out);
        }

        if self.zk_mode && has_org_pk {
            return Err(
                "Zero-Knowledge mode requires client-encrypted zk_envelope for check-in"
                    .to_string(),
            );
        }
        let res = self.add_checkin(handle, contact, district, stance, role_tag)?;
        self.enroll_trigger_ladders("qr_checkin", &res.0);
        Ok(res)
    }

    /// Consume a single-use 2-Steward export grant and build a complete portable JSON bundle.
    /// In `zk_mode`, returns opaque `zk_envelope` rows untouched so only the Steward's device can decrypt.
    pub fn consume_export_grant_and_build_bundle(
        &self,
        steward_person_id: &str,
        raw_token: &str,
    ) -> Result<serde_json::Value, String> {
        let token_hash = sha256_bytes(raw_token.trim());
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let updated = tx
                .execute(
                    "UPDATE export_grants SET used = 1
                     WHERE token_hash = ?1 AND steward_person_id = ?2 AND used = 0 AND expires_at > ?3",
                    params![token_hash, steward_person_id, now],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err(
                    "Invalid, expired, or already-used 2-Steward export token".to_string(),
                );
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('EXPORT_DOWNLOADED', ?1, ?2)",
                params![format!("steward={steward_person_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })?;

        let pack = self.active_pack()?;
        let zk = self.zk_state_summary()?;
        let campaigns = self.list_campaigns().map_err(|e| e.to_string())?;
        let loops = self.list_loops().map_err(|e| e.to_string())?;
        let walk_routes = self.list_walk_routes().map_err(|e| e.to_string())?;
        let staging_areas = self.list_staging_areas().map_err(|e| e.to_string())?;
        let pods = self.list_pods().map_err(|e| e.to_string())?;
        let leader_huddle = self.list_leader_messages()?;
        let pulses = self.list_pulses().map_err(|e| e.to_string())?;
        let people_raw = self.list_people_steward()?;
        let envelopes = self.list_people_zk_envelopes()?;
        let people_out: Vec<serde_json::Value> = people_raw
            .into_iter()
            .map(|p| {
                let env = envelopes.get(&p.id).cloned();
                serde_json::json!({
                    "id": p.id,
                    "handle_or_name": p.handle_or_name,
                    "contact_info": if self.zk_mode { None } else { p.contact_info },
                    "trust_ring": p.trust_ring,
                    "vouched_by": p.vouched_by,
                    "stance": p.stance,
                    "district": p.district,
                    "hours_logged": p.hours_logged,
                    "rest_mode": p.rest_mode,
                    "zk_envelope": env
                })
            })
            .collect();

        Ok(serde_json::json!({
            "export_version": 1,
            "exported_at": Utc::now().to_rfc3339(),
            "zk_mode": zk.zk_mode,
            "zk_org_pk": zk.org_pk,
            "pack": pack,
            "campaigns": campaigns,
            "mobius_loops": loops,
            "people": people_out,
            "walk_routes": walk_routes,
            "staging_areas": staging_areas,
            "pods": pods,
            "leader_huddle": leader_huddle,
            "pulses": pulses,
            "petitions": self.list_petitions(true).unwrap_or_default(),
            "events": self.list_events(true).unwrap_or_default()
        }))
    }

    /// Transactional batch importer for client-parsed CSVs (Action Network / NationBuilder / Mobilize).
    /// Enforces Youth/Anonymous Mode PII refusal and `POD_ZK_MODE=1` client-encryption requirement.
    pub fn import_people_batch(
        &self,
        steward_person_id: &str,
        rows: &[ImportPersonRow],
    ) -> Result<usize, String> {
        if rows.is_empty() {
            return Err("Import batch cannot be empty".to_string());
        }
        if rows.len() > 100 {
            return Err("Import batch exceeds maximum of 100 rows per request".to_string());
        }
        let pack = self.active_pack()?;
        let has_org_pk = self.zk_org_pk()?.is_some();

        for (idx, row) in rows.iter().enumerate() {
            if (pack.anonymous_mode || pack.youth_mode) && !row.contact.trim().is_empty() {
                return Err(format!(
                    "Row {}: Anonymous/Youth Mode refuses importing phone numbers or emails",
                    idx + 1
                ));
            }
            if let Some(ref env) = row.zk_envelope {
                if !is_valid_zk_envelope_format(env) {
                    return Err(format!("Row {}: Invalid v3 zk_envelope", idx + 1));
                }
            } else if self.zk_mode && has_org_pk {
                return Err(format!(
                    "Row {}: Zero-Knowledge mode requires client-encrypted zk_envelope",
                    idx + 1
                ));
            }
        }

        self.with_tx(|tx| {
            let mut inserted = 0usize;
            for row in rows {
                let pid = row
                    .id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.len() <= 64)
                    .map(String::from)
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                let stance_s = serde_json::to_string(&row.stance)
                    .unwrap_or_else(|_| "\"on_the_fence\"".into());

                if let Some(ref env) = row.zk_envelope {
                    let stored_handle = if pack.anonymous_mode || pack.youth_mode {
                        unique_codename(tx)?
                    } else {
                        "[ZK-ENCRYPTED]".to_string()
                    };
                    tx.execute(
                        "INSERT OR IGNORE INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode, zk_envelope)
                         VALUES (?1, ?2, '', 1, 'CSV-Import', ?3, '', 0.0, 0, ?4)",
                        params![pid, stored_handle, stance_s.trim_matches('"'), env],
                    )
                    .map_err(|e| e.to_string())?;
                } else {
                    let safe_handle = if pack.anonymous_mode
                        || pack.youth_mode
                        || row.handle_or_name.trim().is_empty()
                    {
                        unique_codename(tx)?
                    } else {
                        row.handle_or_name.trim().to_string()
                    };
                    let safe_contact = if pack.anonymous_mode || pack.youth_mode {
                        ""
                    } else {
                        row.contact.trim()
                    };
                    let aad = format!("people.contact_enc|{pid}");
                    let enc = encrypt_field_aad(&self.master_key, &aad, safe_contact)
                        .map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT OR IGNORE INTO people (id, handle_or_name, contact_enc, trust_ring, vouched_by, stance, district, hours_logged, rest_mode)
                         VALUES (?1, ?2, ?3, 1, 'CSV-Import', ?4, ?5, 0.0, 0)",
                        params![
                            pid,
                            safe_handle,
                            enc,
                            stance_s.trim_matches('"'),
                            row.district.trim()
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                }
                inserted += 1;
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PEOPLE_IMPORTED', ?1, ?2)",
                params![
                    format!("steward={steward_person_id} count={inserted}"),
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(inserted)
        })
    }

    // ---------- Phase 1: Zero-Knowledge Petitions, Write-to-Board, Events, Shifts & .ics ----------

    #[allow(clippy::too_many_arguments)]
    pub fn create_petition(
        &self,
        title: &str,
        target_name: &str,
        target_email: &str,
        demand_body: &str,
        goal_signatures: u32,
        letter_mode: bool,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        validate_c3_text_nonpartisan(pack.org_mode, demand_body).map_err(|e| e.to_string())?;

        let id = uuid::Uuid::new_v4().to_string();
        let slug_base: String = title
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .take(5)
            .collect::<Vec<_>>()
            .join("-");
        let slug = format!(
            "{}-{}",
            if slug_base.is_empty() { "petition" } else { &slug_base },
            &id[..6]
        );
        let goal = goal_signatures.clamp(10, 100_000);
        let now = Utc::now().to_rfc3339();

        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO petitions (id, slug, title, target_name, target_email, demand_body, goal_signatures, letter_mode, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'active', ?9)",
                params![
                    id,
                    slug,
                    title.trim(),
                    target_name.trim(),
                    target_email.trim(),
                    demand_body.trim(),
                    goal,
                    letter_mode as i32,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PETITION_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} petition_id={id} letter_mode={letter_mode}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "slug": slug,
                "title": title.trim(),
                "target_name": target_name.trim(),
                "target_email": target_email.trim(),
                "demand_body": demand_body.trim(),
                "goal_signatures": goal,
                "letter_mode": letter_mode,
                "signature_count": 0,
                "status": "active",
                "created_at": now
            }))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sign_petition(
        &self,
        petition_id: &str,
        explicit_sig_id: Option<&str>,
        display_name: &str,
        zip_or_district: &str,
        comment_text: &str,
        contact: &str,
        zk_envelope: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        self.sign_petition_with_dedup(
            petition_id,
            explicit_sig_id,
            display_name,
            zip_or_district,
            comment_text,
            contact,
            zk_envelope,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sign_petition_with_dedup(
        &self,
        petition_id: &str,
        explicit_sig_id: Option<&str>,
        display_name: &str,
        zip_or_district: &str,
        comment_text: &str,
        contact: &str,
        zk_envelope: Option<&str>,
        dedup_hash: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        let has_org_pk = self.zk_org_pk()?.is_some();

        if (pack.anonymous_mode || pack.youth_mode) && !contact.trim().is_empty() {
            return Err(
                "Anonymous/Youth Mode refuses collecting phone numbers or email addresses on petitions"
                    .to_string(),
            );
        }

        let clean_dedup = dedup_hash
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 128)
            .map(String::from);

        let sig_id = explicit_sig_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();

        let (stored_name, stored_zip, stored_comment, contact_enc, stored_zk) =
            if let Some(env) = zk_envelope {
                if !is_valid_zk_envelope_format(env) {
                    return Err("Invalid v3 zk_envelope format".to_string());
                }
                let safe_name = if pack.anonymous_mode || pack.youth_mode {
                    generate_anonymous_codename(random_u64())
                } else {
                    "[ZK-ENCRYPTED]".to_string()
                };
                (
                    safe_name,
                    String::new(),
                    String::new(),
                    String::new(),
                    Some(env.to_string()),
                )
            } else {
                if self.zk_mode && has_org_pk {
                    return Err(
                        "Zero-Knowledge mode requires client-encrypted zk_envelope to sign petitions"
                            .to_string(),
                    );
                }
                let safe_name = if pack.anonymous_mode || pack.youth_mode || display_name.trim().is_empty() {
                    generate_anonymous_codename(random_u64())
                } else {
                    display_name.trim().to_string()
                };
                let safe_contact = if pack.anonymous_mode || pack.youth_mode {
                    ""
                } else {
                    contact.trim()
                };
                let enc = if safe_contact.is_empty() {
                    String::new()
                } else {
                    encrypt_field_aad(
                        &self.master_key,
                        &format!("petition_signatures.contact_enc|{sig_id}"),
                        safe_contact,
                    )
                    .map_err(|e| e.to_string())?
                };
                (
                    safe_name,
                    zip_or_district.trim().to_string(),
                    comment_text.trim().to_string(),
                    enc,
                    None,
                )
            };

        let out = self.with_tx(|tx| {
            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM petitions WHERE id = ?1 AND status = 'active'",
                    params![petition_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                return Err("Active petition not found".to_string());
            }
            if let Some(ref dh) = clean_dedup {
                let dup: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM petition_signatures WHERE petition_id = ?1 AND dedup_hash = ?2",
                        params![petition_id, dh],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                if dup > 0 {
                    return Err("You have already signed this petition".to_string());
                }
            }
            tx.execute(
                "INSERT INTO petition_signatures (id, petition_id, display_name, zip_or_district, comment_text, contact_enc, zk_envelope, dedup_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    sig_id,
                    petition_id,
                    stored_name,
                    stored_zip,
                    stored_comment,
                    contact_enc,
                    stored_zk,
                    clean_dedup,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            let total: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM petition_signatures WHERE petition_id = ?1",
                    params![petition_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": sig_id,
                "petition_id": petition_id,
                "display_name": stored_name,
                "total_signatures": total
            }))
        })?;
        self.enroll_trigger_ladders("signed_petition", &sig_id);
        Ok(out)
    }

    pub fn get_petition_by_slug(&self, slug: &str) -> Result<Option<serde_json::Value>, String> {
        let org_pk = self.zk_org_pk()?;
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        type PetitionSlugRow = (
            String,
            String,
            String,
            String,
            String,
            String,
            u32,
            i32,
            String,
            String,
        );
        let row: Option<PetitionSlugRow> = c
            .query_row(
                "SELECT id, slug, title, target_name, target_email, demand_body, goal_signatures, letter_mode, status, created_at
                 FROM petitions WHERE slug = ?1 AND status = 'active'",
                params![slug.trim()],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((id, s, title, target_name, target_email, demand_body, goal, letter_mode, status, created_at)) = row else {
            return Ok(None);
        };
        let sig_count: u32 = c
            .query_row(
                "SELECT COUNT(*) FROM petition_signatures WHERE petition_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        Ok(Some(serde_json::json!({
            "id": id,
            "slug": s,
            "title": title,
            "target_name": target_name,
            "target_email": target_email,
            "demand_body": demand_body,
            "goal_signatures": goal,
            "letter_mode": letter_mode != 0,
            "signature_count": sig_count,
            "status": status,
            "created_at": created_at,
            "zk_org_pk": org_pk
        })))
    }

    pub fn list_petitions(&self, include_signatures: bool) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT p.id, p.slug, p.title, p.target_name, p.target_email, p.demand_body, p.goal_signatures, p.letter_mode, p.status, p.created_at,
                        (SELECT COUNT(*) FROM petition_signatures s WHERE s.petition_id = p.id)
                 FROM petitions p ORDER BY p.created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, u32>(6)?,
                    r.get::<_, i32>(7)? != 0,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, i64>(10)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            let (id, slug, title, target_name, target_email, demand_body, goal, letter_mode, status, created_at, sig_count) =
                row.map_err(|e| e.to_string())?;
            let sigs = if include_signatures {
                let mut s_stmt = c
                    .prepare(
                        "SELECT id, display_name, zip_or_district, comment_text, zk_envelope, created_at
                         FROM petition_signatures WHERE petition_id = ?1 ORDER BY created_at DESC LIMIT 200",
                    )
                    .map_err(|e| e.to_string())?;
                let s_rows = s_stmt
                    .query_map(params![id], |sr| {
                        Ok(serde_json::json!({
                            "id": sr.get::<_, String>(0)?,
                            "display_name": sr.get::<_, String>(1)?,
                            "zip_or_district": sr.get::<_, String>(2)?,
                            "comment_text": sr.get::<_, String>(3)?,
                            "zk_envelope": sr.get::<_, Option<String>>(4)?,
                            "created_at": sr.get::<_, String>(5)?
                        }))
                    })
                    .map_err(|e| e.to_string())?;
                s_rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
            } else {
                vec![]
            };
            out.push(serde_json::json!({
                "id": id,
                "slug": slug,
                "title": title,
                "target_name": target_name,
                "target_email": target_email,
                "demand_body": demand_body,
                "goal_signatures": goal,
                "letter_mode": letter_mode,
                "status": status,
                "created_at": created_at,
                "signature_count": sig_count,
                "signatures": sigs
            }));
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_event_with_shifts(
        &self,
        title: &str,
        description: &str,
        event_date: &str,
        neighborhood: &str,
        exact_address: &str,
        shifts: &[(String, String, String, u32)],
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        self.create_event_with_shifts_zk(
            None,
            title,
            description,
            event_date,
            neighborhood,
            exact_address,
            None,
            shifts,
            actor_id,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_event_with_shifts_zk(
        &self,
        explicit_id: Option<&str>,
        title: &str,
        description: &str,
        event_date: &str,
        neighborhood: &str,
        exact_address: &str,
        exact_address_zk: Option<&str>,
        shifts: &[(String, String, String, u32)],
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        let has_org_pk = self.zk_org_pk()?.is_some();
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        validate_c3_text_nonpartisan(pack.org_mode, description).map_err(|e| e.to_string())?;
        if chrono::NaiveDate::parse_from_str(event_date.trim(), "%Y-%m-%d").is_err() {
            return Err("Invalid event_date (expected YYYY-MM-DD)".to_string());
        }
        if shifts.is_empty() {
            return Err("Event must include at least one shift".to_string());
        }

        let (stored_addr, stored_addr_zk) = if let Some(env) = exact_address_zk {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 exact_address_zk envelope format".to_string());
            }
            (String::new(), Some(env.to_string()))
        } else {
            if self.zk_mode && has_org_pk && !exact_address.trim().is_empty() {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted exact_address_zk for event addresses"
                        .to_string(),
                );
            }
            (exact_address.trim().to_string(), None)
        };

        let event_id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO events (id, title, description, event_date, neighborhood, exact_address, exact_address_zk, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active', ?8)",
                params![
                    event_id,
                    title.trim(),
                    description.trim(),
                    event_date.trim(),
                    neighborhood.trim(),
                    stored_addr,
                    stored_addr_zk,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;

            let mut shift_out = Vec::new();
            for (label, start_t, end_t, cap) in shifts {
                let sid = uuid::Uuid::new_v4().to_string();
                let safe_cap = (*cap).clamp(1, 5000);
                tx.execute(
                    "INSERT INTO event_shifts (id, event_id, label, start_time, end_time, capacity)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![sid, event_id, label.trim(), start_t.trim(), end_t.trim(), safe_cap],
                )
                .map_err(|e| e.to_string())?;
                shift_out.push(serde_json::json!({
                    "id": sid,
                    "event_id": event_id,
                    "label": label.trim(),
                    "start_time": start_t.trim(),
                    "end_time": end_t.trim(),
                    "capacity": safe_cap,
                    "rsvp_count": 0,
                    "attended_count": 0,
                    "spots_left": safe_cap,
                    "ics_url": format!("/api/shifts/{sid}/ics")
                }));
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('EVENT_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} event_id={event_id} shifts={}", shifts.len()), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": event_id,
                "title": title.trim(),
                "description": description.trim(),
                "event_date": event_date.trim(),
                "neighborhood": neighborhood.trim(),
                "exact_address": if stored_addr_zk.is_some() { "[ZK-ENCRYPTED]".to_string() } else { stored_addr },
                "exact_address_zk": stored_addr_zk,
                "shifts": shift_out,
                "created_at": now
            }))
        })
    }

    pub fn rsvp_for_shift(
        &self,
        shift_id: &str,
        explicit_rsvp_id: Option<&str>,
        display_handle: &str,
        contact: &str,
        zk_envelope: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        self.rsvp_for_shift_with_waitlist(
            shift_id,
            explicit_rsvp_id,
            display_handle,
            contact,
            zk_envelope,
            false,
        )
    }

    pub fn rsvp_for_shift_with_waitlist(
        &self,
        shift_id: &str,
        explicit_rsvp_id: Option<&str>,
        display_handle: &str,
        contact: &str,
        zk_envelope: Option<&str>,
        allow_waitlist: bool,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        let has_org_pk = self.zk_org_pk()?.is_some();

        if (pack.anonymous_mode || pack.youth_mode) && !contact.trim().is_empty() {
            return Err(
                "Anonymous/Youth Mode refuses collecting phone numbers or email addresses on shift RSVPs"
                    .to_string(),
            );
        }

        let rsvp_id = explicit_rsvp_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();
        let cancel_token = random_token_b64();
        let cancel_hash = sha256_bytes(&cancel_token);

        let (stored_handle, contact_enc, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            let safe_h = if pack.anonymous_mode || pack.youth_mode {
                generate_anonymous_codename(random_u64())
            } else {
                "[ZK-ENCRYPTED]".to_string()
            };
            (safe_h, String::new(), Some(env.to_string()))
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for shift RSVPs"
                        .to_string(),
                );
            }
            let safe_h = if pack.anonymous_mode || pack.youth_mode || display_handle.trim().is_empty() {
                generate_anonymous_codename(random_u64())
            } else {
                display_handle.trim().to_string()
            };
            let safe_contact = if pack.anonymous_mode || pack.youth_mode {
                ""
            } else {
                contact.trim()
            };
            let enc = if safe_contact.is_empty() {
                String::new()
            } else {
                encrypt_field_aad(
                    &self.master_key,
                    &format!("shift_rsvps.contact_enc|{rsvp_id}"),
                    safe_contact,
                )
                .map_err(|e| e.to_string())?
            };
            (safe_h, enc, None)
        };

        self.with_tx(|tx| {
            let shift_row: Option<(String, u32)> = tx
                .query_row(
                    "SELECT event_id, capacity FROM event_shifts WHERE id = ?1",
                    params![shift_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((event_id, capacity)) = shift_row else {
                return Err("Shift not found".to_string());
            };
            let current_count: u32 = tx
                .query_row(
                    "SELECT COUNT(*) FROM shift_rsvps WHERE shift_id = ?1 AND status = 'confirmed'",
                    params![shift_id],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            let status = if current_count >= capacity {
                if allow_waitlist {
                    "waitlist"
                } else {
                    return Err("This volunteer shift is already full".to_string());
                }
            } else {
                "confirmed"
            };
            tx.execute(
                "INSERT INTO shift_rsvps (id, shift_id, event_id, display_handle, contact_enc, zk_envelope, attended, status, cancel_token_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9)",
                params![rsvp_id, shift_id, event_id, stored_handle, contact_enc, stored_zk, status, cancel_hash, now],
            )
            .map_err(|e| e.to_string())?;
            let new_confirmed = if status == "confirmed" { current_count + 1 } else { current_count };
            let spots_left = capacity.saturating_sub(new_confirmed);
            Ok(serde_json::json!({
                "id": rsvp_id,
                "shift_id": shift_id,
                "event_id": event_id,
                "display_handle": stored_handle,
                "status": status,
                "spots_left": spots_left,
                "cancel_token": cancel_token,
                "cancel_url": format!("/rsvp/cancel/{cancel_token}"),
                "ics_url": format!("/api/shifts/{shift_id}/ics")
            }))
        })
    }

    pub fn cancel_shift_rsvp_by_token(&self, raw_token: &str) -> Result<serde_json::Value, String> {
        let token_hash = sha256_bytes(raw_token.trim());
        self.with_tx(|tx| {
            let row: Option<(String, String, String)> = tx
                .query_row(
                    "SELECT id, shift_id, status FROM shift_rsvps WHERE cancel_token_hash = ?1 AND status <> 'canceled'",
                    params![token_hash],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((rsvp_id, shift_id, old_status)) = row else {
                return Ok(serde_json::json!({ "canceled": false, "promoted_waitlist": false }));
            };
            tx.execute(
                "UPDATE shift_rsvps SET status = 'canceled' WHERE id = ?1",
                params![rsvp_id],
            )
            .map_err(|e| e.to_string())?;
            let mut promoted = false;
            if old_status == "confirmed" {
                let next_wait: Option<String> = tx
                    .query_row(
                        "SELECT id FROM shift_rsvps WHERE shift_id = ?1 AND status = 'waitlist' ORDER BY created_at ASC LIMIT 1",
                        params![shift_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?;
                if let Some(wait_id) = next_wait {
                    tx.execute(
                        "UPDATE shift_rsvps SET status = 'confirmed' WHERE id = ?1",
                        params![wait_id],
                    )
                    .map_err(|e| e.to_string())?;
                    promoted = true;
                }
            }
            Ok(serde_json::json!({
                "canceled": true,
                "promoted_waitlist": promoted
            }))
        })
    }

    pub fn get_event_public(&self, event_id: &str) -> Result<Option<serde_json::Value>, String> {
        let org_pk = self.zk_org_pk()?;
        let events = self.list_events(false)?;
        Ok(events.into_iter().find(|e| e["id"] == event_id).map(|mut ev| {
            if let Some(obj) = ev.as_object_mut() {
                obj.insert("zk_org_pk".to_string(), serde_json::json!(org_pk));
            }
            ev
        }))
    }

    pub fn mark_shift_rsvp_attended(&self, rsvp_id: &str) -> Result<(), String> {
        {
            let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
            let updated = c
                .execute(
                    "UPDATE shift_rsvps SET attended = 1 WHERE id = ?1",
                    params![rsvp_id],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                return Err("Shift RSVP not found".to_string());
            }
        }
        self.enroll_trigger_ladders("attended_shift", rsvp_id);
        Ok(())
    }

    pub fn list_events(&self, include_roster: bool) -> Result<Vec<serde_json::Value>, String> {
        let pack = self.active_pack()?;
        let redact_addr = !include_roster && (pack.anonymous_mode || pack.youth_mode);
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut e_stmt = c
            .prepare(
                "SELECT id, title, description, event_date, neighborhood, exact_address, status, created_at, exact_address_zk
                 FROM events ORDER BY event_date ASC, created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        type EventRow = (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            Option<String>,
        );
        let events: Vec<EventRow> = e_stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;

        let mut out = Vec::new();
        for (id, title, description, event_date, neighborhood, exact_address, status, created_at, exact_address_zk) in events {
            let mut s_stmt = c
                .prepare(
                    "SELECT id, label, start_time, end_time, capacity FROM event_shifts WHERE event_id = ?1 ORDER BY start_time ASC",
                )
                .map_err(|e| e.to_string())?;
            let shift_rows: Vec<(String, String, String, String, u32)> = s_stmt
                .query_map(params![id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
                })
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            let mut shifts_json = Vec::new();
            for (sid, label, start_t, end_t, cap) in shift_rows {
                let rsvp_count: u32 = c
                    .query_row(
                        "SELECT COUNT(*) FROM shift_rsvps WHERE shift_id = ?1 AND status = 'confirmed'",
                        params![sid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let waitlist_count: u32 = c
                    .query_row(
                        "SELECT COUNT(*) FROM shift_rsvps WHERE shift_id = ?1 AND status = 'waitlist'",
                        params![sid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let attended_count: u32 = c
                    .query_row(
                        "SELECT COUNT(*) FROM shift_rsvps WHERE shift_id = ?1 AND attended = 1 AND status = 'confirmed'",
                        params![sid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let rsvps = if include_roster {
                    let mut r_stmt = c
                        .prepare(
                            "SELECT id, display_handle, attended, zk_envelope, status, created_at FROM shift_rsvps WHERE shift_id = ?1 AND status <> 'canceled' ORDER BY created_at ASC",
                        )
                        .map_err(|e| e.to_string())?;
                    let rr = r_stmt
                        .query_map(params![sid], |r| {
                            Ok(serde_json::json!({
                                "id": r.get::<_, String>(0)?,
                                "display_handle": r.get::<_, String>(1)?,
                                "attended": r.get::<_, i32>(2)? != 0,
                                "zk_envelope": r.get::<_, Option<String>>(3)?,
                                "status": r.get::<_, String>(4)?,
                                "created_at": r.get::<_, String>(5)?
                            }))
                        })
                        .map_err(|e| e.to_string())?;
                    rr.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
                } else {
                    vec![]
                };
                shifts_json.push(serde_json::json!({
                    "id": sid,
                    "label": label,
                    "start_time": start_t,
                    "end_time": end_t,
                    "capacity": cap,
                    "rsvp_count": rsvp_count,
                    "waitlist_count": waitlist_count,
                    "attended_count": attended_count,
                    "spots_left": cap.saturating_sub(rsvp_count),
                    "ics_url": format!("/api/shifts/{sid}/ics"),
                    "rsvps": rsvps
                }));
            }
            out.push(serde_json::json!({
                "id": id,
                "title": title,
                "description": description,
                "event_date": event_date,
                "neighborhood": neighborhood,
                "exact_address": if redact_addr {
                    "[Sign in / RSVP for exact location]".to_string()
                } else if exact_address_zk.is_some() {
                    "[ZK-ENCRYPTED]".to_string()
                } else {
                    exact_address
                },
                "exact_address_zk": if include_roster { exact_address_zk } else { None },
                "status": status,
                "created_at": created_at,
                "shifts": shifts_json
            }));
        }
        Ok(out)
    }

    /// Generate a Zero-PII RFC 5545 `.ics` calendar file with built-in 24h & 2h VALARM reminders.
    pub fn build_shift_ics(&self, shift_id: &str) -> Result<(String, String), String> {
        let pack = self.active_pack()?;
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        type ShiftIcsRow = (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        );
        let row: Option<ShiftIcsRow> = c
            .query_row(
                "SELECT e.title, e.description, e.event_date, e.neighborhood, e.exact_address, s.label, s.start_time, s.end_time
                 FROM event_shifts s
                 JOIN events e ON e.id = s.event_id
                 WHERE s.id = ?1",
                params![shift_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some((title, desc, date_str, neighborhood, exact_addr, label, start_t, end_t)) = row
        else {
            return Err("Shift not found".to_string());
        };
        let d_clean = date_str.replace('-', "");
        let fmt_time = |t: &str| -> String {
            let digits: String = t.chars().filter(|ch| ch.is_ascii_digit()).collect();
            if digits.len() >= 4 {
                format!("{}00", &digits[..4])
            } else {
                "100000".to_string()
            }
        };
        let dt_start = format!("{d_clean}T{}", fmt_time(&start_t));
        let dt_end = format!("{d_clean}T{}", fmt_time(&end_t));
        let dt_stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let location = if pack.anonymous_mode || pack.youth_mode || exact_addr.trim().is_empty() {
            neighborhood
        } else {
            format!("{neighborhood} — {exact_addr}")
        };
        let esc_ics = |s: &str| s.replace('\\', "\\\\").replace('\n', "\\n").replace(',', "\\,").replace(';', "\\;");
        let ics = format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//GrassrootsOrganizing//ZeroPII//EN\r\nBEGIN:VEVENT\r\nUID:{shift_id}@grassrootsorganizing.local\r\nDTSTAMP:{dt_stamp}\r\nDTSTART:{dt_start}\r\nDTEND:{dt_end}\r\nSUMMARY:{summary}\r\nDESCRIPTION:{desc}\r\nLOCATION:{loc}\r\nBEGIN:VALARM\r\nTRIGGER:-P1D\r\nACTION:DISPLAY\r\nDESCRIPTION:24-hour reminder: {summary}\r\nEND:VALARM\r\nBEGIN:VALARM\r\nTRIGGER:-PT2H\r\nACTION:DISPLAY\r\nDESCRIPTION:2-hour reminder: {summary}\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
            summary = esc_ics(&format!("{title} — {label}")),
            desc = esc_ics(&desc),
            loc = esc_ics(&location),
        );
        Ok((format!("shift-{shift_id}.ics"), ics))
    }

    // ---------- Milestone 2: BYO-Sender Broadcasts, Zero-PII Feed & Opaque Unsubscribe ----------

    pub fn save_sender_config(
        &self,
        explicit_id: Option<&str>,
        provider: &str,
        label: &str,
        config_json: &str,
        zk_envelope: Option<&str>,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let prov = provider.trim().to_ascii_lowercase();
        if !matches!(prov.as_str(), "resend" | "postmark" | "twilio" | "zero_pii_feed") {
            return Err("Provider must be resend, postmark, twilio, or zero_pii_feed".to_string());
        }
        let cfg_id = explicit_id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| format!("sender-{prov}"));
        let has_org_pk = self.zk_org_pk()?.is_some();
        let (config_enc, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope format".to_string());
            }
            (String::new(), Some(env.to_string()))
        } else {
            if self.zk_mode && has_org_pk {
                return Err(
                    "Zero-Knowledge mode requires client-encrypted zk_envelope for sender configs"
                        .to_string(),
                );
            }
            let enc = encrypt_field_aad(
                &self.master_key,
                &format!("sender_configs.config_enc|{cfg_id}"),
                config_json,
            )
            .map_err(|e| e.to_string())?;
            (enc, None)
        };
        let now = Utc::now().to_rfc3339();
        let lbl = if label.trim().is_empty() {
            prov.clone()
        } else {
            label.trim().to_string()
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT OR REPLACE INTO sender_configs (id, provider, label, config_enc, zk_envelope, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![cfg_id, prov, lbl, config_enc, stored_zk, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('SENDER_CONFIG_SAVED', ?1, ?2)",
                params![format!("actor={actor_id} provider={prov}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": cfg_id,
                "provider": prov,
                "label": lbl,
                "zk_envelope": stored_zk,
                "has_server_enc": !config_enc.is_empty(),
                "updated_at": now
            }))
        })
    }

    pub fn list_sender_configs(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, provider, label, config_enc, zk_envelope, updated_at
                 FROM sender_configs ORDER BY updated_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let enc: String = r.get(3)?;
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "provider": r.get::<_, String>(1)?,
                    "label": r.get::<_, String>(2)?,
                    "has_server_enc": !enc.is_empty(),
                    "zk_envelope": r.get::<_, Option<String>>(4)?,
                    "updated_at": r.get::<_, String>(5)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_announcement(
        &self,
        title: &str,
        body: &str,
        audience_ring: u8,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        validate_c3_text_nonpartisan(pack.org_mode, body).map_err(|e| e.to_string())?;
        let ring = audience_ring.clamp(1, 4);
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO announcements (id, title, body, audience_ring, author_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, title.trim(), body.trim(), ring, actor_id, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('ANNOUNCEMENT_PUBLISHED', ?1, ?2)",
                params![format!("actor={actor_id} ring={ring}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "title": title.trim(),
                "body": body.trim(),
                "audience_ring": ring,
                "created_at": now
            }))
        })
    }

    pub fn list_announcements(&self, max_ring: u8) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, title, body, audience_ring, created_at
                 FROM announcements WHERE audience_ring <= ?1 ORDER BY created_at DESC LIMIT 50",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![max_ring], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "body": r.get::<_, String>(2)?,
                    "audience_ring": r.get::<_, u8>(3)?,
                    "created_at": r.get::<_, String>(4)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn ensure_unsub_token(&self, person_id: &str) -> Result<String, String> {
        let raw_token = random_token_b64();
        let token_hash = sha256_bytes(&raw_token);
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let existing: Option<i32> = tx
                .query_row(
                    "SELECT opted_out FROM unsubscribes WHERE person_id = ?1",
                    params![person_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let opted = existing.unwrap_or(0);
            tx.execute(
                "INSERT OR REPLACE INTO unsubscribes (person_id, token_hash, opted_out, updated_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![person_id, token_hash, opted, now],
            )
            .map_err(|e| e.to_string())?;
            Ok(raw_token)
        })
    }

    pub fn opt_out_by_token(&self, raw_token: &str) -> Result<bool, String> {
        let token_hash = sha256_bytes(raw_token.trim());
        let now = Utc::now().to_rfc3339();
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let updated = c
            .execute(
                "UPDATE unsubscribes SET opted_out = 1, updated_at = ?1 WHERE token_hash = ?2",
                params![now, token_hash],
            )
            .map_err(|e| e.to_string())?;
        Ok(updated > 0)
    }

    pub fn list_opted_out_person_ids(&self) -> Result<Vec<String>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT person_id FROM unsubscribes WHERE opted_out = 1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_broadcast(
        &self,
        channel: &str,
        provider: &str,
        subject: &str,
        segment_label: &str,
        recipient_count: u32,
        sent_count: u32,
        failed_count: u32,
        dry_run: bool,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO broadcasts (id, channel, provider, subject, segment_label, recipient_count, sent_count, failed_count, dry_run, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    id,
                    channel,
                    provider,
                    subject.trim(),
                    segment_label.trim(),
                    recipient_count,
                    sent_count,
                    failed_count,
                    dry_run as i32,
                    actor_id,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('BROADCAST_DISPATCHED', ?1, ?2)",
                params![
                    format!("actor={actor_id} channel={channel} provider={provider} count={recipient_count} dry_run={dry_run}"),
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "channel": channel,
                "provider": provider,
                "subject": subject.trim(),
                "segment_label": segment_label.trim(),
                "recipient_count": recipient_count,
                "sent_count": sent_count,
                "failed_count": failed_count,
                "dry_run": dry_run,
                "created_at": now
            }))
        })
    }

    pub fn list_broadcasts(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, channel, provider, subject, segment_label, recipient_count, sent_count, failed_count, dry_run, created_at
                 FROM broadcasts ORDER BY created_at DESC LIMIT 30",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "channel": r.get::<_, String>(1)?,
                    "provider": r.get::<_, String>(2)?,
                    "subject": r.get::<_, String>(3)?,
                    "segment_label": r.get::<_, String>(4)?,
                    "recipient_count": r.get::<_, u32>(5)?,
                    "sent_count": r.get::<_, u32>(6)?,
                    "failed_count": r.get::<_, u32>(7)?,
                    "dry_run": r.get::<_, i32>(8)? != 0,
                    "created_at": r.get::<_, String>(9)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    // ---------- Milestone 4: Automated Follow-Up Ladders ----------

    pub fn create_ladder(
        &self,
        name: &str,
        trigger_event: &str,
        steps: &[(u32, String)],
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let trig = trigger_event.trim().to_ascii_lowercase();
        if !matches!(trig.as_str(), "qr_checkin" | "signed_petition" | "attended_shift") {
            return Err("trigger_event must be qr_checkin, signed_petition, or attended_shift".to_string());
        }
        if steps.is_empty() {
            return Err("Ladder must have at least one step".to_string());
        }
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, name).map_err(|e| e.to_string())?;
        let mut step_vals = Vec::new();
        for (delay_h, msg) in steps {
            validate_c3_text_nonpartisan(pack.org_mode, msg).map_err(|e| e.to_string())?;
            step_vals.push(serde_json::json!({ "delay_hours": delay_h, "prompt": msg.trim() }));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let steps_json = serde_json::to_string(&step_vals).unwrap_or_else(|_| "[]".into());
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO ladders (id, name, trigger_event, steps_json, active, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)",
                params![id, name.trim(), trig, steps_json, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('LADDER_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} trigger={trig}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "name": name.trim(),
                "trigger_event": trig,
                "steps": step_vals,
                "created_at": now
            }))
        })
    }

    pub fn list_ladders(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, name, trigger_event, steps_json, active, created_at FROM ladders ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let sj: String = r.get(3)?;
                let steps: serde_json::Value = serde_json::from_str(&sj).unwrap_or(serde_json::json!([]));
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "name": r.get::<_, String>(1)?,
                    "trigger_event": r.get::<_, String>(2)?,
                    "steps": steps,
                    "active": r.get::<_, i32>(4)? != 0,
                    "created_at": r.get::<_, String>(5)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn enroll_trigger_ladders(&self, trigger_event: &str, person_id: &str) {
        let Ok(c) = self.conn.lock() else { return; };
        let Ok(mut stmt) = c.prepare("SELECT id, steps_json FROM ladders WHERE trigger_event = ?1 AND active = 1") else { return; };
        let Ok(rows) = stmt.query_map(params![trigger_event], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) else { return; };
        let matches: Vec<(String, String)> = rows.filter_map(Result::ok).collect();
        drop(stmt);
        let now = Utc::now();
        for (lid, sj) in matches {
            let steps: Vec<serde_json::Value> = serde_json::from_str(&sj).unwrap_or_default();
            if steps.is_empty() { continue; }
            let delay_h = steps[0]["delay_hours"].as_i64().unwrap_or(0);
            let due_at = (now + Duration::hours(delay_h)).to_rfc3339();
            let _ = c.execute(
                "INSERT INTO ladder_queue (id, ladder_id, person_id, step_index, due_at, status, created_at)
                 VALUES (?1, ?2, ?3, 0, ?4, 'due', ?5)",
                params![uuid::Uuid::new_v4().to_string(), lid, person_id, due_at, now.to_rfc3339()],
            );
        }
    }

    pub fn list_due_ladder_items(&self) -> Result<Vec<serde_json::Value>, String> {
        let now = Utc::now().to_rfc3339();
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT q.id, q.ladder_id, l.name, q.person_id, q.step_index, l.steps_json, q.due_at, q.status
                 FROM ladder_queue q
                 JOIN ladders l ON l.id = q.ladder_id
                 WHERE q.status = 'due' AND q.due_at <= ?1
                 ORDER BY q.due_at ASC LIMIT 100",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![now], |r| {
                let idx: usize = r.get::<_, i64>(4)?.max(0) as usize;
                let sj: String = r.get(5)?;
                let steps: Vec<serde_json::Value> = serde_json::from_str(&sj).unwrap_or_default();
                let prompt = steps.get(idx).and_then(|s| s["prompt"].as_str()).unwrap_or("").to_string();
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "ladder_id": r.get::<_, String>(1)?,
                    "ladder_name": r.get::<_, String>(2)?,
                    "person_id": r.get::<_, String>(3)?,
                    "step_index": idx,
                    "prompt": prompt,
                    "due_at": r.get::<_, String>(6)?,
                    "status": r.get::<_, String>(7)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn advance_ladder_item(&self, queue_id: &str, actor_id: &str) -> Result<serde_json::Value, String> {
        let now = Utc::now();
        self.with_tx(|tx| {
            let row: Option<(String, usize, String)> = tx
                .query_row(
                    "SELECT q.ladder_id, q.step_index, l.steps_json
                     FROM ladder_queue q JOIN ladders l ON l.id = q.ladder_id
                     WHERE q.id = ?1 AND q.status = 'due'",
                    params![queue_id],
                    |r| Ok((r.get(0)?, r.get::<_, i64>(1)?.max(0) as usize, r.get(2)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((_lid, idx, sj)) = row else {
                return Err("Due ladder item not found".to_string());
            };
            let steps: Vec<serde_json::Value> = serde_json::from_str(&sj).unwrap_or_default();
            let next_idx = idx + 1;
            let (new_status, next_due) = if next_idx < steps.len() {
                let delay_h = steps[next_idx]["delay_hours"].as_i64().unwrap_or(24);
                ("due", (now + Duration::hours(delay_h)).to_rfc3339())
            } else {
                ("completed", now.to_rfc3339())
            };
            tx.execute(
                "UPDATE ladder_queue SET step_index = ?1, due_at = ?2, status = ?3 WHERE id = ?4",
                params![next_idx as i64, next_due, new_status, queue_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('LADDER_ADVANCED', ?1, ?2)",
                params![format!("actor={actor_id} queue_id={queue_id} status={new_status}"), now.to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": queue_id,
                "step_index": next_idx,
                "status": new_status,
                "due_at": next_due
            }))
        })
    }

    // ---------- Milestone 5: P2P Phonebank, Canvass Scripts & Turf Cutting ----------

    pub fn create_canvass_script(
        &self,
        title: &str,
        nodes: &serde_json::Value,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        let nodes_str = serde_json::to_string(nodes).unwrap_or_else(|_| "[]".into());
        validate_c3_text_nonpartisan(pack.org_mode, &nodes_str).map_err(|e| e.to_string())?;
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO canvass_scripts (id, title, nodes_json, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, title.trim(), nodes_str, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('SCRIPT_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} script_id={id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "title": title.trim(),
                "nodes": nodes,
                "created_at": now
            }))
        })
    }

    pub fn list_canvass_scripts(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, title, nodes_json, created_at FROM canvass_scripts ORDER BY created_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let nj: String = r.get(2)?;
                let nodes: serde_json::Value = serde_json::from_str(&nj).unwrap_or(serde_json::json!([]));
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "nodes": nodes,
                    "created_at": r.get::<_, String>(3)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn assign_turf_packet(
        &self,
        title: &str,
        script_id: &str,
        assigned_person_id: &str,
        packet_zk_envelope: &str,
        stop_count: u32,
        expires_hours: i64,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        if !is_valid_zk_envelope_format(packet_zk_envelope) {
            return Err("Turf packet must be sealed in a valid v3 zk_envelope for the volunteer's device_pk".to_string());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now();
        let exp = (now + Duration::hours(expires_hours.clamp(1, 72))).to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO turf_packets (id, title, script_id, assigned_person_id, packet_zk_envelope, stop_count, expires_at, status, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active', ?8)",
                params![id, title.trim(), script_id.trim(), assigned_person_id.trim(), packet_zk_envelope, stop_count, exp, now.to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('TURF_PACKET_ASSIGNED', ?1, ?2)",
                params![format!("actor={actor_id} packet_id={id} stops={stop_count}"), now.to_rfc3339()],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "title": title.trim(),
                "script_id": script_id.trim(),
                "assigned_person_id": assigned_person_id.trim(),
                "packet_zk_envelope": packet_zk_envelope,
                "stop_count": stop_count,
                "expires_at": exp
            }))
        })
    }

    pub fn list_turf_packets_for_member(&self, person_id: &str, ring: u8) -> Result<Vec<serde_json::Value>, String> {
        let now = Utc::now().to_rfc3339();
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let sql = if ring >= 3 {
            "SELECT id, title, script_id, assigned_person_id, packet_zk_envelope, stop_count, expires_at, status FROM turf_packets WHERE expires_at > ?1 ORDER BY created_at DESC"
        } else {
            "SELECT id, title, script_id, assigned_person_id, packet_zk_envelope, stop_count, expires_at, status FROM turf_packets WHERE expires_at > ?1 AND assigned_person_id = ?2 ORDER BY created_at DESC"
        };
        let mut stmt = c.prepare(sql).map_err(|e| e.to_string())?;
        let map_row = |r: &rusqlite::Row<'_>| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "title": r.get::<_, String>(1)?,
                "script_id": r.get::<_, String>(2)?,
                "assigned_person_id": r.get::<_, String>(3)?,
                "packet_zk_envelope": r.get::<_, String>(4)?,
                "stop_count": r.get::<_, u32>(5)?,
                "expires_at": r.get::<_, String>(6)?,
                "status": r.get::<_, String>(7)?
            }))
        };
        let rows = if ring >= 3 {
            stmt.query_map(params![now], map_row)
        } else {
            stmt.query_map(params![now, person_id], map_row)
        }
        .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn log_outreach_disposition(
        &self,
        packet_id: &str,
        target_ref: &str,
        channel: &str,
        disposition: &str,
        notes_zk: Option<&str>,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let disp = disposition.trim().to_ascii_lowercase();
        if !matches!(disp.as_str(), "with_us" | "on_the_fence" | "hard_no" | "not_home" | "callback") {
            return Err("Invalid disposition".to_string());
        }
        if let Some(env) = notes_zk {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 notes_zk envelope".to_string());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO outreach_logs (id, packet_id, target_ref, channel, disposition, notes_zk, actor_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![id, packet_id, target_ref.trim(), channel.trim(), disp, notes_zk, actor_id, now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "packet_id": packet_id,
                "disposition": disp,
                "created_at": now
            }))
        })
    }

    // ---------- Milestone 6: Zero-Merge Coalition Collaboration ----------

    #[allow(clippy::too_many_arguments)]
    pub fn create_coalition(
        &self,
        title: &str,
        description: &str,
        local_org_label: &str,
        partner_org_label: &str,
        partner_org_pk: &str,
        partner_pod_url: &str,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        validate_c3_text_nonpartisan(pack.org_mode, description).map_err(|e| e.to_string())?;
        crypto_vault::zk_validate_public_key(partner_org_pk)
            .map_err(|_| "Invalid partner P-256 org_pk".to_string())?;
        core_domain::validate_public_feed_url(partner_pod_url).map_err(|e| e.to_string())?;

        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO coalitions (id, title, description, local_org_label, partner_org_label, partner_org_pk, partner_pod_url, local_count, partner_count, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 0, ?8)",
                params![id, title.trim(), description.trim(), local_org_label.trim(), partner_org_label.trim(), partner_org_pk.trim(), partner_pod_url.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('COALITION_CREATED', ?1, ?2)",
                params![format!("actor={actor_id} coalition_id={id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "title": title.trim(),
                "description": description.trim(),
                "local_org_label": local_org_label.trim(),
                "partner_org_label": partner_org_label.trim(),
                "partner_org_pk": partner_org_pk.trim(),
                "partner_pod_url": partner_pod_url.trim(),
                "local_count": 0,
                "partner_count": 0,
                "combined_count": 0,
                "created_at": now
            }))
        })
    }

    pub fn list_coalitions(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare(
                "SELECT id, title, description, local_org_label, partner_org_label, partner_org_pk, partner_pod_url, local_count, partner_count, created_at
                 FROM coalitions ORDER BY created_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let lc: u32 = r.get(7)?;
                let pc: u32 = r.get(8)?;
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "description": r.get::<_, String>(2)?,
                    "local_org_label": r.get::<_, String>(3)?,
                    "partner_org_label": r.get::<_, String>(4)?,
                    "partner_org_pk": r.get::<_, String>(5)?,
                    "partner_pod_url": r.get::<_, String>(6)?,
                    "local_count": lc,
                    "partner_count": pc,
                    "combined_count": lc + pc,
                    "created_at": r.get::<_, String>(9)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn record_coalition_checkin(
        &self,
        coalition_id: &str,
        choice: &str,
        zk_envelope: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let ch = choice.trim().to_ascii_lowercase();
        if !matches!(ch.as_str(), "local" | "partner" | "anonymous") {
            return Err("choice must be local, partner, or anonymous".to_string());
        }
        // Zero-Merge Rule: NEVER store a partner-chosen supporter's zk_envelope in our pod
        let stored_env = if ch == "local" {
            if let Some(env) = zk_envelope {
                if !is_valid_zk_envelope_format(env) {
                    return Err("Invalid v3 zk_envelope".to_string());
                }
                Some(env.to_string())
            } else {
                None
            }
        } else {
            None
        };
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let exists: i64 = tx
                .query_row("SELECT COUNT(*) FROM coalitions WHERE id = ?1", params![coalition_id], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if exists == 0 {
                return Err("Coalition not found".to_string());
            }
            tx.execute(
                "INSERT INTO coalition_checkins (id, coalition_id, choice, zk_envelope, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![uuid::Uuid::new_v4().to_string(), coalition_id, ch, stored_env, now],
            )
            .map_err(|e| e.to_string())?;
            if ch == "partner" {
                tx.execute("UPDATE coalitions SET partner_count = partner_count + 1 WHERE id = ?1", params![coalition_id])
                    .map_err(|e| e.to_string())?;
            } else {
                tx.execute("UPDATE coalitions SET local_count = local_count + 1 WHERE id = ?1", params![coalition_id])
                    .map_err(|e| e.to_string())?;
            }
            let (lc, pc): (u32, u32) = tx
                .query_row("SELECT local_count, partner_count FROM coalitions WHERE id = ?1", params![coalition_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "ok": true,
                "choice": ch,
                "local_count": lc,
                "partner_count": pc,
                "combined_count": lc + pc
            }))
        })
    }

    pub fn sync_coalition_partner_count(
        &self,
        coalition_id: &str,
        partner_count: u32,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let updated = tx
                .execute(
                    "UPDATE coalitions SET partner_count = ?1 WHERE id = ?2",
                    params![partner_count, coalition_id],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                return Err("Coalition not found".to_string());
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('COALITION_COUNT_SYNCED', ?1, ?2)",
                params![format!("actor={actor_id} coalition_id={coalition_id} partner_count={partner_count}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({ "ok": true, "partner_count": partner_count }))
        })
    }

    // ---------- Milestone 7: Zero-Cut Fundraising Pledge Tracker ----------

    pub fn upsert_pledge_goal(
        &self,
        id: Option<&str>,
        title: &str,
        goal_cents: u64,
        donate_url: &str,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        validate_c3_text_nonpartisan(pack.org_mode, title).map_err(|e| e.to_string())?;
        if !donate_url.trim().is_empty() {
            core_domain::validate_public_feed_url(donate_url).map_err(|e| e.to_string())?;
        }
        let pid = id
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO pledge_goals (id, title, goal_cents, raised_cents, pledge_count, donate_url, updated_at)
                 VALUES (?1, ?2, ?3, 0, 0, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title, goal_cents = excluded.goal_cents, donate_url = excluded.donate_url, updated_at = excluded.updated_at",
                params![pid, title.trim(), goal_cents as i64, donate_url.trim(), now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PLEDGE_GOAL_SAVED', ?1, ?2)",
                params![format!("actor={actor_id} pledge_id={pid}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": pid,
                "title": title.trim(),
                "goal_cents": goal_cents,
                "donate_url": donate_url.trim(),
                "updated_at": now
            }))
        })
    }

    pub fn log_pledge_amount(&self, pledge_id: &str, add_cents: u64, actor_id: &str) -> Result<serde_json::Value, String> {
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let updated = tx
                .execute(
                    "UPDATE pledge_goals SET raised_cents = raised_cents + ?1, pledge_count = pledge_count + 1, updated_at = ?2 WHERE id = ?3",
                    params![add_cents as i64, now, pledge_id],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                return Err("Pledge goal not found".to_string());
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('PLEDGE_LOGGED', ?1, ?2)",
                params![format!("actor={actor_id} pledge_id={pledge_id}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({ "ok": true }))
        })
    }

    pub fn list_pledge_goals(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, title, goal_cents, raised_cents, pledge_count, donate_url, updated_at FROM pledge_goals ORDER BY updated_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "title": r.get::<_, String>(1)?,
                    "goal_cents": r.get::<_, i64>(2)?,
                    "raised_cents": r.get::<_, i64>(3)?,
                    "pledge_count": r.get::<_, i64>(4)?,
                    "donate_url": r.get::<_, String>(5)?,
                    "updated_at": r.get::<_, String>(6)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    // ---------- Milestone 8: BYO County Voter File Local Lookup & 2-Way ZK SMS Inbox ----------

    pub fn import_voter_file_batch(
        &self,
        rows: &[(String, String, String, Option<String>)],
        actor_id: &str,
    ) -> Result<usize, String> {
        let pack = self.active_pack()?;
        if pack.anonymous_mode || pack.youth_mode {
            return Err("Voter file imports are disabled in Anonymous / Youth Mode".to_string());
        }
        let has_org_pk = self.zk_org_pk()?.is_some();
        let now = Utc::now().to_rfc3339();
        self.with_tx(|tx| {
            let mut count = 0usize;
            for (lookup_hash, precinct, district, zk_env) in rows.iter().take(2000) {
                if lookup_hash.trim().is_empty() { continue; }
                if let Some(env) = zk_env {
                    if !is_valid_zk_envelope_format(env) {
                        return Err("Invalid v3 zk_envelope in voter file batch".to_string());
                    }
                } else if self.zk_mode && has_org_pk {
                    return Err("Zero-Knowledge mode requires client-encrypted zk_envelope for voter file rows".to_string());
                }
                tx.execute(
                    "INSERT INTO voter_file_entries (id, lookup_hash, precinct, district, zk_envelope, imported_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![uuid::Uuid::new_v4().to_string(), lookup_hash.trim(), precinct.trim(), district.trim(), zk_env, now],
                )
                .map_err(|e| e.to_string())?;
                count += 1;
            }
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('VOTER_FILE_IMPORTED', ?1, ?2)",
                params![format!("actor={actor_id} count={count}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(count)
        })
    }

    pub fn lookup_voter_file_hash(&self, lookup_hash: &str) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, precinct, district, zk_envelope, imported_at FROM voter_file_entries WHERE lookup_hash = ?1 LIMIT 10")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![lookup_hash.trim()], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?,
                    "precinct": r.get::<_, String>(1)?,
                    "district": r.get::<_, String>(2)?,
                    "zk_envelope": r.get::<_, Option<String>>(3)?,
                    "imported_at": r.get::<_, String>(4)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn ingest_sms_inbox_message(
        &self,
        direction: &str,
        thread_hash: &str,
        body: &str,
        zk_envelope: Option<&str>,
        actor_id: &str,
    ) -> Result<serde_json::Value, String> {
        let pack = self.active_pack()?;
        if pack.anonymous_mode || pack.youth_mode {
            return Err("SMS Inbox is disabled in Anonymous / Youth Mode".to_string());
        }
        let dir = direction.trim().to_ascii_lowercase();
        if !matches!(dir.as_str(), "inbound" | "outbound") {
            return Err("direction must be inbound or outbound".to_string());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let (body_enc, stored_zk) = if let Some(env) = zk_envelope {
            if !is_valid_zk_envelope_format(env) {
                return Err("Invalid v3 zk_envelope".to_string());
            }
            (String::new(), Some(env.to_string()))
        } else if let Some(org_pk) = self.zk_org_pk()? {
            // Seal inbound webhook message with org_pk on the fly so managed host never stores plaintext
            let env = crypto_vault::zk_seal_envelope(&org_pk, &format!("sms_inbox.zk|{id}"), body)
                .map_err(|e| e.to_string())?;
            (String::new(), Some(env))
        } else {
            let enc = encrypt_field_aad(&self.master_key, &format!("sms_inbox.body_enc|{id}"), body)
                .map_err(|e| e.to_string())?;
            (enc, None)
        };
        self.with_tx(|tx| {
            tx.execute(
                "INSERT INTO sms_inbox (id, direction, thread_hash, body_enc, zk_envelope, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, dir, thread_hash.trim(), body_enc, stored_zk, now],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "INSERT INTO audit_log (event_type, detail, created_at) VALUES ('SMS_INBOX_MSG', ?1, ?2)",
                params![format!("actor={actor_id} dir={dir}"), now],
            )
            .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "id": id,
                "direction": dir,
                "thread_hash": thread_hash.trim(),
                "zk_envelope": stored_zk,
                "created_at": now
            }))
        })
    }

    pub fn list_sms_inbox(&self) -> Result<Vec<serde_json::Value>, String> {
        let c = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = c
            .prepare("SELECT id, direction, thread_hash, body_enc, zk_envelope, created_at FROM sms_inbox ORDER BY created_at DESC LIMIT 50")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                let id: String = r.get(0)?;
                let enc: String = r.get(3)?;
                let zk: Option<String> = r.get(4)?;
                let body = if zk.is_some() || enc.is_empty() || self.zk_mode {
                    None
                } else {
                    decrypt_field_aad(&self.master_key, &format!("sms_inbox.body_enc|{id}"), &enc).ok()
                };
                Ok(serde_json::json!({
                    "id": id,
                    "direction": r.get::<_, String>(1)?,
                    "thread_hash": r.get::<_, String>(2)?,
                    "body": body,
                    "zk_envelope": zk,
                    "created_at": r.get::<_, String>(5)?
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }
}
