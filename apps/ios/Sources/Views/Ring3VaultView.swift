import SwiftUI

struct Ring3VaultView: View {
    let store: PodStore
    @State private var monitor = Ring3SecurityMonitor()
    @State private var unlocked = false
    @State private var authNote: String?

    var body: some View {
        NavigationStack {
            Group {
                if store.currentRing < 3 {
                    ContentUnavailableView(
                        L10n.t("ring3_req_title", lang: store.language),
                        systemImage: "lock.shield",
                        description: Text(L10n.t("ring3_req_desc", lang: store.language))
                    )
                } else if !unlocked {
                    VStack(spacing: 16) {
                        Image(systemName: "faceid")
                            .font(.system(size: 48))
                            .foregroundStyle(.blue)
                        Text(L10n.t("unlock_vault", lang: store.language))
                            .font(.title2.bold())
                        Text(L10n.t("unlock_desc", lang: store.language))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal)

                        Button(L10n.t("unlock_btn", lang: store.language)) {
                            Task {
                                let res = await BiometricGate.authenticate(reason: L10n.t("unlock_vault", lang: store.language))
                                unlocked = res.unlocked
                                authNote = res.note
                            }
                        }
                        .buttonStyle(.borderedProminent)

                        if let authNote {
                            Text(authNote)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding()
                } else {
                    ScrollView {
                        VStack(spacing: 14) {
                            if monitor.screenshotCount > 0 {
                                Label(
                                    "Screenshot (\(monitor.screenshotCount)x)",
                                    systemImage: "exclamationmark.shield.fill"
                                )
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(.red)
                                .padding()
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(Color.red.opacity(0.1))
                                .clipShape(RoundedRectangle(cornerRadius: 12))
                            }

                            if let briefs = store.state?.ring3Briefs, !briefs.isEmpty {
                                ForEach(briefs) { brief in
                                    HoldToRevealBriefCard(
                                        brief: brief,
                                        viewerLabel: "CONFIDENTIAL • \(store.currentHandle)",
                                        isScreenCaptured: monitor.isScreenCaptured,
                                        language: store.language
                                    )
                                }
                            } else {
                                ContentUnavailableView(
                                    L10n.t("no_briefs_title", lang: store.language),
                                    systemImage: "doc.text.magnifyingglass",
                                    description: Text(L10n.t("no_briefs_desc", lang: store.language))
                                )
                            }
                        }
                        .padding()
                    }
                    .background(Color(.systemGroupedBackground))
                }
            }
            .navigationTitle(L10n.t("tab_vault", lang: store.language))
            .onAppear {
                monitor.onScreenshotDetected = {
                    await store.reportScreenshotAlert()
                }
                monitor.refreshCaptureState()
            }
        }
    }
}
