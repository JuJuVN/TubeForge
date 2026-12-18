use serde::{Deserialize, Serialize};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

#[cfg(mobile)]
use tauri::plugin::PluginHandle;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("yt-dlp mobile plugin error: {0}")]
    Plugin(String),
    #[cfg(mobile)]
    #[error(transparent)]
    PluginInvoke(#[from] tauri::plugin::mobile::PluginInvokeError),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMetadataRequest {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataResponse {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_sec: u64,
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItemRequest {
    pub id: String,
    pub url: String,
    pub title: String,
    pub mode: String,
    pub best_quality: bool,
    pub video_resolution: String,
    pub video_container: String,
    pub audio_format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelItemRequest {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyResponse {}

#[cfg(mobile)]
pub struct YtDlp<R: Runtime>(PluginHandle<R>);

#[cfg(not(mobile))]
pub struct YtDlp<R: Runtime>(std::marker::PhantomData<fn() -> R>);

impl<R: Runtime> YtDlp<R> {
    pub fn fetch_metadata(&self, url: String) -> Result<MetadataResponse> {
        #[cfg(mobile)]
        {
            self.0
                .run_mobile_plugin("fetchMetadata", FetchMetadataRequest { url })
                .map_err(Into::into)
        }
        #[cfg(not(mobile))]
        {
            let _ = url;
            Err(Error::Plugin(
                "tauri-plugin-ytdlp is only active on Android".into(),
            ))
        }
    }

    pub fn download_item(&self, request: DownloadItemRequest) -> Result<()> {
        #[cfg(mobile)]
        {
            self.0
                .run_mobile_plugin::<EmptyResponse>("downloadItem", request)
                .map(|_| ())
                .map_err(Into::into)
        }
        #[cfg(not(mobile))]
        {
            let _ = request;
            Err(Error::Plugin(
                "tauri-plugin-ytdlp is only active on Android".into(),
            ))
        }
    }

    pub fn cancel_item(&self, id: String) -> Result<()> {
        #[cfg(mobile)]
        {
            self.0
                .run_mobile_plugin::<EmptyResponse>("cancelItem", CancelItemRequest { id })
                .map(|_| ())
                .map_err(Into::into)
        }
        #[cfg(not(mobile))]
        {
            let _ = id;
            Ok(())
        }
    }

    pub fn cancel_all(&self) -> Result<()> {
        #[cfg(mobile)]
        {
            self.0
                .run_mobile_plugin::<EmptyResponse>("cancelAll", serde_json::json!({}))
                .map(|_| ())
                .map_err(Into::into)
        }
        #[cfg(not(mobile))]
        {
            Ok(())
        }
    }
}

pub trait YtDlpExt<R: Runtime> {
    fn ytdlp(&self) -> &YtDlp<R>;
}

impl<R: Runtime, T: Manager<R>> YtDlpExt<R> for T {
    fn ytdlp(&self) -> &YtDlp<R> {
        self.state::<YtDlp<R>>().inner()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("ytdlp")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            let handle = YtDlp(api.register_android_plugin(
                "com.mediadownloader.ytdlp",
                "YtDlpPlugin",
            )?);

            #[cfg(not(target_os = "android"))]
            let handle: YtDlp<R> = {
                let _ = api;
                YtDlp(std::marker::PhantomData)
            };

            app.manage(handle);
            Ok(())
        })
        .build()
}
