# Desktop Sidecar Binaries

Place platform-specific `yt-dlp` and `ffmpeg` binaries here using Tauri's target-triple naming convention:

- Windows (x64 MSVC):
  - `yt-dlp-x86_64-pc-windows-msvc.exe`
  - `ffmpeg-x86_64-pc-windows-msvc.exe`
- Windows (x64 GNU):
  - `yt-dlp-x86_64-pc-windows-gnu.exe`
  - `ffmpeg-x86_64-pc-windows-gnu.exe`
- macOS (Apple Silicon):
  - `yt-dlp-aarch64-apple-darwin`
  - `ffmpeg-aarch64-apple-darwin`
- macOS (Intel):
  - `yt-dlp-x86_64-apple-darwin`
  - `ffmpeg-x86_64-apple-darwin`
- Linux (x64):
  - `yt-dlp-x86_64-unknown-linux-gnu`
  - `ffmpeg-x86_64-unknown-linux-gnu`

On Android, native execution is handled via `plugins/tauri-plugin-ytdlp` (`youtubedl-android` + bundled FFmpeg).
