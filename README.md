# Grassroots Organizing (Protest to Policy)

Privacy-first, zero-knowledge organizing infrastructure for community groups, mutual-aid pods, and nonpartisan advocacy campaigns.

## Architecture

This repository contains a 6-crate Rust workspace, native iOS & Android companion apps, and an Astro static site:

- `crates/core-domain` — Shared domain models, 501(c)(3) nonpartisan guardrails, walk-route optimization, and Ring 1–3 redaction rules.
- `crates/crypto-vault` — `v3.` Zero-Knowledge cryptography (P-256 ECDH + HKDF-SHA256 + AES-256-GCM) and 2-of-3 Shamir key splitting.
- `crates/pod-server` — Self-hostable encrypted pod server (`POD_ZK_MODE=1` keeps plaintext PII and `master.key` off SQLite), bilingual EN/ES web UI, petitions, multi-shift events, `.ics` reminders, BYO-sender broadcasts, P2P turf/scripts, and zero-merge coalitions.
- `crates/mobius-relay` — Zero-PII relay service.
- `crates/pdf-kit` — Printable walk-map sheets and Clerk Packets.
- `crates/mobile-ffi` — C ABI bridge used by the native mobile clients.
- `apps/ios` — Native SwiftUI Ring 3 companion app (`GrassrootsOrganizing.xcodeproj`, generated from `apps/ios/project.yml`).
- `apps/android` — Native Jetpack Compose + Material 3 Ring 3 companion app (`FLAG_SECURE` on the Vault tab).
- `site/` — Astro static site, free organizing tools, and blog (`grassrootsorganizing.org`).

## Development & Verification

### Rust Workspace

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

### iOS App

Build the Rust FFI static library for iOS Simulator (or device `aarch64-apple-ios`) and generate the Xcode project:

```bash
./apps/ios/Scripts/build-rust-ios.sh aarch64-apple-ios-sim release
cd apps/ios && xcodegen generate
xcodebuild -project GrassrootsOrganizing.xcodeproj -scheme GrassrootsOrganizing -destination 'platform=iOS Simulator,name=iPhone Duo' build
```

### Android App

See [apps/android/README.md](apps/android/README.md) for `cargo ndk` and Gradle setup.

### Static Site

```bash
cd site && pnpm install && pnpm verify
```

## License

Licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0-only)**. See [LICENSE](LICENSE) for the full license text.

Built by MWS Consulting Studio.
