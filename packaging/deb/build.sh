#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ROOT_DIR=$(CDPATH= cd -- "$SCRIPT_DIR/../.." && pwd)
OUTPUT_DIR=${1:-"$ROOT_DIR/dist"}

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "dpkg-deb is required. Install dpkg-dev and try again." >&2
    exit 1
fi

VERSION=$(awk '
    $0 == "[package]" { in_package = 1; next }
    /^\[/ { in_package = 0 }
    in_package && $1 == "version" { gsub(sprintf("%c", 34), "", $3); print $3; exit }
' "$ROOT_DIR/Cargo.toml")
if [ -z "$VERSION" ]; then
    echo "Could not read package.version from Cargo.toml" >&2
    exit 1
fi

ARCH=$(dpkg --print-architecture)
mkdir -p "$OUTPUT_DIR"
OUTPUT_DIR=$(CDPATH= cd -- "$OUTPUT_DIR" && pwd)
PACKAGE_NAME="openvivi_${VERSION}-1_${ARCH}.deb"
PACKAGE_PATH="$OUTPUT_DIR/$PACKAGE_NAME"
STAGING_DIR=$(mktemp -d)
trap 'rm -rf "$STAGING_DIR"' EXIT HUP INT TERM

cd "$ROOT_DIR"
cargo build --release --locked

install -D -m 0755 "$ROOT_DIR/target/release/openvivi" \
    "$STAGING_DIR/usr/bin/openvivi"
install -D -m 0644 "$ROOT_DIR/assets/openvivi-icon.png" \
    "$STAGING_DIR/usr/share/icons/hicolor/32x32/apps/openvivi.png"
install -D -m 0644 "$SCRIPT_DIR/openvivi.desktop" \
    "$STAGING_DIR/usr/share/applications/openvivi.desktop"
install -D -m 0644 /dev/null "$STAGING_DIR/DEBIAN/control"
cat > "$STAGING_DIR/DEBIAN/control" <<EOF
Package: openvivi
Version: ${VERSION}-1
Section: editors
Priority: optional
Architecture: ${ARCH}
Depends: libgl1, libxkbcommon0, xdg-desktop-portal, xdg-desktop-portal-gnome
Maintainer: OpenViVi contributors
Description: ViVi-style multi-tab text editor
 OpenViVi is a UTF-8 text editor with Vi-style editing, Markdown preview,
 and a GNOME desktop file picker on Ubuntu.
EOF

dpkg-deb --build --root-owner-group "$STAGING_DIR" "$PACKAGE_PATH"
printf 'Built %s\n' "$PACKAGE_PATH"
