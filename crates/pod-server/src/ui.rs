/// Self-contained offline-capable PWA HTML + CSS + Vanilla JS (zero third-party CDNs or tracking SDKs).
pub const INDEX_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <meta name="theme-color" content="#b83a24" />
  <link rel="manifest" href="/manifest.json" />
  <title>Grassroots Organizing — Local-First Action Workbench</title>
  <style>
    :root {
      --bg: #faf8f4;
      --surface: #ffffff;
      --soft: #f3efe8;
      --ink: #1b1a18;
      --muted: #57534e;
      --border: #e5dfd5;
      --accent: #b83a24;
      --accent-dark: #8c2817;
      --green: #166534;
      --green-bg: #ecfdf3;
      --amber: #b45309;
      --amber-bg: #fffbeb;
      --red: #991b1b;
      --red-bg: #fef2f2;
      --purple: #6b21a8;
      --purple-bg: #faf5ff;
      --radius: 14px;
    }
    * { box-sizing: border-box; }
    html { font-size: 16px; -webkit-text-size-adjust: 100%; }
    body {
      margin: 0;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: var(--bg);
      color: var(--ink);
      line-height: 1.55;
      overflow-x: hidden;
      padding-top: env(safe-area-inset-top);
      padding-bottom: env(safe-area-inset-bottom);
      accent-color: var(--accent);
    }
    ::selection { background: rgba(184, 58, 36, 0.16); color: var(--ink); }
    :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    button, select, input, textarea { transition: background-color 150ms ease, border-color 150ms ease, transform 120ms ease; }
    button:active:not(:disabled) { transform: translateY(1px); }
    @media (prefers-reduced-motion: reduce) {
      *, *::before, *::after { transition: none !important; animation: none !important; }
    }
    header.topbar {
      background: #1b1a18;
      color: #faf8f4;
      padding: 12px 18px;
      border-bottom: 3px solid var(--accent);
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
      align-items: center;
      justify-content: space-between;
    }
    .brand { display: flex; flex-direction: column; }
    .brand strong { font-size: 1.08rem; letter-spacing: -0.01em; }
    .brand span { font-size: 0.78rem; color: #d6d3d1; }
    .controls { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
    select, button.ctrl-btn {
      font-family: inherit;
      font-size: 0.84rem;
      padding: 7px 11px;
      border-radius: 9px;
      border: 1px solid #44403c;
      background: #292524;
      color: #faf8f4;
      cursor: pointer;
    }
    .pill {
      font-size: 0.76rem;
      font-weight: 700;
      padding: 4px 10px;
      border-radius: 999px;
      background: #292524;
      border: 1px solid #44403c;
    }
    .pill.offline { background: var(--amber-bg); color: var(--amber); border-color: #f59e0b; }
    .pill.c3 { background: var(--green-bg); color: var(--green); border-color: #86efac; }
    .pill.club { background: var(--purple-bg); color: var(--purple); border-color: #d8b4fe; }

    nav.tabs {
      display: flex;
      gap: 6px;
      overflow-x: auto;
      padding: 10px 18px;
      background: var(--soft);
      border-bottom: 1px solid var(--border);
      position: sticky;
      top: 0;
      z-index: 40;
    }
    nav.tabs button {
      border: 1px solid transparent;
      background: transparent;
      color: var(--ink);
      padding: 8px 13px;
      border-radius: 999px;
      font-weight: 700;
      font-size: 0.85rem;
      white-space: nowrap;
      cursor: pointer;
    }
    nav.tabs button.active { background: var(--ink); color: #fff; }
    nav.tabs button:hover:not(.active) { background: #e8e2d7; }

    main { max-width: 1120px; margin: 0 auto; padding: 20px 18px 80px; }
    .tab-pane { display: none; }
    .tab-pane.active { display: block; }

    .grid-2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 16px; margin-bottom: 16px; }
    .card {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: var(--radius);
      padding: 18px 20px;
      margin-bottom: 16px;
      box-shadow: 0 2px 10px rgba(0,0,0,0.04);
    }
    .card.urgent { background: var(--red-bg); border-color: #fca5a5; border-left: 6px solid var(--red); }
    .card.purple { background: var(--purple-bg); border-color: #d8b4fe; border-left: 6px solid var(--purple); }
    .card.warn { background: var(--amber-bg); border-color: #fcd34d; }
    .card h2, .card h3 { margin: 0 0 8px; }

    .btn {
      border: none;
      background: var(--accent);
      color: #fff;
      padding: 9px 15px;
      border-radius: 9px;
      font-weight: 700;
      font-size: 0.88rem;
      cursor: pointer;
    }
    .btn:hover { background: var(--accent-dark); }
    .btn.sec { background: var(--ink); }
    .btn.soft { background: var(--soft); color: var(--ink); border: 1px solid var(--border); }
    .btn.green { background: var(--green); }
    .btn.amber { background: var(--amber); }
    .btn.red { background: var(--red); }

    input, textarea, select.field {
      width: 100%;
      padding: 10px 12px;
      border: 1px solid var(--border);
      border-radius: 9px;
      font-family: inherit;
      font-size: 0.94rem;
      margin: 4px 0 10px;
      background: #fff;
      color: var(--ink);
    }
    label.lbl { font-weight: 700; font-size: 0.85rem; color: var(--muted); display: block; margin-top: 6px; }

    /* Interactive Map Canvas */
    .map-shell {
      position: relative;
      width: 100%;
      height: 430px;
      border-radius: 14px;
      border: 2px solid var(--border);
      overflow: hidden;
      background: #e9e5dc;
      user-select: none;
      touch-action: none;
      margin-bottom: 14px;
    }
    .map-layer {
      position: absolute;
      inset: 0;
      cursor: grab;
    }
    .map-layer.adding { cursor: crosshair; }
    .map-layer:active { cursor: grabbing; }
    .map-hud {
      position: absolute;
      top: 10px;
      left: 10px;
      z-index: 10;
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }
    .map-hud button {
      background: rgba(27,26,24,0.9);
      color: #fff;
      border: 1px solid rgba(255,255,255,0.2);
      padding: 6px 11px;
      border-radius: 8px;
      font-weight: 700;
      font-size: 0.8rem;
      cursor: pointer;
    }
    .map-hud button.on { background: var(--accent); border-color: var(--accent); }
    .map-legend {
      position: absolute;
      bottom: 10px;
      left: 10px;
      z-index: 10;
      background: rgba(255,255,255,0.93);
      padding: 6px 11px;
      border-radius: 8px;
      font-size: 0.78rem;
      border: 1px solid var(--border);
    }

    /* Teleprompter */
    .teleprompter-box {
      background: #111110;
      color: #faf8f4;
      border-radius: 14px;
      padding: 22px;
      margin-top: 12px;
    }
    .tele-text {
      font-size: 26px;
      line-height: 1.45;
      font-weight: 600;
      margin: 14px 0;
      min-height: 120px;
    }
    .timer-bar-wrap { height: 14px; background: #292524; border-radius: 999px; overflow: hidden; }
    .timer-bar { height: 100%; width: 100%; background: #22c55e; transition: width 0.4s linear, background 0.3s; }

    /* Ring 3 Watermark + Hold to View */
    .brief-box {
      position: relative;
      border: 2px dashed var(--purple);
      border-radius: 12px;
      padding: 18px;
      background: #fff;
      overflow: hidden;
      margin-top: 10px;
    }
    .brief-blur { filter: blur(8px); transition: filter 0.15s; user-select: none; }
    .brief-box.revealed .brief-blur { filter: none; }
    .watermark {
      position: absolute;
      inset: 0;
      pointer-events: none;
      display: flex;
      align-items: center;
      justify-content: center;
      transform: rotate(-18deg);
      font-size: 1.05rem;
      font-weight: 800;
      color: rgba(184, 58, 36, 0.16);
      text-align: center;
    }

    .badge { display: inline-block; padding: 3px 8px; border-radius: 999px; font-size: 0.74rem; font-weight: 700; text-transform: uppercase; }
    .b-with { background: var(--green-bg); color: var(--green); }
    .b-fence { background: var(--amber-bg); color: var(--amber); }
    .b-no { background: var(--red-bg); color: var(--red); }
    .row-item {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: center;
      gap: 10px;
      padding: 10px 0;
      border-bottom: 1px solid var(--border);
    }
    .row-item:last-child { border-bottom: none; }
    .small { font-size: 0.85rem; color: var(--muted); }
    .kpi-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 12px; margin-bottom: 16px; }
    .kpi-card { background: var(--surface); border: 1px solid var(--border); border-radius: 12px; padding: 13px 15px; box-shadow: 0 2px 8px rgba(0,0,0,0.03); }
    .kpi-label { font-size: 0.72rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; color: var(--muted); }
    .kpi-val { font-size: 1.55rem; font-weight: 800; margin: 3px 0 2px; line-height: 1.15; }
    .kpi-sub { font-size: 0.78rem; color: var(--muted); }
    .stance-bar { display: flex; height: 10px; border-radius: 999px; overflow: hidden; background: var(--soft); margin-top: 8px; }
    .org-tier { border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; background: var(--soft); }
    .org-tier.r4 { border-color: #d8b4fe; background: var(--purple-bg); }
    .org-tier.r3 { border-color: #86efac; background: var(--green-bg); }
    .org-tier.r2 { border-color: #fcd34d; background: var(--amber-bg); }
    .org-connector { width: 2px; height: 12px; background: var(--border); margin: 0 auto; }
    .org-nodes { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; }
    .org-node { background: #fff; border: 1px solid var(--border); border-radius: 8px; padding: 5px 8px; font-size: 0.78rem; display: flex; align-items: center; gap: 6px; }

    .mobile-menu-btn { display: none; }
    .mobile-bottom-nav { display: none; }

    @media (pointer: coarse), (max-width: 767px) {
      .btn, button.ctrl-btn, nav.tabs button, .map-hud button {
        min-height: 44px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
      }
      input, textarea, select, select.field {
        min-height: 44px;
        font-size: 16px;
      }
      header.topbar { padding: 10px 14px; }
      .brand { flex: 1; min-width: 0; }
      .brand span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .mobile-menu-btn { display: inline-flex; }
      .controls {
        display: none;
        width: 100%;
        padding-top: 8px;
        border-top: 1px solid #3f3b37;
      }
      .controls.open {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 8px;
      }
      .controls.open #packSelect { grid-column: 1 / -1; width: 100%; }
      nav.tabs {
        padding: 8px 12px;
        -webkit-overflow-scrolling: touch;
        scrollbar-width: none;
      }
      nav.tabs::-webkit-scrollbar { display: none; }
      main { padding: 14px 12px calc(92px + env(safe-area-inset-bottom)); }
      .grid-2 { grid-template-columns: 1fr; gap: 12px; }
      .kpi-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
      .card { padding: 14px 15px; border-radius: 12px; margin-bottom: 12px; }
      .map-shell { height: clamp(280px, 48vh, 420px); }
      .tele-text { font-size: clamp(20px, 5.5vw, 26px); }
      #inviteModal, #aiOptInModal, #anonModeModal {
        align-items: flex-end !important;
        padding: 0 !important;
      }
      #inviteModal > .card, #aiOptInModal > .card, #anonModeModal > .card {
        border-radius: 18px 18px 0 0;
        max-height: 88vh;
        overflow-y: auto;
        padding-bottom: calc(18px + env(safe-area-inset-bottom));
      }
      .mobile-bottom-nav {
        display: grid;
        grid-template-columns: repeat(5, minmax(0, 1fr));
        position: fixed;
        left: 0;
        right: 0;
        bottom: 0;
        z-index: 90;
        background: #1b1a18;
        border-top: 2px solid var(--accent);
        padding: 6px 4px calc(6px + env(safe-area-inset-bottom));
        gap: 2px;
      }
      .mobile-bottom-nav button {
        border: none;
        background: transparent;
        color: #d6d3d1;
        font-family: inherit;
        font-size: 0.72rem;
        font-weight: 700;
        min-height: 44px;
        border-radius: 8px;
        cursor: pointer;
        padding: 4px 2px;
      }
      .mobile-bottom-nav button.active {
        background: #292524;
        color: #ffffff;
        box-shadow: inset 0 -2px 0 var(--accent);
      }
    }
  </style>
</head>
<body>

<header class="topbar">
  <div class="brand">
    <strong>Grassroots Organizing</strong>
    <span id="orgSubtitle">Loading Local Pack...</span>
  </div>
  <button class="ctrl-btn mobile-menu-btn" id="mobileMenuBtn" aria-expanded="false" aria-controls="topbarControls">Menu</button>
  <div class="controls" id="topbarControls">
    <select id="packSelect" aria-label="Switch Local Pack">
      <option value="hempstead-ny">Client #1: From Protest to Policy (Hempstead, NY)</option>
      <option value="la-seals-demo">National Demo: Save LA Seals (Santa Monica, CA)</option>
      <option value="club-demo">National Demo: Maple County Local Club</option>
    </select>
    <select id="ringPreview" aria-label="Preview Trust Ring" style="display:none;">
      <option value="4">Viewing as: Ring 4 Steward</option>
      <option value="3">Viewing as: Ring 3 Core (Native App)</option>
      <option value="2">Viewing as: Ring 2 Vouched Volunteer</option>
      <option value="1">Viewing as: Ring 1 Public Stranger</option>
    </select>
    <button class="ctrl-btn" id="inviteSignInBtn">Sign In (Invite)</button>
    <button class="ctrl-btn" id="anonModeBtn" title="Org Starting Setting: Standard vs Anonymous Mode">Identity: Standard</button>
    <button class="ctrl-btn" id="offlineToggleBtn" title="Simulate lost Wi-Fi / cell signal">Go Offline (Test)</button>
    <button class="ctrl-btn" id="aiOptInBtn" title="Optional Offline Helper Settings (OFF by default)">Helper: OFF</button>
    <span id="queueBadge" class="pill" style="display:none;">0 queued</span>
    <button class="ctrl-btn" id="cleanSignoutBtn">Clean Sign-Out</button>
  </div>
</header>

<div id="demoModeBanner" style="display:none;background:#991b1b;color:#fff;padding:8px 18px;font-weight:700;font-size:0.85rem;text-align:center;">
  LOCAL DEMO MODE ACTIVE — Ring switcher enabled for testing on this computer only. Do not enter real people's private data.
</div>

<div id="inviteModal" style="display:none;position:fixed;inset:0;background:rgba(27,26,24,0.65);z-index:110;align-items:center;justify-content:center;padding:16px;">
  <div class="card" style="max-width:460px;width:100%;margin:0;">
    <h2 style="margin-top:0;">Sign In With One-Time Invite</h2>
    <p class="small">Paste your 10-minute single-use invite token (or the console bootstrap invite on first setup).</p>
    <label class="lbl">Invite Token</label>
    <input id="invTokenInput" placeholder="v1|..." />
    <label class="lbl">Display Handle (codename auto-assigned in Anonymous/Youth Mode)</label>
    <input id="invHandleInput" placeholder="e.g. Oak-482" />
    <label class="lbl">District / Zone</label>
    <input id="invDistrictInput" placeholder="e.g. District 1" value="District 1" />
    <p id="invErrMsg" class="small" style="color:var(--red);margin:4px 0;"></p>
    <div style="display:flex;gap:8px;justify-content:flex-end;margin-top:8px;">
      <button class="btn" id="redeemInviteBtn">Sign In</button>
      <button class="btn soft" id="inviteCloseBtn">Close</button>
    </div>
  </div>
</div>

<div id="aiOptInModal" style="display:none;position:fixed;inset:0;background:rgba(27,26,24,0.65);z-index:100;align-items:center;justify-content:center;padding:16px;">
  <div class="card" style="max-width:480px;width:100%;margin:0;">
    <h2 style="margin-top:0;">Optional Offline Helper (OFF by Default)</h2>
    <p class="small">Zero AI is installed or running by default. Maps, walk sheets, staging areas, QR check-in, speech timer, and Ring 3 security all work 100% without it.</p>
    <div style="background:var(--soft);padding:12px;border-radius:10px;margin:12px 0;">
      <label style="display:flex;align-items:center;gap:8px;font-weight:700;cursor:pointer;">
        <input type="checkbox" id="aiOrgAllowToggle" style="width:auto;margin:0;" checked />
        Level 1 — Group Policy: Allow optional offline helper for this group
      </label>
      <p class="small" style="margin:6px 0 0;">If unchecked by a Steward, the optional helper stays hidden for every member.</p>
    </div>
    <div style="background:var(--purple-bg);border:1px solid #d8b4fe;padding:12px;border-radius:10px;margin:12px 0;">
      <strong>Level 2 — Personal Device Switch</strong>
      <p id="aiOptInStatus" class="small" style="margin:6px 0 10px;"></p>
      <button class="btn" id="aiUserOptInBtn" style="width:100%;">Enable / Download Optional Helper (Local Only)</button>
    </div>
    <div style="display:flex;justify-content:flex-end;">
      <button class="btn soft" id="aiOptInCloseBtn">Close</button>
    </div>
  </div>
</div>

<div id="anonModeModal" style="display:none;position:fixed;inset:0;background:rgba(27,26,24,0.65);z-index:100;align-items:center;justify-content:center;padding:16px;">
  <div class="card" style="max-width:540px;width:100%;margin:0;">
    <h2 style="margin-top:0;">Org Starting Setting: Identity &amp; Anonymity</h2>
    <p class="small">Choose how your group handles member identity from day one.</p>
    <div style="background:var(--soft);padding:12px;border-radius:10px;margin:10px 0;">
      <strong>Standard Mode</strong>
      <p class="small" style="margin:4px 0 0;">Optional encrypted phone/email (hidden from Ring 1 &amp; 2, visible only to Ring 3/4 Stewards).</p>
    </div>
    <div style="background:var(--purple-bg);border:1px solid #d8b4fe;padding:12px;border-radius:10px;margin:10px 0;">
      <strong>Anonymous Codename Mode</strong>
      <p class="small" style="margin:4px 0 0;">Server assigns random codenames automatically. No phone numbers or emails are accepted, and enabling this mode scrubs stored contacts and old handles. Sign-in is by one-time invite.</p>
    </div>
    <p id="anonModeStatus" class="small" style="font-weight:700;margin:10px 0;"></p>
    <div style="display:flex;gap:8px;justify-content:space-between;flex-wrap:wrap;">
      <button class="btn" id="toggleAnonModeBtn">Switch to 100% Anonymous Mode</button>
      <button class="btn soft" id="anonModeCloseBtn">Close</button>
    </div>
  </div>
</div>

<nav class="tabs" id="tabNav">
  <button class="active" data-tab="org-dash" id="orgDashTabBtn">Org Dashboard</button>
  <button data-tab="mobius">1. Möbius Board</button>
  <button data-tab="checkin">2. QR Check-In &amp; Rides</button>
  <button data-tab="actions">2b. Petitions &amp; Shifts</button>
  <button data-tab="fence">3. On-the-Fence Queue</button>
  <button data-tab="maps">4. Interactive Map &amp; Walk Arrows</button>
  <button data-tab="speak">5. Speak-Up Teleprompter</button>
  <button data-tab="vault">6. Ring 3 Vault &amp; Anti-Spy</button>
  <button data-tab="pulse">7. Pulse &amp; Reports</button>
  <button data-tab="ai" id="aiTabBtn" style="display:none;">8. Optional Offline Helper</button>
  <button type="button" id="langToggleBtn" style="margin-left:auto;background:#e2e8f0;color:#141923;border-radius:8px;padding:6px 10px;font-weight:700;">EN / ES</button>
</nav>

<div id="liveAlertsBar" style="display:none;background:#fffbeb;border-bottom:2px solid #f59e0b;padding:10px 18px;"></div>

<main>
  <!-- ORG COMMAND DASHBOARD (RING 3/4 STEWARD HOME) -->
  <section id="tab-org-dash" class="tab-pane active">
    <div id="orgDashLocked" class="card warn" style="display:none;">
      <h3>Org Command Dashboard Locked</h3>
      <p>You are previewing <strong>Ring 1 or Ring 2</strong>. Switch the top-right preview selector to <strong>Ring 3 Core</strong> or <strong>Ring 4 Steward</strong> to view the organization command center.</p>
    </div>

    <div id="orgDashContent">
      <div class="card purple">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;">
          <div>
            <h2 id="dashOrgTitle" style="margin:0;">Org Command Center</h2>
            <p id="dashOrgSub" class="small" style="margin:2px 0 0;"></p>
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            <button class="btn red" id="dashRailroadBtn">24h Railroad Alert</button>
            <button class="btn" id="dashInviteBtn">Create 10-Min Invite</button>
            <button class="btn sec" id="dashAnonBtn">Identity Mode</button>
            <button class="btn soft" id="dashAiBtn">Optional Helper</button>
            <a class="btn soft" href="/print/impact-report" target="_blank" style="text-decoration:none;">Impact Report</a>
            <a class="btn soft" href="/print/walk-map" target="_blank" style="text-decoration:none;">Arrow Walk Sheet</a>
          </div>
        </div>
        <div id="dashInviteOut" class="small" style="margin-top:8px;font-weight:700;color:var(--purple);"></div>
      </div>

      <div class="kpi-grid" id="dashKpiGrid"></div>

      <div class="grid-2">
        <div class="card">
          <h3 style="margin-top:0;">Visual Org Chart (4 Trust Rings)</h3>
          <p class="small" style="margin-top:0;">Promote or demote members across rings right from the chart.</p>
          <div id="dashOrgChart"></div>
        </div>

        <div class="card">
          <h3 style="margin-top:0;">Organization Pod List</h3>
          <div id="dashPodList"></div>
          <hr style="border:none;border-top:1px solid #e5dfd5;margin:12px 0;">
          <h4 style="margin:0 0 6px;font-size:0.9rem;">+ Launch New Pod</h4>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input id="podName" placeholder="Pod name (e.g. Freeport Youth Pod)" style="flex:1.2;min-width:140px;margin:0;" />
            <input id="podFocus" placeholder="Focus area" style="flex:1;min-width:120px;margin:0;" />
            <input id="podLead" placeholder="Lead" style="flex:0.8;min-width:100px;margin:0;" />
            <select id="podHosting" class="field" style="width:auto;margin:0;">
              <option value="Self-Hosted Free">Self-Hosted Free</option>
              <option value="Managed Pod ($19/mo)">Managed Pod ($19/mo)</option>
            </select>
            <button class="btn sec" id="addPodBtn">Add Pod</button>
          </div>
        </div>
      </div>

      <div class="card purple" id="dashLeaderHuddleCard">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <h3 style="margin:0;">Private Leaders-Only Huddle (Org Leader &amp; Pod Leaders)</h3>
            <p class="small" style="margin:2px 0 0;">Encrypted at rest &bull; Strictly hidden from Ring 1 &amp; Ring 2 members.</p>
          </div>
          <span class="badge b-with">Ring 3/4 Leaders Only</span>
        </div>
        <div id="dashLeaderHuddleList" style="margin:10px 0;"></div>
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
          <select id="huddleSenderSel" class="field" style="width:auto;min-width:220px;margin:0;"></select>
          <input id="huddleMsgInput" placeholder="Coordinate privately with Pod Leaders &amp; Org Leader..." style="flex:1;min-width:220px;margin:0;" />
          <button class="btn" id="sendHuddleBtn">Send to Leaders Only</button>
        </div>
      </div>

      <div class="card" id="dashMarketingCard">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <h3 style="margin:0;">Campaigns &amp; Grassroots Marketing Hub</h3>
            <p class="small" style="margin:2px 0 0;">Launch campaigns, track QR channels, share Bring-3 friend links, and A/B test pitches.</p>
          </div>
          <a class="btn soft" href="/print/flyer" target="_blank" style="text-decoration:none;font-size:0.8rem;">Open Bilingual QR Flyer</a>
        </div>

        <div id="dashCampaignsList" style="margin:10px 0;"></div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:6px;">
          <input id="campTitle" placeholder="New Campaign Title" style="flex:1.2;min-width:150px;margin:0;" />
          <input id="campTarget" placeholder="Target (e.g. Town Board)" style="flex:1;min-width:130px;margin:0;" />
          <select id="campKind" class="field" style="width:auto;margin:0;">
            <option value="public_board">Public Board</option>
            <option value="school_board">School Board</option>
            <option value="agency_commission">Agency / Commission</option>
            <option value="ballot_measure">Ballot Measure</option>
          </select>
          <select id="campAnonLock" class="field" style="width:auto;margin:0;">
            <option value="false">Standard Identity</option>
            <option value="true">Locked 100% Anonymous</option>
          </select>
          <input id="campGoal" placeholder="1-sentence clear goal" style="flex:1.5;min-width:180px;margin:0;" />
          <button class="btn sec" id="addCampBtn">+ Launch Campaign</button>
        </div>
        <p id="campErrMsg" class="small" style="color:var(--red);margin:0 0 10px;"></p>

        <div class="grid-2" style="margin-bottom:0;">
          <div class="card soft" style="margin-bottom:0;">
            <h4 style="margin:0 0 6px;">#1 QR Channel Tracking</h4>
            <div id="dashQrChannels"></div>
            <hr style="border:none;border-top:1px solid #e5dfd5;margin:10px 0;">
            <h4 style="margin:0 0 6px;">#2 &ldquo;Bring 3 Neighbors&rdquo; Friend Link</h4>
            <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
              <select id="bring3Sel" class="field" style="flex:1;margin:0;"></select>
              <button class="btn soft" id="copyBring3Btn" style="padding:6px 10px;font-size:0.78rem;">Copy Link</button>
              <button class="btn green" id="bumpBring3Btn" style="padding:6px 10px;font-size:0.78rem;">+1 Friend RSVP</button>
            </div>
            <div id="bring3Link" class="small" style="margin-top:5px;word-break:break-all;color:var(--purple);font-weight:700;"></div>
          </div>

          <div class="card soft" style="margin-bottom:0;">
            <h4 style="margin:0 0 6px;">#3 A/B Door &amp; Flyer Pitch Test</h4>
            <div id="dashAbPitches"></div>
            <hr style="border:none;border-top:1px solid #e5dfd5;margin:10px 0;">
            <h4 style="margin:0 0 6px;">#4 1-Click Share Kit (Text &amp; Social)</h4>
            <textarea id="shareTextDraft" rows="2" style="font-size:0.82rem;margin:0 0 6px;"></textarea>
            <div style="display:flex;gap:6px;margin-bottom:8px;">
              <button class="btn soft" id="copyTextShareBtn" style="padding:5px 10px;font-size:0.78rem;">Copy 3-Line Text</button>
            </div>
            <textarea id="shareSocialDraft" rows="2" style="font-size:0.82rem;margin:0 0 6px;"></textarea>
            <button class="btn soft" id="copySocialShareBtn" style="padding:5px 10px;font-size:0.78rem;">Copy Social Caption</button>
          </div>
        </div>
      </div>

      <div class="card" id="dashNewsRadarCard">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <h3 style="margin:0;">AI Issue News Radar (Local &amp; National)</h3>
            <p class="small" style="margin:2px 0 0;">Scans local &amp; national news tied to your group&rsquo;s issues, summarizes why it matters, and lets you push to the group in 1 tap.</p>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
            <select id="newsScopeSel" class="field" style="width:auto;margin:0;">
              <option value="all">All Issues (Local + National)</option>
              <option value="local">Local Only</option>
              <option value="national">National Only</option>
            </select>
            <input id="newsTopicInput" placeholder="Filter topic (e.g. board, housing)..." style="width:190px;margin:0;" />
            <button class="btn sec" id="scanNewsBtn">Scan News</button>
          </div>
        </div>
        <div id="dashNewsList" style="margin-top:10px;"></div>
      </div>

      <div class="grid-2">
        <div class="card">
          <h3 style="margin-top:0;">Needs Attention Right Now</h3>
          <h4 style="margin:10px 0 6px;font-size:0.9rem;color:var(--amber);">Active Field Alerts</h4>
          <div id="dashAlertsList" class="small"></div>
          <h4 style="margin:14px 0 6px;font-size:0.9rem;color:var(--ink);">Priority On-the-Fence Follow-Ups</h4>
          <div id="dashFenceList"></div>
          <h4 style="margin:14px 0 6px;font-size:0.9rem;color:var(--red);">Team Burnout &amp; Backup Requests</h4>
          <div id="dashBackupList" class="small"></div>
        </div>

        <div class="card">
          <h3 style="margin-top:0;">Compliance, Safety &amp; Audit Feed</h3>
          <div id="dashComplianceBox" class="card soft" style="margin-bottom:12px;"></div>
          <h4 style="margin:8px 0 6px;font-size:0.9rem;">Recent Security Audit Log</h4>
          <div id="dashAuditList" class="small"></div>
        </div>
      </div>
    </div>
  </section>

  <!-- TAB 1: MOBIUS BOARD -->
  <section id="tab-mobius" class="tab-pane">
    <div id="railroadBanner" class="card urgent" style="display:none;">
      <h3>URGENT RAILROAD ALERT ACTIVE (24-Hour Rapid Loop)</h3>
      <p id="railroadText"></p>
    </div>

    <div class="grid-2">
      <div class="card purple">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <h2>Active Möbius Loop</h2>
          <button class="btn red" id="launchRailroadBtn">Launch 24h Railroad Alert</button>
        </div>
        <div id="activeLoopBox"></div>
        <hr style="border:none;border-top:1px solid #e5dfd5;margin:14px 0;">
        <h3>Möbius Twist Gate (Close &amp; Auto-Launch Next Loop)</h3>
        <label class="lbl">What did we ask?</label>
        <input id="twAsked" placeholder="e.g. Adopt fair-maps resolution" />
        <label class="lbl">What did the target do / say?</label>
        <input id="twResp" placeholder="e.g. Voted yes 6-0 / Deferred to next month" />
        <label class="lbl">What did we learn?</label>
        <input id="twLearned" placeholder="e.g. Need 3 more speakers from District 1" />
        <div class="grid-2" style="margin-bottom:0;">
          <div>
            <label class="lbl">Evidence Stage</label>
            <select id="twStage" class="field">
              <option value="1">1 - Rehearsal</option>
              <option value="2">2 - Submitted / Filed</option>
              <option value="3">3 - Acknowledged</option>
              <option value="4">4 - Official Vote (Auto-spawns 90-Day Watch!)</option>
              <option value="5">5 - Enforced in Real Life</option>
            </select>
          </div>
          <div>
            <label class="lbl">Next Loop Owner &amp; Check Date</label>
            <input id="twOwner" placeholder="Next owner (e.g. Joan S.)" />
            <input id="twDate" type="date" value="2026-12-19" />
          </div>
        </div>
        <button class="btn" id="twistSubmitBtn">Close Loop &amp; Twist Into Next Loop</button>
      </div>

      <div class="card">
        <h3>Campaign Goal &amp; Past Loop Memory (Hand-Off Binder)</h3>
        <div id="campaignBox"></div>
        <h3 style="margin-top:14px;">Previous Loops</h3>
        <div id="pastLoopsBox"></div>
      </div>
    </div>
  </section>

  <!-- TAB 2: QR CHECK-IN & RIDES -->
  <section id="tab-checkin" class="tab-pane">
    <div class="grid-2">
      <div class="card">
        <h2>10-Second QR Check-In &amp; Paper Quick-Entry</h2>
        <p class="small">Zero App Store download. Nicknames welcome. Works even in airplane mode (queues locally and syncs via <code>mobiusrelay.org</code>).</p>
        <div id="anonCheckinBanner" class="card warn" style="display:none;padding:10px 12px;margin:8px 0;">
          <strong>Anonymous Codename Mode Active:</strong> The server assigns a unique random codename automatically; no phone or email is accepted.
          <div style="margin-top:6px;display:flex;gap:8px;align-items:center;flex-wrap:wrap;">
            <button type="button" class="btn soft" id="genCodenameBtn" style="padding:5px 10px;font-size:0.78rem;">Preview Random Codename</button>
          </div>
        </div>
        <label class="lbl">Name or Handle (Codename auto-assigned in Anonymous / Youth Mode)</label>
        <input id="ciHandle" placeholder="e.g. Oak-482 or Surfer-Sam" />
        <div id="ciContactWrap">
          <label class="lbl">Optional Contact (Hidden from Ring 1 &amp; 2!)</label>
          <input id="ciContact" placeholder="Phone or email (encrypted at rest)" />
        </div>
        <label class="lbl">District / Zone</label>
        <select id="ciDistrict" class="field"></select>
        <label class="lbl">Action RSVP / Role</label>
        <select id="ciRole" class="field">
          <option value="in">I'm In (Attending)</option>
          <option value="speak">I Can Speak</option>
          <option value="backup_speak">Backup Speaker</option>
          <option value="give_ride">I Can Give a Ride</option>
          <option value="need_ride">I Need a Ride</option>
          <option value="cant">Can't This Time</option>
        </select>
        <label class="lbl">Initial Stance</label>
        <select id="ciStance" class="field">
          <option value="on_the_fence">On the Fence (Needs warm follow-up)</option>
          <option value="with_us">With Us</option>
          <option value="hard_no">Hard No</option>
        </select>
        <button class="btn" id="checkinBtn">Check In Now</button>
      </div>

      <div class="card">
        <h3>Live QR Flyer &amp; Partner Lanes</h3>
        <p class="small">Show this at library screenings, beach tables, or rallies. Route: <code>mobiusrelay.org</code></p>
        <div style="display:flex;gap:12px;flex-wrap:wrap;margin:12px 0;">
          <a class="btn sec" href="/print/flyer" target="_blank" style="text-decoration:none;">Open Printable Bilingual QR Flyer</a>
          <a class="btn soft" href="/print/action-sheet" target="_blank" style="text-decoration:none;">1-Page Action Sheet PDF</a>
        </div>
        <h3 style="margin-top:16px;">Local Community Contacts</h3>
        <div id="alliesBox"></div>
      </div>
    </div>
  </section>

  <!-- TAB 3: ON-THE-FENCE QUEUE -->
  <section id="tab-fence" class="tab-pane">
    <div class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
        <div>
          <h2>Daily "On-the-Fence" Persuasion Queue</h2>
          <p class="small" style="margin:0;">Bloomberg / Bradley Tusk Scantron discipline: focus warm follow-up on persuadable folks instead of preaching to the choir.</p>
        </div>
        <span id="ringPrivacyNotice" class="badge b-fence"></span>
      </div>
      <div id="fenceList" style="margin-top:14px;"></div>
    </div>
  </section>

  <!-- TAB 4: INTERACTIVE MAP & WALK ARROWS -->
  <section id="tab-maps" class="tab-pane">
    <div class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:10px;margin-bottom:10px;">
        <div>
          <h2 style="margin:0;">Interactive Street Map, Staging Areas &amp; Arrow Walk Route</h2>
          <p class="small" style="margin:0;">Real street-following walking arrows (OSRM) + offline fallback &bull; Purple &#9670; = Staging HQ &bull; Amber &#9888; = Live Field Note</p>
        </div>
        <div style="display:flex;gap:8px;flex-wrap:wrap;">
          <button class="btn" id="optimizeWalkBtn">Optimize Shortest Walk</button>
          <a class="btn sec" href="/print/walk-map" target="_blank" style="text-decoration:none;">Print Arrow Walk Sheet</a>
        </div>
      </div>

      <div class="map-shell" id="mapShell">
        <div class="map-hud">
          <button id="zoomInBtn">+ Zoom</button>
          <button id="zoomOutBtn">- Zoom</button>
          <button id="resetMapBtn">Reset</button>
          <button id="addStopModeBtn">+ Add Stop</button>
          <button id="addStagingModeBtn">+ Add Staging</button>
          <button id="addNoteModeBtn">+ Drop Field Note</button>
        </div>
        <div class="map-layer" id="mapLayer">
          <canvas id="tileCanvas" style="position:absolute;inset:0;width:100%;height:100%;"></canvas>
          <svg id="mapSvg" style="position:absolute;inset:0;width:100%;height:100%;"></svg>
        </div>
        <div class="map-legend">
          <strong style="color:#166534;">&#9679; With Us</strong> &nbsp;
          <strong style="color:#d97706;">&#9679; On Fence</strong> &nbsp;
          <strong style="color:#991b1b;">&#9679; Hard No</strong> &nbsp;
          <strong style="color:#6b21a8;">&#9670; Staging HQ</strong> &nbsp;
          <strong style="color:#b45309;">&#9888; Field Note</strong>
        </div>
      </div>

      <div id="turnByTurnBar" class="card soft" style="margin-bottom:14px;padding:12px 16px;"></div>

      <div class="grid-2">
        <div class="card soft" style="margin-bottom:0;">
          <h3 id="selectedMapTitle">Click any pin, staging HQ, or field note on the map</h3>
          <div id="selectedMapDetail" class="small">Use the top-left map buttons to drop a new Stop, Staging Area, or Traffic/Field Note directly onto the street map.</div>
          <hr style="border:none;border-top:1px solid #e5dfd5;margin:12px 0;">
          <h3>Post Live Activity Note (Traffic / Parking / Room)</h3>
          <select id="noteCat" class="field">
            <option value="traffic">Traffic / Road Alert</option>
            <option value="parking">Parking / Transit</option>
            <option value="venue">Room / Entrance Change</option>
            <option value="weather">Weather / Safety</option>
            <option value="general">General Field Note</option>
          </select>
          <input id="noteMsg" placeholder="e.g. Heavy traffic on Hempstead Tpke — use back lot!" />
          <button class="btn amber" id="postNoteBtn">Post Live Alert to Group</button>
        </div>
        <div class="card soft" style="margin-bottom:0;">
          <h3 id="walkRouteTitle">Walk Route Stops</h3>
          <div id="walkStopsList"></div>
        </div>
      </div>

      <div class="card" id="publicSafetyCard" style="margin-top:16px;">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <h3 style="margin:0;">Live Official Weather &amp; Public Safety Feeds</h3>
            <p class="small" style="margin:2px 0 0;">Official public feeds &amp; links only &mdash; zero unauthorized police scanner scraping.</p>
          </div>
          <button class="btn soft" id="refreshNwsBtn" style="padding:5px 11px;font-size:0.8rem;">Refresh NWS Alerts</button>
        </div>
        <div class="grid-2" style="margin-top:12px;margin-bottom:0;">
          <div class="card soft" style="margin-bottom:0;">
            <h4 style="margin:0 0 8px;">National Weather Service (Auto by Pack GPS)</h4>
            <div id="nwsAlertsBox" class="small">Checking live NWS alerts...</div>
          </div>
          <div class="card soft" style="margin-bottom:0;">
            <h4 style="margin:0 0 8px;">511 Traffic, County OEM &amp; Custom Public Feeds</h4>
            <div id="publicFeedsList"></div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:10px;">
              <input id="feedLabel" placeholder="Feed name (e.g. Town OEM)" style="flex:1;min-width:130px;margin:0;" />
              <select id="feedKind" class="field" style="width:auto;margin:0;">
                <option value="traffic_511">511 Traffic</option>
                <option value="county_oem">County OEM</option>
                <option value="weather">Weather</option>
              </select>
              <input id="feedUrl" placeholder="https://..." style="flex:1.4;min-width:160px;margin:0;" />
              <button class="btn sec" id="addFeedBtn">Add Feed</button>
            </div>
            <p id="feedErrorMsg" class="small" style="color:var(--red);margin:6px 0 0;"></p>
          </div>
        </div>
      </div>
    </div>
  </section>

  <!-- TAB 5: SPEAK-UP TELEPROMPTER -->
  <section id="tab-speak" class="tab-pane">
    <div class="grid-2">
      <div class="card">
        <h2>Local Hearing Rules &amp; 3-Part Script Builder</h2>
        <div id="targetRulesBox" class="card warn" style="margin:8px 0 12px;"></div>
        <label class="lbl">1. Who I Am (Name / Neighborhood)</label>
        <input id="spWho" value="Hi, I'm a local resident and volunteer." />
        <label class="lbl">2. What I've Seen (Real Evidence)</label>
        <input id="spSeen" value="Our community needs fair, transparent local action that listens to residents." />
        <label class="lbl">3. What I Ask You to Vote For</label>
        <input id="spAsk" value="Please support our proposal and put a clear next date on the public record." />
        <div style="display:flex;gap:8px;flex-wrap:wrap;">
          <button class="btn" id="loadTeleBtn">Load Into Teleprompter</button>
          <button class="btn sec" id="aiCoachScriptBtn">AI Coach My Script</button>
        </div>
      </div>

      <div class="card">
        <h2>Walk-Up Microphone Teleprompter (Airplane-Mode Ready)</h2>
        <div class="teleprompter-box">
          <div style="display:flex;justify-content:space-between;align-items:center;">
            <span id="teleClock" style="font-size:1.5rem;font-weight:800;">03:00</span>
            <div style="display:flex;gap:8px;">
              <button class="btn green" id="startTimerBtn">Start Timer</button>
              <button class="btn soft" id="resetTimerBtn">Reset</button>
            </div>
          </div>
          <div class="timer-bar-wrap" style="margin-top:10px;">
            <div class="timer-bar" id="teleBar"></div>
          </div>
          <div class="tele-text" id="teleDisplay">Tap "Load Into Teleprompter" to practice your testimony.</div>
          <button class="btn" id="iSpokeBtn" style="width:100%;">I Spoke! Log Public Testimony</button>
          <p id="spokeConfirm" class="small" style="color:#86efac;margin-top:8px;"></p>
        </div>
      </div>
    </div>
  </section>

  <!-- TAB 2B: ZERO-KNOWLEDGE PETITIONS, WRITE-TO-BOARD & EVENT SHIFTS -->
  <section id="tab-actions" class="tab-pane">
    <div class="grid-2">
      <div class="card">
        <h2>Petitions &amp; Write to the Board</h2>
        <p class="small">Zero data pooling. In Zero-Knowledge mode, your name &amp; contact are encrypted in your browser before upload.</p>
        <div id="petitionsListBox" style="margin-top:10px;"></div>
        <div id="createPetitionBox" class="card soft" style="margin-top:14px;display:none;">
          <h3>Create Petition or Write-to-Board Page (Ring 3+)</h3>
          <label class="lbl">Title</label>
          <input id="petTitle" placeholder="e.g. Protect Clean Drinking Water in Elmont" />
          <label class="lbl">Decision-Maker / Board</label>
          <input id="petTarget" placeholder="e.g. Town of Hempstead Board" />
          <label class="lbl">Board Public Comment Email (optional — enables Write-to-Board)</label>
          <input id="petEmail" placeholder="e.g. clerk@town.example.gov" />
          <label class="lbl">Demand / Suggested Own-Voice Prompt</label>
          <textarea id="petDemand" rows="3" placeholder="Ask the board to schedule a public vote on…"></textarea>
          <label class="lbl">Signature Goal</label>
          <input id="petGoal" type="number" value="150" min="10" max="100000" />
          <label style="display:flex;align-items:center;gap:8px;margin:6px 0;">
            <input type="checkbox" id="petLetterMode" style="width:18px;height:18px;margin:0;" />
            <span>Enable "Write to the Board" email handoff button</span>
          </label>
          <button class="btn" id="createPetitionBtn">Publish Petition</button>
          <div id="petCreateMsg" class="small" style="margin-top:6px;"></div>
        </div>
      </div>

      <div class="card">
        <h2>Events, Volunteer Shifts &amp; Zero-PII Reminders</h2>
        <p class="small">Pick a shift and grab a 1-click <code>.ics</code> calendar reminder (24h + 2h alarms baked in — works even in 100% Anonymous Mode).</p>
        <div id="eventsListBox" style="margin-top:10px;"></div>
        <div id="createEventBox" class="card soft" style="margin-top:14px;display:none;">
          <h3>Create Event &amp; Volunteer Shifts (Ring 3+)</h3>
          <label class="lbl">Event Title</label>
          <input id="evTitle" placeholder="e.g. Saturday Neighborhood Canvass" />
          <label class="lbl">Description</label>
          <textarea id="evDesc" rows="2" placeholder="Knock doors &amp; invite neighbors to Tuesday's hearing."></textarea>
          <label class="lbl">Date (YYYY-MM-DD)</label>
          <input id="evDate" value="2026-12-19" />
          <label class="lbl">Public Neighborhood</label>
          <input id="evNeighborhood" placeholder="e.g. Elmont / North Valley Stream" />
          <label class="lbl">Exact Address (redacted for Ring 1 in Youth/Anon Mode)</label>
          <input id="evAddress" placeholder="e.g. 700 Hempstead Tpke" />
          <label class="lbl">Shift 1 (Label / Start / End / Spots)</label>
          <div style="display:grid;grid-template-columns:2fr 1fr 1fr 1fr;gap:6px;">
            <input id="sh1Label" value="Morning Canvass" />
            <input id="sh1Start" value="10:00" />
            <input id="sh1End" value="12:30" />
            <input id="sh1Cap" type="number" value="12" min="1" />
          </div>
          <label class="lbl">Shift 2 (Optional — leave label blank to skip)</label>
          <div style="display:grid;grid-template-columns:2fr 1fr 1fr 1fr;gap:6px;">
            <input id="sh2Label" value="Afternoon Phonebank" />
            <input id="sh2Start" value="14:00" />
            <input id="sh2End" value="16:00" />
            <input id="sh2Cap" type="number" value="10" min="1" />
          </div>
          <button class="btn" id="createEventBtn" style="margin-top:8px;">Publish Event &amp; Shifts</button>
          <div id="evCreateMsg" class="small" style="margin-top:6px;"></div>
        </div>
      </div>
    </div>

    <div class="card" style="margin-top:16px;">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
        <h2 style="margin:0;">Broadcast Studio (BYO-Sender &amp; Zero-PII Feed)</h2>
        <a class="btn soft" href="/feed/announcements.xml" target="_blank" style="text-decoration:none;">Public RSS Feed (.xml)</a>
      </div>
      <p class="small">We never pool lists or touch your sender account. Filter your list locally in RAM and send through your own Resend, Postmark, or Twilio key — or publish a Zero-PII announcement.</p>
      <div id="announcementsListBox" style="margin-top:8px;"></div>

      <div id="broadcastStudioBox" class="card soft" style="margin-top:12px;display:none;">
        <h3>Compose Broadcast (Ring 3+)</h3>
        <div class="grid2" style="gap:10px;">
          <div>
            <label class="lbl">Channel</label>
            <select id="bcChannel">
              <option value="announcement">Zero-PII Announcement (Works in Youth/Anon Mode)</option>
              <option value="email">Email (BYO Resend / Postmark)</option>
              <option value="sms">SMS (BYO Twilio)</option>
            </select>
          </div>
          <div>
            <label class="lbl">Provider</label>
            <select id="bcProvider">
              <option value="zero_pii_feed">Zero-PII Feed</option>
              <option value="resend">Resend (Email)</option>
              <option value="postmark">Postmark (Email)</option>
              <option value="twilio">Twilio (SMS)</option>
            </select>
          </div>
        </div>
        <div class="grid2" style="gap:10px;margin-top:6px;">
          <div>
            <label class="lbl">Filter Stance (Local RAM)</label>
            <select id="bcStance">
              <option value="all">All Eligible Supporters</option>
              <option value="with_us">With Us Only</option>
              <option value="on_the_fence">On the Fence Only</option>
            </select>
          </div>
          <div>
            <label class="lbl">Filter District (Optional)</label>
            <input id="bcDistrict" placeholder="e.g. District 2" />
          </div>
        </div>
        <div id="bcMatchCount" class="small" style="margin:6px 0;font-weight:600;"></div>
        <label class="lbl">Subject / Headline</label>
        <input id="bcSubject" placeholder="e.g. Hearing Tonight at 6 PM — Need 12 Speakers" />
        <label class="lbl">Message Body</label>
        <textarea id="bcBody" rows="3" placeholder="Plain everyday words — nonpartisan guardrails apply automatically."></textarea>

        <div class="grid2" style="gap:10px;margin-top:6px;">
          <div>
            <label class="lbl">Your Own API Key / Token (Optional for Dry-Run)</label>
            <input id="bcApiKey" type="password" placeholder="re_... or Postmark/Twilio token" />
          </div>
          <div>
            <label class="lbl">Your From Email / Twilio Number + SID</label>
            <input id="bcFrom" placeholder="organizers@yourgroup.org or +15165550100" />
            <input id="bcSid" placeholder="Twilio AC... SID (SMS only)" style="margin-top:4px;" />
          </div>
        </div>
        <div style="display:flex;flex-wrap:wrap;gap:8px;margin-top:10px;">
          <button class="btn soft" id="bcDryRunBtn">Dry-Run Preview</button>
          <button class="btn" id="bcSendBtn">Send via My Own Sender</button>
          <button class="btn sec" id="bcHandoffBtn">$0 Personal Handoff Queue</button>
          <button class="btn soft" id="bcSaveCfgBtn">Save Sender Key to ZK Vault</button>
        </div>
        <div id="bcStatusMsg" class="small" style="margin-top:8px;"></div>
        <div id="bcHandoffList" style="margin-top:8px;"></div>
        <div id="bcHistoryBox" class="small" style="margin-top:10px;"></div>
      </div>
    </div>

    <div class="grid2" style="margin-top:16px;gap:14px;">
      <div class="card">
        <h3 style="margin-top:0;">Follow-Up Ladders (Steward Queue)</h3>
        <div id="laddersDueBox" class="small"></div>
        <div id="ladderCreateBox" class="card soft" style="margin-top:8px;display:none;">
          <input id="ladName" placeholder="Ladder name (e.g. Post-Hearing Bring 3)" />
          <select id="ladTrigger" style="margin-top:4px;">
            <option value="attended_shift">Trigger: Attended Shift</option>
            <option value="qr_checkin">Trigger: QR Check-In</option>
            <option value="signed_petition">Trigger: Signed Petition</option>
          </select>
          <input id="ladPrompt" placeholder="Step 1 prompt (e.g. Thank them & ask to bring 3 friends)" style="margin-top:4px;" />
          <button class="btn soft" id="createLadderBtn" style="margin-top:6px;">Create Ladder</button>
        </div>
      </div>

      <div class="card">
        <h3 style="margin-top:0;">Zero-Merge Coalitions &amp; Zero-Cut Pledges</h3>
        <div id="coalitionsListBox" class="small"></div>
        <div id="pledgeListBox" class="small" style="margin-top:10px;"></div>
      </div>
    </div>
  </section>

  <!-- TAB 6: RING 3 VAULT & ANTI-SPY -->
  <section id="tab-vault" class="tab-pane">
    <div id="vaultBlockedNotice" class="card warn" style="display:none;">
      <h3>Ring 3 &amp; 4 Locked</h3>
      <p>You are currently previewing <strong>Ring 1 or Ring 2</strong>. Switch the top-right preview selector to <strong>Ring 3 Core</strong> or <strong>Ring 4 Steward</strong> to inspect the anti-spy vault, watermarks, and 2-of-3 Split-Key backup.</p>
    </div>

    <div id="vaultContent">
      <div class="card warn">
        <strong>WHO WILL SEE THIS BANNER:</strong>
        <span id="audienceBanner">CORE &amp; STEWARDS ONLY (Ring 3+ Native App — Zero public/stranger access)</span>
      </div>

      <div class="grid-2">
        <div class="card purple">
          <h3>Ring 3 Strategy Briefs (Watermark + Keyed Canary)</h3>
          <p class="small">In a web browser, screenshots are not blocked. Native mobile screenshot protections are planned for Phase 2.</p>
          <button class="btn sec" id="holdRevealBtn">Hold / Toggle Reveal Brief</button>
          <div id="briefsBox"></div>
        </div>

        <div class="card">
          <h3>Anti-Spy Controls &amp; 2-of-3 Split-Key Backup</h3>
          <div style="display:flex;flex-wrap:wrap;gap:8px;margin-bottom:12px;">
            <button class="btn" id="newInviteBtn">Create 10-Min Single-Use Vouch Invite</button>
            <button class="btn soft" id="exportApproveBtn">Tap 2-Steward Roster Export</button>
            <button class="btn sec" id="splitKeyBtn">Claim My Recovery Share (1 of 3)</button>
          </div>
          <div id="vaultResultBox" class="card soft" style="display:none;margin-bottom:12px;"></div>
          <div id="exportDownloadBar" style="display:none;margin-bottom:12px;gap:8px;flex-wrap:wrap;"></div>
          <h3>Steward-Only Audit Log</h3>
          <div id="auditLogBox" class="small"></div>
        </div>
      </div>

      <div class="grid-2">
        <div class="card">
          <h3>Zero-Knowledge Managed Pod Keys (Envelope v3)</h3>
          <p class="small" id="zkStatusLine">Checking Zero-Knowledge status…</p>
          <div style="display:flex;flex-wrap:wrap;gap:8px;margin:10px 0;">
            <button class="btn" id="zkSetupBtn">Run Client-Side ZK Key Ceremony (2-of-3)</button>
            <button class="btn soft" id="zkUnlockBtn">Unlock Locally with 2 Shares</button>
          </div>
          <div id="zkCeremonyOut" class="card soft small" style="display:none;"></div>
        </div>

        <div class="card">
          <h3>Encrypted CSV Importer (Action Network / Mobilize / NationBuilder)</h3>
          <p class="small">CSV is parsed &amp; encrypted 100% in your browser. Our server never sees your raw file.</p>
          <input type="file" id="csvFileInput" accept=".csv,text/csv" style="margin:8px 0;" />
          <div id="csvPreviewBox" class="small" style="margin:8px 0;"></div>
          <button class="btn" id="csvImportBtn" disabled>Encrypt &amp; Import Rows</button>
          <div id="csvImportStatus" class="small" style="margin-top:8px;"></div>
        </div>
      </div>
    </div>
  </section>

  <!-- TAB 7: PULSE & REPORTS -->
  <section id="tab-pulse" class="tab-pane">
    <div class="grid-2">
      <div class="card">
        <h2>Safe Workload &amp; Confidence Pulse</h2>
        <p class="small">Structured operational sliders only — zero clinical or crisis text traps.</p>
        <label class="lbl">Your Handle (automatically uses your signed-in session)</label>
        <input id="pHandle" value="Volunteer" />
        <label class="lbl">Task Workload (1 = Room for more, 2 = Just right, 3 = Overloaded — send backup!)</label>
        <input id="pLoad" type="range" min="1" max="3" value="2" />
        <label class="lbl">Civic Readiness / Confidence (1 to 5)</label>
        <input id="pReady" type="range" min="1" max="5" value="4" />
        <label style="display:flex;align-items:center;gap:8px;margin:8px 0;">
          <input type="checkbox" id="pRest" style="width:18px;height:18px;margin:0;" />
          <span><strong>Rest Switch:</strong> Pause my tasks this week &amp; keep me on the Möbius track</span>
        </label>
        <label style="display:flex;align-items:center;gap:8px;margin:8px 0;">
          <input type="checkbox" id="pBackup" style="width:18px;height:18px;margin:0;" />
          <span><strong>Need Backup:</strong> Quietly flag a facilitator to split this shift</span>
        </label>
        <button class="btn" id="pulseBtn">Submit Weekly Pulse</button>
        <div id="pulseRecentBox" style="margin-top:12px;"></div>
      </div>

      <div class="card">
        <h2>1-Click Printable Reports &amp; Clean Exports</h2>
        <p class="small">Every report prints only logged pod facts (zero minor PII).</p>
        <div style="display:flex;flex-direction:column;gap:10px;margin-top:10px;">
          <a class="btn" href="/print/impact-report" target="_blank" style="text-decoration:none;text-align:center;">Open 1-Click Anonymized Impact Report</a>
          <a class="btn sec" href="/print/action-sheet" target="_blank" style="text-decoration:none;text-align:center;">Open 1-Page Grassroots Action Sheet PDF</a>
          <a class="btn soft" href="/print/flyer" target="_blank" style="text-decoration:none;text-align:center;">Open Bilingual Paper + QR Flyer</a>
          <a class="btn soft" href="/print/walk-map" target="_blank" style="text-decoration:none;text-align:center;">Open Dummy-Proof Arrow Walk Map Sheet</a>
          <a id="donateLinkBtn" class="btn green" href="#" target="_blank" style="text-decoration:none;text-align:center;">Open External Donate Link (Zeffy / Club)</a>
        </div>
      </div>
    </div>
  </section>

  <!-- TAB 8: LOCAL AI COACH (BOTH SIDES) -->
  <section id="tab-ai" class="tab-pane">
    <div class="card purple">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
        <div>
          <h2 style="margin:0;">Small Privacy-First Local AI Coach (Both Sides)</h2>
          <p class="small" style="margin:0;">Zero cloud PII &bull; Auto-strips emails &amp; phone numbers &bull; Works 100% offline or with your local LLM</p>
        </div>
        <div style="display:flex;gap:8px;align-items:center;">
          <span class="badge b-with" id="aiEngineBadge">Offline Rust Coach Ready</span>
          <button class="btn soft" id="aiQuickRemoveBtn" style="padding:5px 10px;font-size:0.78rem;">1-Tap Turn Off</button>
        </div>
      </div>

      <div style="display:flex;gap:8px;margin:14px 0 10px;flex-wrap:wrap;">
        <button class="btn" id="aiSideVolBtn">Volunteer / Member Coach</button>
        <button class="btn soft" id="aiSideOrgBtn">Organizer / Steward Ops (Ring 3/4)</button>
      </div>

      <div id="aiVolButtons" style="display:flex;gap:8px;flex-wrap:wrap;margin-bottom:10px;">
        <button class="btn soft" data-action="runAi" data-id="volunteer" data-arg="coach_testimony">Coach My Testimony</button>
        <button class="btn soft" data-action="runAi" data-id="volunteer" data-arg="practice_objection">Practice Tough Objection</button>
        <button class="btn soft" data-action="runAi" data-id="volunteer" data-arg="plain_language_check">Simplify Flyer Language</button>
      </div>

      <div id="aiOrgButtons" style="display:none;gap:8px;flex-wrap:wrap;margin-bottom:10px;">
        <button class="btn soft" data-action="runAi" data-id="organizer" data-arg="analyze_on_the_fence">Build Tomorrow's On-the-Fence Plan</button>
        <button class="btn soft" data-action="runAi" data-id="organizer" data-arg="draft_railroad_or_twist">Draft 24h Railroad Ask &amp; Twist</button>
        <button class="btn soft" data-action="runAi" data-id="organizer" data-arg="draft_grant_narrative">Write Zero-Fluff Funder Paragraph</button>
      </div>

      <label class="lbl">Your Draft, Question, or Field Notes (PII auto-redacted)</label>
      <textarea id="aiPrompt" rows="3" placeholder="Paste your 3-minute speech draft, a neighbor objection, or rough meeting notes..."></textarea>

      <div id="aiOutputBox" class="card" style="display:none;margin-top:12px;">
        <h3 id="aiHeadline"></h3>
        <p id="aiReply"></p>
        <ul id="aiBullets"></ul>
        <p id="aiPrivacy" class="small"></p>
      </div>
    </div>
  </section>
</main>

<nav class="mobile-bottom-nav" id="mobileBottomNav" aria-label="Mobile Navigation">
  <button type="button" class="active" data-mobile-tab="org-dash">Home</button>
  <button type="button" data-mobile-tab="checkin">Check-In</button>
  <button type="button" data-mobile-tab="maps">Map</button>
  <button type="button" data-mobile-tab="speak">Speak</button>
  <button type="button" data-mobile-tab="mobius">Loops</button>
</nav>

<script src="/app.js" defer></script>
</body>
</html>
"##;

pub const APP_JS: &str = r##"
let STATE = null;
let OFFLINE_SIM = false;
let MAP_PAN = { x: 0, y: 0 };
let MAP_ZOOM_DELTA = 0;
let MAP_MODE = 'pan'; // 'pan' | 'stop' | 'staging' | 'note'
let TELE_SECS = 180;
let TELE_MAX = 180;
let TELE_TIMER = null;
const TILE_CACHE = {};
const OSRM_CACHE = {};
window._NEWS_ITEMS = [];
window._NWS_ITEMS = [];

const ESC_MAP = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;', '`': '&#96;' };
function escapeHtml(s) {
  return String(s ?? '').replace(/[&<>"'`]/g, (c) => ESC_MAP[c]);
}
const raw = (s) => ({ __raw: String(s ?? '') });
function html(strings, ...vals) {
  let out = '';
  for (let i = 0; i < strings.length; i++) {
    out += strings[i];
    if (i < vals.length) {
      const v = vals[i];
      out += (v && typeof v === 'object' && v.__raw !== undefined) ? v.__raw : escapeHtml(v);
    }
  }
  return out;
}
function safeHttpsUrl(u) {
  try {
    const parsed = new URL(String(u || ''));
    if (parsed.protocol === 'https:' && !parsed.username && !parsed.password) return parsed.href;
  } catch (_) {}
  return '#';
}
function cryptoRandInt(maxExclusive) {
  const buf = new Uint32Array(1);
  crypto.getRandomValues(buf);
  return buf[0] % maxExclusive;
}

// Single delegated click listener replacing all inline onclick="..." handlers
document.addEventListener('click', (e) => {
  const el = e.target.closest('[data-action]');
  if (!el) return;
  const { action, id, arg, arg2 } = el.dataset;
  if (action === 'runAi') return window.runAi(id, arg);
  if (action === 'resolveNote') return window.resolveNote(id);
  if (action === 'setStance') return window.setStance(id, arg);
  if (action === 'editLocalNickname') return window.editLocalNickname(id, arg);
  if (action === 'kickMember') return window.kickMember(id);
  if (action === 'moveStop') return window.moveStop(id, arg, parseInt(arg2, 10));
  if (action === 'selectStop') return window.selectStop(id);
  if (action === 'selectDistrict') return window.selectDistrict(id);
  if (action === 'selectStaging') return window.selectStaging(id);
  if (action === 'selectNote') return window.selectNote(id);
  if (action === 'setStopStance') return window.setStopStance(id, arg, arg2);
  if (action === 'promoteRing') return window.promoteRing(id, parseInt(arg, 10));
  if (action === 'removePodMember') return window.removePodMember(id, arg);
  if (action === 'assignPodMember') return window.assignPodMember(id);
  if (action === 'hitChannel') return window.hitChannel(id, arg === 'true');
  if (action === 'recordPitch') return window.recordPitch(id, arg === 'true');
  if (action === 'pushNewsToGroup') {
    const item = window._NEWS_ITEMS[Number(id)];
    if (item) return window.pushNewsToGroup(`${item.title} — ${item.ai_takeaway}`);
  }
  if (action === 'pushNewsToHuddle') {
    const item = window._NEWS_ITEMS[Number(id)];
    if (item) return window.pushNewsToHuddle(`${item.title} — ${item.ai_takeaway}`);
  }
  if (action === 'pinNwsAlert') {
    const msg = window._NWS_ITEMS[Number(id)];
    if (msg) return window.pinNwsAlert(msg);
  }
});

if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('/sw.js').catch(() => {});
}

// Tab switching + Mobile Bottom Nav & Header Menu
function syncMobileNav(tabName) {
  document.querySelectorAll('#mobileBottomNav button').forEach(mb => {
    mb.classList.toggle('active', mb.dataset.mobileTab === tabName);
  });
}
document.querySelectorAll('#tabNav button').forEach(btn => {
  btn.addEventListener('click', () => {
    document.querySelectorAll('#tabNav button').forEach(b => b.classList.remove('active'));
    document.querySelectorAll('.tab-pane').forEach(p => p.classList.remove('active'));
    btn.classList.add('active');
    document.getElementById('tab-' + btn.dataset.tab).classList.add('active');
    syncMobileNav(btn.dataset.tab);
    if (btn.dataset.tab === 'maps') drawInteractiveMap();
  });
});
const mobileMenuBtn = document.getElementById('mobileMenuBtn');
const topbarControls = document.getElementById('topbarControls');
if (mobileMenuBtn && topbarControls) {
  mobileMenuBtn.addEventListener('click', () => {
    const open = topbarControls.classList.toggle('open');
    mobileMenuBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
    mobileMenuBtn.textContent = open ? 'Close' : 'Menu';
  });
}
const mobileBottomNav = document.getElementById('mobileBottomNav');
if (mobileBottomNav) {
  mobileBottomNav.addEventListener('click', (e) => {
    const btn = e.target.closest('button[data-mobile-tab]');
    if (!btn) return;
    const target = document.querySelector(`#tabNav button[data-tab="${btn.dataset.mobileTab}"]`);
    if (target) target.click();
  });
}

// Offline queue helpers
function getQueue() { return JSON.parse(localStorage.getItem('go_offline_queue') || '[]'); }
function setQueue(q) {
  localStorage.setItem('go_offline_queue', JSON.stringify(q));
  const b = document.getElementById('queueBadge');
  b.style.display = q.length ? '' : 'none';
  b.textContent = q.length + ' queued';
}

async function apiPost(url, body) {
  if (OFFLINE_SIM || !navigator.onLine) {
    const q = getQueue();
    q.push({ url, body });
    setQueue(q);
    return { queued: true };
  }
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body)
  });
  return res.json();
}

async function flushQueue() {
  const q = getQueue();
  if (!q.length || OFFLINE_SIM || !navigator.onLine) return;
  const rem = [];
  for (const item of q) {
    try {
      await fetch(item.url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(item.body)
      });
    } catch (_) { rem.push(item); }
  }
  setQueue(rem);
}

document.getElementById('offlineToggleBtn').addEventListener('click', async () => {
  OFFLINE_SIM = !OFFLINE_SIM;
  const btn = document.getElementById('offlineToggleBtn');
  btn.textContent = OFFLINE_SIM ? 'OFFLINE MODE (Tap to Reconnect)' : 'Go Offline (Test)';
  btn.style.background = OFFLINE_SIM ? '#b45309' : '#292524';
  if (!OFFLINE_SIM) {
    await flushQueue();
    await loadState();
  }
  drawInteractiveMap();
});

document.getElementById('cleanSignoutBtn').addEventListener('click', async () => {
  await fetch('/api/auth/logout', { method: 'POST' }).catch(() => {});
  localStorage.clear();
  sessionStorage.clear();
  setQueue([]);
  syncAiOptInUi();
  await loadState();
  alert('Clean Sign-Out complete: session revoked and local browser cache wiped.');
});

async function loadState() {
  const res = await fetch('/api/state');
  STATE = await res.json();
  if (STATE && STATE.session && STATE.session.trust_ring) {
    document.getElementById('ringPreview').value = String(STATE.session.trust_ring);
  }
  renderAll();
}

document.getElementById('packSelect').addEventListener('change', async (e) => {
  MAP_PAN = { x: 0, y: 0 };
  MAP_ZOOM_DELTA = 0;
  const res = await fetch('/api/pack/switch', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ pack_id: e.target.value })
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({}));
    alert(err.error || 'Pack switch requires Ring 4 Steward in demo mode');
  }
  await loadState();
});

document.getElementById('ringPreview').addEventListener('change', async (e) => {
  const ring = parseInt(e.target.value, 10);
  const res = await fetch('/api/auth/demo-ring', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ring })
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({}));
    alert(err.error || 'Ring switching requires local demo mode; sign in via signed invite in production.');
  }
  await loadState();
});

