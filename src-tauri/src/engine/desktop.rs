use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::time::timeout;
use uuid::Uuid;

use crate::engine::parser::{parse_ytdlp_line, ParsedLine, StageTracker};
use crate::engine::{BoxFuture, MediaEngine};
use crate::models::{
    AudioFormat, GlobalConfig, ItemStatus, MediaMode, ProgressPayload, QueueItem, VideoContainer,
    EVENT_DOWNLOAD_PROGRESS,
};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const METADATA_TIMEOUT: Duration = Duration::from_secs(15);
const PROGRESS_THROTTLE: Duration = Duration::from_millis(100); // max 10 updates/sec per item
const PROGRESS_TEMPLATE: &str =
    "download:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._total_bytes_estimate_str)s";

pub struct ChildHandle {
    pub pid: u32,
    pub cancelled: Arc<AtomicBool>,
    pub temp_files: Arc<Mutex<Vec<PathBuf>>>,
}

pub struct DesktopEngine {
    active_processes: Arc<Mutex<HashMap<String, ChildHandle>>>,
}

impl DesktopEngine {
    pub fn new() -> Self {
        Self {
            active_processes: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl Default for DesktopEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn configure_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd;
}

fn target_triple() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "gnu"))]
    {
        "x86_64-pc-windows-gnu"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "aarch64-unknown-linux-gnu"
    }
}

fn is_non_empty_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn find_in_path(binary_name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;

    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if let Ok(meta) = std::fs::metadata(&candidate) {
            if meta.is_file() && meta.len() > 0 && (meta.permissions().mode() & 0o111 != 0) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Returns the platform default output directory when no custom folder is configured.
/// On Linux, defaults to `~/Downloads/TubeForge`.
pub fn default_output_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            return PathBuf::from(home).join("Downloads").join("TubeForge");
        }
    }

    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Resolves `yt-dlp` or `ffmpeg`.
/// On Linux, checks system-installed binaries in `PATH` first (e.g. from pacman),
/// then falls back to bundled Tauri sidecars.
/// On other desktop platforms, prefers bundled Tauri sidecars with fallback to `PATH`.
pub fn resolve_sidecar_binary(base_name: &str) -> PathBuf {
    let ext = if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ""
    };
    let triple = target_triple();
    let plain_name = format!("{base_name}{ext}");
    let triple_name = format!("{base_name}-{triple}{ext}");

    #[cfg(target_os = "linux")]
    if let Some(system_bin) = find_in_path(&plain_name) {
        return system_bin;
    }

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            // 1. Production bundled sidecar next to executable
            let candidate_plain = exe_dir.join(&plain_name);
            if is_non_empty_file(&candidate_plain) {
                return candidate_plain;
            }
            // 2. Target-triple sidecar next to executable
            let candidate_triple = exe_dir.join(&triple_name);
            if is_non_empty_file(&candidate_triple) {
                return candidate_triple;
            }
        }
    }

    // 3. Development workspace binaries directory
    let dev_bins = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    let dev_candidate = dev_bins.join(&triple_name);
    if is_non_empty_file(&dev_candidate) {
        return dev_candidate;
    }

    // 4. Fallback to system PATH
    PathBuf::from(plain_name)
}

