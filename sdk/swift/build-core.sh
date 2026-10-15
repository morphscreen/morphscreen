#!/usr/bin/env bash
# Builds the Rust core as HoundCore.xcframework (iOS device, iOS simulator,
# macOS arm64 + x86_64) for the Swift package. Output stays out of git.
#   bash sdk/swift/build-core.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
rust="$here/../../rust"
out="$here/Frameworks.nosync"
targets=(aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin x86_64-apple-darwin)
for t in "${targets[@]}"; do
  (cd "$rust" && IPHONEOS_DEPLOYMENT_TARGET=17.0 MACOSX_DEPLOYMENT_TARGET=14.0 cargo build -q --release -p houndui-ffi --target "$t")
done
lib() { echo "$rust/target.nosync/$1/release/libhoundui.a"; }
rm -rf "$out" && mkdir -p "$out/macos" "$out/headers"
# The C header comes from the FFI crate; the module map is ours.
cp "$rust/ffi/include/houndui.h" "$here/include/module.modulemap" "$out/headers/"
lipo -create "$(lib aarch64-apple-darwin)" "$(lib x86_64-apple-darwin)" -output "$out/macos/libhoundui.a"
for f in "$(lib aarch64-apple-ios)" "$(lib aarch64-apple-ios-sim)" "$out/macos/libhoundui.a"; do strip -S -x "$f" 2>/dev/null || true; done
xcodebuild -create-xcframework \
  -library "$(lib aarch64-apple-ios)" -headers "$out/headers" \
  -library "$(lib aarch64-apple-ios-sim)" -headers "$out/headers" \
  -library "$out/macos/libhoundui.a" -headers "$out/headers" \
  -output "$out/HoundCore.xcframework" >/dev/null
du -sh "$out/HoundCore.xcframework"/*/libhoundui.a
