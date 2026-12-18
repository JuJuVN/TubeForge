import { useState, type FormEvent } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import {
  AlertCircle,
  ClipboardPaste,
  FolderOpen,
  Plus,
  X,
} from "lucide-react";
import { useDownloaderStore } from "../store/useDownloaderStore";

export interface TopBarProps {
  isMobile: boolean;
}

function formatOutputDir(dir: string): string {
  if (!dir) return "Select folder";
  const normalized = dir.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  if (parts.length <= 2) return normalized;
  return `.../${parts.slice(-2).join("/")}`;
}

export function TopBar({ isMobile }: TopBarProps) {
  const [urlInput, setUrlInput] = useState("");
  const [isAdding, setIsAdding] = useState(false);

  const outputDir = useDownloaderStore((s) => s.config.outputDir);
  const warningMessage = useDownloaderStore((s) => s.warningMessage);
  const addUrl = useDownloaderStore((s) => s.addUrl);
  const updateConfig = useDownloaderStore((s) => s.updateConfig);
  const clearWarning = useDownloaderStore((s) => s.clearWarning);

  const handleSubmit = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!urlInput.trim() || isAdding) return;

    const current = urlInput;
    setIsAdding(true);
    setUrlInput("");
    const added = await addUrl(current);
    if (!added) {
      setUrlInput(current);
    }
    setIsAdding(false);
  };

  const handlePaste = async () => {
    let text = "";
    try {
      text = await readText();
    } catch {
      try {
        text = await navigator.clipboard.readText();
      } catch {
        text = "";
      }
    }
    if (text.trim()) {
      setUrlInput(text.trim());
    }
  };

  const handlePickOutputDir = async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        defaultPath: outputDir || undefined,
      });
      if (typeof selected === "string" && selected.trim()) {
        await updateConfig({ outputDir: selected });
      }
    } catch {
      // User cancelled or running outside Tauri
    }
  };

  if (isMobile) {
    return (
      <header className="shrink-0 bg-app-surface border-b border-app-border pt-safe">
        <form onSubmit={handleSubmit} className="flex flex-col gap-2 p-3">
          <input
            type="url"
            inputMode="url"
            value={urlInput}
            onChange={(e) => {
              setUrlInput(e.target.value);
              if (warningMessage) clearWarning();
            }}
            placeholder="Paste YouTube URL..."
            className="min-h-[48px] w-full rounded-md border border-app-border bg-app-bg px-3 text-sm text-ink-primary placeholder:text-ink-disabled focus:border-ink-secondary focus:outline-none"
          />
          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={handlePaste}
              className="flex min-h-[48px] items-center justify-center gap-2 rounded-md border border-app-border bg-app-bg px-3 text-sm font-medium text-ink-primary active:bg-app-hover"
            >
              <ClipboardPaste size={16} strokeWidth={1.75} />
              <span>Paste</span>
            </button>
            <button
              type="submit"
              disabled={!urlInput.trim() || isAdding}
              className="flex min-h-[48px] items-center justify-center gap-2 rounded-md border border-app-border bg-app-hover px-3 text-sm font-medium text-ink-primary disabled:text-ink-disabled"
            >
              <Plus size={16} strokeWidth={1.75} />
              <span>Add</span>
            </button>
          </div>
        </form>

        {warningMessage && (
          <div className="flex items-center justify-between gap-2 border-t border-app-border bg-app-bg px-3 py-2 text-xs text-status-error">
            <div className="flex items-center gap-2 min-w-0">
              <AlertCircle size={16} strokeWidth={1.75} className="shrink-0" />
              <span className="truncate">{warningMessage}</span>
            </div>
            <button
              type="button"
              onClick={clearWarning}
              aria-label="Dismiss warning"
              className="shrink-0 p-1 text-ink-secondary hover:text-ink-primary"
            >
              <X size={16} strokeWidth={1.75} />
            </button>
          </div>
        )}
      </header>
    );
  }

  return (
    <header className="shrink-0 bg-app-surface border-b border-app-border">
      <form
        onSubmit={handleSubmit}
        className="flex h-12 items-center gap-2 px-3"
      >
        <input
          type="text"
          value={urlInput}
          onChange={(e) => {
            setUrlInput(e.target.value);
            if (warningMessage) clearWarning();
          }}
          placeholder="Paste YouTube URL..."
          className="h-8 flex-1 rounded border border-app-border bg-app-bg px-2.5 text-xs text-ink-primary placeholder:text-ink-disabled focus:border-ink-secondary focus:outline-none"
        />

        <button
          type="submit"
          disabled={!urlInput.trim() || isAdding}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded border border-app-border bg-app-bg px-3 text-xs font-medium text-ink-primary hover:bg-app-hover disabled:cursor-not-allowed disabled:text-ink-disabled"
        >
          <Plus size={16} strokeWidth={1.75} />
          <span>Add</span>
        </button>

        <div className="h-5 w-px bg-app-border shrink-0" />

        <button
          type="button"
          onClick={handlePickOutputDir}
          title={outputDir || "Choose output folder"}
          className="inline-flex h-8 max-w-[240px] shrink-0 items-center gap-1.5 rounded border border-app-border bg-app-bg px-2.5 text-xs text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
        >
          <FolderOpen size={16} strokeWidth={1.75} className="shrink-0" />
          <span className="truncate">
            Save to: <span className="text-ink-primary">{formatOutputDir(outputDir)}</span>
          </span>
        </button>
      </form>

      {warningMessage && (
        <div className="flex items-center justify-between gap-2 border-t border-app-border bg-app-bg px-3 py-1.5 text-xs text-status-error">
          <div className="flex items-center gap-2 min-w-0">
            <AlertCircle size={16} strokeWidth={1.75} className="shrink-0" />
            <span className="truncate">{warningMessage}</span>
          </div>
          <button
            type="button"
            onClick={clearWarning}
            aria-label="Dismiss warning"
            className="shrink-0 rounded p-0.5 text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
          >
            <X size={16} strokeWidth={1.75} />
          </button>
        </div>
      )}
    </header>
  );
}
