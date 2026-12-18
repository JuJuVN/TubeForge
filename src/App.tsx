import { useEffect } from "react";
import {
  Columns2,
  Download,
  ListVideo,
  Search,
  Trash2,
  XOctagon,
} from "lucide-react";
import { ControlStrip } from "./components/ControlStrip";
import { QueueList } from "./components/QueueList";
import { SearchView } from "./components/SearchView";
import { TopBar } from "./components/TopBar";
import { usePlatform } from "./hooks/usePlatform";
import { useDownloaderStore } from "./store/useDownloaderStore";

export default function App() {
  const { isMobile, isWideDesktop } = usePlatform();

  const queue = useDownloaderStore((s) => s.queue);
  const isRunning = useDownloaderStore((s) => s.isRunning);
  const activeView = useDownloaderStore((s) => s.activeView);
  const splitView = useDownloaderStore((s) => s.splitView);

  const initConfig = useDownloaderStore((s) => s.initConfig);
  const initListeners = useDownloaderStore((s) => s.initListeners);
  const setActiveView = useDownloaderStore((s) => s.setActiveView);
  const setSplitView = useDownloaderStore((s) => s.setSplitView);
  const startAll = useDownloaderStore((s) => s.startAll);
  const cancelAll = useDownloaderStore((s) => s.cancelAll);
  const clearDone = useDownloaderStore((s) => s.clearDone);

  useEffect(() => {
    void initConfig(isMobile);
  }, [initConfig, isMobile]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void initListeners().then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [initListeners]);

  // Desktop keyboard shortcut: Ctrl/Cmd + Shift + D starts Download All
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        (e.ctrlKey || e.metaKey) &&
        e.shiftKey &&
        e.key.toLowerCase() === "d"
      ) {
        e.preventDefault();
        if (!useDownloaderStore.getState().isRunning) {
          void useDownloaderStore.getState().startAll();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const queuedCount = queue.filter((i) => i.status === "queued").length;
  const activeOrQueuedCount = queue.filter(
    (i) => i.status !== "done" && i.status !== "cancelled"
  ).length;
  const doneCount = queue.filter((i) => i.status === "done").length;

  const showSplit = isWideDesktop && splitView;

  if (isMobile) {
    return (
      <div className="flex h-screen w-screen flex-col overflow-hidden bg-app-bg text-ink-primary">
        {activeView === "search" ? (
          <SearchView isMobile={true} />
        ) : (
          <div className="flex flex-1 min-h-0 flex-col">
            <TopBar isMobile={true} />
            <ControlStrip isMobile={true} />
            <QueueList isMobile={true} />
          </div>
        )}

        {/* Sticky bottom bar: Queue actions (when on Queue tab) + Search | Queue (N) tabs */}
        <footer className="fixed inset-x-0 bottom-0 z-20 border-t border-app-border bg-app-surface pb-safe">
          {activeView === "queue" && (
            <div className="flex items-center gap-2 border-b border-app-border px-3 py-2">
              {doneCount > 0 && (
                <button
                  type="button"
                  onClick={clearDone}
                  aria-label="Clear done items"
                  className="inline-flex min-h-[48px] shrink-0 items-center justify-center rounded-md border border-app-border bg-app-bg px-3.5 text-ink-secondary active:bg-app-hover"
                >
                  <Trash2 size={16} strokeWidth={1.75} />
                </button>
              )}

              {isRunning ? (
                <button
                  type="button"
                  onClick={() => void cancelAll()}
                  className="flex min-h-[48px] flex-1 items-center justify-center gap-2 rounded-md bg-accent px-4 text-sm font-medium text-white active:bg-accent-active"
                >
                  <XOctagon size={16} strokeWidth={1.75} />
                  <span>Cancel All</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void startAll()}
                  disabled={queuedCount === 0}
                  className="flex min-h-[48px] flex-1 items-center justify-center gap-2 rounded-md bg-accent px-4 text-sm font-medium text-white active:bg-accent-active disabled:bg-app-hover disabled:text-ink-disabled"
                >
                  <Download size={16} strokeWidth={1.75} />
                  <span className="tabular-nums">
                    Download All ({queuedCount})
                  </span>
                </button>
              )}
            </div>
          )}

          <nav className="grid grid-cols-2">
            <button
              type="button"
              onClick={() => setActiveView("search")}
              className={`flex min-h-[48px] items-center justify-center gap-2 text-xs font-medium ${
                activeView === "search"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary"
              }`}
            >
              <Search size={16} strokeWidth={1.75} />
              <span>Search</span>
            </button>
            <button
              type="button"
              onClick={() => setActiveView("queue")}
              className={`flex min-h-[48px] items-center justify-center gap-2 border-l border-app-border text-xs font-medium ${
                activeView === "queue"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary"
              }`}
            >
              <ListVideo size={16} strokeWidth={1.75} />
              <span className="tabular-nums">
                Queue ({activeOrQueuedCount})
              </span>
            </button>
          </nav>
        </footer>
      </div>
    );
  }

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-app-bg text-ink-primary">
      {/* Compact Desktop View Switcher */}
      <nav className="flex h-9 shrink-0 items-center justify-between border-b border-app-border bg-app-surface px-3">
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => {
              setSplitView(false);
              setActiveView("search");
            }}
            className={`inline-flex h-7 items-center gap-1.5 rounded px-2.5 text-xs font-medium ${
              !showSplit && activeView === "search"
                ? "bg-app-hover text-ink-primary border border-app-border"
                : "text-ink-secondary hover:text-ink-primary"
            }`}
          >
            <Search size={16} strokeWidth={1.75} />
            <span>Search</span>
          </button>

          <button
            type="button"
            onClick={() => {
              setSplitView(false);
              setActiveView("queue");
            }}
            className={`inline-flex h-7 items-center gap-1.5 rounded px-2.5 text-xs font-medium ${
              !showSplit && activeView === "queue"
                ? "bg-app-hover text-ink-primary border border-app-border"
                : "text-ink-secondary hover:text-ink-primary"
            }`}
          >
            <ListVideo size={16} strokeWidth={1.75} />
            <span>Queue</span>
            <span className="rounded bg-app-bg border border-app-border px-1.5 py-0.5 font-mono text-[11px] leading-none text-ink-primary tabular-nums">
              {activeOrQueuedCount}
            </span>
          </button>
        </div>

        {/* Wide Desktop (>= 1280px) side-by-side split view toggle */}
        {isWideDesktop && (
          <button
            type="button"
            onClick={() => setSplitView(!splitView)}
            className={`inline-flex h-7 items-center gap-1.5 rounded px-2.5 text-xs font-medium ${
              showSplit
                ? "bg-app-hover text-ink-primary border border-app-border"
                : "text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
            }`}
          >
            <Columns2 size={16} strokeWidth={1.75} />
            <span>Split View</span>
          </button>
        )}
      </nav>

      {/* Main Content Area */}
      {showSplit ? (
        <div className="flex flex-1 min-h-0">
          <div className="flex w-[44%] min-w-[420px] flex-col border-r border-app-border">
            <SearchView isMobile={false} />
          </div>
          <div className="flex flex-1 min-w-0 flex-col">
            <TopBar isMobile={false} />
            <ControlStrip isMobile={false} />
            <QueueList isMobile={false} />
          </div>
        </div>
      ) : activeView === "search" ? (
        <SearchView isMobile={false} />
      ) : (
        <div className="flex flex-1 min-h-0 flex-col">
          <TopBar isMobile={false} />
          <ControlStrip isMobile={false} />
          <QueueList isMobile={false} />
        </div>
      )}
    </div>
  );
}