function renderAll() {
  if (!STATE) return;
  const p = STATE.pack;
  const sess = STATE.session || { authenticated: false, trust_ring: 1, demo_mode: false };
  document.getElementById('packSelect').value = p.id;
  document.getElementById('orgSubtitle').textContent = `${p.name} • ${p.place} • ${(p.languages || []).join(' / ')}`;
  document.getElementById('ringPreview').style.display = sess.demo_mode ? '' : 'none';
  document.getElementById('demoModeBanner').style.display = sess.demo_mode ? 'block' : 'none';
  document.getElementById('inviteSignInBtn').style.display = sess.authenticated ? 'none' : '';
  document.getElementById('donateLinkBtn').href = safeHttpsUrl(p.donate_url);

  // Loops
  const active = STATE.loops.find(l => l.status === 'active') || STATE.loops[0];
  const past = STATE.loops.filter(l => l.id !== (active && active.id));
  const rBanner = document.getElementById('railroadBanner');
  if (active && active.rhythm === 'railroad_urgent') {
    rBanner.style.display = 'block';
    document.getElementById('railroadText').textContent = `${active.title} — Due ${active.action_date} — ${active.ask}`;
  } else {
    rBanner.style.display = 'none';
  }

  document.getElementById('activeLoopBox').innerHTML = active ? html`
    <p><strong>Loop #${active.loop_number}: ${active.title}</strong> (${active.rhythm})</p>
    <p><strong>Action Date:</strong> ${active.action_date} &bull; <strong>Stage:</strong> ${active.evidence_stage}/5</p>
    <p><strong>Ask:</strong> ${active.ask}</p>
    <p class="small">Owner: ${active.owner} &bull; Backup: ${active.backup}</p>
  ` : '<p>No active loop.</p>';

  document.getElementById('campaignBox').innerHTML = (STATE.campaigns || []).map(c => html`
    <p><strong>${c.title}</strong></p>
    <p class="small">Target: ${c.target_name}</p>
    <p>${c.goal_sentence}</p>
  `).join('');

  document.getElementById('pastLoopsBox').innerHTML = past.length ? past.map(l => html`
    <div class="row-item">
      <div><strong>Loop #${l.loop_number}: ${l.title}</strong><br><span class="small">Learned: ${l.twist_learned || '—'}</span></div>
      <span class="badge b-with">${l.status}</span>
    </div>
  `).join('') : '<p class="small">Close Loop #1 via the Möbius Twist Gate to see the Hand-Off Binder history grow.</p>';

  // Districts dropdown + Allies
  document.getElementById('ciDistrict').innerHTML = (p.districts || []).map(d => html`<option value="${d.name}">${d.name}</option>`).join('');
  document.getElementById('alliesBox').innerHTML = (p.verified_allies || []).map(a => html`
    <div class="row-item"><div><strong>${a.name}</strong><br><span class="small">${a.role} &bull; ${a.location}</span></div></div>
  `).join('');

  // Live Active Field Notes Bar
  const notes = STATE.activity_notes || [];
  const alertsBar = document.getElementById('liveAlertsBar');
  const ringNum = (STATE.session && STATE.session.trust_ring) || 1;
  if (notes.length) {
    alertsBar.style.display = 'block';
    alertsBar.innerHTML = notes.map(n => html`
      <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;margin:2px 0;">
        <span><strong style="color:#92400e;text-transform:uppercase;">&#9888; ${n.category}:</strong> ${n.message} <span class="small">(${n.author})</span></span>
        ${ringNum >= 3 ? raw(html`<button class="btn soft" style="padding:3px 9px;font-size:0.76rem;" data-action="resolveNote" data-id="${n.id}">Clear</button>`) : ''}
      </div>
    `).join('');
  } else {
    alertsBar.style.display = 'none';
  }

  const anon = !!p.anonymous_mode;
  const anonBtn = document.getElementById('anonModeBtn');
  anonBtn.textContent = anon ? 'Identity: 100% Anonymous' : 'Identity: Standard';
  anonBtn.style.background = anon ? '#6b21a8' : '#292524';
  anonBtn.style.borderColor = anon ? '#d8b4fe' : '#44403c';
  document.getElementById('ciContactWrap').style.display = (anon || p.youth_mode) ? 'none' : 'block';
  document.getElementById('anonCheckinBanner').style.display = anon ? 'block' : 'none';
  document.getElementById('anonModeStatus').textContent = anon
    ? 'Current Org Setting: Anonymous Codename Mode is ON.'
    : 'Current Org Setting: Standard Mode (encrypted optional contact).';
  document.getElementById('toggleAnonModeBtn').textContent = anon
    ? 'Switch Back to Standard Mode'
    : 'Switch to 100% Anonymous Mode';
  document.getElementById('toggleAnonModeBtn').className = anon ? 'btn soft' : 'btn';

  // On-the-Fence Queue
  document.getElementById('ringPrivacyNotice').textContent = anon
    ? '100% Anonymous Mode: Server Codenames Only'
    : (ringNum >= 3 && !p.youth_mode ? 'Ring 3/4: Decrypted Contacts Visible' : 'Ring 1/2: Contacts Redacted');
  const localNicks = getLocalNicknames();
  const sorted = [...STATE.people].sort((a, b) => (a.stance === 'on_the_fence' ? -1 : 1));
  document.getElementById('fenceList').innerHTML = sorted.map(person => {
    const cls = person.stance === 'with_us' ? 'b-with' : person.stance === 'hard_no' ? 'b-no' : 'b-fence';
    const contactLine = person.contact_info ? raw(html` &bull; ${person.contact_info}`) : '';
    const nick = ringNum >= 3 ? localNicks[person.id] : '';
    const nickBadge = nick
      ? raw(html` <span class="badge" style="background:var(--purple-bg);color:var(--purple);border:1px solid #d8b4fe;" title="Saved ONLY on this device — never uploaded">Local only: ${nick}</span>`)
      : '';
    const ring3Btns = ringNum >= 3
      ? raw(html`<button class="btn soft" style="padding:5px 9px;font-size:0.78rem;" data-action="editLocalNickname" data-id="${person.id}" data-arg="${person.handle_or_name}">Tag Locally</button><button class="btn soft" style="padding:5px 9px;font-size:0.78rem;" data-action="kickMember" data-id="${person.id}">Kick &rarr; R1</button>`)
      : '';
    return html`<div class="row-item">
      <div>
        <strong>${person.handle_or_name}</strong> <span class="badge ${cls}">${person.stance.replace(/_/g,' ')}</span>${nickBadge}
        <div class="small">Ring ${person.trust_ring} &bull; ${person.district}${contactLine}${person.rest_mode ? ' • ON REST LOOP' : ''}</div>
      </div>
      <div style="display:flex;gap:6px;flex-wrap:wrap;">
        <button class="btn green" style="padding:5px 9px;font-size:0.78rem;" data-action="setStance" data-id="${person.id}" data-arg="with_us">With Us</button>
        <button class="btn amber" style="padding:5px 9px;font-size:0.78rem;" data-action="setStance" data-id="${person.id}" data-arg="on_the_fence">On Fence</button>
        <button class="btn red" style="padding:5px 9px;font-size:0.78rem;" data-action="setStance" data-id="${person.id}" data-arg="hard_no">Hard No</button>
        ${ring3Btns}
      </div>
    </div>`;
  }).join('');

  // Hearing Rules + Teleprompter
  const t = (p.targets || [])[0];
  if (t) {
    TELE_MAX = t.speech_limit_secs || 180;
    if (!TELE_TIMER) { TELE_SECS = TELE_MAX; updateClockDisplay(); }
    document.getElementById('targetRulesBox').innerHTML = html`
      <strong>${t.name}</strong><br>
      <span class="small">${t.location} &bull; ${t.meeting_schedule}</span><br>
      <span class="small">${t.speaking_rules} (Timer: ${Math.floor(TELE_MAX/60)} min)</span>
    `;
  }

  // Walk Route List + Turn-by-Turn Cue Bar + Map
  const route = (STATE.walk_routes || [])[0];
  if (route) {
    document.getElementById('walkRouteTitle').textContent = route.title;
    document.getElementById('walkStopsList').innerHTML = route.stops.map(s => {
      const cls = s.stance === 'with_us' ? 'b-with' : s.stance === 'hard_no' ? 'b-no' : 'b-fence';
      return html`<div class="row-item">
        <div><strong>#${s.order} ${s.label}</strong> <span class="badge ${cls}">${s.stance.replace(/_/g,' ')}</span><br><span class="small">${s.address}</span></div>
        <div style="display:flex;gap:4px;">
          <button class="btn soft" style="padding:4px 8px;font-size:0.75rem;" data-action="moveStop" data-id="${route.id}" data-arg="${s.id}" data-arg2="-1">&#8593;</button>
          <button class="btn soft" style="padding:4px 8px;font-size:0.75rem;" data-action="moveStop" data-id="${route.id}" data-arg="${s.id}" data-arg2="1">&#8595;</button>
          <button class="btn soft" style="padding:4px 9px;font-size:0.75rem;" data-action="selectStop" data-id="${s.id}">Inspect</button>
        </div>
      </div>`;
    }).join('');
    renderTurnByTurnBar(route);
  }
  drawInteractiveMap();
  renderPublicFeeds();
  loadNwsAlerts();

  // Ring 3 Vault
  const vBlocked = document.getElementById('vaultBlockedNotice');
  const vContent = document.getElementById('vaultContent');
  if (ringNum < 3) {
    vBlocked.style.display = 'block';
    vContent.style.display = 'none';
  } else {
    vBlocked.style.display = 'none';
    vContent.style.display = 'block';
    document.getElementById('briefsBox').innerHTML = (STATE.ring3_briefs || []).map(b => html`
      <div class="brief-box" id="brief-${b.id}">
        <div class="watermark">${b.watermark}</div>
        <h4>${b.title}</h4>
        <div class="brief-blur"><p>${b.rendered_body}</p><p class="small">Expires: ${b.expires_at}</p></div>
      </div>
    `).join('');
    document.getElementById('auditLogBox').innerHTML = (STATE.audit_log || []).map(a => html`
      <div style="padding:4px 0;border-bottom:1px solid #e5dfd5;"><strong>${a.event_type}</strong>: ${a.detail}</div>
    `).join('');
    const zkLine = document.getElementById('zkStatusLine');
    if (zkLine) {
      const z = STATE.zk || {};
      const unlocked = !!GrassrootsZK.getUnlockedOrgSk();
      zkLine.textContent = `Mode: ${z.zk_mode ? 'Zero-Knowledge Managed Pod' : 'Self-Hosted Pod'} • Org Padlock: ${z.initialized ? 'Active' : 'Not Initialized'} • Browser Vault: ${unlocked ? 'Unlocked in RAM' : 'Locked'}`;
    }
  }

  renderOrgDashboard(ringNum);
  renderPetitionsAndEvents(ringNum);
  // Pulses
  document.getElementById('pulseRecentBox').innerHTML = (STATE.pulses || []).slice(0, 5).map(x => html`
    <div class="row-item">
      <span><strong>${x.person_handle}</strong>: Load ${x.workload}/3, Ready ${x.readiness}/5 ${x.rest_switch ? '(REST)' : ''} ${x.need_backup ? '(BACKUP REQUESTED)' : ''}</span>
    </div>
  `).join('');
}

