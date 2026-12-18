use std::sync::OnceLock;
use regex::Regex;
use crate::models::{ItemStatus, MediaMode};

/// Represents a parsed event from a single line of yt-dlp stdout/stderr.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedLine {
    /// Transitioned to a new download destination file (e.g. first video stream, then audio stream).
    Destination(String),
    /// Progress telemetry from `--progress-template`.
    Progress {
        percent: f64,
        speed_text: String,
        eta_text: String,
        file_size_text: String,
    },
    /// FFmpeg merge or audio extraction/post-processing started, optionally with final output path.
    Merging { output_path: Option<String> },
    /// Already downloaded file path.
    AlreadyDownloaded(String),
    /// Error message reported by yt-dlp.
    Error(String),
}

/// Stateful per-item tracker that maps parsed stdout/stderr lines into accurate `ItemStatus` stages.
#[derive(Debug, Clone)]
pub struct StageTracker {
    mode: MediaMode,
    destination_count: usize,
    pub status: ItemStatus,
    pub output_path: Option<String>,
    pub temp_files: Vec<String>,
}

impl StageTracker {
    pub fn new(mode: MediaMode) -> Self {
        let initial = match mode {
            MediaMode::Video => ItemStatus::DownloadingVideo,
            MediaMode::Audio => ItemStatus::DownloadingAudio,
        };
        Self {
            mode,
            destination_count: 0,
            status: initial,
            output_path: None,
            temp_files: Vec::new(),
        }
    }

    pub fn on_destination(&mut self, path: String) -> ItemStatus {
        self.destination_count += 1;
        if !self.temp_files.contains(&path) {
            self.temp_files.push(path.clone());
        }
        self.output_path = Some(path);

        self.status = match self.mode {
            MediaMode::Video => {
                if self.destination_count == 1 {
                    ItemStatus::DownloadingVideo
                } else {
                    ItemStatus::DownloadingAudio
                }
            }
            MediaMode::Audio => ItemStatus::DownloadingAudio,
        };
        self.status
    }

    pub fn on_merging(&mut self, final_path: Option<String>) -> ItemStatus {
        if let Some(path) = final_path {
            self.output_path = Some(path);
        }
        self.status = ItemStatus::Merging;
        self.status
    }
}

fn merger_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"\[Merger\] Merging formats into "(.+)""#).unwrap())
}

fn destination_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^\[download\] Destination:\s+(.+)$"#).unwrap())
}

fn extract_audio_dest_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^\[ExtractAudio\] Destination:\s+(.+)$"#).unwrap())
}

fn already_downloaded_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^\[download\] (.+) has already been downloaded$"#).unwrap())
}

fn clean_field(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("na")
        || trimmed.eq_ignore_ascii_case("n/a")
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("unknown")
    {
        String::new()
    } else {
        trimmed.to_string()
    }
}

