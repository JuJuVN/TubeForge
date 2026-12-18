use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};
use tokio::sync::Semaphore;

use crate::engine::MediaEngine;
use crate::models::{
    GlobalConfig, ItemStatus, ProgressPayload, QueueItem, EVENT_DOWNLOAD_PROGRESS,
};

pub struct QueueManager {
    engine: Arc<dyn MediaEngine>,
    semaphore_state: Mutex<(usize, Arc<Semaphore>)>,
    cancelled_ids: Arc<Mutex<HashSet<String>>>,
    cancel_epoch: Arc<AtomicU64>,
}

impl QueueManager {
    pub fn new(engine: Arc<dyn MediaEngine>) -> Self {
        #[cfg(mobile)]
        let default_concurrency = 1;
        #[cfg(not(mobile))]
        let default_concurrency = 2;

        Self {
            engine,
            semaphore_state: Mutex::new((
                default_concurrency,
                Arc::new(Semaphore::new(default_concurrency)),
            )),
            cancelled_ids: Arc::new(Mutex::new(HashSet::new())),
            cancel_epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    fn get_semaphore(&self, max_concurrent: usize) -> Arc<Semaphore> {
        let limit = max_concurrent.max(1);
        let mut guard = self.semaphore_state.lock().unwrap();
        if guard.0 != limit {
            *guard = (limit, Arc::new(Semaphore::new(limit)));
        }
        Arc::clone(&guard.1)
    }

    pub async fn fetch_metadata(&self, url: String) -> Result<QueueItem, String> {
        self.engine.fetch_metadata(url).await
    }

    pub async fn start_queue(
        &self,
        app: AppHandle,
        items: Vec<QueueItem>,
        config: GlobalConfig,
    ) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }

        let semaphore = self.get_semaphore(config.max_concurrent);
        let batch_epoch = self.cancel_epoch.load(Ordering::SeqCst);

        // Clear any stale per-item cancellation flags for items explicitly (re-)started
        {
            let mut cancelled = self.cancelled_ids.lock().unwrap();
            for item in &items {
                cancelled.remove(&item.id);
            }
        }

        for item in items {
            let engine = Arc::clone(&self.engine);
            let sem = Arc::clone(&semaphore);
            let cancelled_ids = Arc::clone(&self.cancelled_ids);
            let cancel_epoch = Arc::clone(&self.cancel_epoch);
            let app_handle = app.clone();
            let cfg = config.clone();

            tokio::spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return;
                };

                // Check if cancelled while waiting for a concurrency slot
                let epoch_changed = cancel_epoch.load(Ordering::SeqCst) != batch_epoch;
                let item_cancelled = cancelled_ids.lock().unwrap().remove(&item.id);

                if epoch_changed || item_cancelled {
                    let _ = app_handle.emit(
                        EVENT_DOWNLOAD_PROGRESS,
                        ProgressPayload {
                            id: item.id,
                            status: ItemStatus::Cancelled,
                            progress: 0.0,
                            speed_text: String::new(),
                            eta_text: String::new(),
                            file_size_text: String::new(),
                            error_message: None,
                            output_path: None,
                        },
                    );
                    return;
                }

                let _ = engine.download_item(app_handle, item, cfg).await;
            });
        }

        Ok(())
    }

    pub async fn cancel_item(&self, id: &str) -> Result<(), String> {
        self.cancelled_ids.lock().unwrap().insert(id.to_string());
        self.engine.cancel_item(id).await
    }

    pub async fn cancel_all(&self) -> Result<(), String> {
        self.cancel_epoch.fetch_add(1, Ordering::SeqCst);
        self.cancelled_ids.lock().unwrap().clear();
        self.engine.cancel_all().await
    }
}
