#!/bin/bash
# Build the macOS release files: Monsun.app in a disk image, and SHA256SUMS.
#
#   cargo build --release
#   installer/package-macos.sh
#
# For Intel and Apple silicon in one app, build both and pass both:
#
#   rustup target add x86_64-apple-darwin aarch64-apple-darwin
#   cargo build --release --target x86_64-apple-darwin
#   cargo build --release --target aarch64-apple-darwin
#   installer/package-macos.sh --exe target/x86_64-apple-darwin/release/monsun \
#                              --exe target/aarch64-apple-darwin/release/monsun
#
# Options:
#   --version V   defaults to Cargo.toml's
#   --exe PATH    the program, once per architecture; defaults to the release build in Cargo's target folder
#   --out DIR     where the files go (default dist)
#   --sign ID     the identity to sign with, by name or hash. By default, the first
#                 "Developer ID Application" in the keychain, or else the first "Apple Development",
#                 so that every build is the same app to macOS: the keychain doesn't ask again
#                 after each one. Without either, or with --sign -, the app is signed ad hoc.
#                 Only a Developer ID build opens on other Macs without right-click > Open.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
version=""
exes=()
out="dist"
identity=""

while [ $# -gt 0 ]; do
    case "$1" in
        --version) version="$2"; shift 2 ;;
        --exe) exes+=("$2"); shift 2 ;;
        --out) out="$2"; shift 2 ;;
        --sign) identity="$2"; shift 2 ;;
        -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done

if [ -z "$version" ] || [ ${#exes[@]} -eq 0 ]; then
    metadata="$(cargo metadata --no-deps --format-version 1 --manifest-path "$repo/Cargo.toml")"
    # The repository is a workspace: the app is the package named monsun.
    field() { python3 -c "import json,sys; d=json.load(sys.stdin); app=next(p for p in d['packages'] if p['name']=='monsun'); print($1)" <<<"$metadata"; }
    [ -n "$version" ] || version="$(field "app['version']")"
    [ ${#exes[@]} -gt 0 ] || exes=("$(field "d['target_directory']")/release/monsun")
fi
for exe in "${exes[@]}"; do
    [ -f "$exe" ] || { echo "No program at $exe; run cargo build --release first." >&2; exit 1; }
done
if ! [[ "$version" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+) ]]; then
    echo "Version '$version' does not start with X.Y.Z." >&2
    exit 1
fi
if [ -z "$identity" ]; then
    identities="$(security find-identity -v -p codesigning 2>/dev/null || true)"
    for kind in "Developer ID Application" "Apple Development"; do
        identity="$(awk -v kind="\"$kind" 'index($0, kind) { print $2; exit }' <<<"$identities")"
        [ -n "$identity" ] && break
    done
    [ -n "$identity" ] || identity="-"
fi
# The bundle version wants numbers only: 0.2.0-rc1 gives 0.2.0.
bundle_version="${BASH_REMATCH[1]}.${BASH_REMATCH[2]}.${BASH_REMATCH[3]}"

mkdir -p "$out"
out="$(cd "$out" && pwd)"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

# The app.
app="$stage/Monsun.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ ${#exes[@]} -gt 1 ]; then
    lipo -create "${exes[@]}" -output "$app/Contents/MacOS/monsun"
else
    cp "${exes[0]}" "$app/Contents/MacOS/monsun"
fi
chmod 755 "$app/Contents/MacOS/monsun"
cp "$repo/assets/monsun.icns" "$app/Contents/Resources/monsun.icns"
# The licences go in the app, which people keep, and beside it, where they can be seen.
for folder in "$app/Contents/Resources" "$stage"; do
    cp "$repo/LICENSE" "$folder/LICENSE.txt"
    cp "$repo/THIRD-PARTY-NOTICES.txt" "$folder/"
done
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Monsun</string>
    <key>CFBundleDisplayName</key><string>Monsun</string>
    <key>CFBundleIdentifier</key><string>io.github.ragb.monsun</string>
    <key>CFBundleExecutable</key><string>monsun</string>
    <key>CFBundleIconFile</key><string>monsun</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key>
    <array><string>en</string><string>pt-PT</string><string>pt-BR</string></array>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$bundle_version</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
    <key>NSHumanReadableCopyright</key><string>Rui Batista</string>
    <!-- Finding Music Assistant servers, and playing from them, is on the local network. -->
    <key>NSLocalNetworkUsageDescription</key>
    <string>Monsun finds your Music Assistant server on the local network and plays music from it.</string>
    <key>NSBonjourServices</key>
    <array><string>_mass._tcp</string></array>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null
# What macOS asks before the first connection, in the other languages.
localize() {
    mkdir -p "$app/Contents/Resources/$1.lproj"
    printf '"NSLocalNetworkUsageDescription" = "%s";\n' "$2" > "$app/Contents/Resources/$1.lproj/InfoPlist.strings"
    plutil -lint "$app/Contents/Resources/$1.lproj/InfoPlist.strings" >/dev/null
}
localize en "Monsun finds your Music Assistant server on the local network and plays music from it."
localize pt-PT "O Monsun procura o seu servidor Music Assistant na rede local e reproduz música a partir dele."
localize pt-BR "O Monsun procura o seu servidor Music Assistant na rede local e reproduz música a partir dele."
# A Developer ID build is for others: hardened and timestamped, as notarizing wants.
if [ "$identity" != "-" ] && security find-identity -v -p codesigning | grep -q "$identity.*\"Developer ID Application"; then
    distribution=1
    codesign --force --options runtime --timestamp --sign "$identity" "$app"
else
    distribution=""
    codesign --force --sign "$identity" "$app"
fi
signer="$(codesign -dvv "$app" 2>&1 || true)"
signer="$(awk -F= '/^Authority=/ { print $2; exit }' <<<"$signer")"
echo "Signed with: ${signer:-ad hoc}"
codesign --verify --strict "$app"

# The disk image: the app beside a link to Applications, to drag it into, and the licences.
archs="$(lipo -archs "$app/Contents/MacOS/monsun" | tr ' ' '\n' | sort | tr '\n' ' ' | sed 's/ $//')"
case "$archs" in
    "arm64 x86_64") arch="universal" ;;
    *) arch="${archs// /-}" ;;
esac
ln -s /Applications "$stage/Applications"
dmg="$out/monsun-$version-macos-$arch.dmg"
rm -f "$dmg"
hdiutil create -quiet -volname "Monsun $version" -srcfolder "$stage" -fs HFS+ -format UDZO "$dmg"
[ -z "$distribution" ] || codesign --force --timestamp --sign "$identity" "$dmg"

# Checksums, in the format sha256sum -c reads.
(cd "$out" && shasum -a 256 "$(basename "$dmg")" > SHA256SUMS)

ls -l "$dmg" "$out/SHA256SUMS" | awk '{print $NF"  "$5" bytes"}'