/// Deterministically parses a single line from yt-dlp stdout or stderr.
pub fn parse_ytdlp_line(raw_line: &str) -> Option<ParsedLine> {
    let line = raw_line.trim();
    if line.is_empty() {
        return None;
    }

    // 1. Error lines
    if let Some(err) = line.strip_prefix("ERROR:") {
        return Some(ParsedLine::Error(err.trim().to_string()));
    }

    // 2. Merger / post-processing transitions
    if let Some(caps) = merger_regex().captures(line) {
        let out = caps.get(1).map(|m| m.as_str().to_string());
        return Some(ParsedLine::Merging { output_path: out });
    }
    if line.starts_with("[Merger]") {
        return Some(ParsedLine::Merging { output_path: None });
    }
    if let Some(caps) = extract_audio_dest_regex().captures(line) {
        let out = caps.get(1).map(|m| m.as_str().to_string());
        return Some(ParsedLine::Merging { output_path: out });
    }
    if line.starts_with("[ExtractAudio]")
        || line.starts_with("[EmbedThumbnail]")
        || line.starts_with("[Metadata]")
        || line.starts_with("[ThumbnailsConvertor]")
        || line.starts_with("[Fixup")
    {
        return Some(ParsedLine::Merging { output_path: None });
    }

    // 3. Stream destination detection
    if let Some(caps) = destination_regex().captures(line) {
        if let Some(m) = caps.get(1) {
            return Some(ParsedLine::Destination(m.as_str().trim().to_string()));
        }
    }

    // 4. Already downloaded
    if let Some(caps) = already_downloaded_regex().captures(line) {
        if let Some(m) = caps.get(1) {
            return Some(ParsedLine::AlreadyDownloaded(m.as_str().trim().to_string()));
        }
    }

    // 5. Progress template:
    //    `%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._total_bytes_estimate_str)s`
    //    (handles both bare and `download:`-prefixed output)
    let progress_candidate = line.strip_prefix("download:").unwrap_or(line);
    let parts: Vec<&str> = progress_candidate.split('|').collect();
    if parts.len() == 4 {
        let pct_raw = parts[0].trim();
        if let Some(num_str) = pct_raw.strip_suffix('%') {
            if let Ok(pct) = num_str.trim().parse::<f64>() {
                return Some(ParsedLine::Progress {
                    percent: pct.clamp(0.0, 100.0),
                    speed_text: clean_field(parts[1]),
                    eta_text: clean_field(parts[2]),
                    file_size_text: clean_field(parts[3]),
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_template_line() {
        let line = " 45.2%| 14.20MiB/s|00:12| 384.50MiB";
        assert_eq!(
            parse_ytdlp_line(line),
            Some(ParsedLine::Progress {
                percent: 45.2,
                speed_text: "14.20MiB/s".into(),
                eta_text: "00:12".into(),
                file_size_text: "384.50MiB".into(),
            })
        );
    }

    #[test]
    fn parses_prefixed_progress_and_na_fields() {
        let line = "download:100.0%| Unknown B/s|Unknown|N/A";
        assert_eq!(
            parse_ytdlp_line(line),
            Some(ParsedLine::Progress {
                percent: 100.0,
                speed_text: "Unknown B/s".into(),
                eta_text: "".into(),
                file_size_text: "".into(),
            })
        );
    }

    #[test]
    fn tracks_video_dash_split_and_merge_stages() {
        let mut tracker = StageTracker::new(MediaMode::Video);

        let d1 = parse_ytdlp_line("[download] Destination: C:\\Videos\\Clip.f313.webm");
        if let Some(ParsedLine::Destination(p)) = d1 {
            assert_eq!(tracker.on_destination(p), ItemStatus::DownloadingVideo);
        } else {
            panic!("expected destination 1");
        }

        let d2 = parse_ytdlp_line("[download] Destination: C:\\Videos\\Clip.f251.webm");
        if let Some(ParsedLine::Destination(p)) = d2 {
            assert_eq!(tracker.on_destination(p), ItemStatus::DownloadingAudio);
        } else {
            panic!("expected destination 2");
        }

        let m = parse_ytdlp_line(r#"[Merger] Merging formats into "C:\Videos\Clip.mp4""#);
        assert_eq!(
            m,
            Some(ParsedLine::Merging {
                output_path: Some(r"C:\Videos\Clip.mp4".into())
            })
        );
        if let Some(ParsedLine::Merging { output_path }) = m {
            assert_eq!(tracker.on_merging(output_path), ItemStatus::Merging);
        }
        assert_eq!(tracker.output_path.as_deref(), Some(r"C:\Videos\Clip.mp4"));
        assert_eq!(tracker.temp_files.len(), 2);
    }

    #[test]
    fn tracks_audio_extract_and_error() {
        let m = parse_ytdlp_line(r"[ExtractAudio] Destination: C:\Music\Song.m4a");
        assert_eq!(
            m,
            Some(ParsedLine::Merging {
                output_path: Some(r"C:\Music\Song.m4a".into())
            })
        );

        let e = parse_ytdlp_line("ERROR: [youtube] dQw4w9WgXcQ: Video unavailable");
        assert_eq!(
            e,
            Some(ParsedLine::Error(
                "[youtube] dQw4w9WgXcQ: Video unavailable".into()
            ))
        );
    }
}