// Actions
async function setStance(id, stance) {
  await apiPost(`/api/people/${id}/stance`, { stance });
  await loadState();
}
async function kickMember(id) {
  await apiPost(`/api/people/${id}/ring`, { new_ring: 1, actor: 'Steward' });
  await loadState();
}

// ================= PHASE 0: NATIVE WEBCRYPTO ZERO-KNOWLEDGE ENGINE (ENVELOPE v3) =================
// 100% native SubtleCrypto (P-256 ECDH + HKDF-SHA256 + AES-256-GCM) — zero third-party JS!
const GrassrootsZK = (() => {
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  let unlockedOrgSk = null; // Uint8Array(32) kept in RAM only, never sent to server

  function b64uEncode(bytes) {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
  }
  function b64uDecode(str) {
    const pad = str.length % 4 === 0 ? '' : '='.repeat(4 - (str.length % 4));
    const b64 = (str + pad).replace(/-/g, '+').replace(/_/g, '/');
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  // GF(256) Shamir 2-of-3 matching crates/crypto-vault/src/lib.rs byte-for-byte
  function gfMul(a, b) {
    let p = 0;
    for (let i = 0; i < 8; i++) {
      if (b & 1) p ^= a;
      const hi = a & 0x80;
      a = (a << 1) & 0xff;
      if (hi) a ^= 0x1b;
      b >>= 1;
    }
    return p;
  }
  function gfInv(a) {
    if (a === 0) return 0;
    let res = 1, base = a, exp = 254;
    while (exp > 0) {
      if (exp & 1) res = gfMul(res, base);
      base = gfMul(base, base);
      exp >>= 1;
    }
    return res;
  }
  async function shareChecksum(x, y) {
    const buf = new Uint8Array(11 + 1 + 32);
    buf.set(enc.encode('MO-SHARE-V2'), 0);
    buf[11] = x;
    buf.set(y, 12);
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', buf));
    return digest.slice(0, 4);
  }
  async function splitKey2of3(secret32) {
    const slopes = crypto.getRandomValues(new Uint8Array(32));
    const shares = [];
    for (let x = 1; x <= 3; x++) {
      const y = new Uint8Array(32);
      for (let i = 0; i < 32; i++) y[i] = secret32[i] ^ gfMul(slopes[i], x);
      const csum = await shareChecksum(x, y);
      const raw = new Uint8Array(37);
      raw[0] = x;
      raw.set(y, 1);
      raw.set(csum, 33);
      shares.push(`MO-SHARE-${x}-${b64uEncode(raw)}`);
    }
    return shares;
  }
  async function recoverKey2of3(shareList) {
    if (shareList.length < 2) throw new Error('Need at least 2 shares');
    const parsed = [];
    const seen = new Set();
    for (const s of shareList) {
      const rest = s.trim().replace(/^MO-SHARE-/, '');
      const dash = rest.indexOf('-');
      if (dash < 1) throw new Error('Invalid share format');
      const declaredX = parseInt(rest.slice(0, dash), 10);
      const raw = b64uDecode(rest.slice(dash + 1));
      if (raw.length !== 37 || raw[0] !== declaredX || raw[0] === 0 || seen.has(raw[0])) {
        throw new Error('Invalid or duplicate share');
      }
      seen.add(raw[0]);
      const y = raw.slice(1, 33);
      const csum = await shareChecksum(raw[0], y);
      for (let i = 0; i < 4; i++) if (raw[33 + i] !== csum[i]) throw new Error('Share checksum mismatch');
      parsed.push({ x: raw[0], y });
    }
    const { x: x0, y: y0 } = parsed[0];
    const { x: x1, y: y1 } = parsed[1];
    const dInv = gfInv(x0 ^ x1);
    const l0 = gfMul(x1, dInv);
    const l1 = gfMul(x0, dInv);
    const secret = new Uint8Array(32);
    for (let i = 0; i < 32; i++) secret[i] = gfMul(y0[i], l0) ^ gfMul(y1[i], l1);
    return secret;
  }

  async function deriveAesKey(sharedBits, ephemPkRaw, recipientPkRaw, aad) {
    const salt = new Uint8Array(ephemPkRaw.length + recipientPkRaw.length);
    salt.set(ephemPkRaw, 0);
    salt.set(recipientPkRaw, ephemPkRaw.length);
    const info = enc.encode('grassroots-zk-v3|' + aad);
    const ikm = await crypto.subtle.importKey('raw', sharedBits, 'HKDF', false, ['deriveKey']);
    return crypto.subtle.deriveKey(
      { name: 'HKDF', hash: 'SHA-256', salt, info },
      ikm,
      { name: 'AES-GCM', length: 256 },
      false,
      ['encrypt', 'decrypt']
    );
  }

  async function generateKeypair() {
    const kp = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
    const pkRaw = new Uint8Array(await crypto.subtle.exportKey('raw', kp.publicKey));
    const jwk = await crypto.subtle.exportKey('jwk', kp.privateKey);
    const skBytes = b64uDecode(jwk.d);
    return { pkB64u: b64uEncode(pkRaw), skBytes, kp };
  }

  async function importPrivateFromRaw(pkB64u, skBytes) {
    const pkRaw = b64uDecode(pkB64u);
    if (pkRaw.length !== 65 || pkRaw[0] !== 0x04) throw new Error('Invalid uncompressed P-256 public key');
    const jwk = {
      kty: 'EC', crv: 'P-256', ext: true,
      x: b64uEncode(pkRaw.slice(1, 33)),
      y: b64uEncode(pkRaw.slice(33, 65)),
      d: b64uEncode(skBytes)
    };
    return crypto.subtle.importKey('jwk', jwk, { name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
  }

  async function seal(recipientPkB64u, aad, plaintext) {
    const recipientPkRaw = b64uDecode(recipientPkB64u);
    const recipientPub = await crypto.subtle.importKey('raw', recipientPkRaw, { name: 'ECDH', namedCurve: 'P-256' }, true, []);
    const ephem = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
    const ephemPkRaw = new Uint8Array(await crypto.subtle.exportKey('raw', ephem.publicKey));
    const shared = await crypto.subtle.deriveBits({ name: 'ECDH', public: recipientPub }, ephem.privateKey, 256);
    const aesKey = await deriveAesKey(shared, ephemPkRaw, recipientPkRaw, aad);
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const ct = new Uint8Array(await crypto.subtle.encrypt(
      { name: 'AES-GCM', iv, additionalData: enc.encode(aad) },
      aesKey,
      enc.encode(plaintext)
    ));
    return `v3.${b64uEncode(ephemPkRaw)}.${b64uEncode(iv)}.${b64uEncode(ct)}`;
  }

  async function open(pkB64u, skBytes, aad, envelope) {
    if (!envelope || !envelope.startsWith('v3.')) throw new Error('Not a v3 envelope');
    const parts = envelope.slice(3).split('.');
    if (parts.length !== 3) throw new Error('Malformed v3 envelope');
    const ephemPkRaw = b64uDecode(parts[0]);
    const iv = b64uDecode(parts[1]);
    const ct = b64uDecode(parts[2]);
    const recipientPkRaw = b64uDecode(pkB64u);
    const ephemPub = await crypto.subtle.importKey('raw', ephemPkRaw, { name: 'ECDH', namedCurve: 'P-256' }, true, []);
    const priv = await importPrivateFromRaw(pkB64u, skBytes);
    const shared = await crypto.subtle.deriveBits({ name: 'ECDH', public: ephemPub }, priv, 256);
    const aesKey = await deriveAesKey(shared, ephemPkRaw, recipientPkRaw, aad);
    const pt = await crypto.subtle.decrypt(
      { name: 'AES-GCM', iv, additionalData: enc.encode(aad) },
      aesKey,
      ct
    );
    return dec.decode(pt);
  }

  function setUnlockedOrgSk(sk) { unlockedOrgSk = sk; }
  function getUnlockedOrgSk() { return unlockedOrgSk; }

  return { b64uEncode, b64uDecode, generateKeypair, seal, open, splitKey2of3, recoverKey2of3, setUnlockedOrgSk, getUnlockedOrgSk };
})();

function parseCsvText(text) {
  const rows = [];
  let row = [], cur = '', inQ = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inQ) {
      if (ch === '"' && text[i + 1] === '"') { cur += '"'; i++; }
      else if (ch === '"') inQ = false;
      else cur += ch;
    } else {
      if (ch === '"') inQ = true;
      else if (ch === ',') { row.push(cur.trim()); cur = ''; }
      else if (ch === '\n' || ch === '\r') {
        if (ch === '\r' && text[i + 1] === '\n') i++;
        row.push(cur.trim());
        if (row.some(c => c.length > 0)) rows.push(row);
        row = []; cur = '';
      } else cur += ch;
    }
  }
  if (cur.length > 0 || row.length > 0) { row.push(cur.trim()); if (row.some(c => c.length > 0)) rows.push(row); }
  if (rows.length < 2) return [];
  const headers = rows[0].map(h => h.toLowerCase().replace(/[^a-z0-9_]/g, '_'));
  const pickIdx = (names) => headers.findIndex(h => names.some(n => h === n || h.includes(n)));
  const iFirst = pickIdx(['first_name', 'firstname']);
  const iLast = pickIdx(['last_name', 'lastname']);
  const iName = headers.findIndex(h => ['full_name', 'name', 'handle', 'handle_or_name'].includes(h));
  const iEmail = pickIdx(['email', 'email_address']);
  const iPhone = pickIdx(['phone', 'mobile', 'cell', 'phone_number']);
  const iDist = pickIdx(['district', 'zip', 'zip_code', 'postal', 'city']);
  const iStance = pickIdx(['stance', 'support']);
  return rows.slice(1).map(r => {
    const name = iName >= 0 && r[iName] ? r[iName] : [iFirst >= 0 ? r[iFirst] : '', iLast >= 0 ? r[iLast] : ''].filter(Boolean).join(' ').trim();
    const contact = [iEmail >= 0 ? r[iEmail] : '', iPhone >= 0 ? r[iPhone] : ''].filter(Boolean).join(' / ').trim();
    const rawStance = (iStance >= 0 ? (r[iStance] || '') : '').toLowerCase();
    const stance = rawStance.includes('with') || rawStance === 'yes' ? 'with_us' : rawStance.includes('hard') || rawStance === 'no' ? 'hard_no' : 'on_the_fence';
    return {
      handle_or_name: name || 'Supporter',
      contact,
      district: iDist >= 0 ? (r[iDist] || '') : '',
      stance
    };
  });
}

function triggerFileDownload(filename, content, mime) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}

