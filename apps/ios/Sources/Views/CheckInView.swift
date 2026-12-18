import SwiftUI

struct CheckInView: View {
    let store: PodStore

    @State private var handle = RustBridge.generateCodename()
    @State private var contact = ""
    @State private var district = "Hempstead"
    @State private var stance = "with_us"
    @State private var roleTag = "volunteer"

    @State private var workload = 2
    @State private var readiness = 4
    @State private var restSwitch = false
    @State private var needBackup = false
    @State private var lastResult: String?

    var body: some View {
        NavigationStack {
            Form {
                Section(L10n.t("zero_pii_checkin", lang: store.language)) {
                    HStack {
                        TextField(L10n.t("codename_label", lang: store.language), text: $handle)
                        Button {
                            handle = RustBridge.generateCodename()
                        } label: {
                            Image(systemName: "dice")
                        }
                        .accessibilityLabel(L10n.t("new_codename", lang: store.language))
                    }

                    if !store.isPrivacyLockedMode {
                        TextField(L10n.t("optional_contact", lang: store.language), text: $contact)
                            .textInputAutocapitalization(.never)
                    } else {
                        Label(L10n.t("anon_contact_disabled", lang: store.language), systemImage: "hand.raised.fill")
                            .font(.caption)
                            .foregroundStyle(.blue)
                    }

                    TextField(L10n.t("district_placeholder", lang: store.language), text: $district)

                    Picker(L10n.t("stance", lang: store.language), selection: $stance) {
                        Text(L10n.t("stance_with_us", lang: store.language)).tag("with_us")
                        Text(L10n.t("stance_fence", lang: store.language)).tag("on_the_fence")
                        Text(L10n.t("stance_hard_no", lang: store.language)).tag("hard_no")
                    }

                    Picker(L10n.t("role", lang: store.language), selection: $roleTag) {
                        Text(L10n.t("role_volunteer", lang: store.language)).tag("volunteer")
                        Text(L10n.t("role_canvasser", lang: store.language)).tag("canvasser")
                        Text(L10n.t("role_speaker", lang: store.language)).tag("speaker")
                        Text(L10n.t("role_youth", lang: store.language)).tag("youth")
                    }

                    Button(L10n.t("submit_checkin", lang: store.language)) {
                        Task {
                            let sentContact = store.isPrivacyLockedMode ? "" : contact
                            if let savedHandle = await store.checkIn(
                                handle: handle,
                                contact: sentContact,
                                district: district,
                                stance: stance,
                                roleTag: roleTag
                            ) {
                                lastResult = store.isOffline
                                    ? L10n.t("saved_offline_msg", lang: store.language)
                                    : "\(savedHandle)"
                            }
                        }
                    }
                    .buttonStyle(.borderedProminent)
                }

                Section(L10n.t("pulse_section", lang: store.language)) {
                    Stepper("\(L10n.t("workload", lang: store.language)): \(workload) / 3", value: $workload, in: 1...3)
                    Stepper("\(L10n.t("readiness", lang: store.language)): \(readiness) / 5", value: $readiness, in: 1...5)
                    Toggle(L10n.t("rest_switch", lang: store.language), isOn: $restSwitch)
                    Toggle(L10n.t("need_backup", lang: store.language), isOn: $needBackup)

                    Button(L10n.t("send_pulse", lang: store.language)) {
                        Task {
                            if await store.submitPulse(
                                workload: workload,
                                readiness: readiness,
                                restSwitch: restSwitch,
                                needBackup: needBackup
                            ) {
                                lastResult = store.statusBanner
                            }
                        }
                    }
                    .disabled(store.currentRing < 2)

                    if store.currentRing < 2 {
                        Text(L10n.t("pulse_ring_hint", lang: store.language))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }

                if let lastResult {
                    Section {
                        Label(lastResult, systemImage: "checkmark.seal.fill")
                            .foregroundStyle(.green)
                    }
                }
            }
            .navigationTitle(L10n.t("tab_checkin", lang: store.language))
        }
    }
}
