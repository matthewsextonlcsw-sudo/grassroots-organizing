# App Store & Google Play Readiness Checklist

## 1. Apple App Store Privacy Nutrition Labels
- **Data Linked to You:** None (zero user tracking across apps/websites).
- **Data Not Linked to You:** Optional volunteer display handle / neighborhood district stored only in the organization's self-hosted or isolated encrypted pod (`pod-server`).
- **Youth / Anonymous Mode:** Server refuses contact info (email/phone) and generates random nature codenames (`Oak-482`).
- **On-Device AI:** Disabled (`OFF`) by default; never sends data to external third-party AI APIs.

## 2. Google Play Data Safety Form
- **Does your app collect or share user data?** Only organization-scoped operational records transmitted directly to the organization's chosen Pod URL over HTTPS (`NSAllowsLocalNetworking` / `network_security_config.xml` restricts cleartext to `localhost` / `127.0.0.1` / `10.0.2.2` for local development).
- **Is all data encrypted in transit?** Yes (TLS/HTTPS for remote pods).
- **Are third-party analytics or ad SDKs included?** None.

## 3. App Store Review Guideline 3.1.3 (Org / B2B Accounts)
- The mobile app is a companion client to organization-provisioned encrypted pods (like Basecamp/Slack/Signal org clients).
- Organizations provision access outside the app; members join by redeeming an invite token or connecting to their self-hosted pod URL. Do not link to external checkout flows from inside the iOS app.

## 4. App Review Notes Template
- **Demo Pod / Review Account:** Provide a dedicated Ring 3 demo invite token + Ring 4 Steward review token in App Store Connect Review Notes before submission.
- **501(c)(3) Nonpartisan Guardrails:** Built into shared Rust domain crate (`core-domain` / `mobile-ffi`) so 501(c)(3) pods cannot target political candidates or use electioneering terms.
- **Non-Clinical Disclaimer:** Operational Workload & Readiness check-in is strictly an organizing workload pulse, not a medical, diagnostic, or clinical tool.
- **TestFlight / Play Internal Testing Gate:**
  1. Archive Release build for `aarch64-apple-ios` (`apps/ios/Scripts/build-rust-ios.sh aarch64-apple-ios release`).
  2. Verify Face ID / Passcode gate + Hold-to-View + `isCaptured` blackout on a physical iPhone (simulators do not trigger real AirPlay/screen-recording hardware states).
  3. Verify `FLAG_SECURE` screenshot block on a physical Android device.
