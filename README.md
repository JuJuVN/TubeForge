# TubeForge

Lightweight, cross-platform YouTube & YouTube Music bulk downloader built with **Tauri v2**, **Rust**, **React (TypeScript)**, **yt-dlp**, and **FFmpeg**.

## Key Features

- **Two-Step Bulk Queue:** Add multiple URLs or search results first, inspect titles/durations, and batch-download with configurable concurrency.
- **Automatic Best Quality 4K/8K DASH Video:** Downloads separate high-bitrate video and audio streams and merges them cleanly with FFmpeg into universally compatible MP4 (`-c:v copy`, AAC audio fallback, `-movflags +faststart`) or MKV.
- **Music Library-Ready MP3 Audio:** Extracts best audio to MP3 (optional M4A / Opus) with metadata tags and **1:1 center-cropped square JPG album art** embedded in **ID3v2.3** format for Windows Explorer, Windows Media Player, and Android players.
- **Built-In Fast YouTube & YouTube Music Search:** Direct Rust HTTP InnerTube search (`WEB` & `WEB_REMIX`) with an in-memory 5-minute cache, zero-latency queueing, and keyboard navigation (`/`, `Tab`, `↑`/`↓`, `Enter`).
- **Cross-Platform Ready:** Utilitarian flat dark desktop UI (Windows, macOS, Linux) + thumb-friendly Android UI with Share Sheet (`ACTION_SEND`), Foreground Service, and `MediaStore` integration.

## Installation

### Windows

Download the latest Windows installer (`TubeForge_1.0.0_x64-setup.exe`) from the [GitHub Releases](https://github.com/JuJuVN/TubeForge/releases) page. The Windows installer bundles `yt-dlp` and `ffmpeg` so it works out of the box with zero external dependencies.

### Linux (Arch / CachyOS)

On Arch Linux, CachyOS, and other Arch-based distributions, TubeForge uses system-installed `yt-dlp` and `ffmpeg` (managed via `pacman`) and includes an automated one-command install script:

```bash
git clone https://github.com/JuJuVN/TubeForge.git
cd TubeForge
./scripts/install-arch.sh
```

The script installs required Tauri v2 and media dependencies via `pacman`, compiles the release binary if needed, installs `/usr/local/bin/tubeforge`, registers the application icon and `.desktop` launcher entry, and refreshes the desktop database.

To uninstall:

```bash
./scripts/install-arch.sh --uninstall
```

## Development Setup

### Prerequisites
- **Node.js** 18+ & npm
- **Rust** (stable toolchain) & Cargo
- **Tauri v2** system dependencies (WebView2 on Windows, WebKitGTK on Linux)
- Platform sidecar binaries placed in `src-tauri/binaries/` (not tracked in Git due to size limits):
  - `yt-dlp-<target-triple>[.exe]` (e.g., `yt-dlp-x86_64-pc-windows-gnu.exe` or `yt-dlp-x86_64-pc-windows-msvc.exe`)
  - `ffmpeg-<target-triple>[.exe]` (e.g., `ffmpeg-x86_64-pc-windows-gnu.exe` or `ffmpeg-x86_64-pc-windows-msvc.exe`)

### Commands

```bash
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Build production installer (Windows NSIS)
npm run tauri build

# Run Rust engine & parser unit tests
cargo test --lib --manifest-path src-tauri/Cargo.toml
```
