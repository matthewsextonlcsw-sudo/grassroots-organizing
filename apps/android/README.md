# Grassroots Organizing — Android App Scaffold

Native Jetpack Compose + Material 3 shell matching the 5-tab iOS Ring 3 app (`Home`, `Check-In`, `Map`, `Speak`, `Vault`), with `WindowManager.LayoutParams.FLAG_SECURE` enforced whenever the Ring 3 Vault tab is active.

## Toolchain Status on Current Build Machine

- Rust Android cross-target (`aarch64-linux-android`) is installed.
- Android SDK / Gradle / `adb` (`~/Library/Android/sdk/platform-tools/adb`) are **not** installed yet on this Mac.
- Once Android SDK + NDK are installed, compile `crates/mobile-ffi` with `cargo ndk -t arm64-v8a -o app/src/main/jniLibs build --release` and open `apps/android` in Android Studio or run `./gradlew assembleDebug`.
