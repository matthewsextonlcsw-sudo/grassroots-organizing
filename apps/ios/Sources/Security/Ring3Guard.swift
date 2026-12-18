import Foundation
import Observation
import SwiftUI
import UIKit

@Observable
@MainActor
final class Ring3SecurityMonitor {
    var isScreenCaptured: Bool = false
    var screenshotCount: Int = 0
    var lastScreenshotAt: Date?
    var onScreenshotDetected: (@Sendable () async -> Void)?

    private var captureObserver: NSObjectProtocol?
    private var screenshotObserver: NSObjectProtocol?

    init() {
        refreshCaptureState()
        let center = NotificationCenter.default
        captureObserver = center.addObserver(
            forName: UIScreen.capturedDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.refreshCaptureState()
            }
        }
        screenshotObserver = center.addObserver(
            forName: UIApplication.userDidTakeScreenshotNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                guard let self else { return }
                self.screenshotCount += 1
                self.lastScreenshotAt = Date()
                if let callback = self.onScreenshotDetected {
                    Task { await callback() }
                }
            }
        }
    }

    func refreshCaptureState() {
        let captured = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .contains { $0.screen.isCaptured }
        isScreenCaptured = captured
    }
}

struct HoldToRevealBriefCard: View {
    let brief: Ring3BriefItem
    let viewerLabel: String
    let isScreenCaptured: Bool
    let language: AppLanguage

    @State private var isHolding = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(brief.title)
                    .font(.headline)
                Spacer()
                if !brief.expiresAt.isEmpty {
                    Text(brief.expiresAt)
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }

            ZStack {
                if isScreenCaptured {
                    VStack(spacing: 8) {
                        Image(systemName: "eye.slash.fill")
                            .font(.title2)
                        Text(L10n.t("capture_blackout", lang: language))
                            .font(.subheadline.weight(.semibold))
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity, minHeight: 110)
                    .padding()
                    .background(Color.black)
                    .foregroundStyle(.white)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                } else {
                    ZStack {
                        Text(brief.renderedBody)
                            .font(.body)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(14)
                            .blur(radius: shouldReveal ? 0 : 9)
                            .opacity(shouldReveal ? 1 : 0.25)

                        if shouldReveal {
                            WatermarkOverlay(text: brief.watermark.isEmpty ? viewerLabel : brief.watermark)
                                .allowsHitTesting(false)
                        } else {
                            VStack(spacing: 6) {
                                Image(systemName: "hand.tap.fill")
                                    .font(.title3)
                                Text(L10n.t("press_hold", lang: language))
                                    .font(.subheadline.weight(.semibold))
                            }
                            .foregroundStyle(.primary)
                        }
                    }
                    .frame(minHeight: 110)
                    .background(Color(.secondarySystemGroupedBackground))
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                    .contentShape(Rectangle())
                    .gesture(
                        DragGesture(minimumDistance: 0)
                            .onChanged { _ in
                                if !isHolding { isHolding = true }
                            }
                            .onEnded { _ in
                                isHolding = false
                            }
                    )
                    .accessibilityLabel("\(brief.title). Press and hold to reveal confidential brief.")
                }
            }

            if !brief.watermark.isEmpty {
                Text("Protected Ring 3 Brief • Hold-to-View active")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
        .padding()
        .background(Color(.systemBackground))
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .overlay(
            RoundedRectangle(cornerRadius: 16)
                .stroke(Color.primary.opacity(0.08), lineWidth: 1)
        )
    }

    private var shouldReveal: Bool {
        !brief.holdToView || isHolding
    }
}

private struct WatermarkOverlay: View {
    let text: String

    var body: some View {
        GeometryReader { geo in
            Text(text)
                .font(.caption.weight(.bold))
                .foregroundStyle(.primary.opacity(0.14))
                .rotationEffect(.degrees(-18))
                .frame(width: geo.size.width, height: geo.size.height)
        }
        .clipped()
    }
}
