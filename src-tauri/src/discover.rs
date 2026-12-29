use std::sync::Arc;

use rand::seq::SliceRandom;
use rand::Rng;
use serde_json::Value;

use crate::models::{AppState, AudioSource, Track};
use crate::playlist_import;
use crate::proxy::DEFAULT_USER_AGENT;
use crate::resolver::{
    get_bilibili_cookie_header, normalize_cover, search_bilibili, search_youtube,
};

const TARGET_COUNT: usize = 16;

fn filter_listen_duration(dur: Option<f64>) -> bool {
    match dur {
        Some(d) => (50.0..=14_400.0).contains(&d),
        None => true,
    }
}

pub async fn fetch_discover(
    state: Arc<AppState>,
    source: AudioSource,
    category: String,
    refresh: bool,
) -> Result<Vec<Track>, String> {
    if refresh {
        // Keep history to avoid repeating previous batch; auto reset if too large
        let mut seen = state.seen_discover_ids.write().await;
        if seen.len() > 200 {
            seen.clear();
        }
    }

    let mut pool = match source {
        AudioSource::Bilibili => fetch_bilibili_pool(&state, &category).await?,
        AudioSource::Youtube => fetch_youtube_pool(&state, &category).await?,
    };

    // Randomize order every time
    {
        let mut rng = rand::thread_rng();
        pool.shuffle(&mut rng);
    }

    // Filter out already seen IDs first so every refresh feels fresh
    let mut selected = Vec::with_capacity(TARGET_COUNT);
    {
        let mut seen = state.seen_discover_ids.write().await;
        for track in &pool {
            if selected.len() >= TARGET_COUNT {
                break;
            }
            if !seen.contains(&track.id) {
                seen.insert(track.id.clone());
                selected.push(track.clone());
            }
        }

        if selected.len() < TARGET_COUNT {
            // Reset seen pool when exhausted, keeping items already chosen in this batch
            seen.clear();
            for t in &selected {
                seen.insert(t.id.clone());
            }
            for track in pool {
                if selected.len() >= TARGET_COUNT {
                    break;
                }
                if selected.iter().any(|s| s.id == track.id) {
                    continue;
                }
                seen.insert(track.id.clone());
                selected.push(track);
            }
        }
    }

    Ok(selected)
}

async fn fetch_bilibili_pool(state: &AppState, category: &str) -> Result<Vec<Track>, String> {
    match category {
        "rcmd" => fetch_bilibili_rcmd_filtered(state).await,
        "cover" => fetch_bilibili_region(state, 31, "翻唱").await,
        "live" => fetch_bilibili_region(state, 29, "现场").await,
        "original" => fetch_bilibili_region(state, 28, "原创").await,
        "perform" => fetch_bilibili_region(state, 59, "演奏").await,
        "mv" => fetch_bilibili_region(state, 193, "MV").await,
        "chill" => {
            let keywords = [
                "纯音乐 钢琴 放松",
                "Lo-Fi 助眠 轻音乐",
                "吉他 纯音乐 安静",
                "轻音乐 学习 BGM",
                "爵士 放松 音乐",
            ];
            let idx = rand::thread_rng().gen_range(0..keywords.len());
            let mut list = search_bilibili(state, keywords[idx]).await.unwrap_or_default();
            list.retain(|t| filter_listen_duration(t.duration));
            for t in &mut list {
                t.badge = Some("放松精选".to_string());
            }
            if list.len() < TARGET_COUNT {
                if let Ok(rank) = fetch_bilibili_ranking(state, 3, "音乐热门").await {
                    for t in rank {
                        if !list.iter().any(|x| x.id == t.id) {
                            list.push(t);
                        }
                    }
                }
            }
            Ok(list)
        }
        _ => {
            let keywords = [
                "循环歌单 合集",
                "音乐合集 Playlist",
                "华语 歌单 合集 1小时",
                "好听 歌单 合集",
                "深夜 歌单 合集",
                "流行歌曲 精选 歌单",
            ];
            let mut idx = rand::thread_rng().gen_range(0..keywords.len());
            let mut list = search_bilibili(state, keywords[idx]).await.unwrap_or_default();
            list.retain(|t| filter_listen_duration(t.duration));

            // 若单次关键词返回过少，自动补充下一组词避免只剩两三条
            let mut tries = 1usize;
            while list.len() < TARGET_COUNT && tries < 3 {
                idx = (idx + 1) % keywords.len();
                tries += 1;
                if let Ok(extra) = search_bilibili(state, keywords[idx]).await {
                    for t in extra {
                        if filter_listen_duration(t.duration) && !list.iter().any(|x| x.id == t.id) {
                            list.push(t);
                        }
                    }
                }
            }

            // 优先展示时长 >= 5 分钟的歌单音乐合集，但数量不足时保留全部有效曲目
            let long_list: Vec<Track> = list
                .iter()
                .filter(|t| t.duration.unwrap_or(0.0) >= 300.0)
                .cloned()
                .collect();
            if long_list.len() >= TARGET_COUNT {
                list = long_list;
            }
            for t in &mut list {
                t.badge = Some("歌单合集".to_string());
            }
            if list.len() < TARGET_COUNT {
                if let Ok(rank) = fetch_bilibili_ranking(state, 3, "音乐热门").await {
                    for t in rank {
                        if !list.iter().any(|x| x.id == t.id) {
                            list.push(t);
                        }
                    }
                }
            }
            if list.len() < TARGET_COUNT {
                if let Ok(region) = fetch_bilibili_region(state, 31, "翻唱精选").await {
                    for t in region {
                        if !list.iter().any(|x| x.id == t.id) {
                            list.push(t);
                        }
                    }
                }
            }
            Ok(list)
        }
    }
}