document.getElementById('checkinBtn').addEventListener('click', async () => {
  const handle = document.getElementById('ciHandle').value.trim() || 'Newcomer-QR';
  const contact = document.getElementById('ciContact').value.trim();
  const district = document.getElementById('ciDistrict').value;
  const role_tag = document.getElementById('ciRole').value;
  const stance = document.getElementById('ciStance').value;
  let payload = { handle, contact, district, role_tag, stance };
  if (STATE && STATE.zk && STATE.zk.org_pk && window.crypto && window.crypto.subtle) {
    const pid = crypto.randomUUID ? crypto.randomUUID() : ('zk-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8));
    const anonOrYouth = !!(STATE.pack && (STATE.pack.anonymous_mode || STATE.pack.youth_mode));
    const inner = JSON.stringify({ handle: anonOrYouth ? '' : handle, contact: anonOrYouth ? '' : contact, district, role_tag });
    const env = await GrassrootsZK.seal(STATE.zk.org_pk, 'people.zk|' + pid, inner);
    payload = { person_id: pid, handle: '', contact: '', district: '', role_tag, stance, zk_envelope: env };
  }
  const res = await apiPost('/api/checkin', payload);
  document.getElementById('ciHandle').value = '';
  document.getElementById('ciContact').value = '';
  if (res.queued) alert('Offline: Check-in saved on your device and queued for sync!');
  else if (res.error) alert(res.error);
  else await loadState();
});

document.getElementById('launchRailroadBtn').addEventListener('click', async () => {
  await apiPost('/api/loops/railroad', {
    title: 'URGENT: Surprise Board Vote Tomorrow Night!',
    ask: 'Show up at 6:30 PM with 3-minute testimony & pack the room.',
    owner: 'Rapid Response Lead'
  });
  await loadState();
});

document.getElementById('twistSubmitBtn').addEventListener('click', async () => {
  const active = STATE.loops.find(l => l.status === 'active');
  if (!active) return;
  const res = await apiPost(`/api/loops/${active.id}/twist`, {
    asked: document.getElementById('twAsked').value.trim(),
    target_response: document.getElementById('twResp').value.trim(),
    learned: document.getElementById('twLearned').value.trim(),
    next_title: '',
    next_owner: document.getElementById('twOwner').value.trim(),
    next_backup: 'Backup Mentor',
    next_check_date: document.getElementById('twDate').value,
    evidence_stage: parseInt(document.getElementById('twStage').value, 10)
  });
  if (res.error) alert(res.error);
  else await loadState();
});

// Teleprompter
function updateClockDisplay() {
  const m = String(Math.floor(TELE_SECS / 60)).padStart(2, '0');
  const s = String(TELE_SECS % 60).padStart(2, '0');
  document.getElementById('teleClock').textContent = `${m}:${s}`;
  const pct = Math.max(0, (TELE_SECS / TELE_MAX) * 100);
  const bar = document.getElementById('teleBar');
  bar.style.width = pct + '%';
  bar.style.background = TELE_SECS <= 10 ? '#ef4444' : TELE_SECS <= 30 ? '#f59e0b' : '#22c55e';
}
document.getElementById('loadTeleBtn').addEventListener('click', () => {
  document.getElementById('teleDisplay').textContent =
    `${document.getElementById('spWho').value} ${document.getElementById('spSeen').value} ${document.getElementById('spAsk').value}`;
});
document.getElementById('startTimerBtn').addEventListener('click', () => {
  if (TELE_TIMER) { clearInterval(TELE_TIMER); TELE_TIMER = null; document.getElementById('startTimerBtn').textContent = 'Start Timer'; return; }
  document.getElementById('startTimerBtn').textContent = 'Pause';
  TELE_TIMER = setInterval(() => {
    if (TELE_SECS > 0) { TELE_SECS--; updateClockDisplay(); }
    else { clearInterval(TELE_TIMER); TELE_TIMER = null; }
  }, 1000);
});
document.getElementById('resetTimerBtn').addEventListener('click', () => {
  if (TELE_TIMER) { clearInterval(TELE_TIMER); TELE_TIMER = null; }
  document.getElementById('startTimerBtn').textContent = 'Start Timer';
  TELE_SECS = TELE_MAX;
  updateClockDisplay();
});
document.getElementById('iSpokeBtn').addEventListener('click', async () => {
  const res = await apiPost('/api/testimony/log', { speaker: 'Volunteer Speaker' });
  document.getElementById('spokeConfirm').textContent = `Logged! Total testimonies in this pod: ${res.testimonies_logged || 'queued'}`;
});

// Ring 3 Vault Actions
document.getElementById('holdRevealBtn').addEventListener('click', () => {
  document.querySelectorAll('.brief-box').forEach(b => b.classList.toggle('revealed'));
});
document.getElementById('newInviteBtn').addEventListener('click', async () => {
  const res = await apiPost('/api/invites', { target_ring: 2 });
  const box = document.getElementById('vaultResultBox');
  box.style.display = 'block';
  if (res.error) { box.textContent = res.error; return; }
  box.innerHTML = html`<strong>Single-Use 10-Min Vouch Invite:</strong> <code>${res.code}</code> (Expires: ${res.expires_at})`;
  await loadState();
});
document.getElementById('exportApproveBtn').addEventListener('click', async () => {
  const res = await apiPost('/api/export/request', {});
  const box = document.getElementById('vaultResultBox');
  const bar = document.getElementById('exportDownloadBar');
  box.style.display = 'block';
  if (res.error) { box.textContent = res.error; return; }
  if (res.unlocked && res.download_token) {
    box.innerHTML = '<strong>2/2 Distinct Steward Approvals Recorded!</strong> Your single-use 5-minute export bundle is ready below.';
    const resp = await fetch('/api/export/download?token=' + encodeURIComponent(res.download_token), { credentials: 'same-origin' });
    if (!resp.ok) { box.textContent = 'Export download failed.'; return; }
    const bundle = await resp.json();
    bar.style.display = 'flex';
    bar.innerHTML = '';
    const jsonBtn = document.createElement('button');
    jsonBtn.className = 'btn';
    jsonBtn.textContent = 'Download Full Pod JSON';
    jsonBtn.addEventListener('click', () => triggerFileDownload('grassroots-pod-export.json', JSON.stringify(bundle, null, 2), 'application/json'));
    const csvBtn = document.createElement('button');
    csvBtn.className = 'btn sec';
    csvBtn.textContent = 'Download People CSV';
    csvBtn.addEventListener('click', async () => {
      const sk = GrassrootsZK.getUnlockedOrgSk();
      const orgPk = bundle.zk_org_pk;
      const lines = ['id,handle_or_name,contact_info,district,stance,trust_ring'];
      for (const p of (bundle.people || [])) {
        let name = p.handle_or_name || '', contact = p.contact_info || '', dist = p.district || '';
        if (p.zk_envelope && sk && orgPk) {
          try {
            const opened = JSON.parse(await GrassrootsZK.open(orgPk, sk, 'people.zk|' + p.id, p.zk_envelope));
            name = opened.handle || name; contact = opened.contact || contact; dist = opened.district || dist;
          } catch (_) {}
        }
        const esc = (v) => '"' + String(v || '').replace(/"/g, '""') + '"';
        lines.push([p.id, name, contact, dist, p.stance, p.trust_ring].map(esc).join(','));
      }
      triggerFileDownload('grassroots-people-export.csv', lines.join('\n'), 'text/csv');
    });
    bar.appendChild(jsonBtn);
    bar.appendChild(csvBtn);
  } else {
    box.innerHTML = html`<strong>Export Approval ${res.approvals}/2 recorded.</strong> A second distinct Ring 4 Steward must tap Approve within 15 minutes.`;
  }
  await loadState();
});

// Phase 0: Client-Side ZK Key Ceremony & Local Unlock
document.getElementById('zkSetupBtn').addEventListener('click', async () => {
  const out = document.getElementById('zkCeremonyOut');
  out.style.display = 'block';
  try {
    const orgKp = await GrassrootsZK.generateKeypair();
    const devKp = await GrassrootsZK.generateKeypair();
    const pid = (STATE && STATE.session && STATE.session.person_id) ? STATE.session.person_id : 'steward-1';
    const wrapped = await GrassrootsZK.seal(devKp.pkB64u, 'zk.wrap|' + pid, GrassrootsZK.b64uEncode(orgKp.skBytes));
    const shares = await GrassrootsZK.splitKey2of3(orgKp.skBytes);
    const res = await apiPost('/api/zk/setup', {
      org_pk: orgKp.pkB64u,
      device_pk: devKp.pkB64u,
      wrapped_org_sk: wrapped
    });
    if (res.error) { out.textContent = res.error; return; }
    GrassrootsZK.setUnlockedOrgSk(orgKp.skBytes);
    out.innerHTML = html`<strong>Zero-Knowledge Pod Initialized!</strong> Server holds ONLY your public padlock. Save these 3 shares with 3 different Stewards (any 2 recover your pod):<br><code style="display:block;margin-top:6px;word-break:break-all;">${shares[0]}</code><code style="display:block;margin-top:4px;word-break:break-all;">${shares[1]}</code><code style="display:block;margin-top:4px;word-break:break-all;">${shares[2]}</code>`;
    await loadState();
  } catch (e) {
    out.textContent = 'ZK Setup failed: ' + e.message;
  }
});

document.getElementById('zkUnlockBtn').addEventListener('click', async () => {
  const s1 = prompt('Paste Steward Share #1 (MO-SHARE-...):');
  if (!s1) return;
  const s2 = prompt('Paste Steward Share #2 (MO-SHARE-...):');
  if (!s2) return;
  const out = document.getElementById('zkCeremonyOut');
  out.style.display = 'block';
  try {
    const sk = await GrassrootsZK.recoverKey2of3([s1, s2]);
    GrassrootsZK.setUnlockedOrgSk(sk);
    out.textContent = 'Org key unlocked locally in browser memory! Server never saw your shares.';
  } catch (e) {
    out.textContent = 'Unlock failed: ' + e.message;
  }
});

// Phase 0: Client-Side Encrypted CSV Importer
let PENDING_CSV_ROWS = [];
document.getElementById('csvFileInput').addEventListener('change', async (ev) => {
  const file = ev.target.files && ev.target.files[0];
  const prev = document.getElementById('csvPreviewBox');
  const btn = document.getElementById('csvImportBtn');
  if (!file) { PENDING_CSV_ROWS = []; btn.disabled = true; prev.textContent = ''; return; }
  const text = await file.text();
  PENDING_CSV_ROWS = parseCsvText(text);
  if (!PENDING_CSV_ROWS.length) {
    prev.textContent = 'No valid supporter rows found in CSV.';
    btn.disabled = true;
    return;
  }
  const sample = PENDING_CSV_ROWS.slice(0, 5).map(r => `${r.handle_or_name} (${r.district || 'no district'} • ${r.stance})`).join(' | ');
  prev.textContent = `Ready to import ${PENDING_CSV_ROWS.length} rows. Preview: ${sample}`;
  btn.disabled = false;
});

document.getElementById('csvImportBtn').addEventListener('click', async () => {
  const st = document.getElementById('csvImportStatus');
  if (!PENDING_CSV_ROWS.length) return;
  const orgPk = STATE && STATE.zk && STATE.zk.org_pk;
  const anonOrYouth = !!(STATE && STATE.pack && (STATE.pack.anonymous_mode || STATE.pack.youth_mode));
  st.textContent = 'Encrypting & uploading in batches of 25…';
  let total = 0;
  for (let i = 0; i < PENDING_CSV_ROWS.length; i += 25) {
    const slice = PENDING_CSV_ROWS.slice(i, i + 25);
    const batch = [];
    for (const r of slice) {
      if (anonOrYouth && r.contact) {
        st.textContent = 'Blocked: Anonymous/Youth Mode refuses importing phone numbers or emails.';
        return;
      }
      const pid = crypto.randomUUID ? crypto.randomUUID() : ('imp-' + Date.now() + '-' + Math.random().toString(36).slice(2, 8));
      if (orgPk && window.crypto && window.crypto.subtle) {
        const env = await GrassrootsZK.seal(orgPk, 'people.zk|' + pid, JSON.stringify({
          handle: r.handle_or_name, contact: r.contact, district: r.district
        }));
        batch.push({ id: pid, handle_or_name: '', contact: '', district: '', stance: r.stance, zk_envelope: env });
      } else {
        batch.push({ id: pid, handle_or_name: r.handle_or_name, contact: r.contact, district: r.district, stance: r.stance });
      }
    }
    const res = await apiPost('/api/people/import-batch', { rows: batch });
    if (res.error) { st.textContent = 'Import stopped: ' + res.error; return; }
    total += (res.imported || 0);
  }
  st.textContent = `Imported ${total} supporter(s) cleanly!`;
  PENDING_CSV_ROWS = [];
  document.getElementById('csvImportBtn').disabled = true;
  await loadState();
});
document.getElementById('splitKeyBtn').addEventListener('click', async () => {
  const res = await apiPost('/api/backup/my-share', {});
  const box = document.getElementById('vaultResultBox');
  box.style.display = 'block';
  if (res.error) { box.textContent = res.error; return; }
  box.innerHTML = html`<strong>Your Recovery Share (#${res.share_index} of ${res.total}, shown once — save offline):</strong><br><code style="display:block;margin-top:4px;word-break:break-all;">${res.share}</code><p class="small" style="margin:6px 0 0;">Any 2 of 3 steward shares rebuild <code>master.key</code> via <code>pod-server recover-key</code>.</p>`;
});

document.getElementById('pulseBtn').addEventListener('click', async () => {
  await apiPost('/api/pulse', {
    person_handle: document.getElementById('pHandle').value.trim() || 'Volunteer',
    workload: parseInt(document.getElementById('pLoad').value, 10),
    readiness: parseInt(document.getElementById('pReady').value, 10),
    rest_switch: document.getElementById('pRest').checked,
    need_backup: document.getElementById('pBackup').checked
  });
  await loadState();
});

// ================= PHASE 1: PETITIONS, WRITE-TO-BOARD & MULTI-SHIFT EVENTS =================
function renderPetitionsAndEvents(ringNum) {
  const createPetBox = document.getElementById('createPetitionBox');
  const createEvBox = document.getElementById('createEventBox');
  const bcBox = document.getElementById('broadcastStudioBox');
  if (createPetBox) createPetBox.style.display = ringNum >= 3 ? 'block' : 'none';
  if (createEvBox) createEvBox.style.display = ringNum >= 3 ? 'block' : 'none';
  if (bcBox) bcBox.style.display = ringNum >= 3 ? 'block' : 'none';

  const annList = document.getElementById('announcementsListBox');
  const anns = (STATE && STATE.announcements) ? STATE.announcements : [];
  if (annList) {
    annList.innerHTML = '';
    if (!anns.length) {
      const p = document.createElement('p');
      p.className = 'small';
      p.textContent = 'No public announcements yet.';
      annList.appendChild(p);
    } else {
      for (const a of anns.slice(0, 6)) {
        const div = document.createElement('div');
        div.className = 'card soft';
        div.style.marginBottom = '6px';
        div.innerHTML = html`<strong>${a.title}</strong><div class="small">${a.body}</div>`;
        annList.appendChild(div);
      }
    }
  }
  const bcHist = document.getElementById('bcHistoryBox');
  if (bcHist && STATE && STATE.broadcasts) {
    bcHist.innerHTML = '';
    if (STATE.broadcasts.length) {
      const h = document.createElement('strong');
      h.textContent = 'Recent Broadcast Counts (Zero PII stored):';
      bcHist.appendChild(h);
      for (const b of STATE.broadcasts.slice(0, 5)) {
        const line = document.createElement('div');
        line.textContent = `${b.channel.toUpperCase()} (${b.provider}) • "${b.subject}" • eligible=${b.recipient_count} sent=${b.sent_count}${b.dry_run ? ' [DRY RUN]' : ''}`;
        bcHist.appendChild(line);
      }
    }
  }
  if (typeof updateBroadcastMatchCount === 'function') updateBroadcastMatchCount();

  const ladBox = document.getElementById('laddersDueBox');
  const ladCreate = document.getElementById('ladderCreateBox');
  if (ladCreate) ladCreate.style.display = ringNum >= 3 ? 'block' : 'none';
  if (ladBox) {
    ladBox.innerHTML = '';
    const due = (STATE && STATE.ladder_due) || [];
    if (!due.length) {
      ladBox.textContent = 'No due follow-up ladder items right now.';
    } else {
      for (const item of due.slice(0, 10)) {
        const row = document.createElement('div');
        row.style.cssText = 'display:flex;justify-content:space-between;align-items:center;gap:6px;padding:4px 0;border-bottom:1px solid #e2e8f0;';
        const txt = document.createElement('span');
        txt.textContent = `${item.ladder_name} • ${item.prompt} (ID: ${item.person_id.slice(0, 8)}…)`;
        const btn = document.createElement('button');
        btn.className = 'btn soft';
        btn.style.padding = '3px 8px';
        btn.textContent = 'Mark Sent';
        btn.addEventListener('click', async () => {
          await apiPost('/api/ladders/queue/' + encodeURIComponent(item.id) + '/advance', {});
          await loadState();
        });
        row.appendChild(txt);
        row.appendChild(btn);
        ladBox.appendChild(row);
      }
    }
  }

  const coBox = document.getElementById('coalitionsListBox');
  if (coBox) {
    coBox.innerHTML = '';
    const cols = (STATE && STATE.coalitions) || [];
    if (!cols.length) {
      coBox.textContent = 'No coalition events yet (member lists never merge).';
    } else {
      for (const c of cols.slice(0, 4)) {
        const div = document.createElement('div');
        div.style.marginBottom = '6px';
        const a = document.createElement('a');
        a.href = '/c/' + encodeURIComponent(c.id);
        a.target = '_blank';
        a.textContent = `${c.title} (${c.combined_count} combined)`;
        div.appendChild(a);
        coBox.appendChild(div);
      }
    }
  }

  const plBox = document.getElementById('pledgeListBox');
  if (plBox) {
    plBox.innerHTML = '';
    const pledges = (STATE && STATE.pledge_goals) || [];
    for (const p of pledges.slice(0, 4)) {
      const pct = p.goal_cents > 0 ? Math.min(100, Math.round((p.raised_cents * 100) / p.goal_cents)) : 0;
      const d = document.createElement('div');
      d.style.marginBottom = '6px';
      d.textContent = `${p.title}: $${(p.raised_cents / 100).toFixed(0)} / $${(p.goal_cents / 100).toFixed(0)} (${pct}%)`;
      plBox.appendChild(d);
    }
  }

  const petList = document.getElementById('petitionsListBox');
  const pets = (STATE && STATE.petitions) ? STATE.petitions : [];
  if (petList) {
    petList.innerHTML = '';
    if (!pets.length) {
      const p = document.createElement('p');
      p.className = 'small';
      p.textContent = 'No active petitions yet. Ring 3/4 organizers can publish one below.';
      petList.appendChild(p);
    } else {
      for (const pet of pets) {
        const pct = Math.min(100, Math.round(((pet.signature_count || 0) / Math.max(1, pet.goal_signatures || 100)) * 100));
        const card = document.createElement('div');
        card.className = 'card soft';
        card.style.marginBottom = '10px';
        card.innerHTML = html`
          <strong>${pet.title}</strong>
          <div class="small">Target: ${pet.target_name} &bull; <strong>${pet.signature_count} / ${pet.goal_signatures}</strong> signatures (${pct}%)</div>
          <div style="height:8px;background:#e5dfd5;border-radius:999px;overflow:hidden;margin:6px 0;"><div style="height:100%;width:${pct}%;background:#166534;"></div></div>
          <p class="small" style="margin:6px 0;">${pet.demand_body}</p>
        `;
        const btnRow = document.createElement('div');
        btnRow.style.cssText = 'display:flex;flex-wrap:wrap;gap:6px;margin-top:8px;';

        const signBtn = document.createElement('button');
        signBtn.className = 'btn';
        signBtn.textContent = 'Sign This Petition';
        signBtn.addEventListener('click', async () => {
          const anonOrYouth = !!(STATE.pack && (STATE.pack.anonymous_mode || STATE.pack.youth_mode));
          const name = anonOrYouth ? '' : (prompt('Your Name (or leave blank for anonymous codename):') || '');
          const zip = prompt('Your Neighborhood or ZIP:') || '';
          const comment = prompt('Add 1 personal sentence in your own voice (optional):') || '';
          const contact = anonOrYouth ? '' : (prompt('Optional email/phone for updates (leave blank for none):') || '');
          let body = { display_name: name, zip_or_district: zip, comment_text: comment, contact };
          if (STATE.zk && STATE.zk.org_pk && window.crypto && window.crypto.subtle) {
            const sigId = crypto.randomUUID ? crypto.randomUUID() : ('sig-' + Date.now());
            const env = await GrassrootsZK.seal(STATE.zk.org_pk, 'petition_sig.zk|' + sigId, JSON.stringify({ name, zip, comment, contact }));
            body = { sig_id: sigId, display_name: '', zip_or_district: '', comment_text: '', contact: '', zk_envelope: env };
          }
          const res = await apiPost('/api/petitions/' + encodeURIComponent(pet.id) + '/sign', body);
          if (res.error) alert(res.error);
          else { alert(`Signed! Total signatures: ${res.total_signatures}`); await loadState(); }
        });
        btnRow.appendChild(signBtn);

        if (pet.letter_mode && pet.target_email) {
          const mailA = document.createElement('a');
          mailA.className = 'btn sec';
          mailA.style.textDecoration = 'none';
          mailA.textContent = 'Write to the Board (Email)';
          mailA.href = `mailto:${encodeURIComponent(pet.target_email)}?subject=${encodeURIComponent(pet.title)}&body=${encodeURIComponent(pet.demand_body + '\n\n[Add 1 sentence in your own words about why this matters to your block!]')}`;
          btnRow.appendChild(mailA);
        }

        if (ringNum >= 3) {
          const pktA = document.createElement('a');
          pktA.className = 'btn soft';
          pktA.style.textDecoration = 'none';
          pktA.target = '_blank';
          pktA.href = '/print/petition-packet/' + encodeURIComponent(pet.id);
          pktA.textContent = 'Print Clerk Packet';
          btnRow.appendChild(pktA);

          if (STATE.zk && STATE.zk.zk_mode) {
            const zkPktBtn = document.createElement('button');
            zkPktBtn.className = 'btn sec';
            zkPktBtn.textContent = 'Print Decrypted Packet (ZK)';
            zkPktBtn.addEventListener('click', async () => {
              const sk = GrassrootsZK.getUnlockedSk();
              const orgPk = STATE.zk && STATE.zk.org_pk;
              if (!sk || !orgPk) {
                alert('Unlock your Steward Key Vault first to decrypt signer names locally.');
                return;
              }
              const sigs = pet.signatures || [];
              const win = window.open('', '_blank', 'noopener');
              if (!win) { alert('Allow popups to open the printable Clerk Packet.'); return; }
              const d = win.document;
              d.title = 'Clerk Petition Packet — ' + (pet.title || 'Petition');
              const style = d.createElement('style');
              style.textContent = 'body{font-family:system-ui,-apple-system,sans-serif;max-width:780px;margin:28px auto;padding:0 16px;color:#111}h1{font-size:22px;margin:0 0 6px}p{margin:6px 0}table{width:100%;border-collapse:collapse;margin-top:14px;font-size:14px}th,td{border:1px solid #cbd5e1;padding:7px 9px;text-align:left}th{background:#f1f5f9}@media print{.no-print{display:none}}';
              d.head.appendChild(style);
              const printBtn = d.createElement('button');
              printBtn.className = 'no-print';
              printBtn.textContent = 'Print / Save PDF';
              printBtn.style.cssText = 'padding:8px 14px;margin-bottom:14px;cursor:pointer;';
              printBtn.addEventListener('click', () => win.print());
              d.body.appendChild(printBtn);
              const h1 = d.createElement('h1');
              h1.textContent = pet.title || 'Petition';
              d.body.appendChild(h1);
              const meta = d.createElement('p');
              meta.textContent = `To: ${pet.target_name || 'Decision Board'} • Total Signatures: ${pet.signature_count || sigs.length}`;
              d.body.appendChild(meta);
              const demand = d.createElement('p');
              demand.textContent = pet.demand_body || '';
              d.body.appendChild(demand);
              const tbl = d.createElement('table');
              const thead = d.createElement('thead');
              const htr = d.createElement('tr');
              for (const col of ['#', 'Supporter', 'ZIP / District', 'Comment', 'Date']) {
                const th = d.createElement('th');
                th.textContent = col;
                htr.appendChild(th);
              }
              thead.appendChild(htr);
              tbl.appendChild(thead);
              const tbody = d.createElement('tbody');
              let idx = 0;
              for (const s of sigs) {
                idx += 1;
                let name = s.display_name || 'Supporter';
                let zip = s.zip_or_district || '';
                let comment = s.comment_text || '';
                if (s.zk_envelope) {
                  try {
                    const opened = JSON.parse(await GrassrootsZK.open(orgPk, sk, 'petition_sig.zk|' + s.id, s.zk_envelope));
                    name = opened.name || name;
                    zip = opened.zip || zip;
                    comment = opened.comment || comment;
                  } catch {
                    name = '[Unable to decrypt]';
                  }
                }
                const tr = d.createElement('tr');
                for (const val of [String(idx), name, zip, comment, (s.created_at || '').slice(0, 10)]) {
                  const td = d.createElement('td');
                  td.textContent = val;
                  tr.appendChild(td);
                }
                tbody.appendChild(tr);
              }
              tbl.appendChild(tbody);
              d.body.appendChild(tbl);
            });
            btnRow.appendChild(zkPktBtn);
          }
        }
        if (pet.slug) {
          const shareA = document.createElement('a');
          shareA.className = 'btn soft';
          shareA.style.textDecoration = 'none';
          shareA.target = '_blank';
          shareA.href = '/p/' + encodeURIComponent(pet.slug);
          shareA.textContent = 'Public Share Page (/p/' + pet.slug + ')';
          btnRow.appendChild(shareA);
        }
        card.appendChild(btnRow);
        petList.appendChild(card);
      }
    }
  }

  const evList = document.getElementById('eventsListBox');
  const events = (STATE && STATE.events) ? STATE.events : [];
  if (evList) {
    evList.innerHTML = '';
    if (!events.length) {
      const p = document.createElement('p');
      p.className = 'small';
      p.textContent = 'No upcoming events scheduled yet. Ring 3/4 organizers can publish one below.';
      evList.appendChild(p);
    } else {
      for (const ev of events) {
        const card = document.createElement('div');
        card.className = 'card soft';
        card.style.marginBottom = '10px';
        card.innerHTML = html`
          <strong>${ev.title}</strong>
          <div class="small">${ev.event_date} &bull; ${ev.neighborhood} ${ev.exact_address ? '(' + ev.exact_address + ')' : ''}</div>
          <p class="small" style="margin:6px 0;">${ev.description}</p>
          <div style="margin-bottom:6px;"><a class="btn soft" href="/e/${encodeURIComponent(ev.id)}" target="_blank" style="text-decoration:none;">Public Event Link (/e/${ev.id.slice(0, 8)}…)</a></div>
        `;
        for (const sh of (ev.shifts || [])) {
          const shRow = document.createElement('div');
          shRow.style.cssText = 'display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:6px;padding:6px 0;border-top:1px solid #e5dfd5;';
          const info = document.createElement('span');
          info.className = 'small';
          info.innerHTML = html`<strong>${sh.label}</strong> (${sh.start_time}–${sh.end_time}) &bull; ${sh.spots_left}/${sh.capacity} spots left &bull; ${sh.attended_count} checked in`;
          const actions = document.createElement('span');
          actions.style.cssText = 'display:flex;gap:6px;flex-wrap:wrap;';

          const rsvpBtn = document.createElement('button');
          rsvpBtn.className = 'btn';
          rsvpBtn.textContent = sh.spots_left > 0 ? 'RSVP Shift' : 'Full';
          rsvpBtn.disabled = sh.spots_left <= 0;
          rsvpBtn.addEventListener('click', async () => {
            const anonOrYouth = !!(STATE.pack && (STATE.pack.anonymous_mode || STATE.pack.youth_mode));
            const handle = anonOrYouth ? '' : (prompt('Your Name or Handle:') || '');
            const contact = anonOrYouth ? '' : (prompt('Optional email/phone (leave blank for zero-PII .ics reminder only):') || '');
            let body = { display_handle: handle, contact };
            if (STATE.zk && STATE.zk.org_pk && window.crypto && window.crypto.subtle) {
              const rsvpId = crypto.randomUUID ? crypto.randomUUID() : ('rsvp-' + Date.now());
              const env = await GrassrootsZK.seal(STATE.zk.org_pk, 'shift_rsvp.zk|' + rsvpId, JSON.stringify({ handle, contact }));
              body = { rsvp_id: rsvpId, display_handle: '', contact: '', zk_envelope: env };
            }
            const res = await apiPost('/api/shifts/' + encodeURIComponent(sh.id) + '/rsvp', body);
            if (res.error) alert(res.error);
            else { alert('RSVP confirmed! Tap "Add Reminder (.ics)" for 24h & 2h device alarms.'); await loadState(); }
          });

          const icsA = document.createElement('a');
          icsA.className = 'btn soft';
          icsA.style.textDecoration = 'none';
          icsA.href = sh.ics_url;
          icsA.textContent = 'Add Reminder (.ics)';

          actions.appendChild(rsvpBtn);
          actions.appendChild(icsA);
          shRow.appendChild(info);
          shRow.appendChild(actions);
          card.appendChild(shRow);

          if (ringNum >= 2 && sh.rsvps && sh.rsvps.length) {
            const rosterDiv = document.createElement('div');
            rosterDiv.className = 'small';
            rosterDiv.style.paddingLeft = '10px';
            for (const r of sh.rsvps) {
              const line = document.createElement('div');
              line.style.cssText = 'display:flex;justify-content:space-between;align-items:center;padding:2px 0;';
              const lbl = document.createElement('span');
              lbl.textContent = `${r.display_handle} — ${r.attended ? 'Attended' : 'RSVPed'}`;
              line.appendChild(lbl);
              if (!r.attended) {
                const checkBtn = document.createElement('button');
                checkBtn.className = 'btn soft';
                checkBtn.style.padding = '2px 8px';
                checkBtn.textContent = 'Mark Attended';
                checkBtn.addEventListener('click', async () => {
                  await apiPost('/api/shifts/rsvps/' + encodeURIComponent(r.id) + '/attend', {});
                  await loadState();
                });
                line.appendChild(checkBtn);
              }
              rosterDiv.appendChild(line);
            }
            card.appendChild(rosterDiv);
          }
        }
        evList.appendChild(card);
      }
    }
  }
}

document.getElementById('createPetitionBtn').addEventListener('click', async () => {
  const res = await apiPost('/api/petitions', {
    title: document.getElementById('petTitle').value.trim(),
    target_name: document.getElementById('petTarget').value.trim() || 'Local Board',
    target_email: document.getElementById('petEmail').value.trim(),
    demand_body: document.getElementById('petDemand').value.trim(),
    goal_signatures: parseInt(document.getElementById('petGoal').value, 10) || 100,
    letter_mode: document.getElementById('petLetterMode').checked
  });
  const msg = document.getElementById('petCreateMsg');
  if (res.error) { msg.textContent = res.error; return; }
  msg.textContent = 'Petition published!';
  document.getElementById('petTitle').value = '';
  document.getElementById('petDemand').value = '';
  await loadState();
});

document.getElementById('createEventBtn').addEventListener('click', async () => {
  const shifts = [{
    label: document.getElementById('sh1Label').value.trim() || 'Main Shift',
    start_time: document.getElementById('sh1Start').value.trim() || '10:00',
    end_time: document.getElementById('sh1End').value.trim() || '12:00',
    capacity: parseInt(document.getElementById('sh1Cap').value, 10) || 15
  }];
  const sh2 = document.getElementById('sh2Label').value.trim();
  if (sh2) {
    shifts.push({
      label: sh2,
      start_time: document.getElementById('sh2Start').value.trim() || '14:00',
      end_time: document.getElementById('sh2End').value.trim() || '16:00',
      capacity: parseInt(document.getElementById('sh2Cap').value, 10) || 15
    });
  }
  const exactAddr = document.getElementById('evAddress').value.trim();
  let evId = undefined;
  let exactAddrField = exactAddr;
  let exactAddrZk = undefined;
  if (exactAddr && STATE.zk && STATE.zk.org_pk && window.crypto && window.crypto.subtle) {
    evId = crypto.randomUUID ? crypto.randomUUID() : ('ev-' + Date.now());
    exactAddrZk = await GrassrootsZK.seal(STATE.zk.org_pk, 'events.addr_zk|' + evId, exactAddr);
    exactAddrField = '';
  }
  const res = await apiPost('/api/events', {
    id: evId,
    title: document.getElementById('evTitle').value.trim(),
    description: document.getElementById('evDesc').value.trim(),
    event_date: document.getElementById('evDate').value.trim(),
    neighborhood: document.getElementById('evNeighborhood').value.trim(),
    exact_address: exactAddrField,
    exact_address_zk: exactAddrZk,
    shifts
  });
  const msg = document.getElementById('evCreateMsg');
  if (res.error) { msg.textContent = res.error; return; }
  msg.textContent = 'Event & shifts published!';
  document.getElementById('evTitle').value = '';
  document.getElementById('evDesc').value = '';
  await loadState();
});

async function getSegmentedRecipientsInRam() {
  const stance = document.getElementById('bcStance').value;
  const dist = document.getElementById('bcDistrict').value.trim().toLowerCase();
  const optedOut = new Set((STATE && STATE.opted_out_person_ids) || []);
  const people = (STATE && STATE.people) || [];
  const sk = GrassrootsZK.getUnlockedSk();
  const orgPk = STATE && STATE.zk && STATE.zk.org_pk;
  const out = [];
  for (const p of people) {
    if (optedOut.has(p.id)) continue;
    let pStance = p.stance || 'on_the_fence';
    let pDist = p.district || '';
    let contact = p.contact_info || '';
    let handle = p.handle_or_name || 'Supporter';
    if (p.zk_envelope && sk && orgPk) {
      try {
        const opened = JSON.parse(await GrassrootsZK.open(orgPk, sk, 'people.zk|' + p.id, p.zk_envelope));
        pStance = opened.stance || pStance;
        pDist = opened.district || pDist;
        contact = opened.contact || contact;
        handle = opened.handle || handle;
      } catch {}
    }
    if (stance !== 'all' && pStance !== stance) continue;
    if (dist && !pDist.toLowerCase().includes(dist)) continue;
    out.push({ person_id: p.id, handle, destination: contact });
  }
  return out;
}

async function updateBroadcastMatchCount() {
  const el = document.getElementById('bcMatchCount');
  if (!el || !STATE) return;
  const list = await getSegmentedRecipientsInRam();
  const withContact = list.filter(x => x.destination && x.destination.trim().length > 0).length;
  el.textContent = `Local RAM Match: ${list.length} supporters (${withContact} with contact info, opted-out auto-excluded)`;
}

['bcStance', 'bcDistrict'].forEach(id => {
  const el = document.getElementById(id);
  if (el) el.addEventListener('input', updateBroadcastMatchCount);
  if (el) el.addEventListener('change', updateBroadcastMatchCount);
});

async function runBroadcastDispatch(dryRun) {
  const msg = document.getElementById('bcStatusMsg');
  const channel = document.getElementById('bcChannel').value;
  const provider = document.getElementById('bcProvider').value;
  const subject = document.getElementById('bcSubject').value.trim();
  const body = document.getElementById('bcBody').value.trim();
  const stance = document.getElementById('bcStance').value;
  const dist = document.getElementById('bcDistrict').value.trim();
  const segLabel = `${stance}${dist ? ' • ' + dist : ''}`;
  const recs = await getSegmentedRecipientsInRam();
  const res = await apiPost('/api/broadcasts/dispatch', {
    channel,
    provider,
    subject,
    body,
    segment_label: segLabel,
    dry_run: dryRun,
    api_key: document.getElementById('bcApiKey').value.trim(),
    account_sid: document.getElementById('bcSid').value.trim(),
    from_addr: document.getElementById('bcFrom').value.trim(),
    recipients: recs.map(r => ({ person_id: r.person_id, destination: r.destination }))
  });
  if (res.error) { msg.textContent = res.error; return; }
  if (res.announcement) {
    msg.textContent = 'Zero-PII Announcement published!';
  } else if (res.dry_run) {
    msg.textContent = `Dry-Run OK: ${res.eligible_count} eligible, ${res.skipped_opted_out} opted-out skipped. Unsub link format: ${res.sample_unsub_path}`;
  } else {
    msg.textContent = `Dispatched: ${res.sent_count} sent, ${res.failed_count} failed, ${res.skipped_opted_out} opted-out skipped.`;
  }
  await loadState();
}

document.getElementById('bcDryRunBtn').addEventListener('click', () => runBroadcastDispatch(true));
document.getElementById('bcSendBtn').addEventListener('click', () => runBroadcastDispatch(false));
document.getElementById('bcHandoffBtn').addEventListener('click', async () => {
  const list = document.getElementById('bcHandoffList');
  const subject = document.getElementById('bcSubject').value.trim();
  const body = document.getElementById('bcBody').value.trim();
  const recs = (await getSegmentedRecipientsInRam()).filter(r => r.destination);
  list.innerHTML = '';
  if (!recs.length) { list.textContent = 'No matching supporters with unlocked contact info.'; return; }
  for (const r of recs.slice(0, 25)) {
    const a = document.createElement('a');
    a.className = 'btn soft';
    a.style.cssText = 'display:inline-block;margin:3px;text-decoration:none;';
    const isEmail = r.destination.includes('@');
    a.href = isEmail
      ? `mailto:${encodeURIComponent(r.destination)}?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body)}`
      : `sms:${encodeURIComponent(r.destination)}?&body=${encodeURIComponent(body)}`;
    a.textContent = `${isEmail ? 'Email' : 'Text'} ${r.handle}`;
    list.appendChild(a);
  }
});

document.getElementById('bcSaveCfgBtn').addEventListener('click', async () => {
  const msg = document.getElementById('bcStatusMsg');
  const provider = document.getElementById('bcProvider').value;
  const cfgId = 'sender-' + provider;
  const cfgJson = JSON.stringify({
    api_key: document.getElementById('bcApiKey').value.trim(),
    account_sid: document.getElementById('bcSid').value.trim(),
    from_addr: document.getElementById('bcFrom').value.trim()
  });
  let zkEnv = undefined;
  let plainCfg = cfgJson;
  if (STATE.zk && STATE.zk.org_pk && window.crypto && window.crypto.subtle) {
    zkEnv = await GrassrootsZK.seal(STATE.zk.org_pk, 'sender_configs.zk|' + cfgId, cfgJson);
    plainCfg = '';
  }
  const res = await apiPost('/api/sender-configs', {
    id: cfgId,
    provider,
    label: provider.toUpperCase() + ' Sender',
    config_json: plainCfg,
    zk_envelope: zkEnv
  });
  msg.textContent = res.error ? res.error : `Saved ${provider} sender config (${zkEnv ? 'ZK-sealed' : 'encrypted'}).`;
  await loadState();
});

const createLadBtn = document.getElementById('createLadderBtn');
if (createLadBtn) {
  createLadBtn.addEventListener('click', async () => {
    const name = document.getElementById('ladName').value.trim();
    const trigger_event = document.getElementById('ladTrigger').value;
    const prompt = document.getElementById('ladPrompt').value.trim();
    if (!name || !prompt) return;
    await apiPost('/api/ladders', { name, trigger_event, steps: [{ delay_hours: 0, prompt }] });
    document.getElementById('ladName').value = '';
    document.getElementById('ladPrompt').value = '';
    await loadState();
  });
}

(function initWebLangToggle() {
  const ES_TABS = {
    'org-dash': 'Panel Org',
    'mobius': '1. Tablero Möbius',
    'checkin': '2. Registro QR',
    'actions': '2b. Peticiones y Turnos',
    'fence': '3. Indecisos',
    'maps': '4. Mapa de Caminata',
    'speak': '5. Testimonio 3-Min',
    'vault': '6. Bóveda Ring 3',
    'pulse': '7. Pulso y Reportes',
    'ai': '8. Ayudante Local'
  };
  const EN_TABS = {
    'org-dash': 'Org Dashboard',
    'mobius': '1. Möbius Board',
    'checkin': '2. QR Check-In & Rides',
    'actions': '2b. Petitions & Shifts',
    'fence': '3. On-the-Fence Queue',
    'maps': '4. Interactive Map & Walk Arrows',
    'speak': '5. Speak-Up Teleprompter',
    'vault': '6. Ring 3 Vault & Anti-Spy',
    'pulse': '7. Pulse & Reports',
    'ai': '8. Optional Offline Helper'
  };
  function applyLang(lang) {
    const map = lang === 'es' ? ES_TABS : EN_TABS;
    document.querySelectorAll('#tabNav button[data-tab]').forEach(btn => {
      const k = btn.getAttribute('data-tab');
      if (map[k]) btn.textContent = map[k];
    });
    const tBtn = document.getElementById('langToggleBtn');
    if (tBtn) tBtn.textContent = lang === 'es' ? 'ES → EN' : 'EN → ES';
  }
  const btn = document.getElementById('langToggleBtn');
  if (btn) {
    let cur = localStorage.getItem('gr_lang') || 'en';
    applyLang(cur);
    btn.addEventListener('click', () => {
      cur = cur === 'en' ? 'es' : 'en';
      localStorage.setItem('gr_lang', cur);
      applyLang(cur);
    });
  }
})();

// ================= INTERACTIVE PAN/ZOOM MAP ENGINE (OSRM STREETS + OSM TILES + OFFLINE FALLBACK) =================
function haversineM(lat1, lng1, lat2, lng2) {
  const R = 6371000, dLat = (lat2 - lat1) * Math.PI / 180, dLng = (lng2 - lng1) * Math.PI / 180;
  const a = Math.sin(dLat / 2) ** 2 + Math.cos(lat1 * Math.PI / 180) * Math.cos(lat2 * Math.PI / 180) * Math.sin(dLng / 2) ** 2;
  return R * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
}
function bearingLbl(lat1, lng1, lat2, lng2) {
  const dLng = (lng2 - lng1) * Math.PI / 180;
  const y = Math.sin(dLng) * Math.cos(lat2 * Math.PI / 180);
  const x = Math.cos(lat1 * Math.PI / 180) * Math.sin(lat2 * Math.PI / 180) - Math.sin(lat1 * Math.PI / 180) * Math.cos(lat2 * Math.PI / 180) * Math.cos(dLng);
  const deg = (Math.atan2(y, x) * 180 / Math.PI + 360) % 360;
  return ['N','NE','E','SE','S','SW','W','NW'][Math.floor((deg + 22.5) / 45) % 8];
}
function renderTurnByTurnBar(route) {
  const bar = document.getElementById('turnByTurnBar');
  if (!route || route.stops.length < 2) { bar.innerHTML = '<strong>Turn-by-Turn Walk Cues:</strong> Add 2+ stops to see walking legs.'; return; }
  let totalM = 0;
  const legs = [];
  for (let i = 1; i < route.stops.length; i++) {
    const a = route.stops[i - 1], b = route.stops[i];
    const m = haversineM(a.lat, a.lng, b.lat, b.lng);
    totalM += m;
    const mins = Math.max(1, Math.round(m / 80));
    legs.push(`<strong>#${a.order}&rarr;#${b.order}</strong> ${bearingLbl(a.lat, a.lng, b.lat, b.lng)} ~${(m/1609.34).toFixed(2)}mi (${mins}m)`);
  }
  bar.innerHTML = `<strong>Walk Summary (~${(totalM/1609.34).toFixed(2)} mi / ${Math.max(1, Math.round(totalM/80))} min):</strong> ${legs.join(' &bull; ')}`;
}

async function fetchOsrmRoute(route) {
  if (!route || route.stops.length < 2 || OFFLINE_SIM || !navigator.onLine || (STATE && STATE.pack && STATE.pack.anonymous_mode)) return null;
  const key = route.id + ':' + route.stops.map(s => `${s.order}:${s.lat.toFixed(4)},${s.lng.toFixed(4)}`).join('|');
  if (OSRM_CACHE[key]) return OSRM_CACHE[key];
  try {
    const coords = route.stops.map(s => `${s.lng},${s.lat}`).join(';');
    const res = await fetch(`https://router.project-osrm.org/route/v1/foot/${coords}?overview=full&geometries=geojson`);
    const data = await res.json();
    const geom = data && data.routes && data.routes[0] && data.routes[0].geometry && data.routes[0].geometry.coordinates;
    if (geom && geom.length) { OSRM_CACHE[key] = geom; drawInteractiveMap(); return geom; }
  } catch (_) {}
  return null;
}

function lon2x(lon, z) { return ((lon + 180) / 360) * Math.pow(2, z) * 256; }
function lat2y(lat, z) {
  const rad = lat * Math.PI / 180;
  return ((1 - Math.log(Math.tan(rad) + 1 / Math.cos(rad)) / Math.PI) / 2) * Math.pow(2, z) * 256;
}
function x2lon(x, z) { return (x / (Math.pow(2, z) * 256)) * 360 - 180; }
function y2lat(y, z) {
  const n = Math.PI - (2 * Math.PI * y) / (Math.pow(2, z) * 256);
  return (180 / Math.PI) * Math.atan(0.5 * (Math.exp(n) - Math.exp(-n)));
}

function getMapTransform() {
  const p = STATE.pack;
  const z = Math.max(10, Math.min(16, (p.map_zoom || 12) + MAP_ZOOM_DELTA));
  const shell = document.getElementById('mapShell');
  const w = shell.clientWidth || 800;
  const h = shell.clientHeight || 430;
  const cx = lon2x(p.map_center_lng, z) - MAP_PAN.x;
  const cy = lat2y(p.map_center_lat, z) - MAP_PAN.y;
  return { z, w, h, cx, cy, topLeftX: cx - w / 2, topLeftY: cy - h / 2 };
}

function drawInteractiveMap() {
  if (!STATE) return;
  const canvas = document.getElementById('tileCanvas');
  const svg = document.getElementById('mapSvg');
  const { z, w, h, topLeftX, topLeftY } = getMapTransform();
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ebe6dc';
  ctx.fillRect(0, 0, w, h);

  ctx.strokeStyle = '#d8d0c3';
  ctx.lineWidth = 1;
  for (let gx = (-topLeftX % 64); gx < w; gx += 64) { ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, h); ctx.stroke(); }
  for (let gy = (-topLeftY % 64); gy < h; gy += 64) { ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(w, gy); ctx.stroke(); }

  if (!OFFLINE_SIM && navigator.onLine && !(STATE && STATE.pack && STATE.pack.anonymous_mode)) {
    const xStart = Math.floor(topLeftX / 256), xEnd = Math.floor((topLeftX + w) / 256);
    const yStart = Math.floor(topLeftY / 256), yEnd = Math.floor((topLeftY + h) / 256);
    for (let tx = xStart; tx <= xEnd; tx++) {
      for (let ty = yStart; ty <= yEnd; ty++) {
        const key = `${z}/${tx}/${ty}`;
        const px = tx * 256 - topLeftX, py = ty * 256 - topLeftY;
        if (TILE_CACHE[key] && TILE_CACHE[key].complete && TILE_CACHE[key].naturalWidth > 0) {
          ctx.drawImage(TILE_CACHE[key], px, py);
        } else if (!TILE_CACHE[key]) {
          const img = new Image();
          img.crossOrigin = 'anonymous';
          img.onload = () => drawInteractiveMap();
          img.src = `https://tile.openstreetmap.org/${z}/${tx}/${ty}.png`;
          TILE_CACHE[key] = img;
        }
      }
    }
  } else {
    ctx.fillStyle = '#92400e';
    ctx.font = 'bold 13px sans-serif';
    ctx.fillText('OFFLINE VECTOR GRID ACTIVE — ZERO CELL SIGNAL NEEDED', 14, h - 42);
  }

  let svgHtml = '';
  // Compass Rose
  svgHtml += `<g transform="translate(${w - 34}, 36)"><circle cx="0" cy="0" r="18" fill="rgba(255,255,255,0.92)" stroke="#1b1a18" stroke-width="1.5"/><text x="0" y="-6" text-anchor="middle" font-size="9.5" font-weight="800" fill="#b83a24">N</text><text x="0" y="13" text-anchor="middle" font-size="8" fill="#57534e">S</text><text x="-10" y="3" text-anchor="middle" font-size="8" fill="#57534e">W</text><text x="10" y="3" text-anchor="middle" font-size="8" fill="#57534e">E</text></g>`;

  // Districts
  (STATE.pack.districts || []).forEach(d => {
    const dx = lon2x(d.lng, z) - topLeftX, dy = lat2y(d.lat, z) - topLeftY;
    svgHtml += html`<g style="cursor:pointer" data-action="selectDistrict" data-id="${d.id}">
      <circle cx="${dx}" cy="${dy}" r="26" fill="rgba(29,78,216,0.14)" stroke="#1d4ed8" stroke-width="2" stroke-dasharray="4,3"/>
      <text x="${dx}" y="${dy + 4}" text-anchor="middle" fill="#1e3a8a" font-size="11" font-weight="800">${d.name}</text>
    </g>`;
  });

  const route = (STATE.walk_routes || [])[0];
  if (route && route.stops.length) {
    const pts = route.stops.map(s => ({ s, x: lon2x(s.lng, z) - topLeftX, y: lat2y(s.lat, z) - topLeftY }));
    const osrmKey = route.id + ':' + route.stops.map(s => `${s.order}:${s.lat.toFixed(4)},${s.lng.toFixed(4)}`).join('|');
    const osrmCoords = OSRM_CACHE[osrmKey];
    if (!osrmCoords) fetchOsrmRoute(route);

    if (osrmCoords && osrmCoords.length > 1) {
      const poly = osrmCoords.map(([ln, lt]) => `${(lon2x(ln, z) - topLeftX).toFixed(1)},${(lat2y(lt, z) - topLeftY).toFixed(1)}`).join(' ');
      svgHtml += `<polyline points="${poly}" fill="none" stroke="#b83a24" stroke-width="4.5" stroke-linejoin="round" stroke-linecap="round" opacity="0.88"/>`;
    } else {
      for (let i = 0; i < pts.length - 1; i++) {
        svgHtml += `<line x1="${pts[i].x}" y1="${pts[i].y}" x2="${pts[i+1].x}" y2="${pts[i+1].y}" stroke="#b83a24" stroke-width="4" stroke-dasharray="8,5"/>`;
      }
    }

    // Mid-leg directional chevrons + distance/time pills
    for (let i = 0; i < pts.length - 1; i++) {
      const a = pts[i], b = pts[i + 1];
      const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2;
      const angle = Math.atan2(b.y - a.y, b.x - a.x) * 180 / Math.PI;
      const m = haversineM(a.s.lat, a.s.lng, b.s.lat, b.s.lng);
      const dir = bearingLbl(a.s.lat, a.s.lng, b.s.lat, b.s.lng);
      const mins = Math.max(1, Math.round(m / 80));
      svgHtml += `<g transform="translate(${mx},${my}) rotate(${angle})"><polygon points="-8,-7 10,0 -8,7 -4,0" fill="#b83a24" stroke="#fff" stroke-width="1.3"/></g>`;
      svgHtml += `<rect x="${mx - 36}" y="${my + 10}" width="72" height="15" rx="7" fill="rgba(255,255,255,0.92)" stroke="#c7bfb3"/><text x="${mx}" y="${my + 21}" text-anchor="middle" fill="#1b1a18" font-size="9" font-weight="800">${(m/1609.34).toFixed(1)}mi ${mins}m ${dir}</text>`;
    }

    pts.forEach(({ s, x, y }, idx) => {
      const col = s.stance === 'with_us' ? '#166534' : s.stance === 'hard_no' ? '#991b1b' : '#d97706';
      if (idx === 0) svgHtml += `<rect x="${x-20}" y="${y-31}" width="40" height="13" rx="4" fill="#166534"/><text x="${x}" y="${y-21}" text-anchor="middle" fill="#fff" font-size="8.5" font-weight="800">START</text>`;
      else if (idx + 1 === pts.length) svgHtml += `<rect x="${x-22}" y="${y-31}" width="44" height="13" rx="4" fill="#1b1a18"/><text x="${x}" y="${y-21}" text-anchor="middle" fill="#fff" font-size="8.5" font-weight="800">FINISH</text>`;
      svgHtml += html`<g style="cursor:pointer" data-action="selectStop" data-id="${s.id}">
        <circle cx="${x}" cy="${y}" r="14" fill="${col}" stroke="#fff" stroke-width="2.5"/>
        <text x="${x}" y="${y + 4}" text-anchor="middle" fill="#fff" font-size="12" font-weight="800">${s.order}</text>
      </g>`;
    });
  }

  // Staging Areas (Purple Diamonds)
  (STATE.staging_areas || []).forEach(sa => {
    const sx = lon2x(sa.lng, z) - topLeftX, sy = lat2y(sa.lat, z) - topLeftY;
    svgHtml += html`<g style="cursor:pointer" data-action="selectStaging" data-id="${sa.id}">
      <polygon points="${sx},${sy-13} ${sx+13},${sy} ${sx},${sy+13} ${sx-13},${sy}" fill="#6b21a8" stroke="#fff" stroke-width="2.5"/>
      <text x="${sx}" y="${sy-16}" text-anchor="middle" fill="#6b21a8" font-size="9.5" font-weight="800">STAGING</text>
    </g>`;
  });

  // Live Active Field Notes (Amber Hazard Pins)
  (STATE.activity_notes || []).forEach(n => {
    if (n.lat == null || n.lng == null) return;
    const nx = lon2x(n.lng, z) - topLeftX, ny = lat2y(n.lat, z) - topLeftY;
    svgHtml += html`<g style="cursor:pointer" data-action="selectNote" data-id="${n.id}">
      <polygon points="${nx},${ny-14} ${nx+13},${ny+10} ${nx-13},${ny+10}" fill="#f59e0b" stroke="#1b1a18" stroke-width="2"/>
      <text x="${nx}" y="${ny+6}" text-anchor="middle" fill="#1b1a18" font-size="12" font-weight="900">!</text>
    </g>`;
  });

  svg.innerHTML = svgHtml;
}

window.selectDistrict = function(id) {
  const d = (STATE.pack.districts || []).find(x => x.id === id);
  if (!d) return;
  document.getElementById('selectedMapTitle').textContent = d.name;
  document.getElementById('selectedMapDetail').innerHTML = html`<p>${d.summary}</p><p class="small">Coords: ${d.lat.toFixed(4)}, ${d.lng.toFixed(4)}</p>`;
};

window.selectStaging = function(id) {
  const sa = (STATE.staging_areas || []).find(x => x.id === id);
  if (!sa) return;
  document.getElementById('selectedMapTitle').textContent = `Staging HQ: ${sa.name}`;
  document.getElementById('selectedMapDetail').innerHTML = html`
    <p><strong>${sa.address}</strong></p>
    <p><strong>Hours:</strong> ${sa.hours}</p>
    <p><strong>Supplies:</strong> ${sa.supplies}</p>
    <p class="small"><strong>Captain:</strong> ${sa.captain}</p>
  `;
};

window.selectNote = function(id) {
  const n = (STATE.activity_notes || []).find(x => x.id === id);
  if (!n) return;
  document.getElementById('selectedMapTitle').textContent = `Live Alert (${n.category.toUpperCase()})`;
  document.getElementById('selectedMapDetail').innerHTML = html`
    <p>${n.message}</p>
    <p class="small">Posted by ${n.author}</p>
    <button class="btn soft" data-action="resolveNote" data-id="${n.id}">Clear / Mark Resolved</button>
  `;
};

window.resolveNote = async function(id) {
  await apiPost(`/api/activity-notes/${id}/resolve`, {});
  await loadState();
};

window.selectStop = function(id) {
  const route = (STATE.walk_routes || [])[0];
  if (!route) return;
  const s = route.stops.find(x => x.id === id);
  if (!s) return;
  document.getElementById('selectedMapTitle').textContent = `Stop #${s.order}: ${s.label}`;
  document.getElementById('selectedMapDetail').innerHTML = html`
    <p><strong>${s.address}</strong></p>
    <p>${s.notes}</p>
    <div style="display:flex;gap:6px;flex-wrap:wrap;margin-top:8px;">
      <button class="btn green" data-action="setStopStance" data-id="${route.id}" data-arg="${s.id}" data-arg2="with_us">With Us</button>
      <button class="btn amber" data-action="setStopStance" data-id="${route.id}" data-arg="${s.id}" data-arg2="on_the_fence">On the Fence</button>
      <button class="btn red" data-action="setStopStance" data-id="${route.id}" data-arg="${s.id}" data-arg2="hard_no">Hard No</button>
    </div>
  `;
};

window.setStopStance = async function(routeId, stopId, stance) {
  await apiPost(`/api/walk-routes/${routeId}/stops/${stopId}/stance`, { stance });
  await loadState();
  selectStop(stopId);
};

window.moveStop = async function(routeId, stopId, delta) {
  await apiPost(`/api/walk-routes/${routeId}/stops/${stopId}/move`, { delta });
  await loadState();
};

document.getElementById('optimizeWalkBtn').addEventListener('click', async () => {
  const route = (STATE.walk_routes || [])[0];
  if (!route) return;
  await apiPost(`/api/walk-routes/${route.id}/optimize`, {});
  await loadState();
});

document.getElementById('postNoteBtn').addEventListener('click', async () => {
  const msg = document.getElementById('noteMsg').value.trim();
  if (!msg) return;
  const ring = parseInt(document.getElementById('ringPreview').value, 10);
  const res = await apiPost('/api/activity-notes', {
    category: document.getElementById('noteCat').value,
    message: msg,
    author: ring >= 3 ? 'Steward' : 'Vouched Organizer',
    lat: STATE.pack.map_center_lat,
    lng: STATE.pack.map_center_lng,
    ring
  });
  if (res.error) alert(res.error);
  else { document.getElementById('noteMsg').value = ''; await loadState(); }
});

// Map Pan + Click-to-Drop Stop / Staging / Field Note
const mapLayer = document.getElementById('mapLayer');
let dragging = false, moved = false, startPt = { x: 0, y: 0 };
mapLayer.addEventListener('pointerdown', (e) => {
  if (e.target.closest('g')) return;
  dragging = true; moved = false;
  startPt = { x: e.clientX, y: e.clientY };
});
window.addEventListener('pointermove', (e) => {
  if (!dragging) return;
  const dx = e.clientX - startPt.x, dy = e.clientY - startPt.y;
  if (Math.abs(dx) > 3 || Math.abs(dy) > 3) moved = true;
  MAP_PAN.x += dx; MAP_PAN.y += dy;
  startPt = { x: e.clientX, y: e.clientY };
  drawInteractiveMap();
});
window.addEventListener('pointerup', async (e) => {
  if (!dragging) return;
  dragging = false;
  if (!moved && MAP_MODE !== 'pan') {
    const rect = mapLayer.getBoundingClientRect();
    const { z, topLeftX, topLeftY } = getMapTransform();
    const lng = x2lon(topLeftX + (e.clientX - rect.left), z);
    const lat = y2lat(topLeftY + (e.clientY - rect.top), z);
    const route = (STATE.walk_routes || [])[0];
    if (MAP_MODE === 'stop' && route) {
      const label = prompt('New stop name (e.g. Corner Deli or School Gate):', 'New Field Stop');
      if (label) {
        await apiPost(`/api/walk-routes/${route.id}/stops`, { label, address: `${lat.toFixed(4)}, ${lng.toFixed(4)}`, lat, lng, notes: 'Added on interactive map' });
      }
    } else if (MAP_MODE === 'staging') {
      const name = prompt('Staging Area name (e.g. Library Side Lot):', 'Pop-Up Staging Table');
      if (name) {
        await apiPost('/api/staging-areas', { name, address: `${lat.toFixed(4)}, ${lng.toFixed(4)}`, lat, lng, hours: 'Today 12 PM – 5 PM', supplies: 'Flyers, clipboards, water', captain: 'Field Lead' });
      }
    } else if (MAP_MODE === 'note') {
      const message = prompt('Live field note (e.g. Heavy traffic at this corner):', 'Heavy traffic here — use side street');
      if (message) {
        const ring = parseInt(document.getElementById('ringPreview').value, 10);
        const res = await apiPost('/api/activity-notes', { category: 'traffic', message, author: 'Field Lead', lat, lng, ring });
        if (res.error) alert(res.error);
      }
    }
    setMapMode('pan');
    await loadState();
  }
});

function setMapMode(mode) {
  MAP_MODE = mode;
  document.getElementById('addStopModeBtn').classList.toggle('on', mode === 'stop');
  document.getElementById('addStagingModeBtn').classList.toggle('on', mode === 'staging');
  document.getElementById('addNoteModeBtn').classList.toggle('on', mode === 'note');
  mapLayer.classList.toggle('adding', mode !== 'pan');
}
document.getElementById('zoomInBtn').addEventListener('click', () => { MAP_ZOOM_DELTA = Math.min(4, MAP_ZOOM_DELTA + 1); drawInteractiveMap(); });
document.getElementById('zoomOutBtn').addEventListener('click', () => { MAP_ZOOM_DELTA = Math.max(-3, MAP_ZOOM_DELTA - 1); drawInteractiveMap(); });
document.getElementById('resetMapBtn').addEventListener('click', () => { MAP_PAN = { x: 0, y: 0 }; MAP_ZOOM_DELTA = 0; setMapMode('pan'); drawInteractiveMap(); });
document.getElementById('addStopModeBtn').addEventListener('click', () => setMapMode(MAP_MODE === 'stop' ? 'pan' : 'stop'));
document.getElementById('addStagingModeBtn').addEventListener('click', () => setMapMode(MAP_MODE === 'staging' ? 'pan' : 'staging'));
document.getElementById('addNoteModeBtn').addEventListener('click', () => setMapMode(MAP_MODE === 'note' ? 'pan' : 'note'));

// ================= LOCAL AI COACH (BOTH SIDES) =================
document.getElementById('aiSideVolBtn').addEventListener('click', () => {
  document.getElementById('aiSideVolBtn').className = 'btn';
  document.getElementById('aiSideOrgBtn').className = 'btn soft';
  document.getElementById('aiVolButtons').style.display = 'flex';
  document.getElementById('aiOrgButtons').style.display = 'none';
});
document.getElementById('aiSideOrgBtn').addEventListener('click', () => {
  document.getElementById('aiSideOrgBtn').className = 'btn';
  document.getElementById('aiSideVolBtn').className = 'btn soft';
  document.getElementById('aiOrgButtons').style.display = 'flex';
  document.getElementById('aiVolButtons').style.display = 'none';
});
document.getElementById('aiCoachScriptBtn').addEventListener('click', () => {
  const draft = `${document.getElementById('spWho').value} ${document.getElementById('spSeen').value} ${document.getElementById('spAsk').value}`;
  document.getElementById('aiPrompt').value = draft;
  document.querySelector('#tabNav button[data-tab="ai"]').click();
  runAi('volunteer', 'coach_testimony');
});

window.runAi = async function(side, task) {
  const ring = parseInt(document.getElementById('ringPreview').value, 10);
  const prompt = document.getElementById('aiPrompt').value.trim();
  const res = await fetch('/api/ai/assist', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ side, task, prompt, ring })
  });
  const data = await res.json();
  const box = document.getElementById('aiOutputBox');
  box.style.display = 'block';
  if (data.error) {
    document.getElementById('aiHeadline').textContent = 'Access Locked';
    document.getElementById('aiReply').textContent = data.error;
    document.getElementById('aiBullets').innerHTML = '';
    document.getElementById('aiPrivacy').textContent = '';
    return;
  }
  document.getElementById('aiEngineBadge').textContent = data.engine === 'local-llm' ? 'Local LLM Active' : 'Offline Rust Coach';
  document.getElementById('aiHeadline').textContent = data.headline;
  document.getElementById('aiReply').textContent = data.reply;
  document.getElementById('aiBullets').innerHTML = (data.bullets || []).map(b => html`<li>${b}</li>`).join('');
  document.getElementById('aiPrivacy').textContent = data.privacy_note;
};

