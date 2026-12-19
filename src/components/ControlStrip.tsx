import { Download, Film, Music, Trash2, XOctagon } from "lucide-react";
import { useDownloaderStore } from "../store/useDownloaderStore";
import type {
  AudioFormat,
  MediaMode,
  VideoContainer,
  VideoResolution,
} from "../types/media";

export interface ControlStripProps {
  isMobile: boolean;
}

export function ControlStrip({ isMobile }: ControlStripProps) {
  const config = useDownloaderStore((s) => s.config);
  const queue = useDownloaderStore((s) => s.queue);
  const isRunning = useDownloaderStore((s) => s.isRunning);
  const updateConfig = useDownloaderStore((s) => s.updateConfig);
  const startAll = useDownloaderStore((s) => s.startAll);
  const cancelAll = useDownloaderStore((s) => s.cancelAll);
  const clearDone = useDownloaderStore((s) => s.clearDone);

  const queuedCount = queue.filter((i) => i.status === "queued").length;
  const doneCount = queue.filter((i) => i.status === "done").length;

  const setMode = (mode: MediaMode) => {
    void updateConfig({ mode });
  };

  const toggleBestQuality = () => {
    void updateConfig({ bestQuality: !config.bestQuality });
  };

  const toggleFetchLyrics = () => {
    void updateConfig({ fetchLyrics: !config.fetchLyrics });
  };

  if (isMobile) {
    return (
      <section className="shrink-0 border-b border-app-border bg-app-surface px-3 py-2">
        <div className="flex items-center justify-between gap-2">
          {/* Segmented Video | Audio switch */}
          <div className="inline-flex rounded-md border border-app-border bg-app-bg p-0.5">
            <button
              type="button"
              onClick={() => setMode("video")}
              disabled={isRunning}
              className={`inline-flex min-h-[44px] items-center gap-1.5 rounded px-3 text-xs font-medium ${
                config.mode === "video"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary"
              }`}
            >
              <Film size={16} strokeWidth={1.75} />
              <span>Video</span>
            </button>
            <button
              type="button"
              onClick={() => setMode("audio")}
              disabled={isRunning}
              className={`inline-flex min-h-[44px] items-center gap-1.5 rounded px-3 text-xs font-medium ${
                config.mode === "audio"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary"
              }`}
            >
              <Music size={16} strokeWidth={1.75} />
              <span>Audio</span>
            </button>
          </div>

          {/* Best Quality toggle */}
          <button
            type="button"
            role="switch"
            aria-checked={config.bestQuality}
            onClick={toggleBestQuality}
            disabled={isRunning}
            className="inline-flex min-h-[48px] items-center gap-2 rounded-md border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-primary"
          >
            <span>Best Quality</span>
            <span
              className={`inline-flex h-5 w-9 items-center rounded border p-0.5 ${
                config.bestQuality
                  ? "border-accent bg-accent justify-end"
                  : "border-app-border bg-app-surface justify-start"
              }`}
            >
              <span className="h-3.5 w-3.5 rounded-sm bg-ink-primary" />
            </span>
          </button>
        </div>

        {/* Optional manual selectors when Best Quality is OFF or Audio format */}
        {config.mode === "video" && !config.bestQuality && (
          <div className="mt-2 grid grid-cols-2 gap-2">
            <select
              aria-label="Video resolution"
              value={config.videoResolution}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  videoResolution: e.target.value as VideoResolution,
                })
              }
              className="min-h-[48px] rounded-md border border-app-border bg-app-bg px-2.5 text-xs text-ink-primary focus:outline-none"
            >
              <option value="2160">2160p (4K)</option>
              <option value="1440">1440p (2K)</option>
              <option value="1080">1080p (FHD)</option>
              <option value="720">720p (HD)</option>
            </select>
            <select
              aria-label="Video container"
              value={config.videoContainer}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  videoContainer: e.target.value as VideoContainer,
                })
              }
              className="min-h-[48px] rounded-md border border-app-border bg-app-bg px-2.5 text-xs text-ink-primary focus:outline-none"
            >
              <option value="mp4">MP4</option>
              <option value="mkv">MKV</option>
            </select>
          </div>
        )}

        {config.mode === "audio" && (
          <div className="mt-2 flex items-center gap-2">
            <select
              aria-label="Audio format"
              value={config.audioFormat}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  audioFormat: e.target.value as AudioFormat,
                })
              }
              className="min-h-[48px] flex-1 rounded-md border border-app-border bg-app-bg px-2.5 text-xs text-ink-primary focus:outline-none"
            >
              <option value="mp3">MP3 (ID3v2.3 + Cover Art)</option>
              <option value="m4a">M4A (AAC + Cover Art)</option>
              <option value="opus">Opus (Best Efficiency)</option>
            </select>
            <button
              type="button"
              role="switch"
              aria-checked={config.fetchLyrics}
              onClick={toggleFetchLyrics}
              disabled={isRunning}
              className="inline-flex min-h-[48px] shrink-0 items-center gap-2 rounded-md border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-primary"
            >
              <span>Fetch Lyrics</span>
              <span
                className={`inline-flex h-5 w-9 items-center rounded border p-0.5 ${
                  config.fetchLyrics
                    ? "border-accent bg-accent justify-end"
                    : "border-app-border bg-app-surface justify-start"
                }`}
              >
                <span className="h-3.5 w-3.5 rounded-sm bg-ink-primary" />
              </span>
            </button>
          </div>
        )}
      </section>
    );
  }

  return (
    <section className="flex h-11 shrink-0 items-center justify-between gap-3 border-b border-app-border bg-app-surface px-3">
      {/* Left controls */}
      <div className="flex items-center gap-2.5">
        {/* Segmented Video | Audio switch */}
        <div className="inline-flex rounded border border-app-border bg-app-bg p-0.5">
          <button
            type="button"
            onClick={() => setMode("video")}
            disabled={isRunning}
            className={`inline-flex h-6 items-center gap-1.5 rounded-sm px-2.5 text-xs font-medium ${
              config.mode === "video"
                ? "bg-app-hover text-ink-primary"
                : "text-ink-secondary hover:text-ink-primary"
            }`}
          >
            <Film size={16} strokeWidth={1.75} />
            <span>Video</span>
          </button>
          <button
            type="button"
            onClick={() => setMode("audio")}
            disabled={isRunning}
            className={`inline-flex h-6 items-center gap-1.5 rounded-sm px-2.5 text-xs font-medium ${
              config.mode === "audio"
                ? "bg-app-hover text-ink-primary"
                : "text-ink-secondary hover:text-ink-primary"
            }`}
          >
            <Music size={16} strokeWidth={1.75} />
            <span>Audio</span>
          </button>
        </div>

        {/* Best Quality Toggle Switch */}
        <button
          type="button"
          role="switch"
          aria-checked={config.bestQuality}
          onClick={toggleBestQuality}
          disabled={isRunning}
          className="inline-flex h-7 items-center gap-2 rounded border border-app-border bg-app-bg px-2.5 text-xs font-medium text-ink-primary hover:bg-app-hover disabled:cursor-not-allowed disabled:opacity-60"
        >
          <span>Best Quality</span>
          <span
            className={`inline-flex h-4 w-7 items-center rounded-sm border p-0.5 ${
              config.bestQuality
                ? "border-accent bg-accent justify-end"
                : "border-app-border bg-app-surface justify-start"
            }`}
          >
            <span className="h-2.5 w-2.5 rounded-[2px] bg-ink-primary" />
          </span>
        </button>

        {/* Manual Resolution / Format dropdowns when Best Quality is OFF */}
        {config.mode === "video" && !config.bestQuality && (
          <div className="flex items-center gap-1.5">
            <select
              aria-label="Video resolution"
              value={config.videoResolution}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  videoResolution: e.target.value as VideoResolution,
                })
              }
              className="h-7 rounded border border-app-border bg-app-bg px-2 text-xs text-ink-primary focus:border-ink-secondary focus:outline-none"
            >
              <option value="2160">2160p</option>
              <option value="1440">1440p</option>
              <option value="1080">1080p</option>
              <option value="720">720p</option>
            </select>
            <select
              aria-label="Video container"
              value={config.videoContainer}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  videoContainer: e.target.value as VideoContainer,
                })
              }
              className="h-7 rounded border border-app-border bg-app-bg px-2 text-xs text-ink-primary focus:border-ink-secondary focus:outline-none"
            >
              <option value="mp4">MP4</option>
              <option value="mkv">MKV</option>
            </select>
          </div>
        )}

        {config.mode === "audio" && (
          <div className="flex items-center gap-2">
            <select
              aria-label="Audio format"
              value={config.audioFormat}
              disabled={isRunning}
              onChange={(e) =>
                void updateConfig({
                  audioFormat: e.target.value as AudioFormat,
                })
              }
              className="h-7 rounded border border-app-border bg-app-bg px-2 text-xs text-ink-primary focus:border-ink-secondary focus:outline-none"
            >
              <option value="mp3">MP3</option>
              <option value="m4a">M4A</option>
              <option value="opus">OPUS</option>
            </select>
            <button
              type="button"
              role="switch"
              aria-checked={config.fetchLyrics}
              onClick={toggleFetchLyrics}
              disabled={isRunning}
              className="inline-flex h-7 items-center gap-2 rounded border border-app-border bg-app-bg px-2.5 text-xs font-medium text-ink-primary hover:bg-app-hover disabled:cursor-not-allowed disabled:opacity-60"
            >
              <span>Fetch Lyrics</span>
              <span
                className={`inline-flex h-4 w-7 items-center rounded-sm border p-0.5 ${
                  config.fetchLyrics
                    ? "border-accent bg-accent justify-end"
                    : "border-app-border bg-app-surface justify-start"
                }`}
              >
                <span className="h-2.5 w-2.5 rounded-[2px] bg-ink-primary" />
              </span>
            </button>
          </div>
        )}
      </div>

      {/* Right actions */}
      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={clearDone}
          disabled={doneCount === 0}
          className="inline-flex h-7 items-center gap-1.5 rounded px-2.5 text-xs font-medium text-ink-secondary hover:bg-app-hover hover:text-ink-primary disabled:cursor-not-allowed disabled:text-ink-disabled disabled:hover:bg-transparent"
        >
          <Trash2 size={16} strokeWidth={1.75} />
          <span>Clear Done</span>
        </button>

        {isRunning ? (
          <button
            type="button"
            onClick={() => void cancelAll()}
            className="inline-flex h-7 items-center gap-1.5 rounded bg-accent px-3 text-xs font-medium text-white hover:bg-accent-hover active:bg-accent-active"
          >
            <XOctagon size={16} strokeWidth={1.75} />
            <span>Cancel All</span>
          </button>
        ) : (
          <button
            type="button"
            onClick={() => void startAll()}
            disabled={queuedCount === 0}
            className="inline-flex h-7 items-center gap-1.5 rounded bg-accent px-3 text-xs font-medium text-white hover:bg-accent-hover active:bg-accent-active disabled:cursor-not-allowed disabled:bg-app-hover disabled:text-ink-disabled"
          >
            <Download size={16} strokeWidth={1.75} />
            <span className="tabular-nums">Download All ({queuedCount})</span>
          </button>
        )}
      </div>
    </section>
  );
}
