#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CORE_DIR="$(cd "$ROOT_DIR/../core" && pwd)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/BossVPN.app"
ICON_SCRIPT="$SCRIPT_DIR/generate-icon.swift"
ICON_FILE="$ROOT_DIR/BossVPNApp/Resources/AppIcon.icns"
ARCH="$(uname -m)"
BREW_PREFIX="$(brew --prefix 2>/dev/null || ([ "$ARCH" = "arm64" ] && echo /opt/homebrew || echo /usr/local))"
OPENVPN_SRC="${OPENVPN_SRC:-${BREW_PREFIX}/opt/openvpn/sbin/openvpn}"

echo "==> [1/6] Ensuring AppIcon.icns..."
if [ ! -f "$ICON_FILE" ] || [ "$ICON_SCRIPT" -nt "$ICON_FILE" ]; then
    swift "$ICON_SCRIPT"
fi

echo "==> [2/6] Building Rust workspace (release)..."
(cd "$CORE_DIR" && cargo build --release --workspace)

echo "==> [3/6] Building SwiftUI BossVPNApp (release)..."
(cd "$ROOT_DIR/BossVPNApp" && swift build -c release)

echo "==> [4/6] Assembling BossVPN.app bundle..."
rm -rf "$APP_DIR" "$DIST_DIR/bossvpnd" "$DIST_DIR/bossvpn"
mkdir -p "$APP_DIR/Contents/MacOS" \
         "$APP_DIR/Contents/Resources/bin" \
         "$APP_DIR/Contents/Resources/lib" \
         "$DIST_DIR"

cp "$ROOT_DIR/BossVPNApp/.build/release/BossVPNApp" "$APP_DIR/Contents/MacOS/BossVPN"
chmod 755 "$APP_DIR/Contents/MacOS/BossVPN"

cp "$ICON_FILE" "$APP_DIR/Contents/Resources/AppIcon.icns"

cp "$CORE_DIR/target/release/bossvpnd" "$APP_DIR/Contents/Resources/bin/bossvpnd"
cp "$CORE_DIR/target/release/bossvpn" "$APP_DIR/Contents/Resources/bin/bossvpn"
chmod 755 "$APP_DIR/Contents/Resources/bin/bossvpnd" "$APP_DIR/Contents/Resources/bin/bossvpn"

echo "==> [5/6] Bundling & relocating self-contained OpenVPN CLI..."
if [ ! -f "$OPENVPN_SRC" ]; then
    echo "ERROR: OpenVPN binary not found at $OPENVPN_SRC (run: brew install openvpn)" >&2
    exit 1
fi

OVPN_DST="$APP_DIR/Contents/Resources/bin/openvpn"
LIB_DIR="$APP_DIR/Contents/Resources/lib"
cp "$OPENVPN_SRC" "$OVPN_DST"
chmod 755 "$OVPN_DST"

# Collect all transitive Homebrew dylibs recursively (supports /opt/homebrew on arm64 & /usr/local on x86_64)
collect_deps() {
    local target="$1"
    otool -L "$target" | awk -v pfx="${BREW_PREFIX}/" 'NR>1 && index($1, pfx) == 1 {print $1}'
}

SEEN_FILE="$(mktemp)"
trap 'rm -f "$SEEN_FILE"' EXIT
QUEUE=("$OVPN_DST")

while [ "${#QUEUE[@]}" -gt 0 ]; do
    CURRENT="${QUEUE[0]}"
    QUEUE=("${QUEUE[@]:1}")
    while IFS= read -r dep; do
        [ -z "$dep" ] && continue
        base="$(basename "$dep")"
        if ! grep -qxF "$base" "$SEEN_FILE"; then
            echo "$base" >> "$SEEN_FILE"
            cp "$dep" "$LIB_DIR/$base"
            chmod 644 "$LIB_DIR/$base"
            QUEUE+=("$LIB_DIR/$base")
        fi
    done < <(collect_deps "$CURRENT")
done

# Rewrite install names in bin/openvpn
while IFS= read -r dep; do
    [ -z "$dep" ] && continue
    base="$(basename "$dep")"
    install_name_tool -change "$dep" "@loader_path/../lib/$base" "$OVPN_DST"
done < <(collect_deps "$OVPN_DST")

# Rewrite install names & IDs in each bundled dylib
for dylib in "$LIB_DIR"/*.dylib; do
    [ -f "$dylib" ] || continue
    dname="$(basename "$dylib")"
    chmod 755 "$dylib"
    install_name_tool -id "@loader_path/$dname" "$dylib"
    while IFS= read -r dep; do
        [ -z "$dep" ] && continue
        base="$(basename "$dep")"
        install_name_tool -change "$dep" "@loader_path/$base" "$dylib"
    done < <(collect_deps "$dylib")
    chmod 644 "$dylib"
done

# Sanity check: zero Homebrew prefix references left
if otool -L "$OVPN_DST" "$LIB_DIR"/*.dylib | grep -Eq "^[[:space:]]+${BREW_PREFIX}/"; then
    echo "ERROR: Relocated OpenVPN still references ${BREW_PREFIX}/!" >&2
    otool -L "$OVPN_DST" "$LIB_DIR"/*.dylib | grep -E "^[[:space:]]+${BREW_PREFIX}/" >&2
    exit 1
fi

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>BossVPN</string>
    <key>CFBundleExecutable</key>
    <string>BossVPN</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>com.bossvpn.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>BossVPN</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.2.3</string>
    <key>CFBundleVersion</key>
    <string>5</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>LSUIElement</key>
    <false/>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
PLIST

echo "==> [6/6] Ad-hoc signing bundle..."
for dylib in "$LIB_DIR"/*.dylib; do
    codesign --force --sign - "$dylib"
done
codesign --force --sign - "$OVPN_DST"
codesign --force --sign - "$APP_DIR/Contents/Resources/bin/bossvpnd"
codesign --force --sign - "$APP_DIR/Contents/Resources/bin/bossvpn"
codesign --force --deep --sign - "$APP_DIR"

# Copy freshly signed binaries to dist/ (unlinking first avoids Apple Silicon exit 137)
cp "$APP_DIR/Contents/Resources/bin/bossvpnd" "$DIST_DIR/bossvpnd"
cp "$APP_DIR/Contents/Resources/bin/bossvpn" "$DIST_DIR/bossvpn"
chmod 755 "$DIST_DIR/bossvpnd" "$DIST_DIR/bossvpn"

echo "Done!"
echo "  App:    $APP_DIR"
echo "  Daemon: $DIST_DIR/bossvpnd"
echo "  CLI:    $DIST_DIR/bossvpn"
