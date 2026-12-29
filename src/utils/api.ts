import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  AccountStatus,
  AppSettings,
  AudioSource,
  BiliQrCode,
  BiliQrPollResult,
  BiliUserInfo,
  BiliVideoPages,
  DownloadItem,
  LyricSearchResult,
  LyricState,
  Playlist,
  ResolvedStream,
  SearchDurationFilter,
  SearchResultPage,
  SearchSort,
  Track,
  YtDeviceCode,
  YtDevicePollResult,
} from '../types';

export const getSettings = () => invoke<AppSettings>('get_settings');
export const saveSettings = (settings: AppSettings) =>
  invoke<void>('save_settings', { settings });

export const getPlaylists = () => invoke<Playlist[]>('get_playlists');
export const savePlaylists = (playlists: Playlist[]) =>
  invoke<void>('save_playlists', { playlists });

export const checkYtDlp = (path: string) =>
  invoke<string>('check_yt_dlp', { path });
export const downloadYtDlp = () => invoke<string>('download_yt_dlp');
export const updateYtDlp = () => invoke<string>('update_yt_dlp');

export const searchTracks = (query: string, source: AudioSource) =>
  invoke<Track[]>('search_tracks', { query, source });
export const searchTracksPaged = (
  query: string,
  source: AudioSource,
  page = 1,
  sort: SearchSort = 'relevance',
  durationFilter: SearchDurationFilter = 'all',
) =>
  invoke<SearchResultPage>('search_tracks_paged', {
    query,
    source,
    page,
    sort,
    durationFilter,
  });
export const getBiliPages = (bvid: string) =>
  invoke<BiliVideoPages>('get_bili_pages', { bvid });
export const importExternalPlaylist = (
  input: string,
  preferSource: AudioSource,
) =>
  invoke<Playlist>('import_external_playlist', { input, preferSource });
export const matchTrackCandidates = (
  title: string,
  artist: string,
  duration: number | null | undefined,
  source: AudioSource,
) =>
  invoke<Track[]>('match_track_candidates', {
    title,
    artist,
    duration: duration ?? null,
    source,
  });
export const autoMatchTrack = (track: Track, preferSource: AudioSource) =>
  invoke<Track>('auto_match_track', { track, preferSource });

export const fetchDiscover = (
  source: AudioSource,
  category: string,
  refresh: boolean,
) => invoke<Track[]>('fetch_discover', { source, category, refresh });

export const fetchRoam = (source: AudioSource, scene: string) =>
  invoke<Track[]>('fetch_roam', { source, scene });

export const fetchChart = (source: AudioSource, chartId: string) =>
  invoke<Track[]>('fetch_chart', { source, chartId });

export const getPlayHistory = () => invoke<Track[]>('get_play_history');
export const recordPlayHistory = (track: Track) =>
  invoke<Track[]>('record_play_history', { track });
export const removeHistoryItem = (trackId: string) =>
  invoke<Track[]>('remove_history_item', { trackId });
export const clearPlayHistory = () => invoke<void>('clear_play_history');

export const resolveAudio = (track: Track, forceRefresh = false) =>
  invoke<ResolvedStream>('resolve_audio', { track, forceRefresh });

export const clearAudioCache = () => invoke<void>('clear_audio_cache');
export const getCacheCount = () => invoke<number>('get_cache_count');

export const fetchAutoLyrics = (
  title: string,
  artist: string,
  duration?: number | null,
  bvid?: string | null,
  aid?: number | null,
  cid?: number | null,
  ytVideoId?: string | null,
) =>
  invoke<LyricSearchResult>('fetch_auto_lyrics', {
    title,
    artist,
    duration: duration ?? null,
    bvid: bvid ?? null,
    aid: aid ?? null,
    cid: cid ?? null,
    ytVideoId: ytVideoId ?? null,
  });

export const searchManualLyrics = (keyword: string, duration?: number | null) =>
  invoke<LyricSearchResult>('search_manual_lyrics', {
    keyword,
    duration: duration ?? null,
  });

export const readLocalLrc = (path: string) =>
  invoke<string>('read_local_lrc', { path });

export const biliQrGenerate = () => invoke<BiliQrCode>('bili_qr_generate');
export const biliQrPoll = (qrcodeKey: string) =>
  invoke<BiliQrPollResult>('bili_qr_poll', { qrcodeKey });
export const openBiliLoginWindow = () =>
  invoke<void>('open_bili_login_window');
export const syncBiliLoginCookies = () =>
  invoke<BiliUserInfo>('sync_bili_login_cookies');
export const importBiliBrowserCookies = (browser: string) =>
  invoke<BiliUserInfo>('import_bili_browser_cookies', { browser });
export const biliLogout = () => invoke<void>('bili_logout');
export const saveBiliCookie = (cookie: string) =>
  invoke<BiliUserInfo>('save_bili_cookie', { cookie });

export const ytDeviceStart = () => invoke<YtDeviceCode>('yt_device_start');
export const ytDevicePoll = (deviceCode: string) =>
  invoke<YtDevicePollResult>('yt_device_poll', { deviceCode });
export const openExternalUrl = (url: string) =>
  invoke<void>('open_external_url', { url });

export const openYoutubeLoginWindow = () =>
  invoke<void>('open_youtube_login_window');
export const syncYoutubeLoginCookies = () =>
  invoke<boolean>('sync_youtube_login_cookies');
export const youtubeLogout = () => invoke<void>('youtube_logout');
export const getAccountStatus = () =>
  invoke<AccountStatus>('get_account_status');

export const startDownload = (track: Track, lrcText?: string | null) =>
  invoke<DownloadItem>('start_download', {
    track,
    lrcText: lrcText ?? null,
  });
export const getDownloads = () => invoke<DownloadItem[]>('get_downloads');
export const deleteDownload = (id: string, deleteFile: boolean) =>
  invoke<DownloadItem[]>('delete_download', { id, deleteFile });
export const clearCompletedDownloads = () =>
  invoke<DownloadItem[]>('clear_completed_downloads');
export const openDownloadFolder = (filePath?: string | null) =>
  invoke<void>('open_download_folder', { filePath: filePath ?? null });

export const toggleLyricWindow = () => invoke<boolean>('toggle_lyric_window');
export const setLyricLocked = (locked: boolean) =>
  invoke<boolean>('set_lyric_locked', { locked });
export const getLyricState = () => invoke<LyricState>('get_lyric_state');
export const updateTrayStatus = (payload: {
  title: string;
  artist: string;
  playing: boolean;
  muted: boolean;
  playMode: string;
}) => invoke<void>('update_tray_status', payload);

export async function pickLrcFile(): Promise<string | null> {
  const selected = await open({
    title: '选择本地 LRC 歌词文件',
    multiple: false,
    filters: [{ name: 'LRC 歌词', extensions: ['lrc', 'txt'] }],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickYtDlpExecutable(): Promise<string | null> {
  const selected = await open({
    title: '选择 yt-dlp 可执行文件',
    multiple: false,
    filters: [{ name: '可执行文件', extensions: ['exe', 'cmd', 'bat'] }],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickDirectory(): Promise<string | null> {
  const selected = await open({
    title: '选择音频下载目录',
    directory: true,
    multiple: false,
  });
  return typeof selected === 'string' ? selected : null;
}
