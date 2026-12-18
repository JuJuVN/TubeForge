import { FolderOpen, RotateCcw, Square, Trash2 } from "lucide-react";
import { useDownloaderStore } from "../store/useDownloaderStore";
import type { ItemStatus, QueueItem } from "../types/media";
import { StatusBadge } from "./StatusBadge";

export interface QueueRowProps {
  item: QueueItem;
  isMobile: boolean;
}

function formatDuration(totalSec: number): string {
  if (!totalSec || totalSec <= 0) return "--:--";
  const hrs = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = Math.floor(totalSec % 60);
  const mm = String(mins).padStart(2, "0");
  const ss = String(secs).padStart(2, "0");
  return hrs > 0 ? `${hrs}:${mm}:${ss}` : `${mm}:${ss}`;
}

function isActiveStatus(status: ItemStatus): boolean {
  return (
    status === "downloading_video" ||
    status === "downloading_audio" ||
    status === "merging"
  );
}

function progressBarColor(status: ItemStatus): string {
  switch (status) {
    case "downloading_video":
    case "downloading_audio":
      return "bg-status-downloading";
    case "merging":
      return "bg-status-merging";
    case "done":
      return "bg-status-done";
    case "error":
      return "bg-status-error";
    default:
      return "bg-status-queued";
  }
}