/// Builds the exact yt-dlp CLI arguments for Video (universal MP4 / MKV DASH split + FFmpeg merge)
/// or Audio (offline music library ready with ID3v2.3 JPG cover art for MP3 & metadata).
pub fn build_download_args(
    url: &str,
    config: &GlobalConfig,
    ffmpeg_path: &Path,
    output_dir: &Path,
) -> Vec<String> {
    let output_template = output_dir
        .join("%(title)s.%(ext)s")
        .to_string_lossy()
        .to_string();
    let ffmpeg_str = ffmpeg_path.to_string_lossy().to_string();

    let mut args = Vec::with_capacity(24);

    match config.mode {
        MediaMode::Video => {
            let is_mp4 = config.video_container == VideoContainer::Mp4;

            let format_expr = match (is_mp4, config.best_quality) {
                (true, true) => {
                    "bestvideo+bestaudio[ext=m4a]/bestvideo+bestaudio/best".to_string()
                }
                (true, false) => {
                    let res = config.video_resolution.as_height_str();
                    format!(
                        "bestvideo[height<={res}]+bestaudio[ext=m4a]/bestvideo[height<={res}]+bestaudio/best[height<={res}]"
                    )
                }
                (false, true) => "bestvideo+bestaudio/best".to_string(),
                (false, false) => {
                    let res = config.video_resolution.as_height_str();
                    format!("bestvideo[height<={res}]+bestaudio/best[height<={res}]")
                }
            };

            args.push("-f".to_string());
            args.push(format_expr);
            args.push("--merge-output-format".to_string());
            args.push(config.video_container.as_str().to_string());

            if is_mp4 {
                // Keep video stream untouched (-c:v copy), guarantee AAC audio (-c:a aac -b:a 192k)
                // when merging non-AAC sources (e.g. Opus), and place moov atom first (+faststart).
                args.push("--postprocessor-args".to_string());
                args.push(
                    "Merger+ffmpeg_o:-c:v copy -c:a aac -b:a 192k -movflags +faststart".to_string(),
                );
            }
        }
        MediaMode::Audio => {
            args.push("-f".to_string());
            args.push("bestaudio/best".to_string());
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push(config.audio_format.as_str().to_string());
            args.push("--audio-quality".to_string());
            args.push("0".to_string());
            args.push("--embed-thumbnail".to_string());
            args.push("--convert-thumbnails".to_string());
            args.push("jpg".to_string());
            args.push("--add-metadata".to_string());
            args.push("--no-embed-info-json".to_string());
            // Normalize artist/title/album metadata so Linux MPRIS & music players get clean tags:
            // 1) Fall back artist -> creator/uploader/channel; title -> track/title; album -> album/track/title
            args.push("--parse-metadata".to_string());
            args.push("%(artist,creator,uploader,channel)s:%(meta_artist)s".to_string());
            args.push("--parse-metadata".to_string());
            args.push("%(track,title)s:%(meta_title)s".to_string());
            args.push("--parse-metadata".to_string());
            args.push("%(album,track,title)s:%(meta_album)s".to_string());
            // 2) Parse "Artist - Track Name" titles when present
            args.push("--parse-metadata".to_string());
            args.push(r"title:(?P<meta_artist>.+?)\s*[-–—]\s*(?P<meta_title>.+)".to_string());
            // 3) Strip " - Topic" and "VEVO" suffixes from artist metadata
            args.push("--replace-in-metadata".to_string());
            args.push("meta_artist,artist".to_string());
            args.push(r"\s*[-–—]\s*Topic\s*$".to_string());
            args.push(String::new());
            args.push("--replace-in-metadata".to_string());
            args.push("meta_artist,artist".to_string());
            args.push(r"(?i)\s*VEVO\s*$".to_string());
            args.push(String::new());
            // Center-crop 16:9 YouTube thumbnails to an exact 1:1 square before embedding.
            // Outer double quotes preserve the inner single quotes through yt-dlp's shlex.split
            // so FFmpeg does not treat the comma inside min(iw,ih) as a filter separator.
            args.push("--postprocessor-args".to_string());
            args.push(
                r#"ThumbnailsConvertor+ffmpeg_o:-vf "crop='min(iw,ih)':'min(iw,ih)'""#.to_string(),
            );

            if config.audio_format == AudioFormat::Mp3 {
                // Force ID3v2.3 so Windows Explorer, WMP, and Android players always display cover art
                args.push("--postprocessor-args".to_string());
                args.push("EmbedThumbnail+ffmpeg_o:-id3v2_version 3".to_string());
            }
        }
    }

    args.push("--ffmpeg-location".to_string());
    args.push(ffmpeg_str);
    args.push("--no-playlist".to_string());
    args.push("--newline".to_string());
    args.push("--progress-template".to_string());
    args.push(PROGRESS_TEMPLATE.to_string());
    args.push("-o".to_string());
    args.push(output_template);
    args.push(url.to_string());

    args
}