function syncAiOptInUi() {
  const orgAllowed = localStorage.getItem('go_ai_org_allowed') !== 'false';
  const userOptedIn = localStorage.getItem('go_ai_user_opted_in') === 'true';
  const aiActive = orgAllowed && userOptedIn;

  const optBtn = document.getElementById('aiOptInBtn');
  optBtn.textContent = aiActive ? 'Helper: ON (Pod)' : 'Helper: OFF';
  optBtn.style.background = aiActive ? '#166534' : '#292524';
  optBtn.style.borderColor = aiActive ? '#22c55e' : '#44403c';

  document.getElementById('aiTabBtn').style.display = aiActive ? '' : 'none';
  document.getElementById('aiCoachScriptBtn').style.display = aiActive ? '' : 'none';

  const aiPane = document.getElementById('tab-ai');
  if (!aiActive && aiPane.classList.contains('active')) {
    document.querySelector('#tabNav button[data-tab="mobius"]').click();
  }

  document.getElementById('aiOrgAllowToggle').checked = orgAllowed;
  const userBtn = document.getElementById('aiUserOptInBtn');
  const statusEl = document.getElementById('aiOptInStatus');
  if (!orgAllowed) {
    userBtn.disabled = true;
    userBtn.className = 'btn soft';
    userBtn.textContent = 'Disabled in Browser';
    statusEl.textContent = 'Optional helper is hidden in this browser.';
  } else if (userOptedIn) {
    userBtn.disabled = false;
    userBtn.className = 'btn red';
    userBtn.textContent = '1-Tap Turn OFF Helper';
    statusEl.textContent = 'Status: ON (runs on your pod server, nothing downloaded). Tap below to turn off anytime.';
  } else {
    userBtn.disabled = false;
    userBtn.className = 'btn';
    userBtn.textContent = 'Enable Optional Helper (Pod Server)';
    statusEl.textContent = 'Status: OFF. Nothing runs unless you opt in here.';
  }
}

