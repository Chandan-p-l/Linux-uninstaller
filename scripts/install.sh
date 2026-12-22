#!/usr/bin/env bash
set -euo pipefail

# Universal Linux Uninstaller installer (downloads from GitHub Releases).
# Installs the checksummed .deb package on Debian/Ubuntu, or extracts
# the portable CLI + GTK4/Libadwaita GUI to ~/.local on other x86_64 Linux distros.

REPO="${REPO:-Chandan-p-l/Linux-uninstaller}"
VERSION="${VERSION:-latest}"
TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

ARCH="$(uname -m)"
if [[ "$ARCH" != "x86_64" ]]; then
  echo "Error: Prebuilt releases currently target x86_64 (detected: $ARCH)." >&2
  exit 1
fi

API_URL="https://api.github.com/repos/${REPO}/releases/${VERSION}"
if [[ "$VERSION" != "latest" ]]; then
  API_URL="https://api.github.com/repos/${REPO}/releases/tags/${VERSION}"
fi

echo "==> Fetching release metadata from ${API_URL}..."
JSON="$(curl -fsSL "$API_URL")"

find_asset() {
  local pattern="$1"
  printf '%s' "$JSON" \
    | grep -oE '"browser_download_url":[[:space:]]*"[^"]+"' \
    | cut -d'"' -f4 \
    | grep -E "$pattern" \
    | head -n1 || true
}

SUMS_URL="$(find_asset 'SHA256SUMS$')"
DEB_URL="$(find_asset '\.deb$')"
TAR_URL="$(find_asset 'x86_64-unknown-linux-gnu\.tar\.gz$')"

if [[ -z "$SUMS_URL" ]]; then
  echo "Error: Release is missing SHA256SUMS; aborting unverified install." >&2
  exit 1
fi

curl -fsSL "$SUMS_URL" -o "$TMPDIR/SHA256SUMS"

if command -v apt-get >/dev/null 2>&1 && [[ -n "$DEB_URL" ]]; then
  DEB_FILE="$(basename "$DEB_URL")"
  echo "==> Downloading ${DEB_FILE}..."
  curl -fsSL "$DEB_URL" -o "$TMPDIR/$DEB_FILE"
  echo "==> Verifying SHA-256 checksum..."
  (cd "$TMPDIR" && grep -F "$DEB_FILE" SHA256SUMS | sha256sum -c -)
  echo "==> Installing via apt (requires sudo)..."
  sudo apt-get install -y "$TMPDIR/$DEB_FILE"
  echo "Installed! Launch 'Universal Linux Uninstaller' from your app grid, or run: linux-uninstaller-gui"
  echo "Uninstall anytime with: sudo apt remove linux-uninstaller"
elif [[ -n "$TAR_URL" ]]; then
  TAR_FILE="$(basename "$TAR_URL")"
  echo "==> Downloading ${TAR_FILE}..."
  curl -fsSL "$TAR_URL" -o "$TMPDIR/$TAR_FILE"
  echo "==> Verifying SHA-256 checksum..."
  (cd "$TMPDIR" && grep -F "$TAR_FILE" SHA256SUMS | sha256sum -c -)
  mkdir -p "$HOME/.local/bin" "$HOME/.local/share/linux-uninstaller" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/scalable/apps"
  tar -xzf "$TMPDIR/$TAR_FILE" -C "$TMPDIR"
  EXTRACTED="$(find "$TMPDIR" -maxdepth 1 -type d -name 'linux-uninstaller-*' | head -n1)"
  install -m 0755 "$EXTRACTED/bin/linux-uninstaller" "$HOME/.local/bin/linux-uninstaller"
  install -m 0755 "$EXTRACTED/bin/linux-uninstaller-gui" "$HOME/.local/bin/linux-uninstaller-gui"
  install -m 0755 "$EXTRACTED/share/linux-uninstaller/gui.py" "$HOME/.local/share/linux-uninstaller/gui.py"
  install -m 0755 "$EXTRACTED/libexec/linux-uninstaller-helper" "$HOME/.local/bin/linux-uninstaller-helper"
  install -m 0644 "$EXTRACTED/share/org.linuxuninstaller.App.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/org.linuxuninstaller.App.svg"
  sed "s|^Exec=.*|Exec=$HOME/.local/bin/linux-uninstaller-gui|; s|^TryExec=.*|TryExec=$HOME/.local/bin/linux-uninstaller-gui|" \
    "$EXTRACTED/share/org.linuxuninstaller.App.desktop" > "$HOME/.local/share/applications/org.linuxuninstaller.App.desktop"
  echo "Installed to ~/.local/bin/linux-uninstaller-gui"
  echo "Make sure ~/.local/bin is in your PATH."
else
  echo "Error: No compatible release asset found." >&2
  exit 1
fi