async fn fetch_bilibili_rcmd_filtered(state: &AppState) -> Result<Vec<Track>, String> {
    let cookie = get_bilibili_cookie_header(state).await;
    let keywords: Vec<String> = state
        .settings
        .read()
        .await
        .recommend_keywords
        .iter()
        .map(|k| k.trim().to_lowercase())
        .filter(|k| !k.is_empty())
        .collect();

    let mut matched = Vec::new();
    let mut seen_bvid = std::collections::HashSet::new();

    for _ in 0..2 {
        let fresh_idx = rand::thread_rng().gen_range(1..20);
        let url = format!(
            "https://api.bilibili.com/x/web-interface/index/top/rcmd?fresh_type=3&version=1&ps=30&fresh_idx={}",
            fresh_idx
        );
        let mut req = state
            .bili_client
            .get(&url)
            .header("User-Agent", DEFAULT_USER_AGENT)
            .header("Referer", "https://www.bilibili.com/");
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie.clone());
        }

        let Ok(resp) = req.send().await else {
            break;
        };
        if !resp.status().is_success() {
            break;
        }
        let Ok(json) = resp.json::<Value>().await else {
            break;
        };
        let Some(items) = json
            .get("data")
            .and_then(|d| d.get("item"))
            .and_then(|v| v.as_array())
        else {
            continue;
        };

        for item in items {
            let Some(bvid) = item.get("bvid").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
            else {
                continue;
            };
            if !seen_bvid.insert(bvid.to_string()) {
                continue;
            }
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(bvid)
                .to_string();
            let artist = item
                .get("owner")
                .and_then(|o| o.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("B站UP主")
                .to_string();
            let duration = item.get("duration").and_then(|v| v.as_f64());
            if !filter_listen_duration(duration) {
                continue;
            }

            let haystack = format!("{} {}", title, artist).to_lowercase();
            let is_match = if keywords.is_empty() {
                true
            } else {
                keywords.iter().any(|kw| haystack.contains(kw))
            };
            if !is_match {
                continue;
            }

            matched.push(Track {
                id: format!("bili:{}", bvid),
                source: AudioSource::Bilibili,
                title,
                artist,
                duration,
                cover: normalize_cover(item.get("pic").and_then(|v| v.as_str())),
                page_url: format!("https://www.bilibili.com/video/{}", bvid),
                local_lrc_path: None,
                local_audio_path: None,
                badge: Some("个性推荐".to_string()),
                cid: None,
                aid: None,
                part_index: None,
                page_count: None,
            });
        }
    }

    // Backfill with Bilibili music ranking & region when personalized matches are fewer than a full batch
    if matched.len() < TARGET_COUNT {
        if let Ok(rank) = fetch_bilibili_ranking(state, 3, "音乐热门").await {
            for t in rank {
                if !matched.iter().any(|m| m.id == t.id) {
                    matched.push(t);
                }
            }
        }
    }
    if matched.len() < TARGET_COUNT {
        if let Ok(cover) = fetch_bilibili_region(state, 31, "翻唱精选").await {
            for t in cover {
                if !matched.iter().any(|m| m.id == t.id) {
                    matched.push(t);
                }
            }
        }
    }
    if matched.len() < TARGET_COUNT {
        if let Ok(extra) = search_bilibili(state, "华语 流行 音乐").await {
            for mut t in extra {
                if filter_listen_duration(t.duration) && !matched.iter().any(|m| m.id == t.id) {
                    t.badge = Some("热门音乐".to_string());
                    matched.push(t);
                }
            }
        }
    }

    Ok(matched)
}