document.getElementById('aiOptInBtn').addEventListener('click', () => {
  syncAiOptInUi();
  document.getElementById('aiOptInModal').style.display = 'flex';
});
document.getElementById('aiOptInCloseBtn').addEventListener('click', () => {
  document.getElementById('aiOptInModal').style.display = 'none';
});
document.getElementById('aiOrgAllowToggle').addEventListener('change', (e) => {
  localStorage.setItem('go_ai_org_allowed', e.target.checked ? 'true' : 'false');
  syncAiOptInUi();
});
document.getElementById('aiUserOptInBtn').addEventListener('click', () => {
  const next = localStorage.getItem('go_ai_user_opted_in') !== 'true';
  localStorage.setItem('go_ai_user_opted_in', next ? 'true' : 'false');
  syncAiOptInUi();
});
document.getElementById('aiQuickRemoveBtn').addEventListener('click', () => {
  localStorage.setItem('go_ai_user_opted_in', 'false');
  syncAiOptInUi();
});

function renderOrgDashboard(ringNum) {
  const locked = document.getElementById('orgDashLocked');
  const content = document.getElementById('orgDashContent');
  if (ringNum < 3) {
    locked.style.display = 'block';
    content.style.display = 'none';
    return;
  }
  locked.style.display = 'none';
  content.style.display = 'block';

  const p = STATE.pack;
  document.getElementById('dashOrgTitle').textContent = `${p.name} — Org Command Dashboard`;
  document.getElementById('dashOrgSub').textContent = `${p.place} • ${p.anonymous_mode ? 'Anonymous Codename Mode' : 'Standard Encrypted Mode'}`;

  const people = STATE.people || [];
  const withUs = people.filter(x => x.stance === 'with_us').length;
  const fence = people.filter(x => x.stance === 'on_the_fence');
  const hardNo = people.filter(x => x.stance === 'hard_no').length;
  const totalP = Math.max(1, people.length);
  const r4 = people.filter(x => x.trust_ring === 4).length;
  const r3 = people.filter(x => x.trust_ring === 3).length;
  const r2 = people.filter(x => x.trust_ring === 2).length;
  const r1 = people.filter(x => x.trust_ring === 1).length;

  const active = (STATE.loops || []).find(l => l.status === 'active') || (STATE.loops || [])[0];
  const pulses = STATE.pulses || [];
  const avgReady = pulses.length ? (pulses.reduce((s, x) => s + x.readiness, 0) / pulses.length).toFixed(1) : '—';
  const restCount = pulses.filter(x => x.rest_switch).length;
  const backupReqs = pulses.filter(x => x.need_backup);
  const route = (STATE.walk_routes || [])[0];
  const stopsCount = route ? (route.stops || []).length : 0;
  const stagingCount = (STATE.staging_areas || []).length;
  const notes = STATE.activity_notes || [];

  document.getElementById('dashKpiGrid').innerHTML = html`
    <div class="kpi-card">
      <div class="kpi-label">Active Möbius Loop</div>
      <div class="kpi-val">${active ? 'Loop #' + active.loop_number : 'None'}</div>
      <div class="kpi-sub">${active ? active.rhythm.replace('_',' ') + ' • Stage ' + active.evidence_stage + '/5' : '—'}</div>
    </div>
    <div class="kpi-card">
      <div class="kpi-label">On-the-Fence Queue</div>
      <div class="kpi-val" style="color:var(--amber);">${fence.length} <span style="font-size:0.9rem;color:var(--muted);">/ ${people.length}</span></div>
      <div class="stance-bar">
        <div style="width:${(withUs/totalP)*100}%;background:var(--green);"></div>
        <div style="width:${(fence.length/totalP)*100}%;background:#f59e0b;"></div>
        <div style="width:${(hardNo/totalP)*100}%;background:var(--red);"></div>
      </div>
    </div>
    <div class="kpi-card">
      <div class="kpi-label">Trust Rings</div>
      <div class="kpi-val">${r3 + r4} <span style="font-size:0.85rem;color:var(--muted);">Core</span></div>
      <div class="kpi-sub">R4:${r4} • R3:${r3} • R2:${r2} • R1:${r1}</div>
    </div>
    <div class="kpi-card">
      <div class="kpi-label">Team Readiness</div>
      <div class="kpi-val">${avgReady}<span style="font-size:0.9rem;color:var(--muted);">/5</span></div>
      <div class="kpi-sub">${restCount} on Rest • ${backupReqs.length} need backup</div>
    </div>
    <div class="kpi-card">
      <div class="kpi-label">Field Ops Live</div>
      <div class="kpi-val">${stagingCount} <span style="font-size:0.85rem;color:var(--muted);">HQs</span></div>
      <div class="kpi-sub">${stopsCount} walk stops • ${notes.length} live alerts</div>
    </div>
    <div class="kpi-card">
      <div class="kpi-label">Privacy Posture</div>
      <div class="kpi-val" style="font-size:1.1rem;padding-top:4px;">${p.anonymous_mode ? 'Codenames' : 'Encrypted'}</div>
      <div class="kpi-sub">${p.youth_mode ? 'Youth Mode ON' : 'Standard'} • Helper ${localStorage.getItem('go_ai_user_opted_in') === 'true' ? 'ON' : 'OFF'}</div>
    </div>
  `;

  document.getElementById('dashAlertsList').innerHTML = notes.length
    ? notes.map(n => html`<div class="row-item"><span><strong>${n.category.toUpperCase()}:</strong> ${n.message}</span><button class="btn soft" style="padding:3px 8px;font-size:0.75rem;" data-action="resolveNote" data-id="${n.id}">Clear</button></div>`).join('')
    : '<p class="small">No active field alerts.</p>';

  const localNicks = getLocalNicknames();
  document.getElementById('dashFenceList').innerHTML = fence.length
    ? fence.slice(0, 5).map(person => {
        const nick = localNicks[person.id] ? raw(html` <span class="badge" style="background:var(--purple-bg);color:var(--purple);">Local: ${localNicks[person.id]}</span>`) : '';
        return html`<div class="row-item">
          <div><strong>${person.handle_or_name}</strong>${nick}<br><span class="small">${person.district} • Ring ${person.trust_ring}</span></div>
          <div style="display:flex;gap:5px;">
            <button class="btn green" style="padding:4px 8px;font-size:0.75rem;" data-action="setStance" data-id="${person.id}" data-arg="with_us">With Us</button>
            <button class="btn soft" style="padding:4px 8px;font-size:0.75rem;" data-action="editLocalNickname" data-id="${person.id}" data-arg="${person.handle_or_name}">Tag Locally</button>
          </div>
        </div>`;
      }).join('')
    : '<p class="small">Zero On-the-Fence contacts left!</p>';

  document.getElementById('dashBackupList').innerHTML = backupReqs.length
    ? backupReqs.map(x => `<div class="row-item"><span><strong>${escapeHtml(x.person_handle)}</strong> requested backup (Load ${x.workload}/3, Ready ${x.readiness}/5)</span></div>`).join('')
    : '<p class="small">Everyone is steady — zero backup requests right now.</p>';

  document.getElementById('dashComplianceBox').innerHTML = html`
    <strong>Org Privacy Settings</strong>
    <ul style="margin:6px 0 0 18px;padding:0;" class="small">
      <li>Identity Posture: <strong>${p.anonymous_mode ? 'Anonymous Codename Mode (contacts refused)' : 'Standard (Ring 1/2 contacts redacted)'}</strong></li>
      <li>Youth Guardrails: <strong>${p.youth_mode ? 'ON (codenames only, contacts refused)' : 'Off'}</strong></li>
      <li>Optional Helper: <strong>${localStorage.getItem('go_ai_user_opted_in') === 'true' ? 'Enabled in this browser (Pod Server)' : 'OFF'}</strong></li>
    </ul>
  `;

  const audit = STATE.audit_log || [];
  document.getElementById('dashAuditList').innerHTML = audit.length
    ? audit.slice(0, 6).map(a => `<div style="padding:4px 0;border-bottom:1px solid #e5dfd5;"><strong>${escapeHtml(a.event_type)}</strong>: ${escapeHtml(a.detail)}</div>`).join('')
    : '<p class="small">Audit feed visible at Ring 4 Steward.</p>';

  // Visual Org Chart (4 Trust Rings)
  const tiers = [
    { ring: 4, cls: 'r4', title: 'Tier 1: Ring 4 Stewards (Owners & Split-Key)' },
    { ring: 3, cls: 'r3', title: 'Tier 2: Ring 3 Core & Staging Captains' },
    { ring: 2, cls: 'r2', title: 'Tier 3: Ring 2 Vouched Volunteers' },
    { ring: 1, cls: '', title: 'Tier 4: Ring 1 Public QR Check-Ins' }
  ];
  document.getElementById('dashOrgChart').innerHTML = tiers.map((t, idx) => {
    const members = people.filter(x => x.trust_ring === t.ring);
    const nodes = members.length ? members.map(m => {
      const nick = localNicks[m.id] ? ` (${escapeHtml(localNicks[m.id])})` : '';
      const upBtn = t.ring < 4 ? raw(html`<button class="btn soft" style="padding:2px 6px;font-size:0.7rem;" data-action="promoteRing" data-id="${m.id}" data-arg="${t.ring + 1}">&uarr;</button>`) : '';
      const dnBtn = t.ring > 1 ? raw(html`<button class="btn soft" style="padding:2px 6px;font-size:0.7rem;" data-action="promoteRing" data-id="${m.id}" data-arg="${t.ring - 1}">&darr;</button>`) : '';
      return html`<div class="org-node"><span><strong>${m.handle_or_name}</strong>${nick ? raw(nick) : ''} <span class="small">${m.district}</span></span>${upBtn}${dnBtn}</div>`;
    }).join('') : '<span class="small">None in this ring yet.</span>';
    return `${idx > 0 ? '<div class="org-connector"></div>' : ''}<div class="org-tier ${t.cls}"><strong>${t.title}</strong> (${members.length})<div class="org-nodes">${nodes}</div></div>`;
  }).join('');

  // Organization Pod List (Pod Leaders + Pod Member Rosters)
  const pods = STATE.pods || [];
  const allHandles = people.map(x => x.handle_or_name);
  document.getElementById('dashPodList').innerHTML = pods.length
    ? pods.map(pod => {
        const stCls = pod.status === 'railroad_ready' ? 'b-no' : pod.status === 'standby' ? 'b-fence' : 'b-with';
        const leadPerson = people.find(x => x.handle_or_name === pod.lead);
        const leadNick = leadPerson && localNicks[leadPerson.id] ? ` (${escapeHtml(localNicks[leadPerson.id])})` : '';
        const mems = pod.members || [];
        const memPills = mems.length ? mems.map(m => {
          const mp = people.find(x => x.handle_or_name === m);
          const mn = mp && localNicks[mp.id] ? ` (${localNicks[mp.id]})` : '';
          return html`<span class="badge" style="background:var(--soft);color:var(--ink);border:1px solid var(--border);display:inline-flex;align-items:center;gap:4px;text-transform:none;">${m}${mn}<button type="button" data-action="removePodMember" data-id="${pod.id}" data-arg="${m}" style="border:none;background:none;cursor:pointer;color:var(--red);font-weight:800;padding:0 2px;">&times;</button></span>`;
        }).join(' ') : '<span class="small">No members assigned yet.</span>';
        const opts = allHandles.map(h => html`<option value="${h}">${h}</option>`).join('');
        return html`<div class="row-item" style="flex-direction:column;align-items:stretch;gap:6px;">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:6px;">
            <div>
              <strong>${pod.name}</strong> <span class="badge ${stCls}">${pod.status.replace('_',' ')}</span>
              <div class="small">${pod.focus_area} &bull; <span class="badge" style="background:var(--purple-bg);color:var(--purple);text-transform:none;">Pod Leader: ${pod.lead}${leadNick ? raw(leadNick) : ''}</span> &bull; ${mems.length} members</div>
            </div>
            <span class="badge b-fence">${pod.hosting_mode}</span>
          </div>
          <div style="display:flex;flex-wrap:wrap;gap:5px;">${raw(memPills)}</div>
          <div style="display:flex;gap:6px;align-items:center;">
            <select id="podAddSel-${pod.id}" class="field" style="flex:1;margin:0;padding:5px 8px;font-size:0.8rem;">${raw(opts)}</select>
            <button class="btn soft" style="padding:5px 10px;font-size:0.78rem;" data-action="assignPodMember" data-id="${pod.id}">+ Assign Member</button>
          </div>
        </div>`;
      }).join('')
    : '<p class="small">No pods configured yet.</p>';

  // Private Leaders-Only Huddle (Org Leader + Pod Leaders)
  const huddle = STATE.leader_huddle || [];
  document.getElementById('dashLeaderHuddleList').innerHTML = huddle.length
    ? huddle.map(m => `
        <div class="row-item" style="padding:6px 0;">
          <div>
            <span class="badge ${m.sender_role === 'Org Leader' ? 'b-no' : 'b-with'}">${escapeHtml(m.sender_role)}</span>
            <strong>${escapeHtml(m.sender)}</strong> <span class="small">(${escapeHtml(m.pod_name)})</span>
            <div>${escapeHtml(m.body)}</div>
          </div>
        </div>
      `).join('')
    : '<p class="small">No leader huddle messages yet.</p>';

  const senderSel = document.getElementById('huddleSenderSel');
  const leaderOpts = [
    { label: `Org Leader (${p.verified_by || 'Steward'}) — All Pods`, sender: p.verified_by || 'Org Leader', role: 'Org Leader', pod: 'All Pods' },
    ...pods.map(pod => ({ label: `Pod Leader: ${pod.lead} (${pod.name})`, sender: pod.lead, role: 'Pod Leader', pod: pod.name }))
  ];
  senderSel.innerHTML = leaderOpts.map((o, idx) =>
    `<option value="${idx}">${escapeHtml(o.label)}</option>`
  ).join('');
  window._HUDDLE_LEADERS = leaderOpts;

  // Campaigns & Grassroots Marketing Hub
  const camps = STATE.campaigns || [];
  document.getElementById('dashCampaignsList').innerHTML = camps.map(c => {
    const anonBadge = c.shared_coalition_id === 'anon_locked'
      ? '<span class="badge" style="background:var(--purple-bg);color:var(--purple);">Locked 100% Anon</span>'
      : '<span class="badge b-with">Standard</span>';
    return `<div class="row-item" style="padding:6px 0;">
      <div><strong>${escapeHtml(c.title)}</strong> ${anonBadge} <span class="badge b-fence">${escapeHtml(c.target_kind.replace('_',' '))}</span><br><span class="small">Target: ${escapeHtml(c.target_name)} &bull; ${escapeHtml(c.goal_sentence)}</span></div>
    </div>`;
  }).join('');

  const channels = STATE.marketing_channels || [];
  document.getElementById('dashQrChannels').innerHTML = channels.map(ch => html`
    <div class="row-item" style="padding:5px 0;">
      <span><strong>${ch.label}</strong> <span class="small">(${ch.scans} scans, ${ch.referrals} friend RSVPs)</span></span>
      <button class="btn soft" style="padding:3px 8px;font-size:0.74rem;" data-action="hitChannel" data-id="${ch.id}" data-arg="false">+1 Scan</button>
    </div>
  `).join('');

  const b3Sel = document.getElementById('bring3Sel');
  b3Sel.innerHTML = people.map(m => `<option value="${escapeHtml(m.handle_or_name)}">${escapeHtml(m.handle_or_name)}</option>`).join('');
  updateBring3Preview();

  const pitches = STATE.ab_pitches || [];
  const rates = pitches.map(x => x.tries ? (x.converted / x.tries) : 0);
  const bestRate = Math.max(...rates, 0);
  document.getElementById('dashAbPitches').innerHTML = pitches.map(pt => {
    const pct = pt.tries ? Math.round((pt.converted / pt.tries) * 100) : 0;
    const isWin = pt.tries > 0 && (pt.converted / pt.tries) >= bestRate;
    return `<div class="row-item" style="padding:6px 0;">
      <div>
        <strong>Pitch ${escapeHtml(pt.variant)}:</strong> ${escapeHtml(pt.headline)}
        ${isWin ? '<span class="badge b-with">Winning ' + pct + '%</span>' : '<span class="badge b-fence">' + pct + '%</span>'}
        <div class="small">${pt.converted} flipped With Us / ${pt.tries} tries</div>
      </div>
      <div style="display:flex;gap:4px;">
        <button class="btn soft" style="padding:3px 7px;font-size:0.73rem;" data-action="recordPitch" data-id="${pt.id}" data-arg="false">+ Tried</button>
        <button class="btn green" style="padding:3px 7px;font-size:0.73rem;" data-action="recordPitch" data-id="${pt.id}" data-arg="true">+ Flipped</button>
      </div>
    </div>`;
  }).join('');

  const topCamp = camps[0];
  if (topCamp) {
    document.getElementById('shareTextDraft').value =
      `Hey! Quick heads up — ${p.name} is asking ${topCamp.target_name} to: ${topCamp.goal_sentence} Can you come with me? RSVP in 10 sec: https://${p.id}.mobiusrelay.org/checkin`;
    document.getElementById('shareSocialDraft').value =
      `${p.place}: ${topCamp.title}. Let's show up together for ${topCamp.target_name}! 10-second check-in (zero app download): https://${p.id}.mobiusrelay.org/checkin`;
  }
  loadNewsRadar();
}

