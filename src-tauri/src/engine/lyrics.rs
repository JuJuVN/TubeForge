use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::{Accessor, ItemKey, TagExt};
use lofty::probe::Probe;
use lofty::tag::{Tag, TagType};
use regex::Regex;
use serde::Deserialize;

const LRCLIB_TIMEOUT: Duration = Duration::from_secs(5);
const LRCLIB_USER_AGENT: &str = "TubeForge/1.0 (https://github.com/JuJuVN/TubeForge)";
const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH_URL: &str = "https://lrclib.net/api/search";
const MAX_DURATION_DIFF_SECS: f64 = 5.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsResult {
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibEntry {
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
    duration: Option<f64>,
}

fn topic_suffix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s*[-–—]\s*Topic\s*$").unwrap())
}

fn vevo_suffix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s*VEVO\s*$").unwrap())
}

fn title_noise_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\s*[\(\[]\s*(official\s+(music\s+|lyric\s+|audio\s+|hd\s+|4k\s+)?(video|audio|visualizer|mv)|music\s+video|lyric\s+video|lyrics?|audio|hd|4k(\s+remaster(ed)?)?|hq|mv)\s*[\)\]]",
        )
        .unwrap()
    })
}

fn artist_title_split_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*(.+?)\s+[-–—]\s+(.+?)\s*$").unwrap())
}

/// Cleans channel / artist noise such as `" - Topic"` and `"VEVO"`.
pub fn clean_artist_name(raw: &str) -> String {
    let s = topic_suffix_regex().replace(raw.trim(), "");
    let s = vevo_suffix_regex().replace(s.trim(), "");
    s.trim().to_string()
}

