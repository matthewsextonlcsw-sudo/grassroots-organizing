import SwiftUI

struct DashboardView: View {
    let store: PodStore
    @State private var activeSheet: DashboardSheet?
    @State private var scannedInviteToken: String = ""
    @State private var showDeleteConfirm = false

    enum DashboardSheet: Identifiable {
        case signIn
        case podSettings
        case qrScanner

        var id: Int { hashValue }
    }

    var body: some View {
        NavigationStack {
            List {
                if let err = store.errorMessage {
                    Section {
                        Label(err, systemImage: "exclamationmark.triangle.fill")
                            .foregroundStyle(.red)
                    }
                }

                if store.queuedCheckinCount > 0 {
                    Section {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(L10n.t("offline_banner_title", lang: store.language))
                                    .font(.subheadline.weight(.semibold))
                                Text("\(L10n.t("queued_count", lang: store.language)): \(store.queuedCheckinCount)")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            Button(L10n.t("sync_now", lang: store.language)) {
                                Task { await store.syncOfflineQueue() }
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                        }
                    }
                }

                if let banner = store.statusBanner {
                    Section {
                        Label(banner, systemImage: "checkmark.circle.fill")
                            .foregroundStyle(.green)
                    }
                }

                // Billboard Org Header — stacks cleanly at every Dynamic Type size
                Section {
                    VStack(alignment: .leading, spacing: 8) {
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 8) {
                                RingBadge(ring: store.currentRing)
                                if store.isPrivacyLockedMode {
                                    Label(L10n.t("zero_pii_badge", lang: store.language), systemImage: "lock.shield.fill")
                                        .font(.caption.weight(.semibold))
                                        .foregroundStyle(.blue)
                                }
                                Spacer()
                            }
                            VStack(alignment: .leading, spacing: 6) {
                                RingBadge(ring: store.currentRing)
                                if store.isPrivacyLockedMode {
                                    Label(L10n.t("zero_pii_badge", lang: store.language), systemImage: "lock.shield.fill")
                                        .font(.caption.weight(.semibold))
                                        .foregroundStyle(.blue)
                                }
                            }
                        }

                        Text(store.state?.pack.name ?? L10n.t("connecting", lang: store.language))
                            .font(.title3.bold())
                            .fixedSize(horizontal: false, vertical: true)

                        if let pack = store.state?.pack {
                            Text("\(pack.place) • \(pack.tagline)")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }

                        Text(store.currentHandle)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 4)

                    VStack(alignment: .leading, spacing: 10) {
                        HStack(spacing: 10) {
                            if store.currentRing < 2 {
                                Button(L10n.t("sign_in_invite", lang: store.language)) {
                                    scannedInviteToken = ""
                                    activeSheet = .signIn
                                }
                                .buttonStyle(.borderedProminent)
                            } else {
                                Button(L10n.t("sign_out", lang: store.language), role: .destructive) {
                                    Task { await store.logout() }
                                }
                                .buttonStyle(.bordered)
                            }

                            Button {
                                activeSheet = .qrScanner
                            } label: {
                                Label(L10n.t("scan_qr", lang: store.language), systemImage: "qrcode.viewfinder")
                            }
                            .buttonStyle(.bordered)
                        }

                        Button(L10n.t("pod_url", lang: store.language)) {
                            activeSheet = .podSettings
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                    }
                }

                Section(L10n.t("active_campaigns", lang: store.language)) {
                    if let campaigns = store.state?.campaigns, !campaigns.isEmpty {
                        ForEach(campaigns) { camp in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(camp.title)
                                    .font(.headline)
                                if let goal = camp.goalSentence, !goal.isEmpty {
                                    Text(goal)
                                        .font(.subheadline)
                                        .foregroundStyle(.secondary)
                                }
                                if let target = camp.targetName, !target.isEmpty {
                                    Text("\(L10n.t("target_prefix", lang: store.language)): \(target)")
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            .padding(.vertical, 2)
                        }
                    } else {
                        Text(L10n.t("no_campaigns", lang: store.language))
                            .foregroundStyle(.secondary)
                    }
                }

                if let loops = store.state?.loops, !loops.isEmpty {
                    Section(L10n.t("mobius_loops", lang: store.language)) {
                        ForEach(loops) { loop in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(loop.title)
                                    .font(.subheadline.weight(.semibold))
                                if let date = loop.actionDate {
                                    Text(date)
                                        .font(.caption2.monospacedDigit())
                                        .foregroundStyle(.secondary)
                                }
                                if let ask = loop.ask, !ask.isEmpty {
                                    Text(ask)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }

                Section(L10n.t("field_alerts", lang: store.language)) {
                    if let notes = store.state?.activityNotes, !notes.isEmpty {
                        ForEach(notes) { note in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(note.category.uppercased())
                                    .font(.caption2.weight(.bold))
                                    .foregroundStyle(.orange)
                                Text(note.message)
                                    .font(.subheadline)
                            }
                        }
                    } else {
                        Text(L10n.t("no_alerts", lang: store.language))
                            .foregroundStyle(.secondary)
                    }
                }

                Section(L10n.t("offline_helper_section", lang: store.language)) {
                    Toggle(L10n.t("offline_helper_toggle", lang: store.language), isOn: Binding(
                        get: { store.offlineHelperEnabled },
                        set: { store.offlineHelperEnabled = $0 }
                    ))
                    Text(L10n.t("offline_helper_note", lang: store.language))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }

                Section(L10n.t("privacy_account_section", lang: store.language)) {
                    Button(L10n.t("delete_account_btn", lang: store.language), role: .destructive) {
                        showDeleteConfirm = true
                    }
                }
            }
            .navigationTitle("Grassroots")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        store.toggleLanguage()
                    } label: {
                        Text(store.language.shortLabel)
                            .font(.caption.weight(.bold))
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Color.blue.opacity(0.15))
                            .clipShape(Capsule())
                    }
                    .accessibilityLabel("Switch language English or Spanish")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        Task { await store.refresh() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .accessibilityLabel("Refresh Pod State")
                }
            }
            .refreshable {
                await store.refresh()
            }
            .confirmationDialog(
                L10n.t("delete_account_title", lang: store.language),
                isPresented: $showDeleteConfirm,
                titleVisibility: .visible
            ) {
                Button(L10n.t("delete_confirm", lang: store.language), role: .destructive) {
                    Task { await store.deleteAccountAndWipeLocalData() }
                }
                Button(L10n.t("cancel", lang: store.language), role: .cancel) {}
            } message: {
                Text(L10n.t("delete_account_msg", lang: store.language))
            }
            .sheet(item: $activeSheet) { sheet in
                switch sheet {
                case .signIn:
                    InviteSignInSheet(store: store, initialToken: scannedInviteToken)
                case .podSettings:
                    PodURLSheet(store: store)
                case .qrScanner:
                    QRScannerSheet(language: store.language) { scanned in
                        let parsed = PodStore.parseScannedQR(scanned)
                        if let pod = parsed.podURL {
                            store.podBaseURL = pod
                        }
                        if let tok = parsed.inviteToken, !tok.isEmpty {
                            scannedInviteToken = tok
                            activeSheet = .signIn
                        } else {
                            Task { await store.refresh() }
                        }
                    }
                }
            }
        }
    }
}

