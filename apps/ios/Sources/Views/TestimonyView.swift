import Combine
import SwiftUI
import UIKit
import UserNotifications

struct TestimonyView: View {
    let store: PodStore

    @State private var draftText = ""
    @State private var secondsRemaining = 180
    @State private var timerRunning = false
    @State private var encryptedStatus: String?
    @State private var reminderStatus: String?
    @State private var loggedTotal: Int?

    private let timer = Timer.publish(every: 1, on: .main, in: .common).autoconnect()
    private let draftStorageKey = "encrypted_testimony_draft_v2"
    private let draftAAD = "ios.testimony.draft"

    var body: some View {
        NavigationStack {
            Form {
                Section(L10n.t("timer_section", lang: store.language)) {
                    HStack {
                        Text(formattedTime)
                            .font(.system(.largeTitle, design: .rounded).monospacedDigit().bold())
                            .foregroundStyle(secondsRemaining <= 20 ? .red : .primary)
                        Spacer()
                        Button(L10n.t(timerRunning ? "pause" : "start", lang: store.language)) {
                            timerRunning.toggle()
                        }
                        .buttonStyle(.borderedProminent)
                        Button(L10n.t("reset", lang: store.language)) {
                            timerRunning = false
                            secondsRemaining = 180
                        }
                        .buttonStyle(.bordered)
                    }

                    Button {
                        scheduleHearingReminder()
                    } label: {
                        Label(L10n.t("remind_hearing", lang: store.language), systemImage: "bell.badge")
                    }
                    if let reminderStatus {
                        Text(reminderStatus)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }

                Section(L10n.t("talking_points", lang: store.language)) {
                    TextEditor(text: $draftText)
                        .frame(minHeight: 150)

                    if !draftText.isEmpty {
                        if RustBridge.isNonpartisan501c3(draftText) {
                            Label(L10n.t("c3_safe", lang: store.language), systemImage: "checkmark.shield.fill")
                                .font(.caption)
                                .foregroundStyle(.green)
                        } else {
                            Label(L10n.t("c3_warn", lang: store.language), systemImage: "exclamationmark.triangle.fill")
                                .font(.caption)
                                .foregroundStyle(.orange)
                        }
                    }

                    HStack {
                        Button(L10n.t("save_draft", lang: store.language)) {
                            saveEncryptedDraft()
                        }
                        .buttonStyle(.bordered)

                        Spacer()

                        Button(L10n.t("log_testimony", lang: store.language)) {
                            Task {
                                loggedTotal = await store.logTestimony()
                            }
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(store.currentRing < 2)
                    }

                    if let encryptedStatus {
                        Text(encryptedStatus)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    if let loggedTotal {
                        Text("\(loggedTotal)")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.green)
                    }
                }
            }
            .navigationTitle(L10n.t("tab_speak", lang: store.language))
            .onAppear(perform: loadEncryptedDraft)
            .onReceive(timer) { _ in
                guard timerRunning, secondsRemaining > 0 else { return }
                secondsRemaining -= 1
                if secondsRemaining == 30 {
                    UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                } else if secondsRemaining == 0 {
                    UINotificationFeedbackGenerator().notificationOccurred(.warning)
                    timerRunning = false
                }
            }
        }
    }

    private var formattedTime: String {
        let mins = secondsRemaining / 60
        let secs = secondsRemaining % 60
        return String(format: "%d:%02d", mins, secs)
    }

    private func saveEncryptedDraft() {
        guard let key = KeychainStore.getOrCreateLocalDraftKey(),
              let cipher = RustBridge.encryptLocalDraft(keyB64: key, aad: draftAAD, plaintext: draftText) else {
            return
        }
        UserDefaults.standard.set(cipher, forKey: draftStorageKey)
        encryptedStatus = L10n.t("draft_saved", lang: store.language)
    }

    private func loadEncryptedDraft() {
        guard let cipher = UserDefaults.standard.string(forKey: draftStorageKey),
              let key = KeychainStore.getOrCreateLocalDraftKey(),
              let plain = RustBridge.decryptLocalDraft(keyB64: key, aad: draftAAD, ciphertext: cipher) else {
            return
        }
        draftText = plain
        encryptedStatus = L10n.t("draft_loaded", lang: store.language)
    }

    private func scheduleHearingReminder() {
        let center = UNUserNotificationCenter.current()
        let lang = store.language
        center.requestAuthorization(options: [.alert, .sound]) { granted, _ in
            guard granted else { return }
            let content = UNMutableNotificationContent()
            content.title = "Grassroots"
            content.body = L10n.t("timer_section", lang: lang)
            content.sound = .default
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval: 3600, repeats: false)
            let req = UNNotificationRequest(identifier: "hearing_reminder_1h", content: content, trigger: trigger)
            center.add(req)
            Task { @MainActor in
                reminderStatus = L10n.t("reminder_scheduled", lang: lang)
            }
        }
    }
}
