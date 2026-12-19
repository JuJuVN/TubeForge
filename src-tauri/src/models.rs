use serde::{Deserialize, Serialize};

pub const EVENT_DOWNLOAD_PROGRESS: &str = "download-progress";
pub const EVENT_SHARED_URL_RECEIVED: &str = "shared-url-received";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaMode {
    Video,
    Audio,
}

impl Default for MediaMode {
    fn default() -> Self {
        Self::Video
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    FetchingMeta,
    Queued,
    DownloadingVideo,
    DownloadingAudio,
    Merging,
    Done,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoResolution {
    #[serde(rename = "2160")]
    R2160,
    #[serde(rename = "1440")]
    R1440,
    #[serde(rename = "1080")]
    R1080,
    #[serde(rename = "720")]
    R720,
}

impl VideoResolution {
    pub fn as_height_str(self) -> &'static str {
        match self {
            Self::R2160 => "2160",
            Self::R1440 => "1440",
            Self::R1080 => "1080",
            Self::R720 => "720",
        }
    }
}

impl Default for VideoResolution {
    fn default() -> Self {
        Self::R2160
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoContainer {
    Mp4,
    Mkv,
}

impl VideoContainer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
        }
    }
}

impl Default for VideoContainer {
    fn default() -> Self {
        Self::Mp4
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    M4a,
    Mp3,
    Opus,
}

impl AudioFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::M4a => "m4a",
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
        }
    }
}

impl Default for AudioFormat {
    fn default() -> Self {
        Self::Mp3
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_sec: u64,
    pub thumbnail_url: String,
    pub status: ItemStatus,
    pub progress: f64,
    pub speed_text: String,
    pub eta_text: String,
    pub file_size_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalConfig {
    pub mode: MediaMode,
    pub best_quality: bool,
    pub video_resolution: VideoResolution,
    pub video_container: VideoContainer,
    pub audio_format: AudioFormat,
    #[serde(default = "default_true")]
    pub fetch_lyrics: bool,
    pub output_dir: String,
    pub max_concurrent: usize,
}

impl Default for GlobalConfig {
    fn default() -> Self {
        Self {
            mode: MediaMode::Video,
            best_quality: true,
            video_resolution: VideoResolution::R2160,
            video_container: VideoContainer::Mp4,
            audio_format: AudioFormat::Mp3,
            fetch_lyrics: true,
            output_dir: String::new(),
            #[cfg(mobile)]
            max_concurrent: 1,
            #[cfg(not(mobile))]
            max_concurrent: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub id: String,
    pub status: ItemStatus,
    pub progress: f64,
    pub speed_text: String,
    pub eta_text: String,
    pub file_size_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedUrlPayload {
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchSource {
    Youtube,
    YoutubeMusic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub video_id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_text: String,
    pub duration_sec: u64,
    pub thumbnail_url: String,
    pub source: SearchSource,
}
