#!/usr/bin/env bash
# Builds monsun-core for iOS, through monsun-ffi, as MonsunCore.xcframework, and makes its Swift
# bindings in Generated/. Run it before building the app in Xcode, and again after changing the
# Rust code.
#
#   ios/build-core.sh            # release
#   ios/build-core.sh --debug
#
# Needs rustup's toolchain with the iOS targets:
#   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/.." && pwd)"
profile=release
flag=--release
if [ "${1:-}" = "--debug" ]; then
    profile=debug
    flag=
fi

# Homebrew's Rust, if it's first on the PATH, has no iOS targets.
if command -v rustup >/dev/null; then
    export PATH="$(dirname "$(rustup which rustc)"):$PATH"
fi
export IPHONEOS_DEPLOYMENT_TARGET=18.0
# A folder of its own: the desktop build sets things that iOS doesn't want.
export CARGO_TARGET_DIR="$repo/target/ios"

cd "$repo"
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    cargo build -p monsun-ffi --lib $flag --target "$target"
done
# The bindings come from the library's metadata, which any build of it has.
cargo build -p monsun-ffi $flag
cargo run -q -p monsun-ffi --bin uniffi-bindgen $flag -- generate \
    --library "$CARGO_TARGET_DIR/$profile/libmonsun_ffi.dylib" \
    --language swift --out-dir "$here/Generated"

headers="$CARGO_TARGET_DIR/xcframework-headers"
rm -rf "$headers" "$here/MonsunCore.xcframework"
mkdir -p "$headers"
cp "$here/Generated/monsun_ffiFFI.h" "$headers/"
cp "$here/Generated/monsun_ffiFFI.modulemap" "$headers/module.modulemap"
xcodebuild -quiet -create-xcframework \
    -library "$CARGO_TARGET_DIR/aarch64-apple-ios/$profile/libmonsun_ffi.a" -headers "$headers" \
    -library "$CARGO_TARGET_DIR/aarch64-apple-ios-sim/$profile/libmonsun_ffi.a" -headers "$headers" \
    -output "$here/MonsunCore.xcframework"
echo "Built $here/MonsunCore.xcframework"
