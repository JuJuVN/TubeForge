#!/usr/bin/env bash
set -euo pipefail

APP_NAME="TubeForge"
BIN_NAME="tubeforge"
INSTALL_BIN="/usr/local/bin/${BIN_NAME}"
ICON_DIR="/usr/share/icons/hicolor/256x256/apps"
ICON_DEST="${ICON_DIR}/${BIN_NAME}.png"
DESKTOP_DEST="/usr/share/applications/${BIN_NAME}.desktop"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
RELEASE_BIN="${REPO_ROOT}/src-tauri/target/release/${BIN_NAME}"
ICON_SRC="${REPO_ROOT}/src-tauri/icons/256x256.png"

info() {
  printf '\033[1;34m==>\033[0m %s\n' "$*"
}

warn() {
  printf '\033[1;33mWarning:\033[0m %s\n' "$*"
}

error() {
  printf '\033[1;31mError:\033[0m %s\n' "$*" >&2
  exit 1
}

update_desktop_caches() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    sudo update-desktop-database /usr/share/applications || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    sudo gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true
  fi
}

uninstall_app() {
  info "Uninstalling ${APP_NAME}..."

  if [[ -f "${INSTALL_BIN}" ]]; then
    sudo rm -f "${INSTALL_BIN}"
    info "Removed ${INSTALL_BIN}"
  fi

  if [[ -f "${ICON_DEST}" ]]; then
    sudo rm -f "${ICON_DEST}"
    info "Removed ${ICON_DEST}"
  fi

  if [[ -f "${DESKTOP_DEST}" ]]; then
    sudo rm -f "${DESKTOP_DEST}"
    info "Removed ${DESKTOP_DEST}"
  fi

  update_desktop_caches
  info "${APP_NAME} has been uninstalled."
  exit 0
}

if [[ "${1:-}" == "--uninstall" ]]; then
  uninstall_app
fi

# 1. Distro check
if ! command -v pacman >/dev/null 2>&1; then
  error "pacman was not found. This install script is intended for Arch Linux, CachyOS, and other Arch-based distributions."
fi

# 2. Install runtime & media dependencies
info "Installing runtime and media dependencies via pacman..."
RUNTIME_PKGS=(
  webkit2gtk-4.1
  gtk3
  libappindicator-gtk3
  librsvg
  yt-dlp
  ffmpeg
  xdg-utils
)
sudo pacman -S --needed --noconfirm "${RUNTIME_PKGS[@]}"

# 3. Build release binary if missing
if [[ ! -f "${RELEASE_BIN}" ]]; then
  info "Compiled binary not found at ${RELEASE_BIN}. Installing build dependencies..."
  BUILD_PKGS=(
    base-devel
    nodejs
    npm
  )
  # Only install pacman's rust package if cargo/rustc are not already available (e.g. via rustup)
  if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
    BUILD_PKGS+=(rust)
  fi
  sudo pacman -S --needed --noconfirm "${BUILD_PKGS[@]}"

  info "Building ${APP_NAME} from source..."
  cd "${REPO_ROOT}"
  npm install
  npm run tauri build
fi

if [[ ! -f "${RELEASE_BIN}" ]]; then
  error "Expected compiled binary at ${RELEASE_BIN}, but it was not found."
fi

# 4. Install binary
info "Installing binary to ${INSTALL_BIN}..."
sudo install -Dm755 "${RELEASE_BIN}" "${INSTALL_BIN}"

# 5. Install icon
if [[ ! -f "${ICON_SRC}" ]]; then
  ICON_SRC="${REPO_ROOT}/src-tauri/icons/32x32.png"
fi
if [[ -f "${ICON_SRC}" ]]; then
  info "Installing icon to ${ICON_DEST}..."
  sudo install -Dm644 "${ICON_SRC}" "${ICON_DEST}"
else
  warn "Icon file not found; skipping icon installation."
fi

# 6. Create .desktop entry
info "Creating desktop entry at ${DESKTOP_DEST}..."
sudo tee "${DESKTOP_DEST}" >/dev/null <<EOF
[Desktop Entry]
Name=${APP_NAME}
Comment=Cross-platform YouTube & YouTube Music bulk downloader
Exec=${INSTALL_BIN}
Icon=${BIN_NAME}
Terminal=false
Type=Application
Categories=AudioVideo;Network;
StartupWMClass=${BIN_NAME}
EOF
sudo chmod 644 "${DESKTOP_DEST}"

# 7. Refresh desktop and icon caches
info "Updating desktop database and icon cache..."
update_desktop_caches

info "${APP_NAME} installed successfully! Launch it from your application menu or run '${BIN_NAME}'."
