use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tauri::AppHandle;

use crate::models::{GlobalConfig, QueueItem};

pub mod parser;
pub mod search;

#[cfg(not(mobile))]
pub mod desktop;
#[cfg(not(mobile))]
pub mod lyrics;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Cross-platform media execution abstraction.
/// Both Desktop (sidecar yt-dlp + FFmpeg) and Android (Kotlin plugin) implement this trait
/// so the React frontend calls the exact same Tauri IPC commands on every OS.
pub trait MediaEngine: Send + Sync {
    fn fetch_metadata(&self, url: String) -> BoxFuture<'_, Result<QueueItem, String>>;

    fn download_item(
        &self,
        app: AppHandle,
        item: QueueItem,
        config: GlobalConfig,
    ) -> BoxFuture<'_, Result<(), String>>;

    fn cancel_item(&self, id: &str) -> BoxFuture<'_, Result<(), String>>;

    fn cancel_all(&self) -> BoxFuture<'_, Result<(), String>>;
}

/// Platform router selecting the appropriate MediaEngine implementation at compile time.
#[cfg(not(mobile))]
pub fn create_engine(_app: AppHandle) -> Arc<dyn MediaEngine> {
    Arc::new(desktop::DesktopEngine::new())
}

#[cfg(mobile)]
pub fn create_engine(app: AppHandle) -> Arc<dyn MediaEngine> {
    Arc::new(MobileEngine { app })
}

#[cfg(mobile)]
struct MobileEngine {
    app: AppHandle,
}

#[cfg(mobile)]
impl MediaEngine for MobileEngine {
    fn fetch_metadata(&self, url: String) -> BoxFuture<'_, Result<QueueItem, String>> {
        use tauri_plugin_ytdlp::YtDlpExt;
        let app = self.app.clone();

        Box::pin(async move {
            let meta = tokio::task::spawn_blocking(move || app.ytdlp().fetch_metadata(url))
                .await
                .map_err(|e| format!("Mobile metadata task failed: {e}"))?
                .map_err(|e| e.to_string())?;

            Ok(QueueItem {
                id: meta.id,
                url: meta.url,
                title: meta.title,
                channel: meta.channel,
                duration_sec: meta.duration_sec,
                thumbnail_url: meta.thumbnail_url,
                status: crate::models::ItemStatus::Queued,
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
        use tauri_plugin_ytdlp::{DownloadItemRequest, YtDlpExt};

        Box::pin(async move {
            let mode = match config.mode {
                crate::models::MediaMode::Video => "video",
                crate::models::MediaMode::Audio => "audio",
            }
            .to_string();

            let req = DownloadItemRequest {
                id: item.id,
                url: item.url,
                title: item.title,
                mode,
                best_quality: config.best_quality,
                video_resolution: config.video_resolution.as_height_str().to_string(),
                video_container: config.video_container.as_str().to_string(),
                audio_format: config.audio_format.as_str().to_string(),
            };

            tokio::task::spawn_blocking(move || app.ytdlp().download_item(req))
                .await
                .map_err(|e| format!("Mobile download task failed: {e}"))?
                .map_err(|e| e.to_string())
        })
    }

    fn cancel_item(&self, id: &str) -> BoxFuture<'_, Result<(), String>> {
        use tauri_plugin_ytdlp::YtDlpExt;
        let app = self.app.clone();
        let id = id.to_string();

        Box::pin(async move {
            tokio::task::spawn_blocking(move || app.ytdlp().cancel_item(id))
                .await
                .map_err(|e| format!("Mobile cancel task failed: {e}"))?
                .map_err(|e| e.to_string())
        })
    }

    fn cancel_all(&self) -> BoxFuture<'_, Result<(), String>> {
        use tauri_plugin_ytdlp::YtDlpExt;
        let app = self.app.clone();

        Box::pin(async move {
            tokio::task::spawn_blocking(move || app.ytdlp().cancel_all())
                .await
                .map_err(|e| format!("Mobile cancel-all task failed: {e}"))?
                .map_err(|e| e.to_string())
        })
    }
}