export function QueueRow({ item, isMobile }: QueueRowProps) {
  const retryItem = useDownloaderStore((s) => s.retryItem);
  const cancelItem = useDownloaderStore((s) => s.cancelItem);
  const removeItem = useDownloaderStore((s) => s.removeItem);
  const openOutputDir = useDownloaderStore((s) => s.openOutputDir);

  const active = isActiveStatus(item.status);
  const canRetry = item.status === "error" || item.status === "cancelled";
  const canOpen = item.status === "done" && Boolean(item.outputPath);
  const clampedProgress =
    item.status === "done" || item.status === "merging"
      ? 100
      : Math.max(0, Math.min(100, item.progress));

  if (isMobile) {
    return (
      <article className="rounded-md border border-app-border bg-app-surface p-3">
        <div className="flex items-start gap-2.5">
          <div className="h-9 w-16 shrink-0 overflow-hidden rounded border border-app-border bg-app-bg">
            {item.thumbnailUrl ? (
              <img
                src={item.thumbnailUrl}
                alt=""
                loading="lazy"
                className="h-full w-full object-cover"
              />
            ) : null}
          </div>

          <div className="min-w-0 flex-1">
            <div className="truncate text-xs font-medium text-ink-primary">
              {item.title}
            </div>
            <div className="mt-0.5 flex items-center justify-between gap-2 text-[11px] text-ink-secondary">
              <span className="truncate">{item.channel}</span>
              <span className="shrink-0 font-mono tabular-nums">
                {formatDuration(item.durationSec)}
              </span>
            </div>
          </div>
        </div>

        <div className="mt-2.5 flex items-center justify-between gap-2">
          <StatusBadge status={item.status} progress={item.progress} />
          <div className="flex items-center gap-2 font-mono text-[11px] text-ink-secondary tabular-nums">
            {item.speedText && <span>{item.speedText}</span>}
            {item.etaText && <span>ETA {item.etaText}</span>}
            {!item.speedText && item.fileSizeText && (
              <span>{item.fileSizeText}</span>
            )}
          </div>
        </div>

        {/* Full-width 2px progress bar */}
        <div className="mt-2 h-[2px] w-full overflow-hidden bg-app-border">
          <div
            className={`h-full ${progressBarColor(item.status)}`}
            style={{ width: `${clampedProgress}%` }}
          />
        </div>

        {item.status === "error" && item.errorMessage && (
          <p className="mt-1.5 truncate text-[11px] text-status-error">
            {item.errorMessage}
          </p>
        )}

        <div className="mt-2.5 flex items-center justify-end gap-2">
          {canRetry && (
            <button
              type="button"
              onClick={() => void retryItem(item.id)}
              className="inline-flex min-h-[48px] items-center gap-1.5 rounded border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-primary active:bg-app-hover"
            >
              <RotateCcw size={16} strokeWidth={1.75} />
              <span>Retry</span>
            </button>
          )}
          {active ? (
            <button
              type="button"
              onClick={() => void cancelItem(item.id)}
              className="inline-flex min-h-[48px] items-center gap-1.5 rounded border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-secondary active:bg-app-hover"
            >
              <Square size={16} strokeWidth={1.75} />
              <span>Cancel</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void removeItem(item.id)}
              aria-label="Remove item"
              className="inline-flex min-h-[48px] items-center gap-1.5 rounded border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-secondary active:bg-app-hover"
            >
              <Trash2 size={16} strokeWidth={1.75} />
              <span>Remove</span>
            </button>
          )}
        </div>
      </article>
    );
  }

  return (
    <tr className="border-b border-app-border bg-app-bg hover:bg-app-hover">
      {/* Thumbnail (64x36px, 4px radius) */}
      <td className="w-[80px] py-2 pl-3 pr-2 align-middle">
        <div className="h-9 w-16 overflow-hidden rounded border border-app-border bg-app-surface">
          {item.thumbnailUrl ? (
            <img
              src={item.thumbnailUrl}
              alt=""
              loading="lazy"
              className="h-full w-full object-cover"
            />
          ) : null}
        </div>
      </td>

      {/* Title & Channel */}
      <td className="max-w-0 py-2 px-2 align-middle">
        <div
          className="truncate text-xs font-medium text-ink-primary"
          title={item.title}
        >
          {item.title}
        </div>
        {item.status === "error" && item.errorMessage ? (
          <div
            className="mt-0.5 truncate text-[11px] text-status-error"
            title={item.errorMessage}
          >
            {item.errorMessage}
          </div>
        ) : (
          <div className="mt-0.5 truncate text-[11px] text-ink-secondary">
            {item.channel}
          </div>
        )}
      </td>

      {/* Duration (monospace) */}
      <td className="w-[76px] py-2 px-2 align-middle font-mono text-xs text-ink-secondary tabular-nums">
        {formatDuration(item.durationSec)}
      </td>

      {/* Status Badge + 2px inline progress bar */}
      <td className="w-[156px] py-2 px-2 align-middle">
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <StatusBadge status={item.status} progress={item.progress} />
            {item.fileSizeText && (
              <span className="truncate font-mono text-[11px] text-ink-secondary tabular-nums">
                {item.fileSizeText}
              </span>
            )}
          </div>
          <div className="h-[2px] w-full overflow-hidden bg-app-border">
            <div
              className={`h-full ${progressBarColor(item.status)}`}
              style={{ width: `${clampedProgress}%` }}
            />
          </div>
        </div>
      </td>

      {/* Speed / ETA (monospace) */}
      <td className="w-[148px] py-2 px-2 align-middle font-mono text-[11px] text-ink-secondary tabular-nums">
        {item.speedText || item.etaText ? (
          <div className="flex flex-col">
            <span className="text-ink-primary">{item.speedText || "--"}</span>
            <span>{item.etaText ? `ETA ${item.etaText}` : ""}</span>
          </div>
        ) : (
          <span className="text-ink-disabled">--</span>
        )}
      </td>

      {/* Row Actions */}
      <td className="w-[100px] py-2 pl-2 pr-3 align-middle text-right">
        <div className="inline-flex items-center justify-end gap-1">
          {canRetry && (
            <button
              type="button"
              onClick={() => void retryItem(item.id)}
              title="Retry"
              aria-label="Retry"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-app-border bg-app-surface text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
            >
              <RotateCcw size={16} strokeWidth={1.75} />
            </button>
          )}
          {canOpen && (
            <button
              type="button"
              onClick={() => void openOutputDir(item.outputPath)}
              title="Open output folder"
              aria-label="Open output folder"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-app-border bg-app-surface text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
            >
              <FolderOpen size={16} strokeWidth={1.75} />
            </button>
          )}
          {active ? (
            <button
              type="button"
              onClick={() => void cancelItem(item.id)}
              title="Cancel"
              aria-label="Cancel"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-app-border bg-app-surface text-ink-secondary hover:bg-app-hover hover:text-status-error"
            >
              <Square size={16} strokeWidth={1.75} />
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void removeItem(item.id)}
              title="Remove"
              aria-label="Remove"
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-app-border bg-app-surface text-ink-secondary hover:bg-app-hover hover:text-status-error"
            >
              <Trash2 size={16} strokeWidth={1.75} />
            </button>
          )}
        </div>
      </td>
    </tr>
  );
}
