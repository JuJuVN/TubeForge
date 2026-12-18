import type { ItemStatus } from "../types/media";

interface StatusMeta {
  label: string;
  colorClass: string;
  borderClass: string;
}

const STATUS_MAP: Record<ItemStatus, StatusMeta> = {
  fetching_meta: {
    label: "Fetching",
    colorClass: "text-status-queued",
    borderClass: "border-status-queued/40",
  },
  queued: {
    label: "Queued",
    colorClass: "text-status-queued",
    borderClass: "border-status-queued/40",
  },
  downloading_video: {
    label: "Video",
    colorClass: "text-status-downloading",
    borderClass: "border-status-downloading/40",
  },
  downloading_audio: {
    label: "Audio",
    colorClass: "text-status-downloading",
    borderClass: "border-status-downloading/40",
  },
  merging: {
    label: "Merging",
    colorClass: "text-status-merging",
    borderClass: "border-status-merging/40",
  },
  done: {
    label: "Done",
    colorClass: "text-status-done",
    borderClass: "border-status-done/40",
  },
  error: {
    label: "Error",
    colorClass: "text-status-error",
    borderClass: "border-status-error/40",
  },
  cancelled: {
    label: "Cancelled",
    colorClass: "text-status-queued",
    borderClass: "border-status-queued/40",
  },
};

export interface StatusBadgeProps {
  status: ItemStatus;
  progress?: number;
}

export function StatusBadge({ status, progress }: StatusBadgeProps) {
  const meta = STATUS_MAP[status];
  const showPercent =
    (status === "downloading_video" || status === "downloading_audio") &&
    typeof progress === "number" &&
    progress > 0;

  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded border px-1.5 py-0.5 text-[11px] font-medium leading-none bg-app-bg ${meta.colorClass} ${meta.borderClass}`}
    >
      <span>{meta.label}</span>
      {showPercent && (
        <span className="font-mono tabular-nums">
          {progress.toFixed(0)}%
        </span>
      )}
    </span>
  );
}