async fn fetch_bilibili_ranking(
    state: &AppState,
    rid: u32,
    badge: &str,
) -> Result<Vec<Track>, String> {
    let url = format!(
        "https://api.bilibili.com/x/web-interface/ranking/v2?rid={}&type=all",
        rid
    );
    let cookie = get_bilibili_cookie_header(state).await;
    let mut req = state
        .bili_client
        .get(&url)
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Referer", "https://www.bilibili.com/");
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("拉取 B站音乐热门失败：{}", e))?;
    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 B站热门响应失败：{}", e))?;

    let list = json
        .get("data")
        .and_then(|d| d.get("list"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let tracks = list
        .into_iter()
        .filter_map(|item| {
            let bvid = item.get("bvid")?.as_str()?.trim();
            if bvid.is_empty() {
                return None;
            }
            let duration = item.get("duration").and_then(|v| v.as_f64());
            if !filter_listen_duration(duration) {
                return None;
            }
            let tname = item
                .get("tname")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(badge);
            Some(Track {
                id: format!("bili:{}", bvid),
                source: AudioSource::Bilibili,
                title: item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or(bvid)
                    .to_string(),
                artist: item
                    .get("owner")
                    .and_then(|o| o.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("B站UP主")
                    .to_string(),
                duration,
                cover: normalize_cover(item.get("pic").and_then(|v| v.as_str())),
                page_url: format!("https://www.bilibili.com/video/{}", bvid),
                local_lrc_path: None,
                local_audio_path: None,
                badge: Some(tname.to_string()),
                cid: None,
                aid: None,
                part_index: None,
                page_count: None,
            })
        })
        .collect();

    Ok(tracks)
}

async fn fetch_bilibili_region(
    state: &AppState,
    rid: u32,
    badge: &str,
) -> Result<Vec<Track>, String> {
    let url = format!(
        "https://api.bilibili.com/x/web-interface/dynamic/region?rid={}&ps=40",
        rid
    );
    let cookie = get_bilibili_cookie_header(state).await;
    let mut req = state
        .bili_client
        .get(&url)
        .header("User-Agent", DEFAULT_USER_AGENT)
        .header("Referer", "https://www.bilibili.com/");
    if !cookie.is_empty() {
        req = req.header("Cookie", cookie);
    }

    let resp = req.send().await;
    let Ok(resp) = resp else {
        return fetch_bilibili_ranking(state, 3, badge).await;
    };
    let Ok(json) = resp.json::<Value>().await else {
        return fetch_bilibili_ranking(state, 3, badge).await;
    };

    let list = json
        .get("data")
        .and_then(|d| d.get("archives"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut tracks: Vec<Track> = list
        .into_iter()
        .filter_map(|item| {
            let bvid = item.get("bvid")?.as_str()?.trim();
            if bvid.is_empty() {
                return None;
            }
            let duration = item.get("duration").and_then(|v| v.as_f64());
            if !filter_listen_duration(duration) {
                return None;
            }
            Some(Track {
                id: format!("bili:{}", bvid),
                source: AudioSource::Bilibili,
                title: item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or(bvid)
                    .to_string(),
                artist: item
                    .get("owner")
                    .and_then(|o| o.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("B站UP主")
                    .to_string(),
                duration,
                cover: normalize_cover(item.get("pic").and_then(|v| v.as_str())),
                page_url: format!("https://www.bilibili.com/video/{}", bvid),
                local_lrc_path: None,
                local_audio_path: None,
                badge: Some(badge.to_string()),
                cid: None,
                aid: None,
                part_index: None,
                page_count: None,
            })
        })
        .collect();

    if tracks.is_empty() {
        tracks = fetch_bilibili_ranking(state, 3, badge).await?;
    }
    Ok(tracks)
}

async fn fetch_youtube_pool(state: &AppState, category: &str) -> Result<Vec<Track>, String> {
    let (pool, badge): (&[&str], &str) = match category {
        "chinese" => (
            &[
                "华语 经典歌曲 MV",
                "周杰伦 林俊杰 音乐 MV",
                "华语 流行金曲 翻唱",
                "中文 抒情 音乐视频",
                "华语 热门歌曲 现场",
            ],
            "华语热歌",
        ),
        "pop" => (
            &[
                "热门流行音乐 MV",
                "Billboard 流行歌曲 MV",
                "欧美 经典 流行 翻唱",
                "Indie Pop Music Video",
                "欧美 吉他 弹唱 音乐",
            ],
            "欧美流行",
        ),
        "live" => (
            &[
                "演唱会 Live 经典现场",
                "THE FIRST TAKE 音乐",
                "Tiny Desk Concert",
                "不插电 音乐 现场",
                "乐队 Live 演出",
            ],
            "Live 现场",
        ),
        "instrumental" => (
            &[
                "钢琴 演奏 纯音乐",
                "指弹 吉他 演奏 音乐",
                "久石让 钢琴 演奏",
                "小提琴 大提琴 演奏 音乐",
                "轻音乐 器乐 演奏",
            ],
            "纯音乐",
        ),
        "lofi" => (
            &[
                "Lo-Fi 轻音乐 助眠",
                "爵士 咖啡厅 放松 音乐",
                "深夜 学习 背景音乐",
                "雨声 钢琴 助眠 音乐",
                "City Pop 放松 歌单",
            ],
            "Lo-Fi",
        ),
        "acg" => (
            &[
                "动漫 歌曲 OP 翻唱",
                "YOASOBI 音乐 MV",
                "Aimer LiSA 现场 Live",
                "日系 热门歌曲 MV",
                "Anime OST Piano Cover",
            ],
            "日系 ACG",
        ),
        _ => (
            &[
                "music playlist mix",
                "chill music mix playlist",
                "华语 歌单 合集",
                "pop music mix 1 hour",
                "流行歌曲 歌单 合集",
                "relaxing piano music mix",
            ],
            "音乐合集",
        ),
    };

    let mut rng_idx = rand::thread_rng().gen_range(0..pool.len());
    let mut tracks = search_youtube(state, pool[rng_idx], 30).await.unwrap_or_default();
    tracks.retain(|t| filter_listen_duration(t.duration));
    // 如果单组词返回不足 TARGET_COUNT 条，自动轮换补充关键词确保填满一页
    let mut tried = 1usize;
    while tracks.len() < TARGET_COUNT && tried < pool.len() {
        rng_idx = (rng_idx + 1) % pool.len();
        tried += 1;
        if let Ok(extra) = search_youtube(state, pool[rng_idx], 30).await {
            for t in extra {
                if !filter_listen_duration(t.duration) {
                    continue;
                }
                if !tracks.iter().any(|x| x.id == t.id) {
                    tracks.push(t);
                }
            }
        }
    }
    for t in &mut tracks {
        t.badge = Some(badge.to_string());
    }
    Ok(tracks)
}

pub async fn fetch_roam_tracks(
    state: Arc<AppState>,
    source: AudioSource,
    scene: String,
) -> Result<Vec<Track>, String> {
    let (mut pool, badge): (Vec<Track>, &str) = match source {
        AudioSource::Bilibili => match scene.as_str() {
            "night" => {
                let kws = [
                    "深夜 治愈 轻音乐 翻唱",
                    "助眠 纯音乐 钢琴 晚安",
                    "安静 民谣 吉他 夜晚",
                    "Lo-Fi 深夜 电台 轻音乐",
                ];
                let idx = rand::thread_rng().gen_range(0..kws.len());
                (search_bilibili(&state, kws[idx]).await?, "深夜助眠")
            }
            "focus" => {
                let kws = [
                    "专注 学习 轻音乐 钢琴",
                    "Lo-Fi 工作 背景音乐",
                    "白噪音 雨声 钢琴 纯音乐",
                    "深度专注 器乐 纯音乐",
                ];
                let idx = rand::thread_rng().gen_range(0..kws.len());
                (search_bilibili(&state, kws[idx]).await?, "专注工作")
            }
            "commute" => {
                let kws = [
                    "通勤 节奏 轻快 华语",
                    "开车 必听 流行金曲",
                    "活力 欧美流行 翻唱",
                    "元气 节奏感 音乐",
                ];
                let idx = rand::thread_rng().gen_range(0..kws.len());
                (search_bilibili(&state, kws[idx]).await?, "通勤提神")
            }
            "chinese" => {
                let kws = [
                    "华语经典 必听 歌单",
                    "周杰伦 林俊杰 孙燕姿 无损",
                    "90后 00后 华语老歌",
                    "宝藏 华语抒情 翻唱",
                ];
                let idx = rand::thread_rng().gen_range(0..kws.len());
                (search_bilibili(&state, kws[idx]).await?, "华语经典")
            }
            "cover" => (fetch_bilibili_region(&state, 31, "翻唱宝藏").await?, "翻唱宝藏"),
            "acg" => {
                let kws = [
                    "日系 燃曲 动漫 OP",
                    "二次元 经典 主题曲 翻唱",
                    "ACG 燃向 神曲",
                    "YOASOBI Aimer 日语热歌",
                ];
                let idx = rand::thread_rng().gen_range(0..kws.len());
                (search_bilibili(&state, kws[idx]).await?, "二次元燃曲")
            }
            "live" => (fetch_bilibili_region(&state, 29, "现场 Live").await?, "现场 Live"),
            "instrumental" => (fetch_bilibili_region(&state, 59, "器乐独奏").await?, "器乐独奏"),
            _ => (fetch_bilibili_ranking(&state, 3, "随心漫游").await?, "随心漫游"),
        },
        AudioSource::Youtube => {
            let (kws, label): (&[&str], &str) = match scene.as_str() {
                "night" => (
                    &[
                        "late night chill music relaxing",
                        "peaceful sleep piano music",
                        "soft acoustic night songs",
                        "ambient lofi sleep beats",
                    ],
                    "深夜助眠",
                ),
                "focus" => (
                    &[
                        "lofi hip hop study focus beats",
                        "deep focus instrumental piano",
                        "coding ambient chillhop",
                        "jazz study background music",
                    ],
                    "专注工作",
                ),
                "commute" => (
                    &[
                        "流行音乐 MV 轻快",
                        "开车 必听 流行歌曲",
                        "活力 欧美流行 MV",
                        "元气 节奏感 音乐视频",
                    ],
                    "通勤提神",
                ),
                "chinese" => (
                    &[
                        "华语 经典歌曲 MV",
                        "周杰伦 林俊杰 音乐 MV",
                        "华语 金曲 现场 Live",
                        "中文 抒情 经典翻唱",
                    ],
                    "华语经典",
                ),
                "cover" => (
                    &[
                        "吉他 翻唱 热门歌曲",
                        "钢琴 翻唱 音乐视频",
                        "神仙 翻唱 现场",
                        "翻唱 热门歌曲",
                    ],
                    "翻唱宝藏",
                ),
                "acg" => (
                    &[
                        "动漫 歌曲 OP 翻唱",
                        "YOASOBI 音乐 MV",
                        "Aimer LiSA 现场 Live",
                        "日语 热歌 MV",
                    ],
                    "二次元燃曲",
                ),
                "live" => (
                    &[
                        "THE FIRST TAKE 音乐",
                        "Tiny Desk Concert",
                        "演唱会 Live 经典现场",
                        "不插电 音乐 现场",
                    ],
                    "现场 Live",
                ),
                "instrumental" => (
                    &[
                        "久石让 钢琴 演奏",
                        "指弹 吉他 演奏 音乐",
                        "小提琴 大提琴 演奏 音乐",
                        "吉卜力 钢琴 演奏",
                    ],
                    "器乐独奏",
                ),
                _ => (
                    &[
                        "热门流行音乐 MV",
                        "华语 经典歌曲 MV",
                    ],
                    "随心漫游",
                ),
            };
            let idx = rand::thread_rng().gen_range(0..kws.len());
            (search_youtube(&state, kws[idx], 18).await?, label)
        }
    };

    pool.retain(|t| filter_listen_duration(t.duration));
    {
        let mut rng = rand::thread_rng();
        pool.shuffle(&mut rng);
    }

    let target = 15usize;
    let mut selected = Vec::with_capacity(target);
    {
        let mut seen = state.seen_discover_ids.write().await;
        if seen.len() > 240 {
            seen.clear();
        }
        for mut track in pool.iter().cloned() {
            if selected.len() >= target {
                break;
            }
            if !seen.contains(&track.id) {
                seen.insert(track.id.clone());
                track.badge = Some(badge.to_string());
                selected.push(track);
            }
        }
        if selected.len() < target {
            for mut track in pool {
                if selected.len() >= target {
                    break;
                }
                if selected.iter().any(|s| s.id == track.id) {
                    continue;
                }
                track.badge = Some(badge.to_string());
                selected.push(track);
            }
        }
    }

    Ok(selected)
}

pub async fn fetch_chart_tracks(
    state: Arc<AppState>,
    source: AudioSource,
    chart_id: String,
) -> Result<Vec<Track>, String> {
    if source == AudioSource::Youtube {
        match chart_id.as_str() {
            "ne-hot" => {
                let (_, mut tracks) = playlist_import::fetch_netease_playlist_tracks(
                    &state,
                    "3778678",
                    50,
                    &AudioSource::Youtube,
                )
                .await?;
                for t in &mut tracks {
                    t.badge = Some("热歌榜".to_string());
                }
                return Ok(tracks);
            }
            "ne-soar" => {
                let (_, mut tracks) = playlist_import::fetch_netease_playlist_tracks(
                    &state,
                    "19723756",
                    50,
                    &AudioSource::Youtube,
                )
                .await?;
                for t in &mut tracks {
                    t.badge = Some("飙升榜".to_string());
                }
                return Ok(tracks);
            }
            _ => {
                let (kws, badge): (&[&str], &str) = match chart_id.as_str() {
                    "yt-chinese" => (
                        &["华语 经典歌曲 MV", "华语 热门歌曲 现场"],
                        "华语热歌",
                    ),
                    "yt-pop" => (
                        &["热门流行音乐 MV", "欧美 经典 流行 翻唱"],
                        "欧美流行",
                    ),
                    "yt-acg" => (
                        &["动漫 歌曲 OP 翻唱", "YOASOBI 音乐 MV"],
                        "日系 ACG",
                    ),
                    "yt-live" => (
                        &["THE FIRST TAKE", "Tiny Desk Concert"],
                        "现场 Live",
                    ),
                    _ => (
                        &["热门流行音乐 MV", "Billboard 流行歌曲 MV"],
                        "全球热歌",
                    ),
                };
                let mut idx = rand::thread_rng().gen_range(0..kws.len());
                let mut tracks = search_youtube(&state, kws[idx], 24).await.unwrap_or_default();
                tracks.retain(|t| filter_listen_duration(t.duration));
                let mut tried = 1usize;
                while tracks.len() < 14 && tried < kws.len() {
                    idx = (idx + 1) % kws.len();
                    tried += 1;
                    if let Ok(extra) = search_youtube(&state, kws[idx], 24).await {
                        for t in extra {
                            if !filter_listen_duration(t.duration) {
                                continue;
                            }
                            if !tracks.iter().any(|x| x.id == t.id) {
                                tracks.push(t);
                            }
                        }
                    }
                }
                for t in &mut tracks {
                    t.badge = Some(badge.to_string());
                }
                return Ok(tracks);
            }
        }
    }

    match chart_id.as_str() {
        "bili-cover" => fetch_bilibili_region(&state, 31, "翻唱精选").await,
        "bili-perform" => fetch_bilibili_region(&state, 59, "演奏精选").await,
        "ne-hot" => {
            let (_, mut tracks) = playlist_import::fetch_netease_playlist_tracks(
                &state,
                "3778678",
                50,
                &AudioSource::Bilibili,
            )
            .await?;
            for t in &mut tracks {
                t.badge = Some("热歌榜".to_string());
            }
            Ok(tracks)
        }
        "ne-soar" => {
            let (_, mut tracks) = playlist_import::fetch_netease_playlist_tracks(
                &state,
                "19723756",
                50,
                &AudioSource::Bilibili,
            )
            .await?;
            for t in &mut tracks {
                t.badge = Some("飙升榜".to_string());
            }
            Ok(tracks)
        }
        "ne-new" => {
            let (_, mut tracks) = playlist_import::fetch_netease_playlist_tracks(
                &state,
                "3779629",
                50,
                &AudioSource::Bilibili,
            )
            .await?;
            for t in &mut tracks {
                t.badge = Some("新歌榜".to_string());
            }
            Ok(tracks)
        }
        _ => fetch_bilibili_ranking(&state, 3, "B站热榜").await,
    }
}
