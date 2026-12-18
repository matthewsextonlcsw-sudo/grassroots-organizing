#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
IOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
ROOT_DIR="$(cd "$IOS_DIR/../.." && pwd)"
VENDOR_DIR="$IOS_DIR/Vendor"

TARGET="${1:-aarch64-apple-ios-sim}"
PROFILE="${2:-release}"

mkdir -p "$VENDOR_DIR"
cp "$ROOT_DIR/crates/mobile-ffi/include/mobile_ffi.h" "$VENDOR_DIR/mobile_ffi.h"

cd "$ROOT_DIR"
if [[ "$PROFILE" == "release" ]]; then
  cargo build -p mobile-ffi --target "$TARGET" --release
  cp "$ROOT_DIR/target/$TARGET/release/libmobile_ffi.a" "$VENDOR_DIR/libmobile_ffi.a"
else
  cargo build -p mobile-ffi --target "$TARGET"
  cp "$ROOT_DIR/target/$TARGET/debug/libmobile_ffi.a" "$VENDOR_DIR/libmobile_ffi.a"
fi

echo "Built mobile-ffi ($TARGET/$PROFILE) -> $VENDOR_DIR/libmobile_ffi.a"
