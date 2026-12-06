use core_domain::{
    compass_bearing_label, estimate_walk_minutes, haversine_meters, CampaignSeed, LocalPack,
    MobiusLoop, StagingArea, Stance, WalkRoute,
};
use qrcode::{render::svg, EcLevel, QrCode};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const PRINT_CSS: &str = r#"
<style>
  @page { size: letter; margin: 0.55in; }
  * { box-sizing: border-box; }
  body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; color: #1b1a18; margin: 0 auto; max-width: 780px; padding: 20px; line-height: 1.5; font-size: 15px; }
  .toolbar { display: flex; justify-content: space-between; align-items: center; background: #f3efe8; padding: 10px 14px; border-radius: 10px; margin-bottom: 18px; }
  .print-btn { background: #b83a24; color: #fff; border: none; padding: 8px 16px; border-radius: 8px; font-weight: 700; cursor: pointer; font-size: 14px; }
  h1 { margin: 0 0 6px; font-size: 24px; }
  h2 { margin: 18px 0 8px; font-size: 16px; text-transform: uppercase; letter-spacing: 0.04em; border-bottom: 2px solid #1b1a18; padding-bottom: 4px; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .box { border: 1.5px solid #c7bfb3; border-radius: 8px; padding: 10px 12px; background: #faf8f4; }
  .box strong { display: block; font-size: 12px; text-transform: uppercase; color: #57534e; margin-bottom: 4px; }
  table { width: 100%; border-collapse: collapse; margin-top: 8px; }
  th, td { border: 1px solid #d6cfc4; padding: 8px 10px; text-align: left; font-size: 13.5px; }
  th { background: #f3efe8; font-size: 12px; text-transform: uppercase; }
  .warn { background: #fffbeb; border: 1px solid #f59e0b; padding: 8px 12px; border-radius: 8px; font-size: 13px; margin-top: 10px; }
  @media print { .toolbar { display: none; } body { padding: 0; } }
</style>
"#;

fn toolbar_html(title: &str) -> String {
    format!(
        r#"<div class="toolbar"><span><strong>Grassroots Organizing</strong> &bull; {}</span><button class="print-btn" id="printSheetBtn" type="button">Print / Save PDF</button></div><script src="/print.js" defer></script>"#,
        esc(title)
    )
}

/// Generates a real, ISO/IEC 18004 scannable QR code SVG representing the check-in URL.
pub fn render_qr_svg(url: &str, size_px: u32) -> String {
    match QrCode::with_error_correction_level(url.as_bytes(), EcLevel::M) {
        Ok(code) => code
            .render::<svg::Color<'_>>()
            .min_dimensions(size_px, size_px)
            .max_dimensions(size_px, size_px)
            .quiet_zone(true)
            .dark_color(svg::Color("#1b1a18"))
            .light_color(svg::Color("#ffffff"))
            .build(),
        Err(_) => format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{s}" height="{s}"><text x="8" y="24" font-size="12">QR unavailable</text></svg>"#,
            s = size_px
        ),
    }
}

/// Codex-inspired 1-page printable Grassroots Action Sheet populated from the active Mobius loop.
pub fn render_action_sheet_html(pack: &LocalPack, campaign: &CampaignSeed, loop_item: &MobiusLoop) -> String {
    format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Grassroots Action Sheet — {org}</title>{css}</head><body>
{bar}
<h1>Grassroots Action Sheet</h1>
<p style="margin:0 0 12px;color:#57534e;">Share only what partners need. Keep private contacts and Ring 3 strategy off this paper copy.</p>
<h2>01 &bull; Name the Change</h2>
<div class="grid">
  <div class="box"><strong>Group &amp; Place</strong>{org} &mdash; {place}</div>
  <div class="box"><strong>Decision Target</strong>{target}</div>
</div>
<div class="box" style="margin-top:10px;"><strong>What Change Do We Want?</strong>{goal}</div>

<h2>02 &bull; Current Mobius Loop (#{lnum}: {ltitle})</h2>
<div class="grid">
  <div class="box"><strong>Action Date &amp; Rhythm</strong>{adate} ({rhythm:?})</div>
  <div class="box"><strong>Current Evidence Stage</strong>Stage {stage_num}/5 ({stage:?})</div>
</div>
<div class="box" style="margin-top:10px;"><strong>One Shared Ask</strong>{ask}</div>

<h2>03 &bull; Share the Work</h2>
<div class="grid">
  <div class="box"><strong>Lead Owner &amp; Backup</strong>Owner: {owner} &bull; Backup: {backup}</div>
  <div class="box"><strong>Next Check-In / Handoff Notes</strong>&nbsp;<br>&nbsp;</div>
</div>

<h2>04 &bull; Report Back (Starts the Next Loop)</h2>
<table>
  <tr><th>What Happened? (Observed Proof)</th><th>Who Follows Up &amp; Date?</th></tr>
  <tr><td style="height:64px;">&nbsp;</td><td style="height:64px;">&nbsp;</td></tr>
</table>
</body></html>"#,
        css = PRINT_CSS,
        bar = toolbar_html("1-Page Grassroots Action Sheet"),
        org = esc(&pack.name),
        place = esc(&pack.place),
        target = esc(&campaign.target_name),
        goal = esc(&campaign.goal_sentence),
        lnum = loop_item.loop_number,
        ltitle = esc(&loop_item.title),
        adate = esc(&loop_item.action_date),
        rhythm = loop_item.rhythm,
        stage_num = loop_item.evidence_stage as u8,
        stage = loop_item.evidence_stage,
        ask = esc(&loop_item.ask),
        owner = esc(&loop_item.owner),
        backup = esc(&loop_item.backup),
    )
}

/// Large-print Bilingual Paper + QR Flyer bridging elders and smartphone users.
pub fn render_bilingual_qr_flyer_html(pack: &LocalPack, campaign: &CampaignSeed, checkin_url: &str) -> String {
    let qr = render_qr_svg(checkin_url, 170);
    let second_lang = pack.languages.get(1).map(|s| s.as_str()).unwrap_or("Español");
    format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Bilingual Paper + QR Flyer</title>{css}</head><body>
{bar}
<div style="border:3px solid #1b1a18;border-radius:14px;padding:22px;">
  <p style="margin:0;font-weight:800;color:#b83a24;text-transform:uppercase;letter-spacing:0.05em;">{org} &bull; {place}</p>
  <h1 style="font-size:28px;margin:6px 0 10px;">{title}</h1>
  <p style="font-size:18px;margin:0 0 16px;"><strong>Goal:</strong> {goal}</p>
  <div style="display:flex;gap:20px;align-items:center;flex-wrap:wrap;background:#faf8f4;padding:16px;border-radius:10px;border:1px solid #d6cfc4;">
    <div>{qr}</div>
    <div style="flex:1;min-width:220px;">
      <p style="margin:0 0 6px;font-size:17px;"><strong>Scan to Join in 10 Seconds (No App Needed)</strong></p>
      <p style="margin:0 0 6px;font-size:14px;color:#57534e;">Works offline &bull; Zero spam &bull; Nicknames welcome</p>
      <p style="margin:0;font-size:13px;"><code>{url}</code></p>
    </div>
  </div>
  <h2>{lang2} &bull; Resumen Rápido / En Kreyòl</h2>
  <p style="font-size:16px;">Únete / Patisipe: Escanea el código QR para confirmar tu asistencia, pedir transporte o ayudar en la próxima reunión de <strong>{org}</strong>.</p>
  <p style="font-size:14px;color:#57534e;"><strong>No smartphone?</strong> Write your first name/nickname on the paper sign-in sheet at the welcome table.</p>
</div>
</body></html>"#,
        css = PRINT_CSS,
        bar = toolbar_html("Bilingual Paper + QR Flyer"),
        org = esc(&pack.name),
        place = esc(&pack.place),
        title = esc(&campaign.title),
        goal = esc(&campaign.goal_sentence),
        qr = qr,
        url = esc(checkin_url),
        lang2 = esc(second_lang),
    )
}

/// Dummy-proof Arrow Walk Map printable sheet with mid-leg directional chevrons, Staging Area HQ, compass rose, and turn-by-turn cues.
pub fn render_walk_map_sheet_html(
    pack: &LocalPack,
    route: &WalkRoute,
    staging_areas: &[StagingArea],
) -> String {
    let mut rows = String::new();
    let mut svg_pts: Vec<(f64, f64, u32, String, Stance, f64, f64)> = Vec::new();
    let mut total_meters = 0.0_f64;

    let min_lat = route
        .stops
        .iter()
        .map(|s| s.lat)
        .chain(staging_areas.iter().map(|a| a.lat))
        .fold(f64::INFINITY, f64::min);
    let max_lat = route
        .stops
        .iter()
        .map(|s| s.lat)
        .chain(staging_areas.iter().map(|a| a.lat))
        .fold(f64::NEG_INFINITY, f64::max);
    let min_lng = route
        .stops
        .iter()
        .map(|s| s.lng)
        .chain(staging_areas.iter().map(|a| a.lng))
        .fold(f64::INFINITY, f64::min);
    let max_lng = route
        .stops
        .iter()
        .map(|s| s.lng)
        .chain(staging_areas.iter().map(|a| a.lng))
        .fold(f64::NEG_INFINITY, f64::max);
    let span_lat = (max_lat - min_lat).max(0.002);
    let span_lng = (max_lng - min_lng).max(0.002);

    if !route.stops.is_empty() {
        for (i, stop) in route.stops.iter().enumerate() {
            let x = 70.0 + ((stop.lng - min_lng) / span_lng) * 600.0;
            let y = 265.0 - ((stop.lat - min_lat) / span_lat) * 200.0;
            svg_pts.push((x, y, stop.order, stop.label.clone(), stop.stance, stop.lat, stop.lng));

            let cue = if i == 0 {
                "START HERE".to_string()
            } else {
                let prev = &route.stops[i - 1];
                let m = haversine_meters(prev.lat, prev.lng, stop.lat, stop.lng);
                total_meters += m;
                let dir = compass_bearing_label(prev.lat, prev.lng, stop.lat, stop.lng);
                let mins = estimate_walk_minutes(m);
                let miles = m / 1609.34;
                format!("#{} &rarr; #{}: Walk <strong>{}</strong> ~{:.2} mi ({} min)", prev.order, stop.order, dir, miles, mins)
            };

            rows.push_str(&format!(
                r##"<tr><td><strong>#{}</strong></td><td style="font-size:12.5px;">{}</td><td><strong>{}</strong><br><span style="color:#57534e;font-size:12px;">{}</span></td><td>[ ] With Us &nbsp; [ ] On Fence<br>[ ] Hard No &nbsp; [ ] Not Home</td><td>{}</td></tr>"##,
                stop.order,
                cue,
                esc(&stop.label),
                esc(&stop.address),
                esc(&stop.notes),
            ));
        }
    }

    let mut grid = String::new();
    for gx in (40..760).step_by(60) {
        grid.push_str(&format!(r##"<line x1="{gx}" y1="0" x2="{gx}" y2="320" stroke="#e5dfd5" stroke-width="1"/>"##));
    }
    for gy in (40..320).step_by(60) {
        grid.push_str(&format!(r##"<line x1="0" y1="{gy}" x2="760" y2="{gy}" stroke="#e5dfd5" stroke-width="1"/>"##));
    }

    let mut legs = String::new();
    for w in svg_pts.windows(2) {
        let (x1, y1, _, _, _, lat1, lng1) = w[0];
        let (x2, y2, _, _, _, lat2, lng2) = w[1];
        let mx = (x1 + x2) / 2.0;
        let my = (y1 + y2) / 2.0;
        let angle = (y2 - y1).atan2(x2 - x1).to_degrees();
        let m = haversine_meters(lat1, lng1, lat2, lng2);
        let dir = compass_bearing_label(lat1, lng1, lat2, lng2);
        let mins = estimate_walk_minutes(m);
        let miles = m / 1609.34;

        legs.push_str(&format!(
            r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#b83a24" stroke-width="4" stroke-dasharray="8,5"/>"##,
        ));
        // Bold directional chevron placed cleanly at the midpoint of the leg
        legs.push_str(&format!(
            r##"<g transform="translate({mx:.1},{my:.1}) rotate({angle:.1})"><polygon points="-8,-7 10,0 -8,7 -4,0" fill="#b83a24" stroke="#fff" stroke-width="1.2"/></g>"##,
        ));
        // Leg distance + time pill
        legs.push_str(&format!(
            r##"<rect x="{bx:.1}" y="{by:.1}" width="84" height="16" rx="8" fill="#fff" stroke="#c7bfb3"/><text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" fill="#1b1a18" font-size="9.5" font-weight="700">{miles:.1}mi · {mins}m {dir}</text>"##,
            bx = mx - 42.0,
            by = my + 10.0,
            ty = my + 21.0,
        ));
    }

    let mut pins = String::new();
    let total_stops = svg_pts.len();
    for (idx, (x, y, ord, lbl, stance, _, _)) in svg_pts.iter().enumerate() {
        let fill = match stance {
            Stance::WithUs => "#166534",
            Stance::OnTheFence => "#d97706",
            Stance::HardNo => "#991b1b",
        };
        if idx == 0 {
            pins.push_str(&format!(
                r##"<rect x="{sx:.1}" y="{sy:.1}" width="44" height="15" rx="4" fill="#166534"/><text x="{x:.1}" y="{st:.1}" text-anchor="middle" fill="#fff" font-size="9" font-weight="800">START</text>"##,
                sx = x - 22.0,
                sy = y - 33.0,
                st = y - 22.0,
            ));
        } else if idx + 1 == total_stops {
            pins.push_str(&format!(
                r##"<rect x="{sx:.1}" y="{sy:.1}" width="48" height="15" rx="4" fill="#1b1a18"/><text x="{x:.1}" y="{st:.1}" text-anchor="middle" fill="#fff" font-size="9" font-weight="800">FINISH</text>"##,
                sx = x - 24.0,
                sy = y - 33.0,
                st = y - 22.0,
            ));
        }
        pins.push_str(&format!(
            r##"<circle cx="{x:.1}" cy="{y:.1}" r="15" fill="{fill}" stroke="#fff" stroke-width="2.5"/><text x="{x:.1}" y="{ty:.1}" text-anchor="middle" fill="#fff" font-size="12.5" font-weight="800">{ord}</text><text x="{x:.1}" y="{ly:.1}" text-anchor="middle" fill="#1b1a18" font-size="11" font-weight="700">{lbl}</text>"##,
            ty = y + 4.5,
            ly = y + 29.0,
            ord = ord,
            lbl = esc(lbl),
        ));
    }

    let mut staging_pins = String::new();
    let mut staging_html = String::new();
    if !staging_areas.is_empty() {
        let mut items = String::new();
        for sa in staging_areas {
            if min_lat.is_finite() {
                let sx = 70.0 + ((sa.lng - min_lng) / span_lng) * 600.0;
                let sy = 265.0 - ((sa.lat - min_lat) / span_lat) * 200.0;
                staging_pins.push_str(&format!(
                    r##"<polygon points="{sx:.1},{top:.1} {right:.1},{sy:.1} {sx:.1},{bot:.1} {left:.1},{sy:.1}" fill="#6b21a8" stroke="#fff" stroke-width="2"/><text x="{sx:.1}" y="{lbl_y:.1}" text-anchor="middle" fill="#6b21a8" font-size="9.5" font-weight="800">STAGING: {name}</text>"##,
                    top = sy - 11.0,
                    right = sx + 11.0,
                    bot = sy + 11.0,
                    left = sx - 11.0,
                    lbl_y = sy - 15.0,
                    name = esc(&sa.name),
                ));
            }
            items.push_str(&format!(
                r##"<div><strong>{}</strong> ({}) &bull; Hours: {} &bull; Supplies: {} &bull; Captain: {}</div>"##,
                esc(&sa.name),
                esc(&sa.address),
                esc(&sa.hours),
                esc(&sa.supplies),
                esc(&sa.captain),
            ));
        }
        staging_html = format!(
            r##"<div class="box" style="border-color:#9333ea;background:#faf5ff;margin-bottom:12px;"><strong style="color:#6b21a8;">Staging Area HQ (Supply Pickup &amp; Sheet Return)</strong>{items}</div>"##
        );
    }

    let total_miles = total_meters / 1609.34;
    let total_mins = estimate_walk_minutes(total_meters);

    format!(
        r##"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Arrow Walk Map — {rtitle}</title>{css}</head><body>
{bar}
<h1>Arrow Walk Sheet: {rtitle}</h1>
<p style="margin:0 0 10px;color:#57534e;">{org} &bull; <strong>{stops_n} Stops</strong> &bull; ~<strong>{miles:.2} mi</strong> ({mins} min walk) &bull; {desc}</p>
{staging_html}
<svg viewBox="0 0 760 320" style="width:100%;height:auto;border:1.5px solid #c7bfb3;border-radius:10px;background:#faf8f4;margin-bottom:14px;">
  {grid}
  <g transform="translate(715,36)">
    <circle cx="0" cy="0" r="20" fill="#fff" stroke="#1b1a18" stroke-width="1.5"/>
    <text x="0" y="-8" text-anchor="middle" font-size="10" font-weight="800" fill="#b83a24">N</text>
    <text x="0" y="15" text-anchor="middle" font-size="8.5" font-weight="700" fill="#57534e">S</text>
    <text x="-12" y="3" text-anchor="middle" font-size="8.5" font-weight="700" fill="#57534e">W</text>
    <text x="12" y="3" text-anchor="middle" font-size="8.5" font-weight="700" fill="#57534e">E</text>
  </g>
  {legs}
  {staging_pins}
  {pins}
</svg>
<table>
  <tr><th>Stop</th><th>Turn-by-Turn Walk Cue</th><th>Location</th><th>Daily Scantron Tag</th><th>Field Notes</th></tr>
  {rows}
</table>
<div class="warn"><strong>End-of-Shift Handoff:</strong> Return this sheet or log tags in the app before <strong>9:00 PM</strong> so tomorrow's <em>On-the-Fence Queue</em> is ready at breakfast.</div>
</body></html>"##,
        css = PRINT_CSS,
        bar = toolbar_html("Dummy-Proof Arrow Walk Sheet"),
        rtitle = esc(&route.title),
        org = esc(&pack.name),
        stops_n = total_stops,
        miles = total_miles,
        mins = total_mins,
        desc = esc(&route.description),
        grid = grid,
        legs = legs,
        pins = pins,
        rows = rows,
    )
}

/// Summary metrics passed to the 1-click Anonymized Impact Report.
pub struct ImpactMetrics {
    pub total_participants: usize,
    pub repeat_participants: usize,
    pub total_hours: f32,
    pub testimonies_logged: usize,
    pub loops_completed: usize,
    pub avg_readiness: Option<f32>,
    pub on_the_fence_count: usize,
}

/// 1-click Anonymized Impact Report (zero minor PII, logged facts only).
pub fn render_impact_report_html(pack: &LocalPack, metrics: &ImpactMetrics) -> String {
    let civic_block = if pack.civic_credit_enabled {
        format!(
            r#"<div class="box"><strong>Civic Credit / Volunteer Hours Logged</strong>{:.1} logged hours across participants (anonymized)</div>"#,
            metrics.total_hours
        )
    } else {
        format!(
            r#"<div class="box"><strong>Volunteer Hours Logged</strong>{:.1} logged hours across shifts &amp; hearings</div>"#,
            metrics.total_hours
        )
    };

    let readiness_str = match metrics.avg_readiness {
        Some(r) => format!("{r:.1}/5.0 readiness"),
        None => "— (no pulses logged yet)".to_string(),
    };

    format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Impact Report — {org}</title>{css}</head><body>
{bar}
<h1>Anonymized Impact Report</h1>
<p style="margin:0 0 12px;color:#57534e;">{org} ({place}) &bull; Zero personal names or minor PII included</p>
<div class="grid">
  <div class="box"><strong>Participants Engaged</strong>{total} people ({repeat} returning)</div>
  <div class="box"><strong>Public Testimonies &amp; Loops</strong>{testimonies} spoken/filed &bull; {loops} Mobius loops completed</div>
  {civic}
  <div class="box"><strong>Avg Civic Readiness &amp; Persuasion Queue</strong>{ready} &bull; {fence} On-the-Fence follow-ups active</div>
</div>
<h2>Local Targets &amp; Community Contacts</h2>
<p style="font-size:13.5px;color:#57534e;">Last reviewed {vdate} by {vby}.</p>
</body></html>"#,
        css = PRINT_CSS,
        bar = toolbar_html("1-Click Anonymized Impact Report"),
        org = esc(&pack.name),
        place = esc(&pack.place),
        total = metrics.total_participants,
        repeat = metrics.repeat_participants,
        testimonies = metrics.testimonies_logged,
        loops = metrics.loops_completed,
        civic = civic_block,
        ready = esc(&readiness_str),
        fence = metrics.on_the_fence_count,
        vdate = esc(&pack.last_verified_at),
        vby = esc(&pack.verified_by),
    )
}

/// Single row in a printable Clerk Petition Signature Packet.
pub struct PetitionPacketRow {
    pub display_name: String,
    pub zip_or_district: String,
    pub comment_text: String,
    pub signed_at: String,
}

/// Renders a clean, printable Clerk Signature Packet for handing directly to a public board or town clerk.
pub fn render_petition_packet_html(
    pack: &LocalPack,
    title: &str,
    target_name: &str,
    demand_body: &str,
    total_signatures: usize,
    rows: &[PetitionPacketRow],
) -> String {
    let mut trs = String::new();
    for (idx, r) in rows.iter().enumerate() {
        trs.push_str(&format!(
            "<tr><td>{}</td><td><strong>{}</strong></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            idx + 1,
            esc(&r.display_name),
            esc(&r.zip_or_district),
            esc(&r.comment_text),
            esc(&r.signed_at),
        ));
    }
    if trs.is_empty() {
        trs.push_str("<tr><td colspan=\"5\">No signatures recorded yet.</td></tr>");
    }
    format!(
        r##"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Petition Packet — {title}</title>{css}</head><body>
{bar}
<h1>Community Petition Packet: {title}</h1>
<p style="margin:0 0 10px;color:#57534e;">Delivered by <strong>{org}</strong> ({place}) &bull; Target: <strong>{target}</strong> &bull; Total Signatures: <strong>{total}</strong></p>
<div class="box"><strong>Petition Demand:</strong><p style="margin:6px 0 0;">{demand}</p></div>
<table style="margin-top:14px;">
  <tr><th>#</th><th>Signer / Codename</th><th>Neighborhood / ZIP</th><th>Personal Note</th><th>Date</th></tr>
  {trs}
</table>
<div class="warn" style="margin-top:14px;"><strong>Privacy Notice:</strong> Contact details (email/phone) are never printed on public Clerk packets. Zero data was pooled or shared with any outside platform.</div>
</body></html>"##,
        css = PRINT_CSS,
        bar = toolbar_html("Clerk Petition Signature Packet"),
        title = esc(title),
        org = esc(&pack.name),
        place = esc(&pack.place),
        target = esc(target_name),
        total = total_signatures,
        demand = esc(demand_body),
        trs = trs,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_domain::{EvidenceStage, LoopRhythm, OrgMode, Stance, TargetKind, WalkStop};

    #[test]
    fn impact_report_never_claims_tax_deductible_when_ein_unverified() {
        let pack = LocalPack {
            id: "test".into(),
            name: "Test Charity".into(),
            place: "Anytown, USA".into(),
            tagline: "".into(),
            org_mode: OrgMode::Charity501c3,
            anonymous_mode: false,
            youth_mode: true,
            civic_credit_enabled: true,
            languages: vec!["English".into()],
            donate_url: "https://zeffy.com".into(),
            ein_verified: false,
            map_center_lat: 40.7,
            map_center_lng: -73.6,
            map_zoom: 12,
            last_verified_at: "2026-12-05".into(),
            verified_by: "Founder".into(),
            targets: vec![],
            districts: vec![],
            staging_areas: vec![],
            public_safety_feeds: vec![],
            pods: vec![],
            verified_allies: vec![],
            sample_campaigns: vec![],
            sample_walk_routes: vec![],
            sample_people: vec![],
            sample_briefs: vec![],
        };
        let html = render_impact_report_html(
            &pack,
            &ImpactMetrics {
                total_participants: 12,
                repeat_participants: 5,
                total_hours: 30.0,
                testimonies_logged: 3,
                loops_completed: 2,
                avg_readiness: None,
                on_the_fence_count: 4,
            },
        );
        assert!(html.contains("no pulses logged yet"));
        assert!(!html.contains("4.2/5.0"));
        assert!(!html.contains("501(c)(3)"));
        assert!(!html.contains("tax-deductible"));
        assert!(!html.contains("onclick="));
    }

    #[test]
    fn walk_map_sheet_renders_arrows_and_scantron_boxes() {
        let pack = LocalPack {
            id: "la".into(),
            name: "Save LA Seals".into(),
            place: "Santa Monica, CA".into(),
            tagline: "".into(),
            org_mode: OrgMode::Charity501c3,
            anonymous_mode: false,
            youth_mode: false,
            civic_credit_enabled: false,
            languages: vec!["English".into(), "Español".into()],
            donate_url: "".into(),
            ein_verified: true,
            map_center_lat: 34.01,
            map_center_lng: -118.49,
            map_zoom: 13,
            last_verified_at: "2026-12-05".into(),
            verified_by: "Lead".into(),
            targets: vec![],
            districts: vec![],
            staging_areas: vec![],
            public_safety_feeds: vec![],
            pods: vec![],
            verified_allies: vec![],
            sample_campaigns: vec![CampaignSeed {
                id: "c1".into(),
                title: "Protect Haul-Out".into(),
                place: "Santa Monica".into(),
                target_name: "Coastal Commission".into(),
                target_kind: TargetKind::AgencyCommission,
                goal_sentence: "Close cove during pupping".into(),
                shared_coalition_id: None,
                active_loop_title: "Surf shop cards".into(),
                active_loop_rhythm: LoopRhythm::Steady,
                active_loop_date: "2026-12-12".into(),
                active_ask: "Display reporting card".into(),
                owner: "Sam".into(),
                backup: "Lee".into(),
                evidence_stage: EvidenceStage::Submitted,
            }],
            sample_walk_routes: vec![],
            sample_people: vec![],
            sample_briefs: vec![],
        };
        let route = WalkRoute {
            id: "r1".into(),
            title: "Pier Strip".into(),
            description: "Ask surf shops".into(),
            stops: vec![
                WalkStop {
                    id: "s1".into(),
                    order: 1,
                    label: "Pier Surf".into(),
                    address: "100 Pier Ave".into(),
                    lat: 34.010,
                    lng: -118.496,
                    stance: Stance::WithUs,
                    notes: "Friendly".into(),
                },
                WalkStop {
                    id: "s2".into(),
                    order: 2,
                    label: "Cove Bait".into(),
                    address: "200 Ocean Ave".into(),
                    lat: 34.015,
                    lng: -118.491,
                    stance: Stance::OnTheFence,
                    notes: "Follow up Tuesday".into(),
                },
            ],
        };
        let html = render_walk_map_sheet_html(&pack, &route, &[]);
        assert!(html.contains("Pier Surf"));
        assert!(html.contains("[ ] On Fence"));
        assert!(html.contains("START"));
        assert!(html.contains("FINISH"));
        assert!(html.contains("Turn-by-Turn Walk Cue"));
    }
}
