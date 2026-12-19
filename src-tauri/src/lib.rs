pub mod engine;
pub mod models;
pub mod queue;

use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use crate::engine::search::SearchEngine;
use crate::models::{GlobalConfig, QueueItem, SearchResult, SearchSource};
use crate::queue::QueueManager;

#[tauri::command]
async fn search_media(
    query: String,
    source: SearchSource,
    limit: u8,
    search: State<'_, SearchEngine>,
) -> Result<Vec<SearchResult>, String> {
    search.search(query, source, limit).await
}

#[tauri::command]
async fn fetch_metadata(
    url: String,
    queue: State<'_, QueueManager>,
) -> Result<QueueItem, String> {
    queue.fetch_metadata(url).await
}

#[tauri::command]
async fn start_queue(
    app: AppHandle,
    items: Vec<QueueItem>,
    config: GlobalConfig,
    queue: State<'_, QueueManager>,
) -> Result<(), String> {
    queue.start_queue(app, items, config).await
}

#[tauri::command]
async fn cancel_item(id: String, queue: State<'_, QueueManager>) -> Result<(), String> {
    queue.cancel_item(&id).await
}

#[tauri::command]
async fn cancel_all(queue: State<'_, QueueManager>) -> Result<(), String> {
    queue.cancel_all().await
}

#[tauri::command]
fn get_default_output_dir() -> String {
    #[cfg(target_os = "linux")]
    {
        return crate::engine::desktop::default_output_dir()
            .to_string_lossy()
            .to_string();
    }

    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

#[tauri::command]
async fn open_output_dir(path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Output path is empty".to_string());
    }

    let target = PathBuf::from(trimmed);
    if !target.exists() {
        return Err(format!("Path does not exist: {}", target.display()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let mut cmd = std::process::Command::new("explorer");
        if target.is_file() {
            cmd.arg(format!("/select,{}", target.display()));
        } else {
            cmd.arg(&target);
        }
        cmd.creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open Explorer: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if target.is_file() {
            cmd.arg("-R").arg(&target);
        } else {
            cmd.arg(&target);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to open Finder: {e}"))?;
        return Ok(());
    }

    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        let dir = if target.is_file() {
            target.parent().unwrap_or(&target)
        } else {
            &target
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "android")]
    {
        Err("Open folder is not supported on Android; files are saved to Movies/Music via MediaStore.".to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_ytdlp::init())
        .setup(|app| {
            let media_engine = engine::create_engine(app.handle().clone());
            let queue_manager = QueueManager::new(media_engine);
            app.manage(queue_manager);
            app.manage(SearchEngine::new());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_media,
            fetch_metadata,
            start_queue,
            cancel_item,
            cancel_all,
            get_default_output_dir,
            open_output_dir
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
