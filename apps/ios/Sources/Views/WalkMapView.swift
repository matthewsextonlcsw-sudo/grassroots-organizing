import MapKit
import SwiftUI

struct WalkMapView: View {
    let store: PodStore
    @State private var locationTracker = LocationTracker()
    @State private var selectedStop: (routeId: String, stop: WalkStopItem)?
    @State private var position: MapCameraPosition = .automatic

    var body: some View {
        NavigationStack {
            Group {
                if store.currentRing < 2 {
                    ContentUnavailableView(
                        L10n.t("tab_map", lang: store.language),
                        systemImage: "map.fill",
                        description: Text(L10n.t("map_signin_req", lang: store.language))
                    )
                } else if let routes = store.state?.walkRoutes, !routes.isEmpty {
                    VStack(spacing: 0) {
                        Map(position: $position) {
                            UserAnnotation()
                            ForEach(routes) { route in
                                let sorted = route.stops.sorted { $0.order < $1.order }
                                let coords = sorted.map { CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lng) }
                                if coords.count >= 2 {
                                    MapPolyline(coordinates: coords)
                                        .stroke(.blue, lineWidth: 3)
                                }
                                ForEach(sorted) { stop in
                                    Annotation("#\(stop.order) \(stop.label)", coordinate: CLLocationCoordinate2D(latitude: stop.lat, longitude: stop.lng)) {
                                        Button {
                                            selectedStop = (route.id, stop)
                                        } label: {
                                            Text("\(stop.order)")
                                                .font(.caption.bold())
                                                .foregroundStyle(.white)
                                                .frame(width: 28, height: 28)
                                                .background(pinColor(for: stop.stance))
                                                .clipShape(Circle())
                                                .overlay(Circle().stroke(.white, lineWidth: 2))
                                        }
                                    }
                                }
                            }
                        }
                        .frame(height: 260)
                        .overlay(alignment: .bottomTrailing) {
                            Button {
                                locationTracker.requestAndStart()
                                if let coord = locationTracker.userCoordinate {
                                    position = .region(MKCoordinateRegion(
                                        center: coord,
                                        span: MKCoordinateSpan(latitudeDelta: 0.015, longitudeDelta: 0.015)
                                    ))
                                }
                            } label: {
                                Label(L10n.t("locate_me", lang: store.language), systemImage: "location.fill")
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(.regularMaterial)
                                    .clipShape(Capsule())
                            }
                            .padding(10)
                        }

                        List {
                            ForEach(routes) { route in
                                Section(route.title) {
                                    let sorted = route.stops.sorted { $0.order < $1.order }
                                    ForEach(Array(sorted.enumerated()), id: \.element.id) { index, stop in
                                        Button {
                                            selectedStop = (route.id, stop)
                                        } label: {
                                            VStack(alignment: .leading, spacing: 4) {
                                                HStack {
                                                    Text("#\(stop.order) \(stop.label)")
                                                        .font(.headline)
                                                        .foregroundStyle(.primary)
                                                    Spacer()
                                                    if let stance = stop.stance, !stance.isEmpty {
                                                        Text(stance.replacingOccurrences(of: "_", with: " "))
                                                            .font(.caption2)
                                                            .padding(.horizontal, 8)
                                                            .padding(.vertical, 2)
                                                            .background(pinColor(for: stance).opacity(0.18))
                                                            .clipShape(Capsule())
                                                    }
                                                }
                                                Text(stop.address)
                                                    .font(.subheadline)
                                                    .foregroundStyle(.secondary)

                                                if index > 0 {
                                                    let prev = sorted[index - 1]
                                                    let meters = RustBridge.haversineMeters(
                                                        lat1: prev.lat,
                                                        lng1: prev.lng,
                                                        lat2: stop.lat,
                                                        lng2: stop.lng
                                                    )
                                                    let dir = RustBridge.compassBearing(
                                                        lat1: prev.lat,
                                                        lng1: prev.lng,
                                                        lat2: stop.lat,
                                                        lng2: stop.lng
                                                    )
                                                    let mins = RustBridge.estimateWalkMinutes(meters: meters)
                                                    Label(
                                                        "\(Int(meters.rounded())) m \(dir) (~\(mins) min)",
                                                        systemImage: "figure.walk"
                                                    )
                                                    .font(.caption)
                                                    .foregroundStyle(.blue)
                                                }
                                            }
                                            .padding(.vertical, 2)
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    ContentUnavailableView(
                        L10n.t("tab_map", lang: store.language),
                        systemImage: "map",
                        description: Text(L10n.t("no_routes", lang: store.language))
                    )
                }
            }
            .navigationTitle(L10n.t("tab_map", lang: store.language))
            .sheet(isPresented: Binding(
                get: { selectedStop != nil },
                set: { if !$0 { selectedStop = nil } }
            )) {
                if let pair = selectedStop {
                    StopStanceSheet(store: store, routeId: pair.routeId, stop: pair.stop)
                }
            }
        }
    }

    private func pinColor(for stance: String?) -> Color {
        switch stance {
        case "with_us": return .green
        case "hard_no": return .red
        default: return .orange
        }
    }
}

private struct StopStanceSheet: View {
    let store: PodStore
    let routeId: String
    let stop: WalkStopItem
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section("#\(stop.order) \(stop.label)") {
                    Text(stop.address)
                        .foregroundStyle(.secondary)
                }
                Section(L10n.t("update_stop_stance", lang: store.language)) {
                    Button(L10n.t("stance_with_us", lang: store.language)) {
                        Task {
                            _ = await store.updateStopStance(routeId: routeId, stopId: stop.id, stance: "with_us")
                            dismiss()
                        }
                    }
                    Button(L10n.t("stance_fence", lang: store.language)) {
                        Task {
                            _ = await store.updateStopStance(routeId: routeId, stopId: stop.id, stance: "on_the_fence")
                            dismiss()
                        }
                    }
                    Button(L10n.t("stance_hard_no", lang: store.language), role: .destructive) {
                        Task {
                            _ = await store.updateStopStance(routeId: routeId, stopId: stop.id, stance: "hard_no")
                            dismiss()
                        }
                    }
                }
            }
            .navigationTitle(L10n.t("update_stop_stance", lang: store.language))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.t("cancel", lang: store.language)) { dismiss() }
                }
            }
        }
    }
}