/// Terminates a process and its entire child process tree (including any spawned `ffmpeg`).
async fn terminate_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        configure_command(&mut cmd);
        let _ = cmd.status().await;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let pid_str = pid.to_string();

        // 1. Send SIGTERM to child processes (e.g. ffmpeg) and the main process (yt-dlp)
        let _ = Command::new("pkill")
            .args(["-TERM", "-P", &pid_str])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;

        let _ = Command::new("kill")
            .args(["-TERM", &pid_str])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;

        // 2. Wait briefly for graceful termination before escalating to SIGKILL
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let alive = Command::new("kill")
                .args(["-0", &pid_str])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await
                .map(|s| s.success())
                .unwrap_or(false);
            if !alive {
                return;
            }
        }

        // 3. Force-kill any remaining children and the main process with SIGKILL
        let _ = Command::new("pkill")
            .args(["-KILL", "-P", &pid_str])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;

        let _ = Command::new("kill")
            .args(["-KILL", &pid_str])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }
}

/// Removes leftover `.part`, `.ytdl`, and split temporary stream files after cancellation.
fn cleanup_temp_files(temp_files: &[PathBuf]) {
    for path in temp_files {
        let candidates = [
            path.clone(),
            PathBuf::from(format!("{}.part", path.display())),
            PathBuf::from(format!("{}.ytdl", path.display())),
        ];
        for candidate in candidates {
            let _ = std::fs::remove_file(&candidate);
        }

        // Also remove any fragmented `.part-Frag*` or `.temp.*` siblings
        if let (Some(parent), Some(file_name)) = (path.parent(), path.file_name()) {
            let prefix = file_name.to_string_lossy();
            if let Ok(entries) = std::fs::read_dir(parent) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with(prefix.as_ref())
                        && (name.contains(".part")
                            || name.ends_with(".ytdl")
                            || name.contains(".temp."))
                    {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
        }
    }
}

fn emit_progress(app: &AppHandle, payload: &ProgressPayload) {
    let _ = app.emit(EVENT_DOWNLOAD_PROGRESS, payload);
}

#[derive(Debug, Deserialize)]
struct YtDlpMetadata {
    title: Option<String>,
    uploader: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

impl MediaEngine for DesktopEngine {
    fn fetch_metadata(&self, url: String) -> BoxFuture<'_, Result<QueueItem, String>> {
        Box::pin(async move {
            let ytdlp = resolve_sidecar_binary("yt-dlp");

            let mut cmd = Command::new(&ytdlp);
            cmd.args([
                "--dump-single-json",
                "--no-playlist",
                "--no-warnings",
                "--skip-download",
                &url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
            configure_command(&mut cmd);

            let child = cmd.spawn().map_err(|e| {
                format!(
                    "Failed to spawn yt-dlp ({}): {e}. Ensure yt-dlp sidecar is bundled or on PATH.",
                    ytdlp.display()
                )
            })?;

            let pid = child.id();

            let output = match timeout(METADATA_TIMEOUT, child.wait_with_output()).await {
                Ok(Ok(out)) => out,
                Ok(Err(e)) => return Err(format!("Failed while reading yt-dlp metadata: {e}")),
                Err(_) => {
                    if let Some(pid) = pid {
                        terminate_process_tree(pid).await;
                    }
                    return Err("Metadata fetch timed out".to_string());
                }
            };

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let first_error = stderr
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("ERROR:").map(str::trim))
                    .unwrap_or_else(|| stderr.trim());
                let message = if first_error.is_empty() {
                    "Metadata fetch failed".to_string()
                } else {
                    first_error.to_string()
                };
                return Err(message);
            }

            let stdout = String::from_utf8_lossy(&output.stdout);
            let meta: YtDlpMetadata = serde_json::from_str(stdout.trim())
                .map_err(|e| format!("Invalid metadata JSON from yt-dlp: {e}"))?;

            let title = meta
                .title
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| url.clone());
            let channel = meta
                .uploader
                .or(meta.channel)
                .unwrap_or_else(|| "Unknown channel".to_string());
            let duration_sec = meta
                .duration
                .map(|d| d.max(0.0).round() as u64)
                .unwrap_or(0);
            let thumbnail_url = meta.thumbnail.unwrap_or_default();

            Ok(QueueItem {
                id: Uuid::new_v4().to_string(),
                url,
                title,
                channel,
                duration_sec,
                thumbnail_url,
                status: ItemStatus::Queued,
                progress: 0.0,
                speed_text: String::new(),
                eta_text: String::new(),
                file_size_text: String::new(),
                error_message: None,
                output_path: None,
            })
        })
    }

    fn download_item(
        &self,
        app: AppHandle,
        item: QueueItem,
        config: GlobalConfig,
    ) -> BoxFuture<'_, Result<(), String>> {
        let active_processes = Arc::clone(&self.active_processes);

        Box::pin(async move {
            let ytdlp = resolve_sidecar_binary("yt-dlp");
            let ffmpeg = resolve_sidecar_binary("ffmpeg");

            let output_dir = if config.output_dir.trim().is_empty() {
                default_output_dir()
            } else {
                PathBuf::from(config.output_dir.trim())
            };

            if let Err(e) = std::fs::create_dir_all(&output_dir) {
                let err_msg = format!("Cannot create output directory: {e}");
                emit_progress(
                    &app,
                    &ProgressPayload {
                        id: item.id.clone(),
                        status: ItemStatus::Error,
                        progress: 0.0,
                        speed_text: String::new(),
                        eta_text: String::new(),
                        file_size_text: String::new(),
                        error_message: Some(err_msg.clone()),
                        output_path: None,
                    },
                );
                return Err(err_msg);
            }

            let args = build_download_args(&item.url, &config, &ffmpeg, &output_dir);

            let mut cmd = Command::new(&ytdlp);
            cmd.args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            configure_command(&mut cmd);

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let err_msg = format!("Failed to launch yt-dlp: {e}");
                    emit_progress(
                        &app,
                        &ProgressPayload {
                            id: item.id.clone(),
                            status: ItemStatus::Error,
                            progress: 0.0,
                            speed_text: String::new(),
                            eta_text: String::new(),
                            file_size_text: String::new(),
                            error_message: Some(err_msg.clone()),
                            output_path: None,
                        },
                    );
                    return Err(err_msg);
                }
            };

            let pid = child.id().unwrap_or(0);
            let cancelled_flag = Arc::new(AtomicBool::new(false));
            let temp_files = Arc::new(Mutex::new(Vec::<PathBuf>::new()));

            {
                let mut guard = active_processes.lock().unwrap();
                guard.insert(
                    item.id.clone(),
                    ChildHandle {
                        pid,
                        cancelled: Arc::clone(&cancelled_flag),
                        temp_files: Arc::clone(&temp_files),
                    },
                );
            }

            let mut tracker = StageTracker::new(config.mode);

            // Emit initial downloading state immediately
            emit_progress(
                &app,
                &ProgressPayload {
                    id: item.id.clone(),
                    status: tracker.status,
                    progress: 0.0,
                    speed_text: String::new(),
                    eta_text: String::new(),
                    file_size_text: String::new(),
                    error_message: None,
                    output_path: None,
                },
            );

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();

            let last_error = Arc::new(Mutex::new(Option::<String>::None));

            // Drain stderr concurrently to capture yt-dlp ERROR lines without deadlocking pipes
            let stderr_error_sink = Arc::clone(&last_error);
            let stderr_task = tokio::spawn(async move {
                if let Some(err_stream) = stderr {
                    let mut reader = BufReader::new(err_stream).lines();
                    while let Ok(Some(line)) = reader.next_line().await {
                        if let Some(ParsedLine::Error(msg)) = parse_ytdlp_line(&line) {
                            *stderr_error_sink.lock().unwrap() = Some(msg);
                        }
                    }
                }
            });

            // Stream stdout line by line with 10 updates/sec throttle
            let mut last_emit = Instant::now();
            let mut last_size_text = String::new();

            if let Some(out_stream) = stdout {
                let mut reader = BufReader::new(out_stream).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if cancelled_flag.load(Ordering::SeqCst) {
                        break;
                    }

                    let Some(parsed) = parse_ytdlp_line(&line) else {
                        continue;
                    };

                    match parsed {
                        ParsedLine::Destination(dest) => {
                            let new_status = tracker.on_destination(dest.clone());
                            if let Ok(mut files) = temp_files.lock() {
                                files.push(PathBuf::from(dest));
                            }
                            last_emit = Instant::now();
                            emit_progress(
                                &app,
                                &ProgressPayload {
                                    id: item.id.clone(),
                                    status: new_status,
                                    progress: 0.0,
                                    speed_text: String::new(),
                                    eta_text: String::new(),
                                    file_size_text: last_size_text.clone(),
                                    error_message: None,
                                    output_path: tracker.output_path.clone(),
                                },
                            );
                        }
                        ParsedLine::Progress {
                            percent,
                            speed_text,
                            eta_text,
                            file_size_text,
                        } => {
                            if !file_size_text.is_empty() {
                                last_size_text = file_size_text.clone();
                            }
                            if last_emit.elapsed() >= PROGRESS_THROTTLE || percent >= 100.0 {
                                last_emit = Instant::now();
                                emit_progress(
                                    &app,
                                    &ProgressPayload {
                                        id: item.id.clone(),
                                        status: tracker.status,
                                        progress: percent,
                                        speed_text,
                                        eta_text,
                                        file_size_text: last_size_text.clone(),
                                        error_message: None,
                                        output_path: tracker.output_path.clone(),
                                    },
                                );
                            }
                        }
                        ParsedLine::Merging { output_path } => {
                            let new_status = tracker.on_merging(output_path);
                            last_emit = Instant::now();
                            emit_progress(
                                &app,
                                &ProgressPayload {
                                    id: item.id.clone(),
                                    status: new_status,
                                    progress: 100.0,
                                    speed_text: String::new(),
                                    eta_text: String::new(),
                                    file_size_text: last_size_text.clone(),
                                    error_message: None,
                                    output_path: tracker.output_path.clone(),
                                },
                            );
                        }
                        ParsedLine::AlreadyDownloaded(path) => {
                            tracker.output_path = Some(path);
                        }
                        ParsedLine::Error(msg) => {
                            *last_error.lock().unwrap() = Some(msg);
                        }
                    }
                }
            }

            let exit_status = child.wait().await;
            let _ = stderr_task.await;

            // Remove handle from active map
            {
                let mut guard = active_processes.lock().unwrap();
                guard.remove(&item.id);
            }

            if cancelled_flag.load(Ordering::SeqCst) {
                let paths = temp_files.lock().unwrap().clone();
                // Allow OS a brief moment to release handles before deleting partial files
                tokio::time::sleep(Duration::from_millis(120)).await;
                cleanup_temp_files(&paths);

                emit_progress(
                    &app,
                    &ProgressPayload {
                        id: item.id.clone(),
                        status: ItemStatus::Cancelled,
                        progress: 0.0,
                        speed_text: String::new(),
                        eta_text: String::new(),
                        file_size_text: String::new(),
                        error_message: None,
                        output_path: None,
                    },
                );
                return Ok(());
            }

            match exit_status {
                Ok(status) if status.success() => {
                    if config.mode == MediaMode::Audio {
                        if let Some(ref final_path) = tracker.output_path {
                            crate::engine::lyrics::post_process_audio_file(
                                Path::new(final_path),
                                &item.title,
                                &item.channel,
                                item.duration_sec,
                                config.fetch_lyrics,
                            )
                            .await;
                        }
                    }

                    emit_progress(
                        &app,
                        &ProgressPayload {
                            id: item.id.clone(),
                            status: ItemStatus::Done,
                            progress: 100.0,
                            speed_text: String::new(),
                            eta_text: String::new(),
                            file_size_text: last_size_text,
                            error_message: None,
                            output_path: tracker
                                .output_path
                                .or_else(|| Some(output_dir.to_string_lossy().to_string())),
                        },
                    );
                    Ok(())
                }
                Ok(status) => {
                    let err_msg = last_error
                        .lock()
                        .unwrap()
                        .clone()
                        .unwrap_or_else(|| format!("yt-dlp exited with status {status}"));
                    emit_progress(
                        &app,
                        &ProgressPayload {
                            id: item.id.clone(),
                            status: ItemStatus::Error,
                            progress: 0.0,
                            speed_text: String::new(),
                            eta_text: String::new(),
                            file_size_text: last_size_text,
                            error_message: Some(err_msg.clone()),
                            output_path: None,
                        },
                    );
                    Err(err_msg)
                }
                Err(e) => {
                    let err_msg = format!("Process wait failed: {e}");
                    emit_progress(
                        &app,
                        &ProgressPayload {
                            id: item.id.clone(),
                            status: ItemStatus::Error,
                            progress: 0.0,
                            speed_text: String::new(),
                            eta_text: String::new(),
                            file_size_text: last_size_text,
                            error_message: Some(err_msg.clone()),
                            output_path: None,
                        },
                    );
                    Err(err_msg)
                }
            }
        })
    }

    fn cancel_item(&self, id: &str) -> BoxFuture<'_, Result<(), String>> {
        let handle_info = {
            let guard = self.active_processes.lock().unwrap();
            guard.get(id).map(|h| {
                h.cancelled.store(true, Ordering::SeqCst);
                (h.pid, Arc::clone(&h.temp_files))
            })
        };

        Box::pin(async move {
            if let Some((pid, temp_files)) = handle_info {
                if pid > 0 {
                    terminate_process_tree(pid).await;
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
                let paths = temp_files.lock().unwrap().clone();
                cleanup_temp_files(&paths);
            }
            Ok(())
        })
    }

    fn cancel_all(&self) -> BoxFuture<'_, Result<(), String>> {
        let handles: Vec<(u32, Arc<Mutex<Vec<PathBuf>>>)> = {
            let guard = self.active_processes.lock().unwrap();
            guard
                .values()
                .map(|h| {
                    h.cancelled.store(true, Ordering::SeqCst);
                    (h.pid, Arc::clone(&h.temp_files))
                })
                .collect()
        };

        Box::pin(async move {
            for (pid, _) in &handles {
                if *pid > 0 {
                    terminate_process_tree(*pid).await;
                }
            }
            if !handles.is_empty() {
                tokio::time::sleep(Duration::from_millis(120)).await;
                for (_, temp_files) in handles {
                    let paths = temp_files.lock().unwrap().clone();
                    cleanup_temp_files(&paths);
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AudioFormat, VideoContainer, VideoResolution};

    #[test]
    fn builds_exact_video_best_quality_mp4_args() {
        let cfg = GlobalConfig {
            mode: MediaMode::Video,
            best_quality: true,
            video_resolution: VideoResolution::R1080,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            fetch_lyrics: true,
            output_dir: "/tmp/out".into(),
            max_concurrent: 2,
        };
        let args = build_download_args(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            &cfg,
            Path::new("/bin/ffmpeg"),
            Path::new("/tmp/out"),
        );
        assert!(args.windows(2).any(|w| w == [
            "-f",
            "bestvideo+bestaudio[ext=m4a]/bestvideo+bestaudio/best"
        ]));
        assert!(args.windows(2).any(|w| w == ["--merge-output-format", "mp4"]));
        assert!(args.windows(2).any(|w| w == [
            "--postprocessor-args",
            "Merger+ffmpeg_o:-c:v copy -c:a aac -b:a 192k -movflags +faststart"
        ]));
        assert!(args.windows(2).any(|w| w == ["--ffmpeg-location", "/bin/ffmpeg"]));
        assert!(args.contains(&"--no-playlist".to_string()));
        assert!(args.contains(&"--newline".to_string()));
    }

    #[test]
    fn builds_exact_video_capped_mp4_and_mkv_args() {
        let mp4_cfg = GlobalConfig {
            mode: MediaMode::Video,
            best_quality: false,
            video_resolution: VideoResolution::R1080,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            fetch_lyrics: true,
            output_dir: "/tmp/out".into(),
            max_concurrent: 2,
        };
        let mp4_args = build_download_args(
            "https://youtu.be/dQw4w9WgXcQ",
            &mp4_cfg,
            Path::new("/bin/ffmpeg"),
            Path::new("/tmp/out"),
        );
        assert!(mp4_args.windows(2).any(|w| w == [
            "-f",
            "bestvideo[height<=1080]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]"
        ]));
        assert!(mp4_args.windows(2).any(|w| w == [
            "--postprocessor-args",
            "Merger+ffmpeg_o:-c:v copy -c:a aac -b:a 192k -movflags +faststart"
        ]));

        let mkv_cfg = GlobalConfig {
            mode: MediaMode::Video,
            best_quality: false,
            video_resolution: VideoResolution::R1440,
            video_container: VideoContainer::Mkv,
            audio_format: AudioFormat::Mp3,
            fetch_lyrics: true,
            output_dir: "/tmp/out".into(),
            max_concurrent: 2,
        };
        let mkv_args = build_download_args(
            "https://youtu.be/dQw4w9WgXcQ",
            &mkv_cfg,
            Path::new("/bin/ffmpeg"),
            Path::new("/tmp/out"),
        );
        assert!(mkv_args.windows(2).any(|w| w == [
            "-f",
            "bestvideo[height<=1440]+bestaudio/best[height<=1440]"
        ]));
        assert!(mkv_args.windows(2).any(|w| w == ["--merge-output-format", "mkv"]));
        assert!(!mkv_args.contains(&"--postprocessor-args".to_string()));
    }

    #[test]
    fn builds_exact_audio_mp3_id3v23_and_opus_args() {
        let mp3_cfg = GlobalConfig {
            mode: MediaMode::Audio,
            best_quality: true,
            video_resolution: VideoResolution::R2160,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            fetch_lyrics: true,
            output_dir: "/tmp/music".into(),
            max_concurrent: 2,
        };
        let mp3_args = build_download_args(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            &mp3_cfg,
            Path::new("/bin/ffmpeg"),
            Path::new("/tmp/music"),
        );
        assert!(mp3_args.windows(2).any(|w| w == ["-f", "bestaudio/best"]));
        assert!(mp3_args.contains(&"-x".to_string()));
        assert!(mp3_args.windows(2).any(|w| w == ["--audio-format", "mp3"]));
        assert!(mp3_args.windows(2).any(|w| w == ["--audio-quality", "0"]));
        assert!(mp3_args.contains(&"--embed-thumbnail".to_string()));
        assert!(mp3_args.windows(2).any(|w| w == ["--convert-thumbnails", "jpg"]));
        assert!(mp3_args.contains(&"--add-metadata".to_string()));
        assert!(mp3_args.contains(&"--no-embed-info-json".to_string()));
        assert!(mp3_args.windows(2).any(|w| w == [
            "--parse-metadata",
            "%(artist,creator,uploader,channel)s:%(meta_artist)s"
        ]));
        assert!(mp3_args.windows(2).any(|w| w == [
            "--parse-metadata",
            "%(album,track,title)s:%(meta_album)s"
        ]));
        assert!(mp3_args.windows(2).any(|w| w == [
            "--postprocessor-args",
            r#"ThumbnailsConvertor+ffmpeg_o:-vf "crop='min(iw,ih)':'min(iw,ih)'""#
        ]));
        assert!(mp3_args.windows(2).any(|w| w == [
            "--postprocessor-args",
            "EmbedThumbnail+ffmpeg_o:-id3v2_version 3"
        ]));

        let opus_cfg = GlobalConfig {
            audio_format: AudioFormat::Opus,
            ..mp3_cfg
        };
        let opus_args = build_download_args(
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            &opus_cfg,
            Path::new("/bin/ffmpeg"),
            Path::new("/tmp/music"),
        );
        assert!(opus_args.windows(2).any(|w| w == ["--audio-format", "opus"]));
        assert!(opus_args.windows(2).any(|w| w == [
            "--postprocessor-args",
            r#"ThumbnailsConvertor+ffmpeg_o:-vf "crop='min(iw,ih)':'min(iw,ih)'""#
        ]));
        assert!(!opus_args.windows(2).any(|w| w == [
            "--postprocessor-args",
            "EmbedThumbnail+ffmpeg_o:-id3v2_version 3"
        ]));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_prefers_system_path_and_defaults_output_dir() {
        // `sh` is guaranteed to exist on PATH on Linux
        let resolved_sh = resolve_sidecar_binary("sh");
        assert!(resolved_sh.is_absolute(), "expected absolute PATH binary, got {resolved_sh:?}");
        assert!(resolved_sh.exists());

        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            let expected = PathBuf::from(home).join("Downloads").join("TubeForge");
            assert_eq!(default_output_dir(), expected);
        }
    }
}