/// Strips common YouTube suffixes like `(Official Video)`, `(Official Audio)`, `[Lyrics]`, etc.
pub fn clean_track_title(raw: &str) -> String {
    let mut current = raw.trim().to_string();
    loop {
        let next = title_noise_regex().replace_all(&current, "").trim().to_string();
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn looks_like_generic_channel(artist: &str, fallback_channel: &str) -> bool {
    let a = artist.trim();
    if a.is_empty() || a.eq_ignore_ascii_case("unknown") || a.eq_ignore_ascii_case("unknown channel") {
        return true;
    }
    let clean_channel = clean_artist_name(fallback_channel);
    if !clean_channel.is_empty() && a.eq_ignore_ascii_case(&clean_channel) {
        return true;
    }
    let lower = a.to_ascii_lowercase();
    lower.contains("records")
        || lower.contains("music")
        || lower.contains("lyrics")
        || lower.contains("official")
        || lower.contains("channel")
        || lower.ends_with("tv")
}

/// Normalizes Title, Artist, and Album metadata for clean ID3v2.3 / MPRIS display.
pub fn normalize_metadata(
    raw_title: &str,
    raw_artist: &str,
    raw_album: &str,
    fallback_title: &str,
    fallback_channel: &str,
) -> NormalizedMetadata {
    let base_title = if raw_title.trim().is_empty() {
        fallback_title
    } else {
        raw_title
    };
    let mut title = clean_track_title(base_title);

    let base_artist = if raw_artist.trim().is_empty() {
        fallback_channel
    } else {
        raw_artist
    };
    let mut artist = clean_artist_name(base_artist);

    // If title follows "Artist - Track Name" and artist is missing or just a generic uploader,
    // split out the real artist and track name.
    if let Some(caps) = artist_title_split_regex().captures(&title) {
        let left = clean_artist_name(caps.get(1).map(|m| m.as_str()).unwrap_or_default());
        let right = clean_track_title(caps.get(2).map(|m| m.as_str()).unwrap_or_default());
        if !left.is_empty()
            && !right.is_empty()
            && (looks_like_generic_channel(&artist, fallback_channel)
                || artist.eq_ignore_ascii_case(&left))
        {
            artist = left;
            title = right;
        }
    }

    if title.is_empty() {
        title = fallback_title.trim().to_string();
    }
    if artist.is_empty() {
        artist = clean_artist_name(fallback_channel);
    }

    let cleaned_album = raw_album.trim();
    let album = if cleaned_album.is_empty() {
        title.clone()
    } else {
        cleaned_album.to_string()
    };

    NormalizedMetadata {
        title,
        artist,
        album,
    }
}

fn non_empty_trimmed(opt: Option<String>) -> Option<String> {
    opt.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn entry_to_result(entry: LrcLibEntry) -> Option<LyricsResult> {
    let plain_lyrics = non_empty_trimmed(entry.plain_lyrics);
    let synced_lyrics = non_empty_trimmed(entry.synced_lyrics);
    if plain_lyrics.is_none() && synced_lyrics.is_none() {
        None
    } else {
        Some(LyricsResult {
            plain_lyrics,
            synced_lyrics,
        })
    }
}

fn pick_best_search_match(entries: Vec<LrcLibEntry>, duration_sec: u64) -> Option<LyricsResult> {
    let mut candidates: Vec<(f64, bool, LyricsResult)> = entries
        .into_iter()
        .filter_map(|entry| {
            let entry_dur = entry.duration;
            let res = entry_to_result(entry)?;
            let has_synced = res.synced_lyrics.is_some();

            if duration_sec > 0 {
                let dur = entry_dur?;
                let diff = (dur - duration_sec as f64).abs();
                if diff <= MAX_DURATION_DIFF_SECS {
                    Some((diff, has_synced, res))
                } else {
                    None
                }
            } else {
                Some((0.0, has_synced, res))
            }
        })
        .collect();

    // Prefer closest duration; on ties (within 0.5s), prefer entries with synced lyrics
    candidates.sort_by(|a, b| {
        if (a.0 - b.0).abs() <= 0.5 {
            b.1.cmp(&a.1)
                .then_with(|| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        } else {
            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    candidates.into_iter().next().map(|(_, _, res)| res)
}

/// Queries LRCLIB for plain and time-synced lyrics.
/// Never returns an error; timeouts (5s) or missing lyrics simply yield `None`.
pub async fn fetch_lyrics(artist: &str, title: &str, duration_sec: u64) -> Option<LyricsResult> {
    let artist = artist.trim();
    let title = title.trim();
    if title.is_empty() {
        return None;
    }

    let client = reqwest::Client::builder()
        .user_agent(LRCLIB_USER_AGENT)
        .timeout(LRCLIB_TIMEOUT)
        .build()
        .ok()?;

    // 1. Primary exact lookup: /api/get
    if !artist.is_empty() {
        let mut params = vec![
            ("artist_name", artist.to_string()),
            ("track_name", title.to_string()),
        ];
        if duration_sec > 0 {
            params.push(("duration", duration_sec.to_string()));
        }

        if let Ok(resp) = client.get(LRCLIB_GET_URL).query(&params).send().await {
            if resp.status().is_success() {
                if let Ok(entry) = resp.json::<LrcLibEntry>().await {
                    if let Some(result) = entry_to_result(entry) {
                        return Some(result);
                    }
                }
            }
        }
    }

    // 2. Fallback search: /api/search?q=<artist> <title>
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} {title}")
    };

    let resp = client
        .get(LRCLIB_SEARCH_URL)
        .query(&[("q", query)])
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let entries: Vec<LrcLibEntry> = resp.json().await.ok()?;
    pick_best_search_match(entries, duration_sec)
}

/// Reads existing tags from the downloaded audio file, normalizes Title/Artist/Album,
/// optionally fetches & embeds lyrics (and writes a `.lrc` sidecar), and saves cleanly
/// using ID3v2.3 without disturbing the embedded 1:1 cover art.
pub async fn post_process_audio_file(
    audio_path: &Path,
    fallback_title: &str,
    fallback_channel: &str,
    duration_sec: u64,
    fetch_lyrics_enabled: bool,
) {
    if !audio_path.is_file() {
        return;
    }

    // Read existing tags (if any) in a blocking task
    let path_for_read = audio_path.to_path_buf();
    let existing = tokio::task::spawn_blocking(move || -> Option<(String, String, String)> {
        let tagged = Probe::open(&path_for_read).ok()?.read().ok()?;
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
        let title = tag.title().map(|s| s.into_owned()).unwrap_or_default();
        let artist = tag.artist().map(|s| s.into_owned()).unwrap_or_default();
        let album = tag.album().map(|s| s.into_owned()).unwrap_or_default();
        Some((title, artist, album))
    })
    .await
    .ok()
    .flatten();

    let (raw_title, raw_artist, raw_album) = existing.unwrap_or_default();
    let normalized = normalize_metadata(
        &raw_title,
        &raw_artist,
        &raw_album,
        fallback_title,
        fallback_channel,
    );

    // Fetch lyrics from LRCLIB if enabled (non-blocking failure, 5s timeout)
    let lyrics = if fetch_lyrics_enabled {
        fetch_lyrics(&normalized.artist, &normalized.title, duration_sec).await
    } else {
        None
    };

    // Write UTF-8 `.lrc` sidecar file when synced lyrics are found
    if let Some(ref lrc) = lyrics {
        if let Some(ref synced) = lrc.synced_lyrics {
            let lrc_path = audio_path.with_extension("lrc");
            if let Err(err) = tokio::fs::write(&lrc_path, synced.as_bytes()).await {
                eprintln!(
                    "[TubeForge] Could not write sidecar LRC file ({}): {err}",
                    lrc_path.display()
                );
            }
        }
    }

    // Write normalized tags + embedded lyrics into the audio file (preserving 1:1 cover art)
    let path_for_write = audio_path.to_path_buf();
    let embedded_lyrics = lyrics.and_then(|l| l.synced_lyrics.or(l.plain_lyrics));
    let write_result = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let mut tagged = Probe::open(&path_for_write)
            .map_err(|e| format!("open failed: {e}"))?
            .read()
            .map_err(|e| format!("read failed: {e}"))?;

        let primary_type = tagged.primary_tag_type();
        if tagged.primary_tag_mut().is_none() {
            tagged.insert_tag(Tag::new(primary_type));
        }

        if let Some(tag) = tagged.primary_tag_mut() {
            if !normalized.title.is_empty() {
                tag.set_title(normalized.title);
            }
            if !normalized.artist.is_empty() {
                tag.set_artist(normalized.artist.clone());
                if tag.get_string(&ItemKey::AlbumArtist).is_none() {
                    tag.insert_text(ItemKey::AlbumArtist, normalized.artist);
                }
            }
            if !normalized.album.is_empty() {
                tag.set_album(normalized.album);
            }
            if let Some(text) = embedded_lyrics {
                tag.insert_text(ItemKey::Lyrics, text);
            }

            let write_opts = if tag.tag_type() == TagType::Id3v2 {
                WriteOptions::new().use_id3v23(true)
            } else {
                WriteOptions::new()
            };

            tag.save_to_path(&path_for_write, write_opts)
                .map_err(|e| format!("save failed: {e}"))?;
        }

        Ok(())
    })
    .await;

    if let Ok(Err(err)) = write_result {
        eprintln!(
            "[TubeForge] Non-fatal metadata/lyrics post-process warning ({}): {err}",
            audio_path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_topic_and_vevo_artist_suffixes() {
        assert_eq!(clean_artist_name("Daft Punk - Topic"), "Daft Punk");
        assert_eq!(clean_artist_name("AdeleVEVO"), "Adele");
        assert_eq!(clean_artist_name("The Weeknd VEVO"), "The Weeknd");
    }

    #[test]
    fn cleans_youtube_title_noise() {
        assert_eq!(
            clean_track_title("Never Gonna Give You Up (Official Music Video)"),
            "Never Gonna Give You Up"
        );
        assert_eq!(
            clean_track_title("Blinding Lights (Official Audio) [Lyrics]"),
            "Blinding Lights"
        );
    }

    #[test]
    fn splits_artist_and_title_when_artist_is_generic() {
        let meta = normalize_metadata(
            "Rick Astley - Never Gonna Give You Up (Official Music Video)",
            "",
            "",
            "Rick Astley - Never Gonna Give You Up (Official Music Video)",
            "RickAstleyVEVO",
        );
        assert_eq!(meta.artist, "Rick Astley");
        assert_eq!(meta.title, "Never Gonna Give You Up");
        assert_eq!(meta.album, "Never Gonna Give You Up");
    }

    #[test]
    fn preserves_explicit_topic_artist_and_album() {
        let meta = normalize_metadata(
            "Instant Crush",
            "Daft Punk - Topic",
            "Random Access Memories",
            "Instant Crush",
            "Daft Punk - Topic",
        );
        assert_eq!(meta.artist, "Daft Punk");
        assert_eq!(meta.title, "Instant Crush");
        assert_eq!(meta.album, "Random Access Memories");
    }

    #[test]
    fn picks_closest_duration_within_five_seconds() {
        let entries = vec![
            LrcLibEntry {
                plain_lyrics: Some("Too far".into()),
                synced_lyrics: Some("[00:01.00] Too far".into()),
                duration: Some(250.0),
            },
            LrcLibEntry {
                plain_lyrics: Some("Close plain".into()),
                synced_lyrics: None,
                duration: Some(212.0),
            },
            LrcLibEntry {
                plain_lyrics: Some("Close synced".into()),
                synced_lyrics: Some("[00:01.00] Close synced".into()),
                duration: Some(212.2),
            },
        ];

        let picked = pick_best_search_match(entries, 212).expect("expected match");
        assert_eq!(picked.synced_lyrics.as_deref(), Some("[00:01.00] Close synced"));
    }

    #[test]
    fn rejects_matches_outside_five_seconds() {
        let entries = vec![LrcLibEntry {
            plain_lyrics: Some("Far".into()),
            synced_lyrics: None,
            duration: Some(220.0),
        }];
        assert!(pick_best_search_match(entries, 210).is_none());
    }
}