function updateBring3Preview() {
  const sel = document.getElementById('bring3Sel');
  const p = STATE && STATE.pack;
  if (!sel || !p) return;
  const ref = encodeURIComponent(sel.value || 'neighbor');
  document.getElementById('bring3Link').textContent = `https://${p.id}.mobiusrelay.org/checkin?ref=${ref}`;
}
document.getElementById('bring3Sel').addEventListener('change', updateBring3Preview);
document.getElementById('copyBring3Btn').addEventListener('click', () => {
  navigator.clipboard && navigator.clipboard.writeText(document.getElementById('bring3Link').textContent);
});
document.getElementById('bumpBring3Btn').addEventListener('click', () => hitChannel('ch-lib', true));
document.getElementById('copyTextShareBtn').addEventListener('click', () => {
  navigator.clipboard && navigator.clipboard.writeText(document.getElementById('shareTextDraft').value);
});
document.getElementById('copySocialShareBtn').addEventListener('click', () => {
  navigator.clipboard && navigator.clipboard.writeText(document.getElementById('shareSocialDraft').value);
});

window.hitChannel = async function(id, isReferral) {
  await apiPost(`/api/marketing/channels/${id}/hit`, { is_referral: isReferral });
  await loadState();
};
window.recordPitch = async function(id, converted) {
  await apiPost(`/api/marketing/pitches/${id}/record`, { converted });
  await loadState();
};
document.getElementById('addCampBtn').addEventListener('click', async () => {
  const errEl = document.getElementById('campErrMsg');
  errEl.textContent = '';
  const title = document.getElementById('campTitle').value.trim();
  const target_name = document.getElementById('campTarget').value.trim();
  const goal_sentence = document.getElementById('campGoal').value.trim();
  if (!title || !target_name || !goal_sentence) {
    errEl.textContent = 'Enter campaign title, target, and 1-sentence goal.';
    return;
  }
  const res = await fetch('/api/campaigns', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      title,
      target_name,
      target_kind: document.getElementById('campKind').value,
      goal_sentence,
      anonymous_locked: document.getElementById('campAnonLock').value === 'true'
    })
  });
  const data = await res.json();
  if (!res.ok) { errEl.textContent = data.error || 'Blocked by guardrail'; return; }
  document.getElementById('campTitle').value = '';
  document.getElementById('campTarget').value = '';
  document.getElementById('campGoal').value = '';
  await loadState();
});

