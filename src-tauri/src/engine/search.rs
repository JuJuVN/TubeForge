use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::{json, Value};

use crate::models::{SearchResult, SearchSource};

const CACHE_CAPACITY: usize = 20;
const CACHE_TTL: Duration = Duration::from_secs(5 * 60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

const YT_SEARCH_ENDPOINT: &str = "https://www.youtube.com/youtubei/v1/search?prettyPrint=false";
const YTM_SEARCH_ENDPOINT: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CacheKey {
    query: String,
    source: SearchSource,
    limit: u8,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    key: CacheKey,
    inserted_at: Instant,
    results: Vec<SearchResult>,
}

struct SearchCache {
    entries: VecDeque<CacheEntry>,
}

impl SearchCache {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(CACHE_CAPACITY),
        }
    }

    fn get(&mut self, key: &CacheKey) -> Option<Vec<SearchResult>> {
        let now = Instant::now();
        // Purge expired entries
        self.entries
            .retain(|entry| now.duration_since(entry.inserted_at) < CACHE_TTL);

        let pos = self.entries.iter().position(|entry| &entry.key == key)?;
        let entry = self.entries.remove(pos)?;
        let results = entry.results.clone();
        self.entries.push_back(entry);
        Some(results)
    }

    fn insert(&mut self, key: CacheKey, results: Vec<SearchResult>) {
        if let Some(pos) = self.entries.iter().position(|entry| entry.key == key) {
            self.entries.remove(pos);
        }
        if self.entries.len() >= CACHE_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(CacheEntry {
            key,
            inserted_at: Instant::now(),
            results,
        });
    }
}

pub struct SearchEngine {
    client: Client,
    cache: Mutex<SearchCache>,
}

