use std::sync::Arc;

use regex::Regex;
use serde_json::Value;
use uuid::Uuid;

use crate::models::{AppState, AudioSource, Playlist, Track};
use crate::proxy::DEFAULT_USER_AGENT;
use crate::resolver::{
    get_bilibili_cookie_header, normalize_cover, search_bilibili, search_youtube,
};
use crate::storage;

pub async fn import_external_playlist(
    state: Arc<AppState>,
    input: String,
    prefer_source: AudioSource,
) -> Result<Playlist, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("请输入歌单链接、ID 或纯文本曲目列表".to_string());
    }

    let playlist = if let Some(ne_id) = extract_netease_playlist_id(raw) {
        import_netease_playlist(&state, &ne_id, &prefer_source).await?
    } else if let Some(qq_id) = extract_qq_playlist_id(raw) {
        import_qq_playlist(&state, &qq_id, &prefer_source).await?
    } else if let Some(bili_fid) = extract_bili_fav_id(raw) {
        import_bili_favorite(&state, &bili_fid).await?
    } else {
        import_plain_text_playlist(raw, &prefer_source)?
    };

    if playlist.tracks.is_empty() {
        return Err("未解析到有效歌曲，请确认链接公开可访问或检查文本格式".to_string());
    }

    {
        let mut playlists = state.playlists.write().await;
        playlists.push(playlist.clone());
        storage::save_playlists(&state.data_dir, &playlists)?;
    }

    Ok(playlist)
}

