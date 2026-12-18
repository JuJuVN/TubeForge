import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { Check, Film, Link2, Music, Plus, Search } from "lucide-react";
import {
  extractFirstUrl,
  isValidYouTubeUrl,
  useDownloaderStore,
} from "../store/useDownloaderStore";
import type { SearchResult } from "../types/media";

export interface SearchViewProps {
  isMobile: boolean;
}

function extractVideoIdFromUrl(url: string): string | null {
  try {
    const parsed = new URL(url.trim());
    const host = parsed.hostname.replace(/^(www\.|m\.)/i, "").toLowerCase();
    if (host === "youtu.be") {
      return parsed.pathname.split("/").filter(Boolean)[0] ?? null;
    }
    if (host === "youtube.com" || host === "music.youtube.com") {
      if (parsed.pathname.startsWith("/shorts/")) {
        return parsed.pathname.split("/").filter(Boolean)[1] ?? null;
      }
      return parsed.searchParams.get("v");
    }
    return null;
  } catch {
    return null;
  }
}

export function SearchView({ isMobile }: SearchViewProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const rowRefs = useRef<(HTMLDivElement | null)[]>([]);
  const [highlightedIndex, setHighlightedIndex] = useState<number>(-1);

  const searchQuery = useDownloaderStore((s) => s.searchQuery);
  const searchSource = useDownloaderStore((s) => s.searchSource);
  const searchResults = useDownloaderStore((s) => s.searchResults);
  const isSearching = useDownloaderStore((s) => s.isSearching);
  const searchError = useDownloaderStore((s) => s.searchError);
  const queue = useDownloaderStore((s) => s.queue);
  const configMode = useDownloaderStore((s) => s.config.mode);

  const setSearchQuery = useDownloaderStore((s) => s.setSearchQuery);
  const setSearchSource = useDownloaderStore((s) => s.setSearchSource);
  const runSearch = useDownloaderStore((s) => s.runSearch);
  const addFromSearchResult = useDownloaderStore((s) => s.addFromSearchResult);
  const updateConfig = useDownloaderStore((s) => s.updateConfig);

  const isDirectUrl = useMemo(() => {
    const candidate = extractFirstUrl(searchQuery);
    return isValidYouTubeUrl(candidate);
  }, [searchQuery]);

  // Fast O(1) lookup set of active videoIds already in the queue
  const queuedVideoIds = useMemo(() => {
    const ids = new Set<string>();
    for (const item of queue) {
      if (item.status === "done" || item.status === "cancelled") continue;
      const vid = extractVideoIdFromUrl(item.url);
      if (vid) ids.add(vid);
    }
    return ids;
  }, [queue]);

  // Reset highlight whenever results list updates
  useEffect(() => {
    setHighlightedIndex(searchResults.length > 0 ? 0 : -1);
    rowRefs.current = [];
  }, [searchResults]);

  // Scroll highlighted row into view on keyboard navigation
  useEffect(() => {
    if (highlightedIndex >= 0) {
      rowRefs.current[highlightedIndex]?.scrollIntoView({ block: "nearest" });
    }
  }, [highlightedIndex]);

  // Desktop global keyboard navigation: `/` focuses search, ArrowUp/Down navigates, Enter adds
  useEffect(() => {
    if (isMobile) return;

    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const isInputFocused =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";

      if (e.key === "/" && !isInputFocused) {
        e.preventDefault();
        inputRef.current?.focus();
        inputRef.current?.select();
        return;
      }

      if (searchResults.length === 0) return;

      if (e.key === "ArrowDown") {
        e.preventDefault();
        setHighlightedIndex((prev) =>
          prev < searchResults.length - 1 ? prev + 1 : 0
        );
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setHighlightedIndex((prev) =>
          prev > 0 ? prev - 1 : searchResults.length - 1
        );
      } else if (e.key === "Enter" && !isInputFocused && highlightedIndex >= 0) {
        const selected = searchResults[highlightedIndex];
        if (selected) {
          e.preventDefault();
          addFromSearchResult(selected, false);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isMobile, searchResults, highlightedIndex, addFromSearchResult]);

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    void runSearch();
  };

  const handleInputKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Tab" && !isMobile) {
      e.preventDefault();
      setSearchSource(
        searchSource === "youtube" ? "youtube_music" : "youtube"
      );
    }
  };

  const handleAdd = (result: SearchResult, forceAudio?: boolean) => {
    addFromSearchResult(result, forceAudio);
  };

  const isMusicSource = searchSource === "youtube_music";

  return (
    <section className="flex flex-1 min-h-0 flex-col bg-app-bg">
      {/* Search Bar */}
      <form
        onSubmit={handleSubmit}
        className={`shrink-0 border-b border-app-border bg-app-surface ${
          isMobile ? "flex flex-col gap-2 p-3" : "flex h-12 items-center gap-2 px-3"
        }`}
      >
        <div className="relative flex flex-1 items-center">
          <Search
            size={16}
            strokeWidth={1.75}
            className="pointer-events-none absolute left-2.5 text-ink-secondary"
          />
          <input
            ref={inputRef}
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={handleInputKeyDown}
            placeholder={
              isMusicSource
                ? "Search YouTube Music or paste URL..."
                : "Search YouTube or paste URL... (Press / to focus, Tab to switch)"
            }
            className={`w-full rounded border border-app-border bg-app-bg pl-8 pr-3 text-ink-primary placeholder:text-ink-disabled focus:border-ink-secondary focus:outline-none ${
              isMobile ? "min-h-[48px] text-sm" : "h-8 text-xs"
            }`}
          />
        </div>

        <div
          className={`flex items-center gap-2 ${
            isMobile ? "justify-between" : "shrink-0"
          }`}
        >
          {/* Segmented YouTube | YT Music toggle */}
          <div className="inline-flex rounded border border-app-border bg-app-bg p-0.5">
            <button
              type="button"
              onClick={() => setSearchSource("youtube")}
              className={`inline-flex items-center gap-1.5 rounded-sm font-medium ${
                isMobile ? "min-h-[44px] px-3 text-xs" : "h-6 px-2.5 text-xs"
              } ${
                searchSource === "youtube"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary hover:text-ink-primary"
              }`}
            >
              <Film size={16} strokeWidth={1.75} />
              <span>YouTube</span>
            </button>
            <button
              type="button"
              onClick={() => setSearchSource("youtube_music")}
              className={`inline-flex items-center gap-1.5 rounded-sm font-medium ${
                isMobile ? "min-h-[44px] px-3 text-xs" : "h-6 px-2.5 text-xs"
              } ${
                searchSource === "youtube_music"
                  ? "bg-app-hover text-ink-primary"
                  : "text-ink-secondary hover:text-ink-primary"
              }`}
            >
              <Music size={16} strokeWidth={1.75} />
              <span>YT Music</span>
            </button>
          </div>

          <button
            type="submit"
            disabled={!searchQuery.trim() || isSearching}
            className={`inline-flex shrink-0 items-center gap-1.5 rounded border border-app-border bg-app-bg font-medium text-ink-primary hover:bg-app-hover disabled:cursor-not-allowed disabled:text-ink-disabled ${
              isMobile ? "min-h-[48px] px-4 text-sm" : "h-8 px-3 text-xs"
            }`}
          >
            {isDirectUrl ? (
              <>
                <Link2 size={16} strokeWidth={1.75} />
                <span>Add URL</span>
              </>
            ) : (
              <>
                <Search size={16} strokeWidth={1.75} />
                <span>Search</span>
              </>
            )}
          </button>
        </div>
      </form>

      {/* Subtle 2px top progress bar during search */}
      <div className="h-[2px] w-full shrink-0 bg-app-bg">
        {isSearching && <div className="h-full w-full bg-status-downloading" />}
      </div>

      {/* Subtle audio mode hint when browsing YT Music while in Video mode */}
      {isMusicSource && configMode !== "audio" && (
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-app-border bg-app-surface px-3 py-1.5 text-xs text-ink-secondary">
          <span>Browsing YouTube Music — queue mode is currently Video.</span>
          <button
            type="button"
            onClick={() => void updateConfig({ mode: "audio" })}
            className="shrink-0 rounded border border-app-border bg-app-bg px-2 py-0.5 text-xs font-medium text-ink-primary hover:bg-app-hover"
          >
            Switch to Audio (MP3)
          </button>
        </div>
      )}

      {/* Results List */}
      <div
        className={`flex-1 overflow-y-auto bg-app-bg ${
          isMobile ? "pb-20" : ""
        }`}
      >
        {isSearching && searchResults.length === 0 && (
          <div className="flex h-full items-center justify-center px-4">
            <p className="text-xs text-ink-secondary">Searching...</p>
          </div>
        )}

        {!isSearching && searchError && (
          <div className="flex h-full items-center justify-center px-4">
            <p className="text-xs text-status-error">{searchError}</p>
          </div>
        )}

        {!isSearching && !searchError && searchResults.length === 0 && (
          <div className="flex h-full items-center justify-center px-4">
            <p className="text-center text-xs text-ink-secondary">
              Search YouTube or YouTube Music above, or paste a link to add it directly.
            </p>
          </div>
        )}

        {searchResults.length > 0 && (
          <div className="divide-y divide-app-border">
            {searchResults.map((result, index) => {
              const inQueue = queuedVideoIds.has(result.videoId);
              const isHighlighted = !isMobile && index === highlightedIndex;
              const isSquare = result.source === "youtube_music";

              return (
                <div
                  key={`${result.source}:${result.videoId}`}
                  ref={(el) => {
                    rowRefs.current[index] = el;
                  }}
                  onMouseEnter={() => !isMobile && setHighlightedIndex(index)}
                  className={`flex items-center gap-3 px-3 py-2 ${
                    isHighlighted ? "bg-app-hover" : "bg-app-bg hover:bg-app-hover"
                  }`}
                >
                  {/* Thumbnail: 80x45 (16:9) for YouTube, 44x44 (1:1) for YT Music */}
                  <div
                    className={`shrink-0 overflow-hidden rounded border border-app-border bg-app-surface ${
                      isSquare ? "h-11 w-11" : "h-[45px] w-20"
                    }`}
                  >
                    {result.thumbnailUrl ? (
                      <img
                        src={result.thumbnailUrl}
                        alt=""
                        loading="lazy"
                        className="h-full w-full object-cover"
                      />
                    ) : null}
                  </div>

                  {/* Title & Channel / Artist */}
                  <div className="min-w-0 flex-1">
                    <div
                      className="truncate text-xs font-medium text-ink-primary"
                      title={result.title}
                    >
                      {result.title}
                    </div>
                    <div className="mt-0.5 flex items-center gap-2 text-[11px] text-ink-secondary">
                      <span className="truncate">{result.channel}</span>
                      {isMobile && result.durationText && (
                        <span className="shrink-0 font-mono tabular-nums text-ink-secondary">
                          {result.durationText}
                        </span>
                      )}
                    </div>
                  </div>

                  {/* Monospace duration (Desktop column) */}
                  {!isMobile && (
                    <div className="w-14 shrink-0 text-right font-mono text-xs text-ink-secondary tabular-nums">
                      {result.durationText || "--:--"}
                    </div>
                  )}

                  {/* Instant + Add / ✓ In Queue button */}
                  <div className="flex shrink-0 items-center gap-1.5">
                    {isSquare && configMode !== "audio" && !inQueue && !isMobile && (
                      <button
                        type="button"
                        onClick={() => handleAdd(result, true)}
                        title="Add to queue and switch to Audio (MP3)"
                        className="inline-flex h-7 items-center gap-1 rounded border border-app-border bg-app-surface px-2 text-[11px] font-medium text-ink-secondary hover:bg-app-hover hover:text-ink-primary"
                      >
                        <Music size={14} strokeWidth={1.75} />
                        <span>MP3</span>
                      </button>
                    )}

                    <button
                      type="button"
                      disabled={inQueue}
                      onClick={() => handleAdd(result, false)}
                      className={`inline-flex items-center justify-center gap-1.5 rounded border font-medium ${
                        isMobile
                          ? "min-h-[48px] min-w-[88px] px-3 text-xs"
                          : "h-7 min-w-[86px] px-2.5 text-xs"
                      } ${
                        inQueue
                          ? "border-app-border bg-app-surface text-status-done cursor-default"
                          : "border-app-border bg-app-surface text-ink-primary hover:bg-app-bg active:bg-app-hover"
                      }`}
                    >
                      {inQueue ? (
                        <>
                          <Check size={16} strokeWidth={1.75} />
                          <span>In Queue</span>
                        </>
                      ) : (
                        <>
                          <Plus size={16} strokeWidth={1.75} />
                          <span>Add</span>
                        </>
                      )}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </section>
  );
}
