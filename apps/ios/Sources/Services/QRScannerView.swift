import AVFoundation
import SwiftUI

struct QRScannerSheet: View {
    let language: AppLanguage
    let onScan: (String) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var manualCode = ""

    private var hasCameraHardware: Bool {
        #if targetEnvironment(simulator)
        return false
        #else
        return AVCaptureDevice.default(for: .video) != nil
        #endif
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 16) {
                if hasCameraHardware {
                    CameraQRRepresentable { code in
                        onScan(code)
                        dismiss()
                    }
                    .clipShape(RoundedRectangle(cornerRadius: 16))
                    .frame(maxHeight: 360)
                    .padding(.horizontal)
                } else {
                    VStack(spacing: 12) {
                        Image(systemName: "qrcode.viewfinder")
                            .font(.system(size: 56))
                            .foregroundStyle(.blue)
                        Text(L10n.t("qr_sim_note", lang: language))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .padding()
                }

                Form {
                    Section(L10n.t("qr_paste_label", lang: language)) {
                        TextField("https://.../join?invite=...", text: $manualCode)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button(L10n.t("qr_apply", lang: language)) {
                            let trimmed = manualCode.trimmingCharacters(in: .whitespacesAndNewlines)
                            if !trimmed.isEmpty {
                                onScan(trimmed)
                                dismiss()
                            }
                        }
                        .disabled(manualCode.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            }
            .navigationTitle(L10n.t("qr_title", lang: language))
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.t("cancel", lang: language)) { dismiss() }
                }
            }
        }
    }
}

private struct CameraQRRepresentable: UIViewControllerRepresentable {
    let onCode: (String) -> Void

    func makeUIViewController(context: Context) -> ScannerVC {
        let vc = ScannerVC()
        vc.onCode = onCode
        return vc
    }

    func updateUIViewController(_ uiViewController: ScannerVC, context: Context) {}

    final class ScannerVC: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
        var onCode: ((String) -> Void)?
        private let session = AVCaptureSession()
        private var didEmit = false

        override func viewDidLoad() {
            super.viewDidLoad()
            guard let device = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device),
                  session.canAddInput(input) else {
                return
            }
            session.addInput(input)

            let output = AVCaptureMetadataOutput()
            guard session.canAddOutput(output) else { return }
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]

            let preview = AVCaptureVideoPreviewLayer(session: session)
            preview.videoGravity = .resizeAspectFill
            preview.frame = view.bounds
            view.layer.addSublayer(preview)

            let captureSession = session
            DispatchQueue.global(qos: .userInitiated).async {
                captureSession.startRunning()
            }
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            let captureSession = session
            DispatchQueue.global(qos: .userInitiated).async {
                if captureSession.isRunning {
                    captureSession.stopRunning()
                }
            }
        }

        nonisolated func metadataOutput(
            _ output: AVCaptureMetadataOutput,
            didOutput metadataObjects: [AVMetadataObject],
            from connection: AVCaptureConnection
        ) {
            guard let obj = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
                  let str = obj.stringValue,
                  !str.isEmpty else {
                return
            }
            Task { @MainActor in
                guard !self.didEmit else { return }
                self.didEmit = true
                self.onCode?(str)
            }
        }
    }
}
