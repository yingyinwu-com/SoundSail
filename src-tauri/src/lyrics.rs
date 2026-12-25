use std::fs;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use regex::Regex;
use serde_json::Value;

use crate::bili_wbi;
use crate::models::{AppState, LyricCandidate, LyricSearchResult};
use crate::proxy::DEFAULT_USER_AGENT;
use crate::yt_innertube;

pub fn parse_music_meta(raw_title: &str, raw_artist: &str) -> (String, String) {
    let title = raw_title.trim().to_string();
    let mut artist = clean_noise(raw_artist);

    // Prefer quoted song names like 《晴天》 / 「晴天」 / 『晴天』
    let quote_re = Regex::new(r"[《「『]([^》」』]{1,40})[》」』]").unwrap();
    if let Some(cap) = quote_re.captures(&title) {
        let cleaned_et = clean_noise(&cap[1]);
        if !cleaned_et.is_empty() {
            let before_quote = title
                .split(&['《', '「', '『'][..])
                .next()
                .map(clean_noise)
                .unwrap_or_default();
            if !before_quote.is_empty() && before_quote.chars().count() <= 16 {
                artist = before_quote;
            }
            return (cleaned_et, filter_uploader_name(&artist));
        }
    }

    let stripped = clean_noise(&title);
    let dash_re = Regex::new(r"^(.{1,24}?)\s*[-–—]\s*(.{1,48})$").unwrap();
    if let Some(cap) = dash_re.captures(&stripped) {
        let left = cap[1].trim().to_string();
        let right = cap[2].trim().to_string();
        if !left.is_empty() && !right.is_empty() && left.chars().count() <= 18 && !left.contains(' ')
        {
            return (right, filter_uploader_name(&left));
        }
    }

    let final_title = if stripped.is_empty() {
        raw_title.trim().to_string()
    } else {
        stripped
    };
    (final_title, filter_uploader_name(&artist))
}

fn filter_uploader_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let noise_accounts = [
        "official", "vevo", "topic", "搬运", "音乐分享", "歌单", "music", "records",
        "频道", "精选", "电台", "合集", "up主", "youtube", "b站",
    ];
    if noise_accounts.iter().any(|k| lower.contains(k)) && name.chars().count() >= 5 {
        return String::new();
    }
    name.trim().to_string()
}