impl SearchEngine {
    pub fn new() -> Self {
        let client = Client::builder()
            .timeout(HTTP_TIMEOUT)
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            client,
            cache: Mutex::new(SearchCache::new()),
        }
    }

    pub async fn search(
        &self,
        query: String,
        source: SearchSource,
        limit: u8,
    ) -> Result<Vec<SearchResult>, String> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let effective_limit = limit.clamp(1, 30);
        let key = CacheKey {
            query: trimmed.to_lowercase(),
            source,
            limit: effective_limit,
        };

        // 0ms in-memory cache hit
        if let Some(cached) = self.cache.lock().unwrap().get(&key) {
            return Ok(cached);
        }

        let primary_result = match source {
            SearchSource::Youtube => self.search_youtube_innertube(trimmed, effective_limit).await,
            SearchSource::YoutubeMusic => {
                self.search_ytmusic_innertube(trimmed, effective_limit).await
            }
        };

        let results = match primary_result {
            Ok(list) if !list.is_empty() => list,
            primary_err => {
                // Fallback to yt-dlp flat-playlist search only if InnerTube fails or yields unexpected empty schema
                #[cfg(not(mobile))]
                {
                    match self.search_ytdlp_fallback(trimmed, source, effective_limit).await {
                        Ok(fallback_list) if !fallback_list.is_empty() => fallback_list,
                        Ok(_) => primary_err.unwrap_or_default(),
                        Err(fallback_err) => {
                            if let Err(err) = primary_err {
                                return Err(format!("{err} (fallback failed: {fallback_err})"));
                            }
                            return Err(fallback_err);
                        }
                    }
                }
                #[cfg(mobile)]
                {
                    primary_err?
                }
            }
        };

        if !results.is_empty() {
            self.cache.lock().unwrap().insert(key, results.clone());
        }

        Ok(results)
    }

    async fn search_youtube_innertube(
        &self,
        query: &str,
        limit: u8,
    ) -> Result<Vec<SearchResult>, String> {
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20241120.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            },
            "query": query,
            "params": "EgIQAQ%3D%3D"
        });

        let response = self
            .client
            .post(YT_SEARCH_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Origin", "https://www.youtube.com")
            .header("Referer", "https://www.youtube.com/")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("YouTube search request failed: {e}"))?;

        if !response.status().is_success() {
            return Err(format!("YouTube search returned HTTP {}", response.status()));
        }

        let payload: Value = response
            .json()
            .await
            .map_err(|e| format!("Invalid YouTube search JSON: {e}"))?;

        Ok(parse_youtube_innertube_json(&payload, limit as usize))
    }

    async fn search_ytmusic_innertube(
        &self,
        query: &str,
        limit: u8,
    ) -> Result<Vec<SearchResult>, String> {
        // First request: Songs filter ("EgWKAQIIAWoMEAMQBBAJEAoQBRAV")
        let songs = self
            .post_ytmusic(query, Some("EgWKAQIIAWoMEAMQBBAJEAoQBRAV"), limit as usize)
            .await?;
        if !songs.is_empty() {
            return Ok(songs);
        }

        // Unfiltered fallback (returns Top Result + Songs + Videos)
        self.post_ytmusic(query, None, limit as usize).await
    }

    async fn post_ytmusic(
        &self,
        query: &str,
        params: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchResult>, String> {
        let mut body = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20241118.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            },
            "query": query
        });

        if let Some(p) = params {
            body["params"] = json!(p);
        }

        let response = self
            .client
            .post(YTM_SEARCH_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", "1.20241118.01.00")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("YouTube Music search request failed: {e}"))?;

        if !response.status().is_success() {
            return Err(format!(
                "YouTube Music search returned HTTP {}",
                response.status()
            ));
        }

        let payload: Value = response
            .json()
            .await
            .map_err(|e| format!("Invalid YouTube Music search JSON: {e}"))?;

        Ok(parse_ytmusic_innertube_json(&payload, limit))
    }

    #[cfg(not(mobile))]
    async fn search_ytdlp_fallback(
        &self,
        query: &str,
        source: SearchSource,
        limit: u8,
    ) -> Result<Vec<SearchResult>, String> {
        use std::process::Stdio;
        use tokio::process::Command;
        use tokio::time::timeout;

        let ytdlp = crate::engine::desktop::resolve_sidecar_binary("yt-dlp");
        let search_expr = format!("ytsearch{limit}:{query}");

        let mut cmd = Command::new(&ytdlp);
        cmd.args([
            "--flat-playlist",
            "--dump-json",
            "--no-warnings",
            &search_expr,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let output = timeout(Duration::from_secs(15), cmd.output())
            .await
            .map_err(|_| "Fallback search timed out".to_string())?
            .map_err(|e| format!("Failed to spawn yt-dlp fallback: {e}"))?;

        if !output.status.success() {
            return Err("yt-dlp fallback search failed".to_string());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut results = Vec::new();
        let mut seen = HashSet::new();

        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let Some(video_id) = v.get("id").and_then(Value::as_str) else {
                continue;
            };
            if !seen.insert(video_id.to_string()) {
                continue;
            }

            let title = v
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled")
                .to_string();
            let channel = v
                .get("channel")
                .or_else(|| v.get("uploader"))
                .and_then(Value::as_str)
                .unwrap_or("Unknown")
                .to_string();
            let duration_sec = v
                .get("duration")
                .and_then(Value::as_f64)
                .map(|d| d.max(0.0).round() as u64)
                .unwrap_or(0);
            let duration_text = format_duration_sec(duration_sec);
            let thumbnail_url = v
                .get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|arr| arr.last())
                .and_then(|t| t.get("url"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

            results.push(SearchResult {
                video_id: video_id.to_string(),
                url: format!("https://www.youtube.com/watch?v={video_id}"),
                title,
                channel,
                duration_text,
                duration_sec,
                thumbnail_url,
                source,
            });
            if results.len() >= limit as usize {
                break;
            }
        }

        Ok(results)
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn extract_text(node: &Value) -> Option<String> {
    if let Some(simple) = node.get("simpleText").and_then(Value::as_str) {
        let s = simple.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(runs) = node.get("runs").and_then(Value::as_array) {
        let joined: String = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .collect();
        let s = joined.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    None
}

pub fn parse_duration_to_secs(text: &str) -> u64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return 0;
    }
    let mut total: u64 = 0;
    for part in parts {
        let Ok(n) = part.trim().parse::<u64>() else {
            return 0;
        };
        total = total * 60 + n;
    }
    total
}

fn is_duration_token(text: &str) -> bool {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
}

fn format_duration_sec(sec: u64) -> String {
    if sec == 0 {
        return String::new();
    }
    let hrs = sec / 3600;
    let mins = (sec % 3600) / 60;
    let secs = sec % 60;
    if hrs > 0 {
        format!("{hrs}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

fn pick_best_thumbnail(node: &Value) -> Option<String> {
    let thumbs = node.get("thumbnails").and_then(Value::as_array)?;
    thumbs
        .last()
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(|u| {
            if u.starts_with("//") {
                format!("https:{u}")
            } else {
                u.to_string()
            }
        })
}

pub fn parse_youtube_innertube_json(root: &Value, limit: usize) -> Vec<SearchResult> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    collect_youtube_renderers(root, limit, &mut seen, &mut results);
    results
}

fn collect_youtube_renderers(
    node: &Value,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<SearchResult>,
) {
    if out.len() >= limit {
        return;
    }

    match node {
        Value::Object(map) => {
            if let Some(vr) = map.get("videoRenderer") {
                if let Some(item) = parse_video_renderer(vr) {
                    if seen.insert(item.video_id.clone()) {
                        out.push(item);
                        if out.len() >= limit {
                            return;
                        }
                    }
                }
            }
            for value in map.values() {
                collect_youtube_renderers(value, limit, seen, out);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Array(arr) => {
            for value in arr {
                collect_youtube_renderers(value, limit, seen, out);
                if out.len() >= limit {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn parse_video_renderer(vr: &Value) -> Option<SearchResult> {
    let video_id = vr.get("videoId").and_then(Value::as_str)?.trim().to_string();
    if video_id.is_empty() {
        return None;
    }

    let title = vr.get("title").and_then(extract_text)?;
    let channel = vr
        .get("ownerText")
        .and_then(extract_text)
        .or_else(|| vr.get("longBylineText").and_then(extract_text))
        .or_else(|| vr.get("shortBylineText").and_then(extract_text))
        .unwrap_or_else(|| "Unknown channel".to_string());

    let duration_text = vr
        .get("lengthText")
        .and_then(extract_text)
        .unwrap_or_default();
    let duration_sec = parse_duration_to_secs(&duration_text);

    let thumbnail_url = vr
        .get("thumbnail")
        .and_then(pick_best_thumbnail)
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

    Some(SearchResult {
        url: format!("https://www.youtube.com/watch?v={video_id}"),
        video_id,
        title,
        channel,
        duration_text,
        duration_sec,
        thumbnail_url,
        source: SearchSource::Youtube,
    })
}

pub fn parse_ytmusic_innertube_json(root: &Value, limit: usize) -> Vec<SearchResult> {
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    collect_ytmusic_renderers(root, limit, &mut seen, &mut results);
    results
}

fn collect_ytmusic_renderers(
    node: &Value,
    limit: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<SearchResult>,
) {
    if out.len() >= limit {
        return;
    }

    match node {
        Value::Object(map) => {
            if let Some(item_node) = map.get("musicResponsiveListItemRenderer") {
                if let Some(item) = parse_ytmusic_list_item(item_node) {
                    if seen.insert(item.video_id.clone()) {
                        out.push(item);
                        if out.len() >= limit {
                            return;
                        }
                    }
                }
            }
            for value in map.values() {
                collect_ytmusic_renderers(value, limit, seen, out);
                if out.len() >= limit {
                    return;
                }
            }
        }
        Value::Array(arr) => {
            for value in arr {
                collect_ytmusic_renderers(value, limit, seen, out);
                if out.len() >= limit {
                    return;
                }
            }
        }
        _ => {}
    }
}

fn extract_ytmusic_video_id(item: &Value) -> Option<String> {
    // 1. playlistItemData.videoId
    if let Some(id) = item
        .pointer("/playlistItemData/videoId")
        .and_then(Value::as_str)
    {
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }

    // 2. overlay play button watchEndpoint.videoId
    if let Some(id) = item
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId")
        .and_then(Value::as_str)
    {
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }

    // 3. flexColumns[0] title run navigationEndpoint.watchEndpoint.videoId
    if let Some(id) = item
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId")
        .and_then(Value::as_str)
    {
        if !id.is_empty() {
            return Some(id.to_string());
        }
    }

    None
}

fn parse_ytmusic_list_item(item: &Value) -> Option<SearchResult> {
    let video_id = extract_ytmusic_video_id(item)?;

    let flex_columns = item.get("flexColumns").and_then(Value::as_array)?;
    let title = flex_columns
        .first()
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|r| r.get("text"))
        .and_then(extract_text)?;

    let mut channel = String::new();
    let mut duration_text = String::new();

    if let Some(runs) = flex_columns
        .get(1)
        .and_then(|c| c.get("musicResponsiveListItemFlexColumnRenderer"))
        .and_then(|r| r.get("text"))
        .and_then(|t| t.get("runs"))
        .and_then(Value::as_array)
    {
        for run in runs {
            let Some(text) = run.get("text").and_then(Value::as_str) else {
                continue;
            };
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed == "•" || trimmed == "·" || trimmed == "," || trimmed == "&" {
                continue;
            }
            if is_duration_token(trimmed) {
                duration_text = trimmed.to_string();
                continue;
            }
            let lower = trimmed.to_lowercase();
            if matches!(
                lower.as_str(),
                "song" | "video" | "album" | "single" | "ep" | "podcast" | "episode"
            ) || lower.ends_with("plays")
                || lower.ends_with("views")
            {
                continue;
            }
            if channel.is_empty() {
                channel = trimmed.to_string();
            }
        }
    }

    if channel.is_empty() {
        channel = "Unknown artist".to_string();
    }

    let duration_sec = parse_duration_to_secs(&duration_text);

    let thumbnail_url = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail")
        .and_then(pick_best_thumbnail)
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

    Some(SearchResult {
        url: format!("https://www.youtube.com/watch?v={video_id}"),
        video_id,
        title,
        channel,
        duration_text,
        duration_sec,
        thumbnail_url,
        source: SearchSource::YoutubeMusic,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations_accurately() {
        assert_eq!(parse_duration_to_secs("3:45"), 225);
        assert_eq!(parse_duration_to_secs("03:45"), 225);
        assert_eq!(parse_duration_to_secs("1:02:03"), 3723);
        assert_eq!(parse_duration_to_secs("LIVE"), 0);
    }

    #[test]
    fn parses_youtube_innertube_video_renderer() {
        let sample = json!({
            "contents": {
                "twoColumnSearchResultsRenderer": {
                    "primaryContents": {
                        "sectionListRenderer": {
                            "contents": [{
                                "itemSectionRenderer": {
                                    "contents": [{
                                        "videoRenderer": {
                                            "videoId": "dQw4w9WgXcQ",
                                            "title": { "runs": [{ "text": "Test 4K Video" }] },
                                            "ownerText": { "runs": [{ "text": "Demo Channel" }] },
                                            "lengthText": { "simpleText": "04:12" },
                                            "thumbnail": {
                                                "thumbnails": [
                                                    { "url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg" },
                                                    { "url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg" }
                                                ]
                                            }
                                        }
                                    }]
                                }
                            }]
                        }
                    }
                }
            }
        });

        let results = parse_youtube_innertube_json(&sample, 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(results[0].url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(results[0].title, "Test 4K Video");
        assert_eq!(results[0].channel, "Demo Channel");
        assert_eq!(results[0].duration_text, "04:12");
        assert_eq!(results[0].duration_sec, 252);
        assert_eq!(results[0].source, SearchSource::Youtube);
    }

    #[test]
    fn parses_ytmusic_innertube_list_item() {
        let sample = json!({
            "contents": {
                "tabbedSearchResultsRenderer": {
                    "tabs": [{
                        "tabRenderer": {
                            "content": {
                                "sectionListRenderer": {
                                    "contents": [{
                                        "musicShelfRenderer": {
                                            "contents": [{
                                                "musicResponsiveListItemRenderer": {
                                                    "playlistItemData": { "videoId": "abc123XYZ99" },
                                                    "thumbnail": {
                                                        "musicThumbnailRenderer": {
                                                            "thumbnail": {
                                                                "thumbnails": [
                                                                    { "url": "https://lh3.googleusercontent.com/art=w120-h120" }
                                                                ]
                                                            }
                                                        }
                                                    },
                                                    "flexColumns": [
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": { "runs": [{ "text": "Midnight City" }] }
                                                            }
                                                        },
                                                        {
                                                            "musicResponsiveListItemFlexColumnRenderer": {
                                                                "text": {
                                                                    "runs": [
                                                                        { "text": "Song" },
                                                                        { "text": " • " },
                                                                        { "text": "M83" },
                                                                        { "text": " • " },
                                                                        { "text": "Hurry Up, We're Dreaming" },
                                                                        { "text": " • " },
                                                                        { "text": "4:03" }
                                                                    ]
                                                                }
                                                            }
                                                        }
                                                    ]
                                                }
                                            }]
                                        }
                                    }]
                                }
                            }
                        }
                    }]
                }
            }
        });

        let results = parse_ytmusic_innertube_json(&sample, 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].video_id, "abc123XYZ99");
        assert_eq!(results[0].title, "Midnight City");
        assert_eq!(results[0].channel, "M83");
        assert_eq!(results[0].duration_text, "4:03");
        assert_eq!(results[0].duration_sec, 243);
        assert_eq!(results[0].source, SearchSource::YoutubeMusic);
    }

    #[test]
    fn cache_evicts_oldest_past_20_entries() {
        let mut cache = SearchCache::new();
        for i in 0..25u8 {
            let key = CacheKey {
                query: format!("q{i}"),
                source: SearchSource::Youtube,
                limit: 15,
            };
            cache.insert(key, Vec::new());
        }
        assert_eq!(cache.entries.len(), 20);
        assert!(cache
            .get(&CacheKey {
                query: "q0".into(),
                source: SearchSource::Youtube,
                limit: 15
            })
            .is_none());
        assert!(cache
            .get(&CacheKey {
                query: "q24".into(),
                source: SearchSource::Youtube,
                limit: 15
            })
            .is_some());
    }
}
