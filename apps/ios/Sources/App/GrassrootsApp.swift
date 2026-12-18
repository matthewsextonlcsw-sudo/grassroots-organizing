import SwiftUI

@main
struct GrassrootsApp: App {
    @State private var store = PodStore()

    var body: some Scene {
        WindowGroup {
            MainTabView(store: store)
                .task {
                    await store.refresh()
                }
        }
    }
}

struct MainTabView: View {
    let store: PodStore

    var body: some View {
        TabView {
            DashboardView(store: store)
                .tabItem {
                    Label(L10n.t("tab_home", lang: store.language), systemImage: "house.fill")
                }

            CheckInView(store: store)
                .tabItem {
                    Label(L10n.t("tab_checkin", lang: store.language), systemImage: "person.badge.plus")
                }

            WalkMapView(store: store)
                .tabItem {
                    Label(L10n.t("tab_map", lang: store.language), systemImage: "map.fill")
                }

            TestimonyView(store: store)
                .tabItem {
                    Label(L10n.t("tab_speak", lang: store.language), systemImage: "mic.fill")
                }

            Ring3VaultView(store: store)
                .tabItem {
                    Label(L10n.t("tab_vault", lang: store.language), systemImage: "lock.shield.fill")
                }
        }
    }
}
