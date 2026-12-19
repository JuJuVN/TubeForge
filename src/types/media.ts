export type MediaMode = "video" | "audio";

export type VideoResolution = "2160" | "1440" | "1080" | "720";

export type VideoContainer = "mp4" | "mkv";

export type AudioFormat = "m4a" | "mp3" | "opus";

export type ItemStatus =
  | "fetching_meta"
  | "queued"
  | "downloading_video"
  | "downloading_audio"
  | "merging"
  | "done"
  | "error"
  | "cancelled";

export interface QueueItem {
  id: string; // UUID v4
  url: string;
  title: string;
  channel: string;
  durationSec: number;
  thumbnailUrl: string;
  status: ItemStatus;
  progress: number; // 0.0 to 100.0
  speedText: string; // e.g., "14.2 MiB/s"
  etaText: string; // e.g., "00:12"
  fileSizeText: string; // e.g., "384.5 MiB"
  errorMessage?: string;
  outputPath?: string;
}

export interface GlobalConfig {
  mode: MediaMode; // Default: "video"
  bestQuality: boolean; // Default: true
  videoResolution: VideoResolution;
  videoContainer: VideoContainer;
  audioFormat: AudioFormat;
  fetchLyrics: boolean; // Default: true (Audio mode)
  outputDir: string;
  maxConcurrent: number; // Default: 2 (Desktop), 1 (Android)
}

export interface ProgressPayload {
  id: string;
  status: ItemStatus;
  progress: number;
  speedText: string;
  etaText: string;
  fileSizeText: string;
  errorMessage?: string;
  outputPath?: string;
}

export interface SharedUrlPayload {
  url: string;
}

export type SearchSource = "youtube" | "youtube_music";

export interface SearchResult {
  videoId: string;
  url: string;
  title: string;
  channel: string;
  durationText: string;
  durationSec: number;
  thumbnailUrl: string;
  source: SearchSource;
}

export const EVENT_DOWNLOAD_PROGRESS = "download-progress" as const;
export const EVENT_SHARED_URL_RECEIVED = "shared-url-received" as const;

export const DEFAULT_CONFIG: GlobalConfig = {
  mode: "video",
  bestQuality: true,
  videoResolution: "2160",
  videoContainer: "mp4",
  audioFormat: "mp3",
  fetchLyrics: true,
  outputDir: "",
  maxConcurrent: 2,
};