struct RingBadge: View {
    let ring: Int

    var body: some View {
        Text("Ring \(ring)")
            .font(.caption.weight(.bold))
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(color.opacity(0.16))
            .foregroundStyle(color)
            .clipShape(Capsule())
    }

    private var color: Color {
        switch ring {
        case 4: return .purple
        case 3: return .blue
        case 2: return .green
        default: return .secondary
        }
    }
}

private struct InviteSignInSheet: View {
    let store: PodStore
    let initialToken: String
    @Environment(\.dismiss) private var dismiss
    @State private var token = ""
    @State private var handle = RustBridge.generateCodename()
    @State private var district = "Hempstead"

    var body: some View {
        NavigationStack {
            Form {
                Section(L10n.t("invite_code", lang: store.language)) {
                    TextField(L10n.t("paste_invite", lang: store.language), text: $token)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Section(L10n.t("display_handle", lang: store.language)) {
                    TextField(L10n.t("codename_placeholder", lang: store.language), text: $handle)
                    Button(L10n.t("new_codename", lang: store.language)) {
                        handle = RustBridge.generateCodename()
                    }
                    TextField(L10n.t("district_placeholder", lang: store.language), text: $district)
                }
            }
            .navigationTitle(L10n.t("redeem_title", lang: store.language))
            .onAppear {
                if !initialToken.isEmpty {
                    token = initialToken
                }
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.t("cancel", lang: store.language)) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.t("join_btn", lang: store.language)) {
                        Task {
                            if await store.redeemInvite(token: token, handle: handle, district: district) {
                                dismiss()
                            }
                        }
                    }
                    .disabled(token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
    }
}

private struct PodURLSheet: View {
    let store: PodStore
    @Environment(\.dismiss) private var dismiss
    @State private var urlDraft = ""

    var body: some View {
        NavigationStack {
            Form {
                Section(L10n.t("pod_url", lang: store.language)) {
                    TextField("http://127.0.0.1:8790", text: $urlDraft)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }
                Section {
                    Button(L10n.t("use_local_sim", lang: store.language)) {
                        urlDraft = "http://127.0.0.1:8790"
                    }
                }
            }
            .navigationTitle(L10n.t("pod_conn_title", lang: store.language))
            .onAppear { urlDraft = store.podBaseURL }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.t("cancel", lang: store.language)) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.t("save", lang: store.language)) {
                        store.podBaseURL = urlDraft
                        Task {
                            await store.refresh()
                            dismiss()
                        }
                    }
                }
            }
        }
    }
}
