#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(grep '^version = ' "$ROOT/Cargo.toml" | head -n1 | cut -d'"' -f2)"
DEB_VERSION="${VERSION}-1"
ARCH="amd64"
PKG_NAME="linux-uninstaller"
DIST_DIR="$ROOT/dist"
STAGE_DEB="$DIST_DIR/pkg-deb"
STAGE_TAR="$DIST_DIR/${PKG_NAME}-${VERSION}-x86_64-unknown-linux-gnu"

echo "==> Building release binaries (${PKG_NAME} v${VERSION})..."
cargo build --release --locked \
  --manifest-path "$ROOT/Cargo.toml" \
  --bin linux-uninstaller \
  --bin linux-uninstaller-helper

BIN_CLI="$ROOT/target/release/linux-uninstaller"
BIN_HELPER="$ROOT/target/release/linux-uninstaller-helper"
GUI_LAUNCHER="$ROOT/scripts/gui/linux-uninstaller-gui"
GUI_SCRIPT="$ROOT/scripts/gui/linux_uninstaller_gui.py"

echo "==> Stripping debug symbols if strip is available..."
if command -v strip >/dev/null 2>&1; then
  strip "$BIN_CLI" "$BIN_HELPER" || true
fi

rm -rf "$STAGE_DEB" "$STAGE_TAR"
mkdir -p \
  "$STAGE_DEB/DEBIAN" \
  "$STAGE_DEB/usr/bin" \
  "$STAGE_DEB/usr/libexec" \
  "$STAGE_DEB/usr/share/linux-uninstaller" \
  "$STAGE_DEB/usr/share/applications" \
  "$STAGE_DEB/usr/share/icons/hicolor/scalable/apps" \
  "$STAGE_DEB/usr/share/polkit-1/actions" \
  "$STAGE_DEB/usr/share/doc/${PKG_NAME}"

install -m 0755 "$BIN_CLI" "$STAGE_DEB/usr/bin/linux-uninstaller"
install -m 0755 "$GUI_LAUNCHER" "$STAGE_DEB/usr/bin/linux-uninstaller-gui"
install -m 0755 "$GUI_SCRIPT" "$STAGE_DEB/usr/share/linux-uninstaller/gui.py"
install -m 0755 "$BIN_HELPER" "$STAGE_DEB/usr/libexec/linux-uninstaller-helper"
install -m 0644 "$ROOT/packaging/debian/org.linuxuninstaller.App.desktop" \
  "$STAGE_DEB/usr/share/applications/org.linuxuninstaller.App.desktop"
install -m 0644 "$ROOT/resources/icons/org.linuxuninstaller.App.svg" \
  "$STAGE_DEB/usr/share/icons/hicolor/scalable/apps/org.linuxuninstaller.App.svg"
install -m 0644 "$ROOT/packaging/debian/org.linuxuninstaller.helper.policy" \
  "$STAGE_DEB/usr/share/polkit-1/actions/org.linuxuninstaller.helper.policy"
install -m 0644 "$ROOT/packaging/debian/copyright" \
  "$STAGE_DEB/usr/share/doc/${PKG_NAME}/copyright"
install -m 0644 "$ROOT/README.md" \
  "$STAGE_DEB/usr/share/doc/${PKG_NAME}/README.md"

# Generate DEBIAN/control with accurate Version and Installed-Size (KiB)
INSTALLED_KB="$(du -sk "$STAGE_DEB/usr" | awk '{print $1}')"
sed "s/^Version:.*/Version: ${DEB_VERSION}/" "$ROOT/packaging/debian/control" \
  > "$STAGE_DEB/DEBIAN/control"
echo "Installed-Size: ${INSTALLED_KB}" >> "$STAGE_DEB/DEBIAN/control"
chmod 0644 "$STAGE_DEB/DEBIAN/control"

# Refresh desktop/icon caches gracefully
cat > "$STAGE_DEB/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$STAGE_DEB/DEBIAN/postinst"

cat > "$STAGE_DEB/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF
chmod 0755 "$STAGE_DEB/DEBIAN/postrm"

DEB_OUT="$DIST_DIR/${PKG_NAME}_${DEB_VERSION}_${ARCH}.deb"
echo "==> Building Debian package: $DEB_OUT"
dpkg-deb --root-owner-group --build "$STAGE_DEB" "$DEB_OUT"

# Build portable release tarball
echo "==> Building portable tarball..."
mkdir -p "$STAGE_TAR/bin" "$STAGE_TAR/libexec" "$STAGE_TAR/share/linux-uninstaller"
install -m 0755 "$BIN_CLI" "$STAGE_TAR/bin/linux-uninstaller"
install -m 0755 "$GUI_LAUNCHER" "$STAGE_TAR/bin/linux-uninstaller-gui"
install -m 0755 "$GUI_SCRIPT" "$STAGE_TAR/share/linux-uninstaller/gui.py"
install -m 0755 "$BIN_HELPER" "$STAGE_TAR/libexec/linux-uninstaller-helper"
install -m 0644 "$ROOT/packaging/debian/org.linuxuninstaller.App.desktop" "$STAGE_TAR/share/"
install -m 0644 "$ROOT/packaging/debian/org.linuxuninstaller.helper.policy" "$STAGE_TAR/share/"
install -m 0644 "$ROOT/resources/icons/org.linuxuninstaller.App.svg" "$STAGE_TAR/share/"
install -m 0644 "$ROOT/README.md" "$STAGE_TAR/"
install -m 0644 "$ROOT/LICENSE" "$STAGE_TAR/"

TAR_OUT="$DIST_DIR/${PKG_NAME}-${VERSION}-x86_64-unknown-linux-gnu.tar.gz"
tar -C "$DIST_DIR" -czf "$TAR_OUT" "$(basename "$STAGE_TAR")"

rm -rf "$STAGE_DEB" "$STAGE_TAR"

echo "==> Generating SHA256SUMS..."
(
  cd "$DIST_DIR"
  sha256sum "$(basename "$DEB_OUT")" "$(basename "$TAR_OUT")" > SHA256SUMS
)

echo ""
echo "Build complete:"
ls -lh "$DEB_OUT" "$TAR_OUT" "$DIST_DIR/SHA256SUMS"
echo ""
echo "Checksums:"
cat "$DIST_DIR/SHA256SUMS"