fn clean_noise(raw: &str) -> String {
    let bracket_re = Regex::new(r"【[^】]*】|\[[^\]]*\]|（[^）]*）|\([^)]*\)").unwrap();
    let mut s = bracket_re.replace_all(raw, " ").to_string();

    let noise_re = Regex::new(
        r"(?i)\b(official\s*m/?v|official\s*audio|official\s*video|lyric\s*video|music\s*video|hi-?res|4k|1080p|60fps|hdr|flac|mv|pv|lyrics?|audio|full\s*ver\.?|hd|topic|vevo|p\d+)\b|完整版|纯享版?|高清|无损|歌词版|字幕版?|现场版|翻唱|live|中文字幕|双语字幕|动态歌词|循环歌单|纯音乐",
    )
    .unwrap();
    s = noise_re.replace_all(&s, " ").to_string();

    let quote_re = Regex::new(r#"[《》「」『』“”"'|｜/\\]"#).unwrap();
    s = quote_re.replace_all(&s, " ").to_string();

    let ws_re = Regex::new(r"\s+").unwrap();
    ws_re.replace_all(&s, " ").trim().to_string()
}

fn score_candidate(
    target_title: &str,
    target_artist: &str,
    target_dur: Option<f64>,
    cand_title: &str,
    cand_artist: &str,
    cand_dur: Option<f64>,
    is_native_sub: bool,
) -> i32 {
    let mut score = 0;
    let tt = target_title.to_lowercase();
    let ct = cand_title.to_lowercase();
    let ta = target_artist.to_lowercase();
    let ca = cand_artist.to_lowercase();

    if is_native_sub {
        score += 65;
    }
    if !tt.is_empty() && !ct.is_empty() {
        if ct == tt {
            score += 48;
        } else if ct.contains(&tt) || tt.contains(&ct) {
            score += 28;
        }
    }
    if !ta.is_empty() && !ca.is_empty() {
        if ca == ta {
            score += 32;
        } else if ca.contains(&ta) || ta.contains(&ca) {
            score += 20;
        }
    }
    if let (Some(td), Some(cd)) = (target_dur, cand_dur) {
        let diff = (td - cd).abs();
        if diff <= 3.0 {
            score += 42;
        } else if diff <= 8.0 {
            score += 28;
        } else if diff <= 15.0 {
            score += 14;
        } else if diff > 45.0 {
            score -= 60;
        }
    }
    score
}

fn is_valid_lrc(lrc: &str) -> bool {
    let trimmed = lrc.trim();
    if trimmed.is_empty() || !trimmed.contains('[') {
        return false;
    }
    let count = trimmed
        .lines()
        .filter(|l| l.contains('[') && l.contains(']'))
        .count();
    if count <= 2 && (trimmed.contains("纯音乐") || trimmed.contains("请欣赏")) {
        return false;
    }
    count >= 3
}

pub async fn fetch_auto_lyrics(
    state: &AppState,
    title: &str,
    artist: &str,
    duration: Option<f64>,
    bvid: Option<String>,
    aid: Option<i64>,
    cid: Option<i64>,
    yt_video_id: Option<String>,
) -> Result<LyricSearchResult, String> {
    let (parsed_title, parsed_artist) = parse_music_meta(title, artist);
    let query = if parsed_artist.is_empty() {
        parsed_title.clone()
    } else {
        format!("{} {}", parsed_artist, parsed_title)
    };

    let mut candidates: Vec<LyricCandidate> = Vec::new();

    // 1. Bilibili WBI /x/player/wbi/v2 exact episode subtitles (human & AI), chapters & official BGM name (mirroring BiliSail)
    let mut bili_bgm_name: Option<String> = None;
    let mut has_native_track = false;
    if let Some(bv) = bvid.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(meta) = bili_wbi::fetch_bili_player_meta(state, bv, aid, cid).await {
            for (idx, sub) in meta.subtitles.into_iter().enumerate() {
                has_native_track = true;
                let source_label = if sub.is_ai {
                    format!("B站 AI 字幕 ({})", sub.label)
                } else {
                    format!("B站字幕 ({})", sub.label)
                };
                let base_score = if sub.is_ai { 920 } else { 1000 };
                candidates.push(LyricCandidate {
                    id: format!("bili-cc:{}:{}:{}", bv, cid.unwrap_or(0), idx),
                    source: source_label,
                    title: title.to_string(),
                    artist: artist.to_string(),
                    duration,
                    lrc: sub.lrc,
                    score: base_score - (idx as i32),
                });
            }
            if meta.view_points.len() >= 3 {
                has_native_track = true;
                let vp_lrc = meta
                    .view_points
                    .iter()
                    .map(|(from, content)| {
                        let total_secs = from.round() as u64;
                        let m = total_secs / 60;
                        let s = total_secs % 60;
                        format!("[{:02}:{:02}.00]{}", m, s, content)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                candidates.push(LyricCandidate {
                    id: format!("bili-vp:{}:{}", bv, cid.unwrap_or(0)),
                    source: "B站章节歌单".to_string(),
                    title: title.to_string(),
                    artist: artist.to_string(),
                    duration,
                    lrc: vp_lrc,
                    score: 800,
                });
            }
            if let Some(bgm) = meta.bgm_title {
                let (ct, ca) = parse_music_meta(&bgm, "");
                let cleaned = if ca.is_empty() {
                    ct
                } else {
                    format!("{} {}", ca, ct)
                };
                if !cleaned.trim().is_empty() {
                    bili_bgm_name = Some(cleaned);
                }
            }
        }
    }

    // 2. YouTube InnerTube native caption track (always outranks external lyric DBs)
    if let Some(vid) = yt_video_id.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(Some((lang_name, lrc))) = yt_innertube::fetch_youtube_captions(state, vid).await {
            has_native_track = true;
            candidates.push(LyricCandidate {
                id: format!("yt-cc:{}", vid),
                source: format!("YouTube 字幕 ({})", lang_name),
                title: title.to_string(),
                artist: artist.to_string(),
                duration,
                lrc,
                score: 950,
            });
        }
    }

    let is_long_compilation = duration.map(|d| d > 720.0).unwrap_or(false);

    // 3. External lyric DBs (Kugou -> LRCLIB -> NetEase)
    let mut queries = Vec::new();
    if let Some(ref bgm) = bili_bgm_name {
        queries.push(bgm.clone());
    }
    if !query.trim().is_empty() {
        queries.push(query.clone());
    }
    if !parsed_title.trim().is_empty() && parsed_title != query {
        queries.push(parsed_title.clone());
    }

    let mut ext_candidates = Vec::new();
    for q in &queries {
        if let Ok(mut kg) =
            search_kugou_hash_lrc(state, q, &parsed_title, &parsed_artist, duration).await
        {
            if !kg.is_empty() {
                ext_candidates.append(&mut kg);
                break;
            }
        }
    }
    for q in [&query, &parsed_title] {
        if q.trim().is_empty() {
            continue;
        }
        if let Ok(mut lr) = search_lrclib(state, q, &parsed_title, &parsed_artist, duration).await {
            if !lr.is_empty() {
                ext_candidates.append(&mut lr);
                break;
            }
        }
    }
    for q in [&query, &parsed_title] {
        if q.trim().is_empty() {
            continue;
        }
        if let Ok(mut ne) =
            search_netease_lrc(state, q, &parsed_title, &parsed_artist, duration).await
        {
            if !ne.is_empty() {
                ext_candidates.append(&mut ne);
                break;
            }
        }
    }

    if is_long_compilation && !has_native_track {
        for c in &mut ext_candidates {
            c.score -= 100;
        }
    }
    candidates.append(&mut ext_candidates);

    candidates.sort_by(|a, b| b.score.cmp(&a.score));
    candidates.truncate(8);

    // Hard safety guard: never auto-pick a 3-min single lyric for a 12+ min compilation without native subtitles/chapters
    let best = candidates.first().and_then(|c| {
        if is_long_compilation && !has_native_track {
            if let (Some(td), Some(cd)) = (duration, c.duration) {
                if (td - cd).abs() > 120.0 {
                    return None;
                }
            } else {
                return None;
            }
        }
        Some(c.clone())
    });
    Ok(LyricSearchResult { best, candidates })
}

pub async fn search_manual_lyrics(
    state: &AppState,
    keyword: &str,
    duration: Option<f64>,
) -> Result<LyricSearchResult, String> {
    let q = keyword.trim();
    if q.is_empty() {
        return Ok(LyricSearchResult {
            best: None,
            candidates: Vec::new(),
        });
    }

    let mut candidates = Vec::new();
    if let Ok(mut kg) = search_kugou_hash_lrc(state, q, q, "", duration).await {
        candidates.append(&mut kg);
    }
    if let Ok(mut lr) = search_lrclib(state, q, q, "", duration).await {
        candidates.append(&mut lr);
    }
    if let Ok(mut ne) = search_netease_lrc(state, q, q, "", duration).await {
        candidates.append(&mut ne);
    }

    candidates.sort_by(|a, b| b.score.cmp(&a.score));
    candidates.truncate(10);
    let best = candidates.first().cloned();
    Ok(LyricSearchResult { best, candidates })
}

/// Exact 2-step Kugou flow: mobilecdn search/song (get hash + exact duration) -> krcs.kugou.com?hash=...
async fn search_kugou_hash_lrc(
    state: &AppState,
    query: &str,
    target_title: &str,
    target_artist: &str,
    target_dur: Option<f64>,
) -> Result<Vec<LyricCandidate>, String> {
    let encoded = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
    let search_url = format!(
        "http://mobilecdn.kugou.com/api/v3/search/song?format=json&keyword={}&page=1&pagesize=5",
        encoded
    );
    let resp = state
        .bili_client
        .get(&search_url)
        .header("User-Agent", DEFAULT_USER_AGENT)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(songs) = json
        .get("data")
        .and_then(|d| d.get("info"))
        .and_then(|v| v.as_array())
    else {
        return Ok(Vec::new());
    };

    let mut results = Vec::new();
    for song in songs.iter().take(4) {
        let Some(hash) = song.get("hash").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
        else {
            continue;
        };
        let dur_sec = song.get("duration").and_then(|v| v.as_f64());
        let dur_ms = dur_sec.map(|d| (d * 1000.0).round() as u64).unwrap_or(0);
        let krcs_url = format!(
            "http://krcs.kugou.com/search?ver=1&man=yes&client=mobi&hash={}&duration={}",
            hash, dur_ms
        );
        let Ok(k_resp) = state
            .bili_client
            .get(&krcs_url)
            .header("User-Agent", DEFAULT_USER_AGENT)
            .send()
            .await
        else {
            continue;
        };
        let Ok(k_json) = k_resp.json::<Value>().await else {
            continue;
        };
        let Some(cands) = k_json.get("candidates").and_then(|v| v.as_array()) else {
            continue;
        };
        let Some(first) = cands.first() else {
            continue;
        };
        let Some(id) = first.get("id").and_then(|v| {
            v.as_str()
                .map(String::from)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        }) else {
            continue;
        };
        let Some(accesskey) = first.get("accesskey").and_then(|v| v.as_str()) else {
            continue;
        };

        let dl_url = format!(
            "http://lyrics.kugou.com/download?ver=1&client=pc&id={}&accesskey={}&fmt=lrc&charset=utf8",
            id, accesskey
        );
        let Ok(dl_resp) = state
            .bili_client
            .get(&dl_url)
            .header("User-Agent", DEFAULT_USER_AGENT)
            .send()
            .await
        else {
            continue;
        };
        let Ok(dl_json) = dl_resp.json::<Value>().await else {
            continue;
        };
        let Some(b64) = dl_json.get("content").and_then(|v| v.as_str()) else {
            continue;
        };
        let Ok(bytes) = BASE64.decode(b64.trim()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .to_string();
        if !is_valid_lrc(&text) {
            continue;
        }

        let cand_title = song
            .get("songname")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cand_artist = song
            .get("singername")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let score = score_candidate(
            target_title,
            target_artist,
            target_dur,
            &cand_title,
            &cand_artist,
            dur_sec,
            false,
        ) + 12;

        results.push(LyricCandidate {
            id: format!("kugou:{}", id),
            source: "酷狗词库".to_string(),
            title: cand_title,
            artist: cand_artist,
            duration: dur_sec,
            lrc: text,
            score,
        });
        if results.len() >= 3 {
            break;
        }
    }

    Ok(results)
}

async fn search_lrclib(
    state: &AppState,
    query: &str,
    target_title: &str,
    target_artist: &str,
    target_dur: Option<f64>,
) -> Result<Vec<LyricCandidate>, String> {
    let encoded = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
    let api_url = format!("https://lrclib.net/api/search?q={}", encoded);

    let resp = state
        .yt_default_client
        .get(&api_url)
        .header("User-Agent", "SoundSail/0.3.0")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }

    let items: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(arr) = items.as_array() else {
        return Ok(Vec::new());
    };

    let mut results = Vec::new();
    for item in arr {
        let Some(synced) = item.get("syncedLyrics").and_then(|v| v.as_str()) else {
            continue;
        };
        if !is_valid_lrc(synced) {
            continue;
        }
        let id_str = item
            .get("id")
            .and_then(|v| v.as_i64())
            .map(|n| n.to_string())
            .unwrap_or_default();
        let cand_title = item
            .get("trackName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cand_artist = item
            .get("artistName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cand_dur = item.get("duration").and_then(|v| v.as_f64());
        let score = score_candidate(
            target_title,
            target_artist,
            target_dur,
            &cand_title,
            &cand_artist,
            cand_dur,
            false,
        );
        results.push(LyricCandidate {
            id: format!("lrclib:{}", id_str),
            source: "LRCLIB 词库".to_string(),
            title: cand_title,
            artist: cand_artist,
            duration: cand_dur,
            lrc: synced.trim().to_string(),
            score,
        });
        if results.len() >= 3 {
            break;
        }
    }

    results.sort_by(|a, b| b.score.cmp(&a.score));
    results.truncate(2);
    Ok(results)
}

async fn search_netease_lrc(
    state: &AppState,
    query: &str,
    target_title: &str,
    target_artist: &str,
    target_dur: Option<f64>,
) -> Result<Vec<LyricCandidate>, String> {
    let encoded = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
    let search_url = format!(
        "https://music.163.com/api/search/get/web?s={}&type=1&limit=6",
        encoded
    );

    let resp = state
        .bili_client
        .get(&search_url)
        .header("Referer", "https://music.163.com")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }

    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(songs) = json
        .get("result")
        .and_then(|r| r.get("songs"))
        .and_then(|s| s.as_array())
    else {
        return Ok(Vec::new());
    };

    let mut ranked: Vec<(i32, i64, String, String, Option<f64>)> = songs
        .iter()
        .filter_map(|song| {
            let id = song.get("id")?.as_i64()?;
            let name = song
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let artist = song
                .get("artists")
                .and_then(|a| a.as_array())
                .and_then(|arr| arr.first())
                .and_then(|o| o.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let dur = song
                .get("duration")
                .and_then(|v| v.as_f64())
                .map(|ms| ms / 1000.0);
            let s = score_candidate(
                target_title,
                target_artist,
                target_dur,
                &name,
                &artist,
                dur,
                false,
            );
            Some((s, id, name, artist, dur))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    let mut results = Vec::new();
    for (score, song_id, cand_title, cand_artist, cand_dur) in ranked.into_iter().take(2) {
        let lyric_url = format!(
            "https://music.163.com/api/song/lyric?id={}&lv=1&kv=1&tv=-1",
            song_id
        );
        let Ok(l_resp) = state
            .bili_client
            .get(&lyric_url)
            .header("Referer", "https://music.163.com")
            .header("User-Agent", DEFAULT_USER_AGENT)
            .send()
            .await
        else {
            continue;
        };
        let Ok(l_json) = l_resp.json::<Value>().await else {
            continue;
        };
        let Some(lrc) = l_json
            .get("lrc")
            .and_then(|l| l.get("lyric"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        if !is_valid_lrc(lrc) {
            continue;
        }
        let t_lrc = l_json
            .get("tlyric")
            .and_then(|l| l.get("lyric"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let merged = merge_bilingual_lrc(lrc.trim(), t_lrc.trim());
        results.push(LyricCandidate {
            id: format!("netease:{}", song_id),
            source: if t_lrc.trim().is_empty() {
                "网易云词库".to_string()
            } else {
                "网易云双语词库".to_string()
            },
            title: cand_title,
            artist: cand_artist,
            duration: cand_dur,
            lrc: merged,
            score,
        });
    }

    Ok(results)
}

pub fn read_local_lrc(path: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取本地歌词文件失败：{}", e))?;
    if let Ok(utf8) = String::from_utf8(bytes.clone()) {
        return Ok(utf8.trim_start_matches('\u{feff}').to_string());
    }
    let (decoded, _, _) = encoding_rs::GB18030.decode(&bytes);
    Ok(decoded.trim_start_matches('\u{feff}').to_string())
}

fn merge_bilingual_lrc(main_lrc: &str, trans_lrc: &str) -> String {
    if trans_lrc.is_empty() {
        return main_lrc.to_string();
    }
    let tag_re = Regex::new(r"^(\[\d{1,3}:\d{2}(?:[.:]\d{1,3})?\])(.*)$").unwrap();
    let mut trans_map = std::collections::HashMap::new();
    for line in trans_lrc.lines() {
        if let Some(cap) = tag_re.captures(line.trim()) {
            let text = cap[2].trim();
            if !text.is_empty() {
                trans_map.insert(cap[1].to_string(), text.to_string());
            }
        }
    }
    if trans_map.is_empty() {
        return main_lrc.to_string();
    }
    let mut out = Vec::new();
    for line in main_lrc.lines() {
        let trimmed = line.trim();
        if let Some(cap) = tag_re.captures(trimmed) {
            let tag = &cap[1];
            let orig = cap[2].trim();
            if let Some(tr) = trans_map.get(tag) {
                if !orig.is_empty() && orig != tr {
                    out.push(format!("{}{} / {}", tag, orig, tr));
                    continue;
                }
            }
        }
        out.push(trimmed.to_string());
    }
    out.join("\n")
}