async function loadNewsRadar() {
  const el = document.getElementById('dashNewsList');
  if (!el) return;
  if (OFFLINE_SIM || !navigator.onLine) {
    el.innerHTML = '<p class="small">Offline Mode — live RSS news scan paused.</p>';
    return;
  }
  const scope = document.getElementById('newsScopeSel').value;
  const q = document.getElementById('newsTopicInput').value.trim();
  const res = await fetch(`/api/news-radar?scope=${encodeURIComponent(scope)}&q=${encodeURIComponent(q)}`);
  const data = await res.json();
  const items = data.items || [];
  if (!items.length) {
    el.innerHTML = '<p class="small">No matching news items for that filter.</p>';
    return;
  }
  window._NEWS_ITEMS = items.slice(0, 6);
  el.innerHTML = window._NEWS_ITEMS.map((it, idx) => {
    const scopeBadge = it.scope === 'local' ? 'b-with' : 'b-fence';
    return html`<div class="row-item" style="flex-direction:column;align-items:stretch;gap:4px;">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
        <div>
          <span class="badge ${scopeBadge}">${it.scope}</span>
          <span class="small">${it.source} &bull; ${it.published}</span><br>
          <a href="${safeHttpsUrl(it.link)}" target="_blank" rel="noopener noreferrer" style="font-weight:700;color:var(--ink);">${it.title}</a>
        </div>
        <div style="display:flex;gap:6px;flex-wrap:wrap;">
          <button class="btn amber" style="padding:4px 9px;font-size:0.75rem;" data-action="pushNewsToGroup" data-id="${idx}">Push to Group</button>
          <button class="btn sec" style="padding:4px 9px;font-size:0.75rem;" data-action="pushNewsToHuddle" data-id="${idx}">Send to Leaders Huddle</button>
        </div>
      </div>
      <div class="small">${it.ai_takeaway}</div>
    </div>`;
  }).join('');
}

window.pushNewsToGroup = async function(msg) {
  await apiPost('/api/activity-notes', { category: 'news', message: msg, author: 'News Radar' });
  await loadState();
};
window.pushNewsToHuddle = async function(msg) {
  const ring = parseInt(document.getElementById('ringPreview').value, 10);
  await apiPost('/api/leader-huddle', {
    sender: 'Issue News Radar',
    sender_role: 'Org Leader',
    pod_name: 'All Pods',
    body: msg,
    ring
  });
  await loadState();
};
document.getElementById('scanNewsBtn').addEventListener('click', loadNewsRadar);
document.getElementById('newsScopeSel').addEventListener('change', loadNewsRadar);

window.assignPodMember = async function(podId) {
  const sel = document.getElementById('podAddSel-' + podId);
  if (!sel || !sel.value) return;
  await apiPost(`/api/pods/${podId}/members`, { member: sel.value });
  await loadState();
};
window.removePodMember = async function(podId, member) {
  await apiPost(`/api/pods/${podId}/members/remove`, { member });
  await loadState();
};
document.getElementById('sendHuddleBtn').addEventListener('click', async () => {
  const body = document.getElementById('huddleMsgInput').value.trim();
  if (!body) return;
  const idx = parseInt(document.getElementById('huddleSenderSel').value || '0', 10);
  const chosen = (window._HUDDLE_LEADERS || [])[idx] || { sender: 'Org Leader', role: 'Org Leader', pod: 'All Pods' };
  const ring = parseInt(document.getElementById('ringPreview').value, 10);
  await apiPost('/api/leader-huddle', {
    sender: chosen.sender,
    sender_role: chosen.role,
    pod_name: chosen.pod,
    body,
    ring
  });
  document.getElementById('huddleMsgInput').value = '';
  await loadState();
});

window.promoteRing = async function(personId, newRing) {
  await apiPost(`/api/people/${personId}/ring`, { new_ring: newRing, actor: 'Org Chart' });
  await loadState();
};

document.getElementById('addPodBtn').addEventListener('click', async () => {
  const name = document.getElementById('podName').value.trim();
  if (!name) return;
  await apiPost('/api/pods', {
    name,
    focus_area: document.getElementById('podFocus').value.trim() || 'Local Outreach',
    lead: document.getElementById('podLead').value.trim() || 'Steward',
    hosting_mode: document.getElementById('podHosting').value,
    status: 'active'
  });
  document.getElementById('podName').value = '';
  document.getElementById('podFocus').value = '';
  document.getElementById('podLead').value = '';
  await loadState();
});

document.getElementById('dashRailroadBtn').addEventListener('click', () => document.getElementById('launchRailroadBtn').click());
document.getElementById('dashAnonBtn').addEventListener('click', () => document.getElementById('anonModeBtn').click());
document.getElementById('dashAiBtn').addEventListener('click', () => document.getElementById('aiOptInBtn').click());
document.getElementById('dashInviteBtn').addEventListener('click', async () => {
  const res = await fetch('/api/invites', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ target_ring: 2, created_by: 'Org Dashboard' })
  });
  const data = await res.json();
  document.getElementById('dashInviteOut').textContent = `10-Min Single-Use Vouch Code: ${data.code} (Expires ${data.expires_at})`;
});

document.getElementById('anonModeBtn').addEventListener('click', () => {
  document.getElementById('anonModeModal').style.display = 'flex';
});
document.getElementById('anonModeCloseBtn').addEventListener('click', () => {
  document.getElementById('anonModeModal').style.display = 'none';
});
document.getElementById('toggleAnonModeBtn').addEventListener('click', async () => {
  const next = !(STATE && STATE.pack && STATE.pack.anonymous_mode);
  await fetch('/api/org/anonymous-mode', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ enabled: next })
  });
  await loadState();
});
document.getElementById('genCodenameBtn').addEventListener('click', () => {
  const words = ['Oak','Cedar','Maple','Pine','Birch','River','Harbor','Meadow','Brook','Linden'];
  const w = words[cryptoRandInt(words.length)];
  const n = 100 + cryptoRandInt(900);
  document.getElementById('ciHandle').value = `${w}-${n}`;
});

function renderPublicFeeds() {
  const feeds = (STATE && STATE.pack && STATE.pack.public_safety_feeds) || [];
  const el = document.getElementById('publicFeedsList');
  if (!feeds.length) {
    el.innerHTML = '<p class="small">No custom public feeds yet.</p>';
    return;
  }
  el.innerHTML = feeds.map(f => html`
    <div class="row-item" style="padding:6px 0;">
      <span><span class="badge b-fence">${f.kind}</span> <strong>${f.label}</strong></span>
      <a class="btn soft" href="${safeHttpsUrl(f.url)}" target="_blank" rel="noopener noreferrer" style="padding:4px 9px;font-size:0.76rem;text-decoration:none;">Open Feed</a>
    </div>
  `).join('');
}

async function loadNwsAlerts() {
  const box = document.getElementById('nwsAlertsBox');
  if (!STATE || !STATE.pack) return;
  if (OFFLINE_SIM || !navigator.onLine || STATE.pack.anonymous_mode) {
    box.textContent = STATE.pack.anonymous_mode
      ? 'Anonymous Mode — external weather API calls disabled to protect your IP.'
      : 'Offline Mode — live weather check paused (local field notes still active).';
    return;
  }
  const lat = Number(STATE.pack.map_center_lat).toFixed(4);
  const lng = Number(STATE.pack.map_center_lng).toFixed(4);
  try {
    const res = await fetch(`https://api.weather.gov/alerts/active?point=${lat},${lng}`, {
      headers: { 'Accept': 'application/geo+json' }
    });
    if (!res.ok) throw new Error('NWS HTTP ' + res.status);
    const data = await res.json();
    const features = data.features || [];
    if (!features.length) {
      box.innerHTML = html`<span class="badge b-with">All Clear</span> No active NWS watches or warnings for ${STATE.pack.place} (${new Date().toLocaleTimeString()}).`;
      return;
    }
    const top = features.slice(0, 4);
    window._NWS_ITEMS = top.map(f => {
      const props = f.properties || {};
      return props.headline || props.event || 'Weather Alert';
    });
    box.innerHTML = top.map((f, idx) => {
      const props = f.properties || {};
      const title = props.event || 'Weather Alert';
      const headline = props.headline || title;
      return html`<div class="row-item" style="padding:6px 0;">
        <div><strong style="color:var(--red);">${title}</strong><br><span class="small">${headline}</span></div>
        <button class="btn amber" style="padding:4px 9px;font-size:0.75rem;" data-action="pinNwsAlert" data-id="${idx}">Pin to Live Bar</button>
      </div>`;
    }).join('');
  } catch (_) {
    box.textContent = 'Could not reach api.weather.gov right now (local field notes still active).';
  }
}

window.pinNwsAlert = async function(msg) {
  await apiPost('/api/activity-notes', { category: 'weather', message: msg, author: 'NWS Feed' });
  await loadState();
};

document.getElementById('refreshNwsBtn').addEventListener('click', loadNwsAlerts);
document.getElementById('addFeedBtn').addEventListener('click', async () => {
  const label = document.getElementById('feedLabel').value.trim();
  const kind = document.getElementById('feedKind').value;
  const url = document.getElementById('feedUrl').value.trim();
  const errEl = document.getElementById('feedErrorMsg');
  errEl.textContent = '';
  if (!label || !url) { errEl.textContent = 'Enter both a feed name and https:// URL.'; return; }
  const res = await fetch('/api/public-alerts/feeds', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ label, kind, url })
  });
  const data = await res.json();
  if (!res.ok) { errEl.textContent = data.error || 'Invalid URL'; return; }
  document.getElementById('feedLabel').value = '';
  document.getElementById('feedUrl').value = '';
  await loadState();
});

function getLocalNicknames() {
  return JSON.parse(localStorage.getItem('go_local_nicknames') || '{}');
}
window.editLocalNickname = function(personId, handle) {
  const nicks = getLocalNicknames();
  const cur = nicks[personId] || '';
  const next = prompt(`Private Local Nickname for ${handle}\n(Saved ONLY on this device — never sent to the server. Leave blank to clear.)`, cur);
  if (next === null) return;
  if (next.trim()) nicks[personId] = next.trim();
  else delete nicks[personId];
  localStorage.setItem('go_local_nicknames', JSON.stringify(nicks));
  renderAll();
};

// Invite sign-in modal + /join#<token> auto-fill
document.getElementById('inviteSignInBtn').addEventListener('click', () => {
  document.getElementById('inviteModal').style.display = 'flex';
});
document.getElementById('inviteCloseBtn').addEventListener('click', () => {
  document.getElementById('inviteModal').style.display = 'none';
});
document.getElementById('redeemInviteBtn').addEventListener('click', async () => {
  const errEl = document.getElementById('invErrMsg');
  errEl.textContent = '';
  const token = document.getElementById('invTokenInput').value.trim();
  if (!token) { errEl.textContent = 'Paste your invite token first.'; return; }
  const res = await fetch('/api/auth/redeem-invite', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      token,
      handle: document.getElementById('invHandleInput').value.trim(),
      district: document.getElementById('invDistrictInput').value.trim() || 'District 1'
    })
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) { errEl.textContent = data.error || 'Invite rejected'; return; }
  document.getElementById('invTokenInput').value = '';
  document.getElementById('inviteModal').style.display = 'none';
  if (location.hash) history.replaceState(null, '', location.pathname);
  await loadState();
});
if (location.pathname === '/join' && location.hash && location.hash.length > 1) {
  document.getElementById('invTokenInput').value = decodeURIComponent(location.hash.slice(1));
  document.getElementById('inviteModal').style.display = 'flex';
}

setQueue(getQueue());
syncAiOptInUi();
loadState();
"##;

pub const MANIFEST_JSON: &str = r##"{
  "name": "Grassroots Organizing",
  "short_name": "Grassroots",
  "start_url": "/",
  "display": "standalone",
  "background_color": "#faf8f4",
  "theme_color": "#b83a24"
}"##;

pub const SW_JS: &str = r#"
const CACHE_NAME = 'grassroots-v1';
self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(CACHE_NAME).then((c) => c.addAll(['/', '/manifest.json'])));
  self.skipWaiting();
});
self.addEventListener('fetch', (e) => {
  if (e.request.method !== 'GET') return;
  e.respondWith(fetch(e.request).catch(() => caches.match(e.request)));
});
"#;