fn extract_netease_playlist_id(raw: &str) -> Option<String> {
    if let Some(id) = raw.strip_prefix("netease:") {
        let trimmed = id.trim();
        if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if raw.contains("music.163.com") {
        let re = Regex::new(r"[?&]id=(\d+)").ok()?;
        if let Some(cap) = re.captures(raw) {
            return Some(cap[1].to_string());
        }
        let re2 = Regex::new(r"/playlist/(\d+)").ok()?;
        if let Some(cap) = re2.captures(raw) {
            return Some(cap[1].to_string());
        }
    }
    None
}

fn extract_qq_playlist_id(raw: &str) -> Option<String> {
    if let Some(id) = raw.strip_prefix("qq:") {
        let trimmed = id.trim();
        if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if raw.contains("y.qq.com") {
        let re = Regex::new(r"(?:playlist/|disstid=|id=)(\d{6,})").ok()?;
        if let Some(cap) = re.captures(raw) {
            return Some(cap[1].to_string());
        }
    }
    None
}

fn extract_bili_fav_id(raw: &str) -> Option<String> {
    if let Some(id) = raw.strip_prefix("bili-fav:") {
        let trimmed = id.trim();
        if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if raw.contains("bilibili.com") && (raw.contains("favlist") || raw.contains("medialist")) {
        let re = Regex::new(r"(?:fid=|media_id=|ml)(\d+)").ok()?;
        if let Some(cap) = re.captures(raw) {
            return Some(cap[1].to_string());
        }
    }
    None
}

pub async fn fetch_netease_playlist_tracks(
    state: &AppState,
    playlist_id: &str,
    limit: usize,
    prefer_source: &AudioSource,
) -> Result<(String, Vec<Track>), String> {
    let url = format!(
        "https://music.163.com/api/v6/playlist/detail?id={}",
        playlist_id
    );
    let json: Value = state
        .bili_client
        .get(&url)
        .header("Referer", "https://music.163.com/")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("请求网易云歌单失败：{}", e))?
        .json()
        .await
        .map_err(|e| format!("解析网易云歌单失败：{}", e))?;

    if json.get("code").and_then(|v| v.as_i64()) != Some(200) {
        return Err("无法访问该网易云歌单（可能为私密歌单或 ID 有误）".to_string());
    }

    let pl = json.get("playlist").ok_or("缺少歌单数据")?;
    let name = pl
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("网易云导入歌单")
        .to_string();

    let ids: Vec<i64> = pl
        .get("trackIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.get("id").and_then(|v| v.as_i64()))
                .take(limit)
                .collect()
        })
        .unwrap_or_default();

    let mut tracks = Vec::new();
    if ids.is_empty() {
        if let Some(arr) = pl.get("tracks").and_then(|v| v.as_array()) {
            for s in arr.iter().take(limit) {
                if let Some(t) = parse_netease_song(s, prefer_source) {
                    tracks.push(t);
                }
            }
        }
    } else {
        // Batch fetch full song metadata (50 per request)
        for chunk in ids.chunks(50) {
            let c_param = format!(
                "[{}]",
                chunk
                    .iter()
                    .map(|id| format!("{{\"id\":{}}}", id))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let encoded = url::form_urlencoded::byte_serialize(c_param.as_bytes()).collect::<String>();
            let d_url = format!("https://music.163.com/api/v3/song/detail?c={}", encoded);
            let Ok(resp) = state
                .bili_client
                .get(&d_url)
                .header("Referer", "https://music.163.com/")
                .header("User-Agent", DEFAULT_USER_AGENT)
                .send()
                .await
            else {
                continue;
            };
            let Ok(d_json) = resp.json::<Value>().await else {
                continue;
            };
            if let Some(songs) = d_json.get("songs").and_then(|v| v.as_array()) {
                for s in songs {
                    if let Some(t) = parse_netease_song(s, prefer_source) {
                        tracks.push(t);
                    }
                }
            }
        }
    }

    Ok((name, tracks))
}

async fn import_netease_playlist(
    state: &AppState,
    playlist_id: &str,
    prefer_source: &AudioSource,
) -> Result<Playlist, String> {
    let (name, tracks) =
        fetch_netease_playlist_tracks(state, playlist_id, 120, prefer_source).await?;
    Ok(Playlist {
        id: format!("pl-ne-{}-{}", playlist_id, &Uuid::new_v4().to_string()[..6]),
        name,
        tracks,
    })
}

fn parse_netease_song(s: &Value, prefer_source: &AudioSource) -> Option<Track> {
    let title = s.get("name")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let artist = s
        .get("ar")
        .or_else(|| s.get("artists"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|o| o.get("name").and_then(|v| v.as_str()))
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .filter(|x| !x.is_empty())
        .unwrap_or_else(|| "未知歌手".to_string());
    let duration = s
        .get("dt")
        .or_else(|| s.get("duration"))
        .and_then(|v| v.as_f64())
        .map(|ms| ms / 1000.0);
    let cover = normalize_cover(
        s.get("al")
            .and_then(|a| a.get("picUrl"))
            .and_then(|v| v.as_str()),
    );
    let song_id = s
        .get("id")
        .and_then(|v| v.as_i64())
        .map(|n| format!("imp:ne:{}", n))
        .unwrap_or_else(|| format!("imp:{}", Uuid::new_v4()));

    Some(Track {
        id: song_id,
        source: prefer_source.clone(),
        title: title.to_string(),
        artist,
        duration,
        cover,
        page_url: String::new(), // resolved on play via Bilibili/YouTube matching
        local_lrc_path: None,
        local_audio_path: None,
        badge: Some("待索引".to_string()),
        cid: None,
        aid: None,
        part_index: None,
        page_count: None,
    })
}

async fn import_qq_playlist(
    state: &AppState,
    disstid: &str,
    prefer_source: &AudioSource,
) -> Result<Playlist, String> {
    let url = format!(
        "https://c.y.qq.com/qzone/fcg-bin/fcg_ucc_getcdinfo_byids_cp.fcg?type=1&json=1&utf8=1&onlysong=0&disstid={}&format=json",
        disstid
    );
    let json: Value = state
        .bili_client
        .get(&url)
        .header("Referer", "https://y.qq.com/")
        .header("User-Agent", DEFAULT_USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("请求 QQ 音乐歌单失败：{}", e))?
        .json()
        .await
        .map_err(|e| format!("解析 QQ 音乐歌单失败：{}", e))?;

    let cd = json
        .get("cdlist")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .ok_or("未找到该 QQ 音乐歌单或歌单未公开")?;
    let name = cd
        .get("dissname")
        .and_then(|v| v.as_str())
        .unwrap_or("QQ音乐导入歌单")
        .to_string();

    let tracks = cd
        .get("songlist")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .take(120)
                .filter_map(|s| {
                    let title = s.get("songname")?.as_str()?.trim();
                    if title.is_empty() {
                        return None;
                    }
                    let artist = s
                        .get("singer")
                        .and_then(|a| a.as_array())
                        .map(|list| {
                            list.iter()
                                .filter_map(|o| o.get("name").and_then(|v| v.as_str()))
                                .collect::<Vec<_>>()
                                .join(" / ")
                        })
                        .filter(|x| !x.is_empty())
                        .unwrap_or_else(|| "未知歌手".to_string());
                    let duration = s.get("interval").and_then(|v| v.as_f64());
                    let mid = s
                        .get("songmid")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let albummid = s
                        .get("albummid")
                        .and_then(|v| v.as_str())
                        .filter(|m| !m.is_empty());
                    let cover = albummid.map(|m| {
                        format!(
                            "https://y.gtimg.cn/music/photo_new/T002R300x300M000{}.jpg",
                            m
                        )
                    });
                    Some(Track {
                        id: if mid.is_empty() {
                            format!("imp:{}", Uuid::new_v4())
                        } else {
                            format!("imp:qq:{}", mid)
                        },
                        source: prefer_source.clone(),
                        title: title.to_string(),
                        artist,
                        duration,
                        cover,
                        page_url: String::new(),
                        local_lrc_path: None,
                        local_audio_path: None,
                        badge: Some("待索引".to_string()),
                        cid: None,
                        aid: None,
                        part_index: None,
                        page_count: None,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(Playlist {
        id: format!("pl-qq-{}-{}", disstid, &Uuid::new_v4().to_string()[..6]),
        name,
        tracks,
    })
}

async fn import_bili_favorite(state: &AppState, media_id: &str) -> Result<Playlist, String> {
    let cookie = get_bilibili_cookie_header(state).await;
    let mut name = format!("B站收藏夹 {}", media_id);
    let mut tracks = Vec::new();

    for pn in 1..=3 {
        let url = format!(
            "https://api.bilibili.com/x/v3/fav/resource/list?media_id={}&pn={}&ps=40&order=mtime&platform=web",
            media_id, pn
        );
        let mut req = state
            .bili_client
            .get(&url)
            .header("Referer", "https://www.bilibili.com/")
            .header("User-Agent", DEFAULT_USER_AGENT);
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie.clone());
        }
        let json: Value = req
            .send()
            .await
            .map_err(|e| format!("请求 B站收藏夹失败：{}", e))?
            .json()
            .await
            .map_err(|e| format!("解析 B站收藏夹失败：{}", e))?;

        if json.get("code").and_then(|v| v.as_i64()) != Some(0) {
            if pn == 1 {
                return Err(json
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("无法读取该 B站收藏夹（私密夹需先登录账号）")
                    .to_string());
            }
            break;
        }
        if pn == 1 {
            if let Some(t) = json
                .get("data")
                .and_then(|d| d.get("info"))
                .and_then(|i| i.get("title"))
                .and_then(|v| v.as_str())
            {
                name = t.to_string();
            }
        }
        let Some(medias) = json
            .get("data")
            .and_then(|d| d.get("medias"))
            .and_then(|v| v.as_array())
        else {
            break;
        };
        if medias.is_empty() {
            break;
        }
        for m in medias {
            let Some(bvid) = m.get("bvid").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
            else {
                continue;
            };
            tracks.push(Track {
                id: format!("bili:{}", bvid),
                source: AudioSource::Bilibili,
                title: m
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or(bvid)
                    .to_string(),
                artist: m
                    .get("upper")
                    .and_then(|u| u.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("B站UP主")
                    .to_string(),
                duration: m.get("duration").and_then(|v| v.as_f64()),
                cover: normalize_cover(m.get("cover").and_then(|v| v.as_str())),
                page_url: format!("https://www.bilibili.com/video/{}", bvid),
                local_lrc_path: None,
                local_audio_path: None,
                badge: None,
                cid: None,
                aid: m.get("id").and_then(|v| v.as_i64()),
                part_index: None,
                page_count: m.get("page").and_then(|v| v.as_u64()).map(|n| n as u32),
            });
        }
        let has_more = json
            .get("data")
            .and_then(|d| d.get("has_more"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !has_more {
            break;
        }
    }

    Ok(Playlist {
        id: format!("pl-bfav-{}-{}", media_id, &Uuid::new_v4().to_string()[..6]),
        name,
        tracks,
    })
}

fn import_plain_text_playlist(raw: &str, prefer_source: &AudioSource) -> Result<Playlist, String> {
    let prefix_re = Regex::new(r"^\s*\d+[.、)\]]\s*").unwrap();
    let mut tracks = Vec::new();
    for line in raw.lines() {
        let cleaned = prefix_re.replace(line, "").trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        let (title, artist) = if let Some((a, b)) = cleaned.split_once(" - ") {
            (a.trim().to_string(), b.trim().to_string())
        } else if let Some((a, b)) = cleaned.split_once('-') {
            (a.trim().to_string(), b.trim().to_string())
        } else {
            (cleaned, "待匹配".to_string())
        };
        if title.is_empty() {
            continue;
        }
        tracks.push(Track {
            id: format!("imp:txt:{}", &Uuid::new_v4().to_string()[..8]),
            source: prefer_source.clone(),
            title,
            artist,
            duration: None,
            cover: None,
            page_url: String::new(),
            local_lrc_path: None,
            local_audio_path: None,
            badge: Some("待索引".to_string()),
            cid: None,
            aid: None,
            part_index: None,
            page_count: None,
        });
        if tracks.len() >= 150 {
            break;
        }
    }
    if tracks.is_empty() {
        return Err("未识别到有效歌单链接或文本曲目".to_string());
    }
    Ok(Playlist {
        id: format!("pl-txt-{}", &Uuid::new_v4().to_string()[..6]),
        name: format!("文本导入 ({}首)", tracks.len()),
        tracks,
    })
}

fn score_match(
    target_title: &str,
    target_artist: &str,
    target_dur: Option<f64>,
    cand: &Track,
) -> i32 {
    let mut score = 0;
    let tt = target_title.to_lowercase();
    let ct = cand.title.to_lowercase();
    let ta = target_artist.to_lowercase();

    if !tt.is_empty() && ct.contains(&tt) {
        score += 40;
    }
    if !ta.is_empty() && ta != "未知歌手" && ta != "待匹配" {
        let first_artist = ta.split('/').next().unwrap_or("").trim();
        if !first_artist.is_empty()
            && (ct.contains(first_artist) || cand.artist.to_lowercase().contains(first_artist))
        {
            score += 25;
        }
    }
    if let (Some(td), Some(cd)) = (target_dur, cand.duration) {
        let diff = (td - cd).abs();
        if diff <= 5.0 {
            score += 40;
        } else if diff <= 15.0 {
            score += 24;
        } else if diff <= 30.0 {
            score += 10;
        } else if diff > 90.0 {
            score -= 25;
        }
    }
    // Slight preference for music/official audio uploads over random compilations
    if ct.contains("纯享") || ct.contains("official") || ct.contains("hi-res") || ct.contains("无损")
    {
        score += 6;
    }
    if ct.contains("合集") || ct.contains("串烧") || ct.contains("1小时") {
        score -= 20;
    }
    score
}

pub async fn match_track_candidates(
    state: Arc<AppState>,
    title: String,
    artist: String,
    duration: Option<f64>,
    source: AudioSource,
) -> Result<Vec<Track>, String> {
    let clean_artist = if artist == "未知歌手" || artist == "待匹配" {
        String::new()
    } else {
        artist
            .split('/')
            .next()
            .unwrap_or(&artist)
            .trim()
            .to_string()
    };
    let keyword = if clean_artist.is_empty() {
        title.trim().to_string()
    } else {
        format!("{} {}", title.trim(), clean_artist)
    };

    let mut list = match source {
        AudioSource::Bilibili => search_bilibili(&state, &keyword).await?,
        AudioSource::Youtube => search_youtube(&state, &keyword, 10).await?,
    };
    list.sort_by(|a, b| {
        score_match(&title, &clean_artist, duration, b)
            .cmp(&score_match(&title, &clean_artist, duration, a))
    });
    list.truncate(10);
    Ok(list)
}

pub async fn auto_match_track(
    state: Arc<AppState>,
    mut track: Track,
    prefer_source: AudioSource,
) -> Result<Track, String> {
    if !track.page_url.trim().is_empty() {
        return Ok(track);
    }

    let fallback_source = if prefer_source == AudioSource::Bilibili {
        AudioSource::Youtube
    } else {
        AudioSource::Bilibili
    };

    let mut matched = match_track_candidates(
        Arc::clone(&state),
        track.title.clone(),
        track.artist.clone(),
        track.duration,
        prefer_source.clone(),
    )
    .await
    .ok()
    .and_then(|mut list| list.drain(..).next());

    if matched.is_none() {
        matched = match_track_candidates(
            Arc::clone(&state),
            track.title.clone(),
            track.artist.clone(),
            track.duration,
            fallback_source,
        )
        .await
        .ok()
        .and_then(|mut list| list.drain(..).next());
    }

    let best = matched.ok_or_else(|| {
        format!(
            "未能在 B站 或 YouTube 找到「{}」的可用音频源",
            track.title
        )
    })?;

    track.source = best.source;
    track.page_url = best.page_url;
    track.duration = best.duration.or(track.duration);
    track.cover = track.cover.or(best.cover);
    track.cid = best.cid;
    track.aid = best.aid;
    track.badge = Some(if track.source == AudioSource::Bilibili {
        "已索引·B站".to_string()
    } else {
        "已索引·YT".to_string()
    });

    // Persist matched playback link back into playlists
    {
        let mut playlists = state.playlists.write().await;
        let mut changed = false;
        for pl in playlists.iter_mut() {
            for t in pl.tracks.iter_mut() {
                if t.id == track.id {
                    *t = track.clone();
                    changed = true;
                }
            }
        }
        if changed {
            let _ = storage::save_playlists(&state.data_dir, &playlists);
        }
    }

    Ok(track)
}
