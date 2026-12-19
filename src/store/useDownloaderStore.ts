import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { downloadDir } from "@tauri-apps/api/path";
import { load, type Store } from "@tauri-apps/plugin-store";
import {
  DEFAULT_CONFIG,
  EVENT_DOWNLOAD_PROGRESS,
  EVENT_SHARED_URL_RECEIVED,
  type GlobalConfig,
  type ItemStatus,
  type ProgressPayload,
  type QueueItem,
  type SearchResult,
  type SearchSource,
  type SharedUrlPayload,
} from "../types/media";

const SETTINGS_FILE = "settings.json";
const CONFIG_STORE_KEY = "globalConfig";

const ACTIVE_STATUSES: ReadonlySet<ItemStatus> = new Set([
  "downloading_video",
  "downloading_audio",
  "merging",
]);

const YOUTUBE_URL_PATTERNS: readonly RegExp[] = [
  /^https?:\/\/(?:www\.|m\.)?youtube\.com\/watch\?(?:[^#]*&)?v=[\w-]{11}/i,
  /^https?:\/\/youtu\.be\/[\w-]{11}/i,
  /^https?:\/\/(?:www\.|m\.)?youtube\.com\/shorts\/[\w-]{11}/i,
  /^https?:\/\/music\.youtube\.com\/watch\?(?:[^#]*&)?v=[\w-]{11}/i,
];

export function extractFirstUrl(raw: string): string {
  const trimmed = raw.trim();
  const match = trimmed.match(/https?:\/\/\S+/i);
  return match ? match[0] : trimmed;
}

export function isValidYouTubeUrl(url: string): boolean {
  const candidate = url.trim();
  return YOUTUBE_URL_PATTERNS.some((pattern) => pattern.test(candidate));
}

function normalizeUrlForDedup(url: string): string {
  try {
    const parsed = new URL(url.trim());
    const host = parsed.hostname.replace(/^(www\.|m\.)/i, "").toLowerCase();
    if (host === "youtu.be") {
      const videoId = parsed.pathname.split("/").filter(Boolean)[0];
      if (videoId) return `yt:${videoId}`;
    }
    if (host === "youtube.com" || host === "music.youtube.com") {
      if (parsed.pathname.startsWith("/shorts/")) {
        const videoId = parsed.pathname.split("/").filter(Boolean)[1];
        if (videoId) return `yt:${videoId}`;
      }
      const v = parsed.searchParams.get("v");
      if (v) return `yt:${v}`;
    }
    return parsed.href;
  } catch {
    return url.trim();
  }
}

function generateTempId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `tmp-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

let settingsStorePromise: Promise<Store | null> | null = null;

async function getSettingsStore(): Promise<Store | null> {
  if (!settingsStorePromise) {
    settingsStorePromise = load(SETTINGS_FILE, { autoSave: true }).catch(
      () => null
    );
  }
  return settingsStorePromise;
}

export type ActiveView = "search" | "queue";

export interface DownloaderState {
  queue: QueueItem[];
  config: GlobalConfig;
  isRunning: boolean;
  isConfigLoaded: boolean;
  warningMessage: string | null;

  // Built-in search state
  activeView: ActiveView;
  splitView: boolean;
  searchQuery: string;
  searchSource: SearchSource;
  searchResults: SearchResult[];
  isSearching: boolean;
  searchError: string | null;

  initConfig: (isMobile: boolean) => Promise<void>;
  initListeners: () => Promise<UnlistenFn>;
  updateConfig: (patch: Partial<GlobalConfig>) => Promise<void>;
  clearWarning: () => void;

  setActiveView: (view: ActiveView) => void;
  setSplitView: (enabled: boolean) => void;
  setSearchQuery: (query: string) => void;
  setSearchSource: (source: SearchSource) => void;
  runSearch: (overrideQuery?: string, overrideSource?: SearchSource) => Promise<void>;
  addFromSearchResult: (result: SearchResult, forceAudioMode?: boolean) => boolean;

  addUrl: (rawInput: string) => Promise<boolean>;
  startAll: () => Promise<void>;
  retryItem: (id: string) => Promise<void>;
  cancelItem: (id: string) => Promise<void>;
  cancelAll: () => Promise<void>;
  removeItem: (id: string) => Promise<void>;
  clearDone: () => void;
  openOutputDir: (path?: string) => Promise<void>;
  applyProgress: (payload: ProgressPayload) => void;
}

export const useDownloaderStore = create<DownloaderState>((set, get) => ({
  queue: [],
  config: { ...DEFAULT_CONFIG },
  isRunning: false,
  isConfigLoaded: false,
  warningMessage: null,

  activeView: "search",
  splitView: false,
  searchQuery: "",
  searchSource: "youtube",
  searchResults: [],
  isSearching: false,
  searchError: null,

  clearWarning: () => set({ warningMessage: null }),

  setActiveView: (view: ActiveView) => set({ activeView: view }),

  setSplitView: (enabled: boolean) => set({ splitView: enabled }),

  setSearchQuery: (query: string) => set({ searchQuery: query }),

  setSearchSource: (source: SearchSource) => {
    set({ searchSource: source });
    const query = get().searchQuery.trim();
    if (query && !isValidYouTubeUrl(query)) {
      void get().runSearch(query, source);
    }
  },

  runSearch: async (overrideQuery?: string, overrideSource?: SearchSource) => {
    const query = (overrideQuery ?? get().searchQuery).trim();
    const source = overrideSource ?? get().searchSource;

    if (!query) {
      set({ searchResults: [], searchError: null, isSearching: false });
      return;
    }

    // If the user pasted a direct YouTube URL, add it immediately to the queue
    const extracted = extractFirstUrl(query);
    if (isValidYouTubeUrl(extracted)) {
      const added = await get().addUrl(extracted);
      if (added) {
        set({ searchQuery: "", searchError: null });
      }
      return;
    }

    set({ isSearching: true, searchError: null });

    try {
      const results = await invoke<SearchResult[]>("search_media", {
        query,
        source,
        limit: 15,
      });
      // Ignore stale responses if the user switched source/query mid-flight
      if (
        get().searchQuery.trim() === query &&
        get().searchSource === source
      ) {
        set({ searchResults: results, isSearching: false, searchError: null });
      }
    } catch (err) {
      const message =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Search failed";
      set({ isSearching: false, searchError: message });
    }
  },

  addFromSearchResult: (result: SearchResult, forceAudioMode?: boolean) => {
    const normalized = normalizeUrlForDedup(result.url);
    const existing = get().queue.find(
      (item) =>
        item.status !== "done" &&
        item.status !== "cancelled" &&
        normalizeUrlForDedup(item.url) === normalized
    );

    if (existing) {
      return false;
    }

    const newItem: QueueItem = {
      id: generateTempId(),
      url: result.url,
      title: result.title,
      channel: result.channel,
      durationSec: result.durationSec,
      thumbnailUrl: result.thumbnailUrl,
      status: "queued",
      progress: 0,
      speedText: "",
      etaText: "",
      fileSizeText: "",
    };

    set((state) => ({
      warningMessage: null,
      queue: [...state.queue, newItem],
    }));

    if (forceAudioMode && get().config.mode !== "audio") {
      void get().updateConfig({ mode: "audio" });
    }

    return true;
  },

  initConfig: async (isMobile: boolean) => {
    const store = await getSettingsStore();
    let saved: Partial<GlobalConfig> | undefined;

    if (store) {
      try {
        saved = await store.get<Partial<GlobalConfig>>(CONFIG_STORE_KEY);
      } catch {
        saved = undefined;
      }
    }

    let defaultOutputDir = saved?.outputDir ?? "";
    if (!defaultOutputDir && !isMobile) {
      try {
        const backendDefault = await invoke<string>("get_default_output_dir");
        defaultOutputDir = backendDefault || (await downloadDir());
      } catch {
        try {
          defaultOutputDir = await downloadDir();
        } catch {
          defaultOutputDir = "";
        }
      }
    }

    const merged: GlobalConfig = {
      ...DEFAULT_CONFIG,
      maxConcurrent: isMobile ? 1 : 2,
      ...saved,
      outputDir: defaultOutputDir,
    };

    set({ config: merged, isConfigLoaded: true });

    if (store && !saved?.outputDir && defaultOutputDir) {
      try {
        await store.set(CONFIG_STORE_KEY, merged);
      } catch {
        // Non-fatal persistence error
      }
    }
  },

  updateConfig: async (patch: Partial<GlobalConfig>) => {
    const nextConfig: GlobalConfig = {
      ...get().config,
      ...patch,
    };
    set({ config: nextConfig });

    const store = await getSettingsStore();
    if (store) {
      try {
        await store.set(CONFIG_STORE_KEY, nextConfig);
      } catch {
        // Non-fatal persistence error
      }
    }
  },

  initListeners: async () => {
    const unlistenFns: UnlistenFn[] = [];

    try {
      const unlistenProgress = await listen<ProgressPayload>(
        EVENT_DOWNLOAD_PROGRESS,
        (event) => {
          get().applyProgress(event.payload);
        }
      );
      unlistenFns.push(unlistenProgress);

      const unlistenShare = await listen<SharedUrlPayload>(
        EVENT_SHARED_URL_RECEIVED,
        (event) => {
          if (event.payload?.url) {
            void get().addUrl(event.payload.url);
          }
        }
      );
      unlistenFns.push(unlistenShare);
    } catch {
      // Running outside Tauri webview (e.g. plain browser preview)
    }

    return () => {
      for (const unlisten of unlistenFns) {
        unlisten();
      }
    };
  },

  addUrl: async (rawInput: string) => {
    const url = extractFirstUrl(rawInput);
    if (!url) {
      set({ warningMessage: "Enter a YouTube URL first." });
      return false;
    }

    if (!isValidYouTubeUrl(url)) {
      set({
        warningMessage:
          "Unsupported URL. Paste a YouTube, Shorts, youtu.be, or YouTube Music link.",
      });
      return false;
    }

    const normalized = normalizeUrlForDedup(url);
    const existing = get().queue.find(
      (item) =>
        item.status !== "done" &&
        item.status !== "cancelled" &&
        normalizeUrlForDedup(item.url) === normalized
    );

    if (existing) {
      set({ warningMessage: "This URL is already in the active queue." });
      return false;
    }

    const placeholderId = generateTempId();
    const placeholder: QueueItem = {
      id: placeholderId,
      url,
      title: url,
      channel: "Fetching metadata...",
      durationSec: 0,
      thumbnailUrl: "",
      status: "fetching_meta",
      progress: 0,
      speedText: "",
      etaText: "",
      fileSizeText: "",
    };

    set((state) => ({
      warningMessage: null,
      queue: [...state.queue, placeholder],
    }));

    try {
      const resolved = await invoke<QueueItem>("fetch_metadata", { url });
      set((state) => ({
        queue: state.queue.map((item) =>
          item.id === placeholderId
            ? {
                ...resolved,
                status: "queued",
                progress: 0,
              }
            : item
        ),
      }));
      return true;
    } catch (err) {
      const errorMessage =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Metadata fetch failed";

      set((state) => ({
        queue: state.queue.map((item) =>
          item.id === placeholderId
            ? {
                ...item,
                channel: "",
                status: "error",
                errorMessage,
              }
            : item
        ),
      }));
      return false;
    }
  },

  startAll: async () => {
    const { queue, config } = get();
    const queuedItems = queue.filter((item) => item.status === "queued");
    if (queuedItems.length === 0) {
      return;
    }

    set({ isRunning: true, warningMessage: null });

    try {
      await invoke("start_queue", {
        items: queuedItems,
        config,
      });
    } catch (err) {
      const message =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Failed to start download queue";

      set({
        isRunning: false,
        warningMessage: message,
      });
    }
  },

  retryItem: async (id: string) => {
    const item = get().queue.find((entry) => entry.id === id);
    if (!item) return;

    // If metadata fetch originally failed, re-fetch metadata first
    if (item.durationSec === 0 && !item.thumbnailUrl) {
      set((state) => ({
        queue: state.queue.map((entry) =>
          entry.id === id
            ? {
                ...entry,
                status: "fetching_meta",
                channel: "Fetching metadata...",
                errorMessage: undefined,
                progress: 0,
              }
            : entry
        ),
      }));

      try {
        const resolved = await invoke<QueueItem>("fetch_metadata", {
          url: item.url,
        });
        set((state) => ({
          queue: state.queue.map((entry) =>
            entry.id === id
              ? { ...resolved, id, status: "queued", progress: 0 }
              : entry
          ),
        }));
      } catch (err) {
        const errorMessage =
          typeof err === "string"
            ? err
            : err instanceof Error
              ? err.message
              : "Metadata fetch failed";
        set((state) => ({
          queue: state.queue.map((entry) =>
            entry.id === id
              ? { ...entry, channel: "", status: "error", errorMessage }
              : entry
          ),
        }));
      }
      return;
    }

    const resetItem: QueueItem = {
      ...item,
      status: "queued",
      progress: 0,
      speedText: "",
      etaText: "",
      fileSizeText: "",
      errorMessage: undefined,
    };

    set((state) => ({
      isRunning: true,
      warningMessage: null,
      queue: state.queue.map((entry) => (entry.id === id ? resetItem : entry)),
    }));

    try {
      await invoke("start_queue", {
        items: [resetItem],
        config: get().config,
      });
    } catch (err) {
      const errorMessage =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Retry failed";
      set((state) => ({
        queue: state.queue.map((entry) =>
          entry.id === id
            ? { ...entry, status: "error", errorMessage }
            : entry
        ),
      }));
    }
  },

  cancelItem: async (id: string) => {
    try {
      await invoke("cancel_item", { id });
    } catch {
      // Proceed to mark cancelled locally even if backend already exited
    }

    set((state) => {
      const nextQueue = state.queue.map((item) =>
        item.id === id
          ? {
              ...item,
              status: "cancelled" as const,
              speedText: "",
              etaText: "",
            }
          : item
      );
      const stillActive = nextQueue.some((item) =>
        ACTIVE_STATUSES.has(item.status)
      );
      return {
        queue: nextQueue,
        isRunning: stillActive,
      };
    });
  },

  cancelAll: async () => {
    try {
      await invoke("cancel_all");
    } catch {
      // Proceed to update UI state
    }

    set((state) => ({
      isRunning: false,
      queue: state.queue.map((item) =>
        ACTIVE_STATUSES.has(item.status) || item.status === "queued"
          ? {
              ...item,
              status: "cancelled" as const,
              speedText: "",
              etaText: "",
            }
          : item
      ),
    }));
  },

  removeItem: async (id: string) => {
    const target = get().queue.find((item) => item.id === id);
    if (target && ACTIVE_STATUSES.has(target.status)) {
      await get().cancelItem(id);
    }

    set((state) => {
      const nextQueue = state.queue.filter((item) => item.id !== id);
      const stillActive = nextQueue.some((item) =>
        ACTIVE_STATUSES.has(item.status)
      );
      return {
        queue: nextQueue,
        isRunning: stillActive,
      };
    });
  },

  clearDone: () => {
    set((state) => ({
      queue: state.queue.filter((item) => item.status !== "done"),
    }));
  },

  openOutputDir: async (path?: string) => {
    const target = path ?? get().config.outputDir;
    if (!target) return;

    try {
      await invoke("open_output_dir", { path: target });
    } catch (err) {
      const message =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Could not open output folder";
      set({ warningMessage: message });
    }
  },

  applyProgress: (payload: ProgressPayload) => {
    set((state) => {
      const nextQueue = state.queue.map((item) => {
        if (item.id !== payload.id) return item;
        return {
          ...item,
          status: payload.status,
          progress: payload.progress,
          speedText: payload.speedText,
          etaText: payload.etaText,
          fileSizeText: payload.fileSizeText || item.fileSizeText,
          errorMessage: payload.errorMessage,
          outputPath: payload.outputPath ?? item.outputPath,
        };
      });

      const hasRunningOrPending = nextQueue.some(
        (item) => ACTIVE_STATUSES.has(item.status) || item.status === "queued"
      );

      return {
        queue: nextQueue,
        isRunning: state.isRunning && hasRunningOrPending,
      };
    });
  },
}));
