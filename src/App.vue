<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue';
import { getVersion } from '@tauri-apps/api/app';
import { emitTo, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import QRCode from 'qrcode';
import {
  Check,
  Compass,
  Download,
  FileText,
  Heart,
  History,
  LayoutGrid,
  List,
  ListMusic,
  Lock,
  Music2,
  Pause,
  Play,
  Plus,
  Radio,
  Repeat,
  Repeat1,
  Search,
  Settings,
  Shuffle,
  SkipBack,
  SkipForward,
  TrendingUp,
  Unlock,
  Volume2,
  VolumeX,
} from 'lucide-vue-next';
import {
  biliLogout,
  biliQrGenerate,
  biliQrPoll,
  checkYtDlp,
  clearAudioCache,
  clearCompletedDownloads,
  deleteDownload,
  downloadYtDlp,
  fetchAutoLyrics,
  fetchChart,
  fetchDiscover,
  fetchRoam,
  getAccountStatus,
  getBiliPages,
  getCacheCount,
  getDownloads,
  getLyricState,
  getPlayHistory,
  getPlaylists,
  getSettings,
  clearPlayHistory,
  recordPlayHistory,
  removeHistoryItem,
  importBiliBrowserCookies,
  openBiliLoginWindow,
  openDownloadFolder,
  openExternalUrl,
  openYoutubeLoginWindow,
  pickDirectory,
  pickLrcFile,
  pickYtDlpExecutable,
  readLocalLrc,
  resolveAudio,
  saveBiliCookie,
  savePlaylists,
  saveSettings,
  searchManualLyrics,
  searchTracks,
  searchTracksPaged,
  setLyricLocked,
  startDownload,
  syncBiliLoginCookies,
  syncYoutubeLoginCookies,
  toggleLyricWindow,
  updateTrayStatus,
  updateYtDlp,
  youtubeLogout,
  ytDevicePoll,
  ytDeviceStart,
  autoMatchTrack,
  importExternalPlaylist,
  matchTrackCandidates,
} from './utils/api';
import { findActiveLyricIndex, formatTime, parseLrc } from './utils/lrc';
import type {
  AccountStatus,
  AppSettings,
  AudioSource,
  BiliPage,
  BiliVideoPages,
  DownloadItem,
  LyricCandidate,
  LyricLine,
  LyricPayload,
  LyricStylePayload,
  Playlist,
  PlayMode,
  SearchDurationFilter,
  SearchSort,
  ThemeMode,
  Track,
  YtDeviceCode,
} from './types';

type ViewMode =
  | 'search'
  | 'discover'
  | 'roam'
  | 'charts'
  | 'history'
  | 'playlist'
  | 'lyrics'
  | 'downloads'
  | 'accounts'
  | 'settings';

interface RoamScene {
  id: string;
  label: string;
  desc: string;
  tag: string;
}

const ROAM_SCENES: RoamScene[] = [
  { id: 'night', label: '深夜助眠', desc: '安静治愈 · 柔声翻唱与晚安钢琴', tag: '夜晚' },
  { id: 'focus', label: '专注工作', desc: 'Lo-Fi 节奏与轻量纯音背景', tag: '专注' },
  { id: 'commute', label: '通勤提神', desc: '轻快流行与节奏感强单曲', tag: '活力' },
  { id: 'chinese', label: '华语经典', desc: '百听不厌的华语金曲回忆', tag: '经典' },
  { id: 'cover', label: '翻唱宝藏', desc: 'B站高口碑神仙翻唱精选', tag: '翻唱' },
  { id: 'acg', label: '二次元燃曲', desc: '动漫主题曲与日系热门单曲', tag: 'ACG' },
  { id: 'live', label: '现场 Live', desc: '身临其境的舞台与不插电演出', tag: '现场' },
  { id: 'instrumental', label: '器乐独奏', desc: '钢琴、吉他与质感弦乐演奏', tag: '器乐' },
];

const BILI_CHART_LIST = [
  { id: 'bili-music', label: 'B站音乐热榜' },
  { id: 'bili-cover', label: 'B站翻唱榜' },
  { id: 'bili-perform', label: 'B站演奏榜' },
  { id: 'ne-hot', label: '热歌榜 Top 50' },
  { id: 'ne-soar', label: '飙升榜 Top 50' },
  { id: 'ne-new', label: '新歌榜 Top 50' },
];

const YT_CHART_LIST = [
  { id: 'yt-global', label: '全球热歌' },
  { id: 'yt-chinese', label: '华语热歌' },
  { id: 'yt-pop', label: '欧美流行' },
  { id: 'yt-acg', label: '日系 / ACG' },
  { id: 'yt-live', label: '现场 Live' },
  { id: 'ne-hot', label: '热歌榜 Top 50' },
  { id: 'ne-soar', label: '飙升榜 Top 50' },
];

interface ToastItem {
  id: number;
  text: string;
  kind: 'info' | 'ok' | 'error';
  actionLabel?: string;
  onAction?: () => void;
}

const LYRIC_PALETTE = [
  { color: '#f8fafc', label: '经典亮白' },
  { color: '#7dd3fc', label: '帆青' },
  { color: '#fde68a', label: '暖金' },
];

const CACHE_PRESETS = [2, 6, 12, 24, 48];

const BILI_CATEGORIES = [
  { id: 'all', label: '歌单合集' },
  { id: 'rcmd', label: '猜你喜欢' },
  { id: 'cover', label: '翻唱' },
  { id: 'live', label: '音乐现场' },
  { id: 'original', label: '原创' },
  { id: 'perform', label: '器乐演奏' },
  { id: 'mv', label: 'MV 精选' },
  { id: 'chill', label: '纯音乐/助眠' },
];

const YT_CATEGORIES = [
  { id: 'all', label: '音乐合集' },
  { id: 'chinese', label: '华语热歌' },
  { id: 'pop', label: '欧美流行' },
  { id: 'live', label: 'Live 现场' },
  { id: 'instrumental', label: '纯音乐/钢琴' },
  { id: 'lofi', label: 'Lo-Fi/助眠' },
  { id: 'acg', label: '日系/ACG' },
];

const view = ref<ViewMode>('discover');
const discoverLayout = ref<'grid' | 'list'>('grid');
const searchSource = ref<AudioSource>('bilibili');
const discoverSource = ref<AudioSource>('bilibili');
const discoverCategory = ref('all');
const discoverLoading = ref(false);
const discoverResults = ref<Track[]>([]);

// Roam radio state
const roamSource = ref<AudioSource>('bilibili');
const roamScene = ref('chinese');
const roamActive = ref(false);
const roamLoading = ref(false);
const roamTracks = ref<Track[]>([]);
const roamFetchingMore = ref(false);

// Charts state
const chartSource = ref<AudioSource>('bilibili');
const activeChartId = ref('bili-music');
const chartLoading = ref(false);
const chartTracks = ref<Track[]>([]);

// Play history state
const playHistory = ref<Track[]>([]);

// Custom context menu state
const ctxMenu = reactive<{
  visible: boolean;
  x: number;
  y: number;
  mode: 'track' | 'playlist' | 'blank';
  track: Track | null;
  trackList: Track[];
  playlist: Playlist | null;
  sourceView: string;
}>({
  visible: false,
  x: 0,
  y: 0,
  mode: 'blank',
  track: null,
  trackList: [],
  playlist: null,
  sourceView: '',
});
const ctxMenuRef = ref<HTMLElement | null>(null);
const ctxShowPlaylistSub = ref(false);
const ctxSubFlipLeft = ref(false);

const searchQuery = ref('');
const searchInputRef = ref<HTMLInputElement | null>(null);
const showSearchHistory = ref(false);
const searching = ref(false);
const searchResults = ref<Track[]>([]);
const searchPage = ref(1);
const searchHasMore = ref(false);
const searchSort = ref<SearchSort>('relevance');
const searchDurationFilter = ref<SearchDurationFilter>('all');
const lastSearchedQuery = ref('');
const showSortDropdown = ref(false);
const showDurationDropdown = ref(false);
const showBiliBrowserMenu = ref(false);

const SEARCH_SORT_OPTIONS: { value: SearchSort; label: string }[] = [
  { value: 'relevance', label: '综合相关' },
  { value: 'latest', label: '最新发布' },
  { value: 'popular', label: '最多播放' },
  { value: 'duration_desc', label: '时长最长' },
  { value: 'duration_asc', label: '时长最短' },
];

const SEARCH_DURATION_OPTIONS: { value: SearchDurationFilter; label: string }[] = [
  { value: 'all', label: '全部时长' },
  { value: 'short', label: '4分钟内' },
  { value: 'medium', label: '4-20分钟' },
  { value: 'long', label: '20分钟以上' },
];

const currentSortLabel = computed(
  () => SEARCH_SORT_OPTIONS.find((o) => o.value === searchSort.value)?.label ?? '综合相关',
);
const currentDurationLabel = computed(
  () => SEARCH_DURATION_OPTIONS.find((o) => o.value === searchDurationFilter.value)?.label ?? '全部时长',
);

const newKeyword = ref('');
const toasts = ref<ToastItem[]>([]);
let toastSeq = 1;

const playlists = ref<Playlist[]>([]);
const activePlaylistId = ref('favorites');
const playlistFilter = ref('');
const showNewPlaylistInput = ref(false);
const newPlaylistName = ref('');
const renamingPlaylistId = ref<string | null>(null);
const renameText = ref('');

// Multi-part episode modal
const episodesModal = ref<BiliVideoPages | null>(null);
const episodesLoading = ref(false);

// External playlist import modal
const showImportModal = ref(false);
const importInput = ref('');
const importPreferSource = ref<AudioSource>('bilibili');
const importing = ref(false);

// Match / switch source modal
const matchModalTrack = ref<Track | null>(null);
const matchSource = ref<AudioSource>('bilibili');
const matchCandidates = ref<Track[]>([]);
const matchLoading = ref(false);

const downloads = ref<DownloadItem[]>([]);

const account = reactive<AccountStatus>({
  bili: { loggedIn: false, uname: '', face: '', mid: '' },
  youtubeHasCookies: false,
  youtubeOauthSignedIn: false,
  youtubeBrowser: '',
});
const qrDataUrl = ref('');
const qrKey = ref('');
const qrMessage = ref('');
const qrLoading = ref(false);
let qrPollTimer: number | null = null;
const biliSyncing = ref(false);
const biliBrowserImporting = ref(false);

const ytDevice = ref<YtDeviceCode | null>(null);
const ytDeviceMsg = ref('');
let ytDevicePollTimer: number | null = null;
const ytSyncing = ref(false);

const settings = reactive<AppSettings>({
  ytDlpPath: '',
  youtubeProxy: '',
  bilibiliCookie: '',
  volume: 0.85,
  playMode: 'order',
  lyricFontSize: 25,
  lyricColor: '#f8fafc',
  theme: 'system',
  youtubeBrowserCookies: '',
  recommendKeywords: [
    '音乐', '歌', '翻唱', 'MV', 'Live', '现场', '演奏', '钢琴',
    '纯音乐', 'OST', '电台', '助眠', 'Lo-Fi', '弹唱', '单曲', 'BGM',
  ],
  downloadDir: '',
  cacheTtlHours: 6,
  searchHistory: [],
  globalShortcutsEnabled: true,
  shortcutPlayPause: 'Ctrl+Alt+P',
  shortcutPrev: 'Ctrl+Alt+Left',
  shortcutNext: 'Ctrl+Alt+Right',
  shortcutLyric: 'Ctrl+Alt+L',
  youtubeFallbackApi: '',
  youtubeAutoBiliFallback: true,
  startupPlayMode: 'resume',
  firstRunTrackUrl: 'BV1ku2KzWEas',
  firstRunPlayed: false,
  lastTrack: null,
  lastPosition: 0,
});
type ShortcutField = 'shortcutPlayPause' | 'shortcutPrev' | 'shortcutNext' | 'shortcutLyric';
const recordingShortcut = ref<ShortcutField | null>(null);
let lastSavedPosAt = 0;
let pendingResumePosition: number | null = null;
let pausedAtMs: number | null = null;
const LONG_PAUSE_REFRESH_MS = 15 * 60 * 1000;
const manualBiliCookie = ref('');
const showManualBiliCookie = ref(false);
const savingBiliCookie = ref(false);
const ytDlpStatus = ref<{ ok: boolean; text: string } | null>(null);
const downloadingYtDlp = ref(false);
const updatingYtDlp = ref(false);
const cacheCount = ref(0);
const savingSettings = ref(false);
const settingsSavedAt = ref('');
let settingsReady = false;
let autoSaveTimer: number | null = null;

// App Auto-Updater
const appVersion = ref('1.0.0');
const checkingUpdate = ref(false);
const installingUpdate = ref(false);
const updateDownloadPct = ref(0);
const updateStatusText = ref('');
const updateStatusOk = ref(true);
let pendingUpdate: Update | null = null;

// Playback state
const audioRef = ref<HTMLAudioElement | null>(null);
const queue = ref<Track[]>([]);
const showQueueDrawer = ref(false);
const showEpisodesPopover = ref(false);
const popoverEpisodes = ref<BiliVideoPages | null>(null);
const popoverEpisodesLoading = ref(false);

const showLrcPopover = ref(false);
const lrcInputFocused = ref(false);
let lrcCloseTimer: number | null = null;

function openLrcPopover() {
  if (lrcCloseTimer !== null) {
    window.clearTimeout(lrcCloseTimer);
    lrcCloseTimer = null;
  }
  showLrcPopover.value = true;
}

function scheduleCloseLrcPopover() {
  if (lrcInputFocused.value) return;
  if (lrcCloseTimer !== null) window.clearTimeout(lrcCloseTimer);
  if (autoSaveTimer !== null) window.clearTimeout(autoSaveTimer);
  lrcCloseTimer = window.setTimeout(() => {
    if (!lrcInputFocused.value) showLrcPopover.value = false;
    lrcCloseTimer = null;
  }, 220);
}

function toggleLrcPopover() {
  showLrcPopover.value = !showLrcPopover.value;
}

function closeAllPopovers() {
  showQueueDrawer.value = false;
  showEpisodesPopover.value = false;
  showSearchHistory.value = false;
  showSortDropdown.value = false;
  showDurationDropdown.value = false;
  showBiliBrowserMenu.value = false;
  closeCtxMenu();
}

function toggleQueuePopover() {
  const next = !showQueueDrawer.value;
  showEpisodesPopover.value = false;
  showQueueDrawer.value = next;
}

async function toggleEpisodesPopover() {
  if (!currentTrack.value) return;
  const next = !showEpisodesPopover.value;
  showQueueDrawer.value = false;
  showEpisodesPopover.value = next;
  if (!next) return;
  const bvid = extractBvid(currentTrack.value);
  if (!bvid) return;
  if (popoverEpisodes.value?.bvid === bvid && popoverEpisodes.value.pages.length > 0) return;
  popoverEpisodesLoading.value = true;
  popoverEpisodes.value = { bvid, aid: 0, title: currentTrack.value.title, artist: currentTrack.value.artist, cover: currentTrack.value.cover, pages: [] };
  try {
    popoverEpisodes.value = await getBiliPages(bvid);
  } catch (err) {
    showEpisodesPopover.value = false;
    showStatus(`获取分集失败：${String(err)}`, 'error', 4000);
  } finally {
    popoverEpisodesLoading.value = false;
  }
}

function syncTrayStatus() {
  void updateTrayStatus({
    title: currentTrack.value?.title ?? '',
    artist: currentTrack.value?.artist ?? '',
    playing: isPlaying.value,
    muted: settings.volume <= 0,
    playMode: settings.playMode,
  }).catch(() => {});
}
const currentIndex = ref(-1);
const currentTrack = ref<Track | null>(null);
const isPlaying = ref(false);
const isResolving = ref(false);
const fromCache = ref(false);
const isLocalPlaying = ref(false);
const currentTime = ref(0);
const duration = ref(0);
const isSeeking = ref(false);
const seekDraft = ref(0);
const prevVolume = ref(0.85);
let retriedCurrentTrack = false;

// Lyrics state
const lyricLines = ref<LyricLine[]>([]);
const lyricRawText = ref('');
const lyricCandidates = ref<LyricCandidate[]>([]);
const selectedCandidateId = ref('');
const lyricManualKeyword = ref('');
const lyricOffsetSec = ref(0);
const lyricSource = ref('');
const lyricMatchedTitle = ref('');
const lyricLoading = ref(false);
const activeLyricIndex = ref(-1);
const lyricVisible = ref(false);
const lyricLocked = ref(false);
const lyricScrollRef = ref<HTMLElement | null>(null);
let userScrollingLyricUntil = 0;

const currentRoamSceneMeta = computed(
  () => ROAM_SCENES.find((s) => s.id === roamScene.value) ?? ROAM_SCENES[0],
);

const roamPreviewTrack = computed<Track | null>(() => {
  if (roamActive.value && currentTrack.value) return currentTrack.value;
  return roamTracks.value[0] ?? null;
});

const currentChartList = computed(() =>
  chartSource.value === 'bilibili' ? BILI_CHART_LIST : YT_CHART_LIST,
);

let lastSentLyricKey = '';
const unlisteners: UnlistenFn[] = [];
let systemThemeMq: MediaQueryList | null = null;

const categories = computed(() =>
  discoverSource.value === 'bilibili' ? BILI_CATEGORIES : YT_CATEGORIES,
);

const displayedDiscoverTracks = computed(() => discoverResults.value);

const activeDownloadCount = computed(
  () => downloads.value.filter((d) => d.status === 'downloading' || d.status === 'queued').length,
);

const completedDownloadMap = computed(() => {
  const map = new Map<string, string>();
  for (const d of downloads.value) {
    if (d.status === 'completed' && d.filePath) {
      map.set(d.track.id, d.filePath);
    }
  }
  return map;
});

const ytSignedIn = computed(
  () => account.youtubeOauthSignedIn || account.youtubeHasCookies,
);

const detectedSource = computed<AudioSource | null>(() => {
  const q = searchQuery.value.trim();
  if (!q) return null;
  if (/^BV[0-9A-Za-z]{10}$/i.test(q) || /^av\d+$/i.test(q)) return 'bilibili';
  const lower = q.toLowerCase();
  if (lower.startsWith('http://') || lower.startsWith('https://')) {
    if (lower.includes('bilibili.com') || lower.includes('b23.tv')) return 'bilibili';
    if (
      lower.includes('youtube.com') ||
      lower.includes('youtu.be') ||
      lower.includes('music.youtube.com')
    ) {
      return 'youtube';
    }
  }
  return null;
});

watch(detectedSource, (d) => {
  if (d) searchSource.value = d;
});

const favoritesPlaylist = computed(
  () => playlists.value.find((p) => p.id === 'favorites') ?? playlists.value[0] ?? null,
);

const favoriteIds = computed(() => {
  const set = new Set<string>();
  for (const t of favoritesPlaylist.value?.tracks ?? []) set.add(t.id);
  return set;
});

const activePlaylist = computed(
  () => playlists.value.find((p) => p.id === activePlaylistId.value) ?? null,
);

const filteredPlaylistTracks = computed(() => {
  const tracks = activePlaylist.value?.tracks ?? [];
  const kw = playlistFilter.value.trim().toLowerCase();
  if (!kw) return tracks;
  return tracks.filter(
    (t) =>
      t.title.toLowerCase().includes(kw) || t.artist.toLowerCase().includes(kw),
  );
});

const displayProgress = computed(() =>
  isSeeking.value ? seekDraft.value : currentTime.value,
);

const progressPct = computed(() => {
  if (!duration.value || duration.value <= 0) return '0%';
  const ratio = Math.max(0, Math.min(1, displayProgress.value / duration.value));
  return `${(ratio * 100).toFixed(2)}%`;
});

const volumePct = computed(() => `${Math.round(Math.max(0, Math.min(1, settings.volume)) * 100)}%`);

const playModeLabel = computed(() => {
  if (settings.playMode === 'loop') return '单曲循环';
  if (settings.playMode === 'shuffle') return '随机播放';
  return '顺序播放';
});

function extractBvid(track: Track): string | null {
  if (track.source !== 'bilibili') return null;
  const m = `${track.id} ${track.pageUrl}`.match(/(BV[0-9A-Za-z]{10})/i);
  return m ? m[1] : null;
}

function extractYtId(track: Track): string | null {
  if (track.source !== 'youtube') return null;
  if (track.id.startsWith('yt:')) return track.id.slice(3);
  const m = track.pageUrl.match(/[?&]v=([^&]+)/);
  return m ? m[1] : null;
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return '';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function applyTheme(mode: ThemeMode) {
  let effective: 'dark' | 'light' = 'dark';
  if (mode === 'light') effective = 'light';
  else if (mode === 'dark') effective = 'dark';
  else effective = systemThemeMq?.matches ? 'dark' : 'light';
  document.documentElement.dataset.theme = effective;
}

function setTheme(mode: ThemeMode) {
  settings.theme = mode;
  applyTheme(mode);
  void persistSettings();
}

function showStatus(
  text: string,
  kind: 'info' | 'ok' | 'error' = 'info',
  autoHideMs = 3600,
  actionLabel?: string,
  onAction?: () => void,
) {
  const id = toastSeq++;
  toasts.value.push({ id, text, kind, actionLabel, onAction });
  if (toasts.value.length > 3) toasts.value.shift();
  if (autoHideMs > 0) window.setTimeout(() => dismissToast(id), autoHideMs);
}

function dismissToast(id: number) {
  toasts.value = toasts.value.filter((t) => t.id !== id);
}

function isLiked(trackId?: string | null): boolean {
  return !!trackId && favoriteIds.value.has(trackId);
}

async function toggleFavorite(track: Track) {
  let fav = favoritesPlaylist.value;
  if (!fav) {
    fav = { id: 'favorites', name: '我喜欢的音乐', tracks: [] };
    playlists.value.unshift(fav);
  }
  const idx = fav.tracks.findIndex((t) => t.id === track.id);
  if (idx >= 0) {
    fav.tracks.splice(idx, 1);
    showStatus(`已取消喜欢「${track.title}」`, 'info', 2000);
  } else {
    fav.tracks.unshift({ ...track });
    showStatus(`已添加到「${fav.name}」`, 'ok', 2000);
  }
  await persistPlaylists();
}

async function persistSettings() {
  await saveSettings({ ...settings });
}

async function persistPlaylists() {
  await savePlaylists(playlists.value);
}

async function refreshCacheCount() {
  try {
    cacheCount.value = await getCacheCount();
  } catch {
    // ignore
  }
}

async function refreshAccountStatus() {
  try {
    const res = await getAccountStatus();
    account.bili = res.bili;
    account.youtubeHasCookies = res.youtubeHasCookies;
    account.youtubeOauthSignedIn = res.youtubeOauthSignedIn;
    account.youtubeBrowser = res.youtubeBrowser;
  } catch {
    // ignore
  }
}

// Search history
function recordSearchHistory(term: string) {
  const q = term.trim();
  if (!q) return;
  const next = [q, ...settings.searchHistory.filter((item) => item !== q)].slice(0, 20);
  settings.searchHistory = next;
  void persistSettings();
}

function removeSearchHistoryItem(term: string) {
  settings.searchHistory = settings.searchHistory.filter((item) => item !== term);
  void persistSettings();
}

function clearAllSearchHistory() {
  settings.searchHistory = [];
  void persistSettings();
}

function useHistorySearch(term: string) {
  searchQuery.value = term;
  showSearchHistory.value = false;
  void handleSearch(true);
}

// Multi-part episodes (Bilibili)
function buildEpisodeTrack(data: BiliVideoPages, p: BiliPage): Track {
  return {
    id: `bili:${data.bvid}:p${p.page}`,
    source: 'bilibili',
    title: p.part || data.title,
    artist: data.artist,
    duration: p.duration,
    cover: data.cover ?? null,
    pageUrl: `https://www.bilibili.com/video/${data.bvid}?p=${p.page}`,
    badge: `P${p.page}`,
    cid: p.cid,
    aid: data.aid,
    partIndex: p.page,
    pageCount: data.pages.length,
  };
}

async function openEpisodesModal(track: Track) {
  const bvid = extractBvid(track);
  if (!bvid) return;
  episodesLoading.value = true;
  episodesModal.value = { bvid, aid: 0, title: track.title, artist: track.artist, cover: track.cover, pages: [] };
  try {
    const detail = await getBiliPages(bvid);
    episodesModal.value = detail;
    if (detail.pages.length <= 1) {
      showStatus('该视频只有 1 个分集', 'info', 1800);
    }
  } catch (err) {
    episodesModal.value = null;
    showStatus(`获取分集失败：${String(err)}`, 'error', 4500);
  } finally {
    episodesLoading.value = false;
  }
}

async function playEpisode(data: BiliVideoPages, p: BiliPage) {
  const list = data.pages.map((item) => buildEpisodeTrack(data, item));
  const target = list.find((t) => t.cid === p.cid) ?? list[0];
  episodesModal.value = null;
  await playTrackFromList(target, list);
}

async function queueAllEpisodes(data: BiliVideoPages) {
  const list = data.pages.map((item) => buildEpisodeTrack(data, item));
  if (list.length === 0) return;
  queue.value = list;
  currentIndex.value = 0;
  episodesModal.value = null;
  await playCurrentTrack(list[0], false);
}

// Discover & random recommendations
async function loadDiscover(refresh = false) {
  discoverLoading.value = true;
  try {
    const tracks = await fetchDiscover(discoverSource.value, discoverCategory.value, refresh);
    discoverResults.value = tracks;
    if (tracks.length === 0) {
      showStatus('该分类暂未获取到曲目，请点击「换一批」重试', 'info');
    }
  } catch (err) {
    showStatus(String(err), 'error', 6000);
  } finally {
    discoverLoading.value = false;
  }
}

function switchDiscoverSource(next: AudioSource) {
  if (discoverSource.value === next) return;
  discoverSource.value = next;
  discoverCategory.value = 'all';
  void loadDiscover(false);
}

function selectCategory(catId: string) {
  discoverCategory.value = catId;
  void loadDiscover(true);
}

async function addRecommendKeyword() {
  const kw = newKeyword.value.trim();
  if (!kw) return;
  if (!settings.recommendKeywords.includes(kw)) {
    settings.recommendKeywords.push(kw);
    await persistSettings();
    if (view.value === 'discover' && discoverSource.value === 'bilibili' && discoverCategory.value === 'rcmd') {
      void loadDiscover(true);
    }
  }
  newKeyword.value = '';
}

async function removeRecommendKeyword(kw: string) {
  settings.recommendKeywords = settings.recommendKeywords.filter((k) => k !== kw);
  await persistSettings();
  if (view.value === 'discover' && discoverSource.value === 'bilibili' && discoverCategory.value === 'rcmd') {
    void loadDiscover(true);
  }
}

// Accounts: Bilibili (QR / Phone+Password window / Browser import)
function stopQrPolling() {
  if (qrPollTimer !== null) {
    window.clearInterval(qrPollTimer);
    qrPollTimer = null;
  }
}

async function startBiliQrLogin() {
  stopQrPolling();
  qrLoading.value = true;
  qrMessage.value = '正在生成二维码...';
  try {
    const qr = await biliQrGenerate();
    qrKey.value = qr.qrcodeKey;
    qrDataUrl.value = await QRCode.toDataURL(qr.url, { width: 220, margin: 1 });
    qrMessage.value = '请使用哔哩哔哩 App 扫码';
    qrPollTimer = window.setInterval(async () => {
      if (!qrKey.value) return;
      try {
        const res = await biliQrPoll(qrKey.value);
        qrMessage.value = res.message;
        if (res.code === 0 && res.user) {
          stopQrPolling();
          account.bili = res.user;
          qrDataUrl.value = '';
          qrKey.value = '';
          showStatus(`B站登录成功：${res.user.uname}`, 'ok', 3000);
          if (discoverSource.value === 'bilibili') {
            discoverCategory.value = 'rcmd';
            void loadDiscover(true);
          }
        } else if (res.code === 86038) {
          stopQrPolling();
        }
      } catch (err) {
        qrMessage.value = String(err);
      }
    }, 2000);
  } catch (err) {
    qrMessage.value = String(err);
    showStatus(String(err), 'error');
  } finally {
    qrLoading.value = false;
  }
}

async function handleOpenBiliWindowLogin() {
  try {
    await openBiliLoginWindow();
    showStatus('请在弹窗中用手机号/密码登录 B站，完成后点击「同步 B站登录态」', 'info', 5500);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handleSyncBiliWindowLogin() {
  biliSyncing.value = true;
  try {
    const user = await syncBiliLoginCookies();
    account.bili = user;
    showStatus(`B站登录成功：${user.uname}`, 'ok', 3000);
    if (discoverSource.value === 'bilibili') {
      discoverCategory.value = 'rcmd';
      void loadDiscover(true);
    }
  } catch (err) {
    showStatus(String(err), 'error', 5500);
  } finally {
    biliSyncing.value = false;
  }
}

async function handleImportBiliBrowser(browser: string) {
  showBiliBrowserMenu.value = false;
  if (!browser) return;
  biliBrowserImporting.value = true;
  try {
    const user = await importBiliBrowserCookies(browser);
    account.bili = user;
    showStatus(`已从 ${browser} 导入 B站账号：${user.uname}`, 'ok', 3500);
  } catch (err) {
    showStatus(String(err), 'error', 7000);
  } finally {
    biliBrowserImporting.value = false;
  }
}

async function handleSaveManualBiliCookie() {
  savingBiliCookie.value = true;
  try {
    const user = await saveBiliCookie(manualBiliCookie.value);
    account.bili = user;
    manualBiliCookie.value = '';
    if (user.loggedIn) {
      showStatus(`B站 Cookie 验证成功：${user.uname}`, 'ok', 3000);
      if (discoverSource.value === 'bilibili') {
        discoverCategory.value = 'rcmd';
        void loadDiscover(true);
      }
    } else {
      showStatus('已清除 B站登录态', 'info', 2200);
    }
  } catch (err) {
    showStatus(String(err), 'error', 6000);
  } finally {
    savingBiliCookie.value = false;
  }
}

async function handleBiliLogout() {
  stopQrPolling();
  qrDataUrl.value = '';
  try {
    await biliLogout();
    await refreshAccountStatus();
    showStatus('已退出 B站账号', 'info', 2200);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

// Accounts: YouTube (TV Device Code OAuth - zero Chrome lock issue!)
function stopYtDevicePolling() {
  if (ytDevicePollTimer !== null) {
    window.clearInterval(ytDevicePollTimer);
    ytDevicePollTimer = null;
  }
}

async function startYtDeviceLogin() {
  stopYtDevicePolling();
  ytDeviceMsg.value = '正在请求授权码...';
  try {
    const dc = await ytDeviceStart();
    ytDevice.value = dc;
    ytDeviceMsg.value = '已在浏览器打开激活页，请输入上方 8 位授权码并点击允许';
    await openExternalUrl(dc.verificationUrl).catch(() => {});

    const intervalMs = Math.max(3, dc.interval) * 1000;
    ytDevicePollTimer = window.setInterval(async () => {
      if (!ytDevice.value) return;
      try {
        const res = await ytDevicePoll(ytDevice.value.deviceCode);
        ytDeviceMsg.value = res.message;
        if (res.status === 'approved') {
          stopYtDevicePolling();
          ytDevice.value = null;
          await refreshAccountStatus();
          showStatus('YouTube 设备码授权成功', 'ok', 3200);
        } else if (res.status === 'error') {
          stopYtDevicePolling();
        }
      } catch (err) {
        ytDeviceMsg.value = String(err);
      }
    }, intervalMs);
  } catch (err) {
    ytDeviceMsg.value = '';
    showStatus(String(err), 'error', 6000);
  }
}

async function handleOpenYoutubeLogin() {
  try {
    await openYoutubeLoginWindow();
    showStatus('请在弹出的窗口中完成 Google 登录，然后点击「同步窗口登录态」', 'info', 5500);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handleSyncYoutubeCookies() {
  ytSyncing.value = true;
  try {
    await syncYoutubeLoginCookies();
    await refreshAccountStatus();
    showStatus('YouTube 登录态已自动同步', 'ok', 3000);
  } catch (err) {
    showStatus(String(err), 'error', 6000);
  } finally {
    ytSyncing.value = false;
  }
}

async function handleYoutubeLogout() {
  stopYtDevicePolling();
  ytDevice.value = null;
  try {
    await youtubeLogout();
    settings.youtubeBrowserCookies = '';
    await refreshAccountStatus();
    showStatus('已清除 YouTube 登录态', 'info', 2200);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

// Downloads
async function handleDownloadTrack(track: Track) {
  try {
    const lrcToSave = currentTrack.value?.id === track.id ? lyricRawText.value : null;
    await startDownload(track, lrcToSave);
    showStatus(`已开始下载：${track.title}`, 'ok', 2400);
  } catch (err) {
    showStatus(String(err), 'error', 4500);
  }
}

async function handleDeleteDownload(item: DownloadItem, deleteFile: boolean) {
  try {
    downloads.value = await deleteDownload(item.id, deleteFile);
    showStatus(deleteFile ? '已删除记录与本地文件' : '已移除下载记录', 'info', 2200);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handleClearDownloads() {
  try {
    downloads.value = await clearCompletedDownloads();
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handlePickDownloadDir() {
  const dir = await pickDirectory();
  if (dir) {
    settings.downloadDir = dir;
    await persistSettings();
    showStatus('下载目录已更新', 'ok', 2200);
  }
}

// MediaSession
function updateMediaSessionMetadata(track: Track | null) {
  if (!('mediaSession' in navigator)) return;
  if (!track) {
    navigator.mediaSession.metadata = null;
    return;
  }
  const artwork: MediaImage[] = track.cover ? [{ src: track.cover, sizes: '512x512' }] : [];
  navigator.mediaSession.metadata = new MediaMetadata({
    title: track.title,
    artist: track.artist,
    album: track.source === 'bilibili' ? 'B站' : 'YouTube',
    artwork,
  });
}

function updateMediaSessionPlaybackState() {
  if (!('mediaSession' in navigator)) return;
  navigator.mediaSession.playbackState = isPlaying.value ? 'playing' : 'paused';
}

function updateMediaSessionPosition() {
  if (!('mediaSession' in navigator) || !('setPositionState' in navigator.mediaSession)) return;
  if (!Number.isFinite(duration.value) || duration.value <= 0) return;
  try {
    navigator.mediaSession.setPositionState({
      duration: duration.value,
      position: Math.min(Math.max(0, currentTime.value), duration.value),
      playbackRate: 1,
    });
  } catch {
    // ignore
  }
}

function setupMediaSessionHandlers() {
  if (!('mediaSession' in navigator)) return;
  try {
    navigator.mediaSession.setActionHandler('play', () => {
      if (audioRef.value?.paused) void togglePlay();
    });
    navigator.mediaSession.setActionHandler('pause', () => {
      if (audioRef.value && !audioRef.value.paused) void togglePlay();
    });
    navigator.mediaSession.setActionHandler('previoustrack', () => void playPrev());
    navigator.mediaSession.setActionHandler('nexttrack', () => void playNext(false));
    navigator.mediaSession.setActionHandler('seekto', (details) => {
      if (details.seekTime != null && audioRef.value && Number.isFinite(details.seekTime)) {
        audioRef.value.currentTime = details.seekTime;
        currentTime.value = details.seekTime;
        updateActiveLyric(details.seekTime);
        updateMediaSessionPosition();
      }
    });
  } catch {
    // ignore
  }
}

function formatCapturedShortcut(e: KeyboardEvent): string | null {
  const code = e.code || '';
  const key = e.key || '';
  if (
    ['ControlLeft', 'ControlRight', 'AltLeft', 'AltRight', 'ShiftLeft', 'ShiftRight', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight'].includes(code) ||
    ['Control', 'Alt', 'Shift', 'Meta', 'OS'].includes(key)
  ) {
    return null;
  }

  let mainKey = '';
  if (code.startsWith('Key') && code.length === 4) {
    mainKey = code.slice(3).toUpperCase();
  } else if (code.startsWith('Digit') && code.length === 6) {
    mainKey = code.slice(5);
  } else if (code === 'Space') {
    mainKey = 'Space';
  } else if (code === 'ArrowLeft') {
    mainKey = 'Left';
  } else if (code === 'ArrowRight') {
    mainKey = 'Right';
  } else if (code === 'ArrowUp') {
    mainKey = 'Up';
  } else if (code === 'ArrowDown') {
    mainKey = 'Down';
  } else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    mainKey = code;
  } else if (code === 'Minus') {
    mainKey = '-';
  } else if (code === 'Equal') {
    mainKey = '=';
  } else if (code === 'BracketLeft') {
    mainKey = '[';
  } else if (code === 'BracketRight') {
    mainKey = ']';
  } else if (code === 'Backslash') {
    mainKey = '\\';
  } else if (code === 'Semicolon') {
    mainKey = ';';
  } else if (code === 'Quote') {
    mainKey = "'";
  } else if (code === 'Comma') {
    mainKey = ',';
  } else if (code === 'Period') {
    mainKey = '.';
  } else if (code === 'Slash') {
    mainKey = '/';
  } else if (code === 'Backquote') {
    mainKey = '`';
  } else if (key && key !== 'Process' && key !== 'Unidentified' && key.length === 1) {
    mainKey = key.toUpperCase();
  } else if (key && key !== 'Process' && key !== 'Unidentified') {
    mainKey = key;
  }

  if (!mainKey) return null;

  const mods: string[] = [];
  if (e.ctrlKey || e.metaKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');

  return [...mods, mainKey].join('+');
}

function handleGlobalKeydown(e: KeyboardEvent) {
  if (recordingShortcut.value) {
    e.preventDefault();
    e.stopPropagation();
    const field = recordingShortcut.value;
    if (e.key === 'Escape') {
      recordingShortcut.value = null;
      return;
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      settings[field] = '';
      recordingShortcut.value = null;
      return;
    }
    const combo = formatCapturedShortcut(e);
    if (combo) {
      settings[field] = combo;
      recordingShortcut.value = null;
      showStatus(`已录入快捷键：${combo}（已自动保存）`, 'info', 2000);
    }
    return;
  }

  const target = e.target as HTMLElement | null;
  const tag = target?.tagName ?? '';
  const isEditing =
    tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || !!target?.isContentEditable;

  if ((e.ctrlKey || e.metaKey) && ['k', 'K', 'f', 'F'].includes(e.key)) {
    e.preventDefault();
    view.value = 'search';
    void nextTick(() => {
      searchInputRef.value?.focus();
      searchInputRef.value?.select();
    });
    return;
  }

  if (e.key === 'Escape') {
    if (ctxMenu.visible) closeCtxMenu();
    else if (episodesModal.value) episodesModal.value = null;
    else if (renamingPlaylistId.value) renamingPlaylistId.value = null;
    else if (showQueueDrawer.value) showQueueDrawer.value = false;
    else if (showNewPlaylistInput.value) showNewPlaylistInput.value = false;
    else if (showSearchHistory.value) showSearchHistory.value = false;
    return;
  }

  if (isEditing) return;

  if (e.code === 'Space') {
    e.preventDefault();
    void togglePlay();
  } else if (e.ctrlKey && e.key === 'ArrowRight') {
    e.preventDefault();
    void playNext(false);
  } else if (e.ctrlKey && e.key === 'ArrowLeft') {
    e.preventDefault();
    void playPrev();
  } else if (e.key === 'ArrowRight' && audioRef.value && duration.value > 0) {
    e.preventDefault();
    const t = Math.min(duration.value, audioRef.value.currentTime + 5);
    audioRef.value.currentTime = t;
    currentTime.value = t;
    updateActiveLyric(t);
  } else if (e.key === 'ArrowLeft' && audioRef.value && duration.value > 0) {
    e.preventDefault();
    const t = Math.max(0, audioRef.value.currentTime - 5);
    audioRef.value.currentTime = t;
    currentTime.value = t;
    updateActiveLyric(t);
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    setVolume(Math.min(1, settings.volume + 0.05));
  } else if (e.key === 'ArrowDown') {
    e.preventDefault();
    setVolume(Math.max(0, settings.volume - 0.05));
  }
}

// Lyrics
async function emitDesktopLyric(force = false) {
  const idx = activeLyricIndex.value;
  const lines = lyricLines.value;
  const track = currentTrack.value;

  let current = '';
  let next = '';
  if (lines.length > 0) {
    if (idx >= 0) {
      current = lines[idx]?.text ?? '';
      next = lines[idx + 1]?.text ?? '';
    } else {
      current = track?.title ?? 'SoundSail';
      next = lines[0]?.text ?? '';
    }
  } else if (track) {
    current = track.title;
    next = track.artist;
  } else {
    current = 'SoundSail 桌面歌词';
    next = '播放歌曲后自动同步当前句与下一句';
  }

  const key = `${track?.id ?? ''}::${idx}::${current}::${next}`;
  if (!force && key === lastSentLyricKey) return;
  lastSentLyricKey = key;

  const payload: LyricPayload = { current, next, title: track?.title ?? 'SoundSail' };
  try {
    await emitTo('lyric', 'lyric-update', payload);
  } catch {
    // ignore
  }
}

function updateActiveLyric(timeSec: number) {
  const adjusted = timeSec + lyricOffsetSec.value;
  const nextIdx = findActiveLyricIndex(lyricLines.value, adjusted);
  if (nextIdx !== activeLyricIndex.value) {
    activeLyricIndex.value = nextIdx;
    void emitDesktopLyric();
    void scrollActiveLyricIntoView();
  }
}

function adjustLyricOffset(delta: number) {
  lyricOffsetSec.value = Number((lyricOffsetSec.value + delta).toFixed(1));
  lastSentLyricKey = '';
  updateActiveLyric(currentTime.value);
}

function resetLyricOffset() {
  lyricOffsetSec.value = 0;
  lastSentLyricKey = '';
  updateActiveLyric(currentTime.value);
}

function handleLyricWheel() {
  userScrollingLyricUntil = Date.now() + 3000;
}

async function scrollActiveLyricIntoView(instant = false, force = false) {
  if (view.value !== 'lyrics') return;
  if (!force && Date.now() < userScrollingLyricUntil) return;
  await nextTick();
  const container = lyricScrollRef.value;
  if (!container) return;
  const el = container.querySelector('.lyric-line-row.active') as HTMLElement | null;
  if (!el) return;
  const targetTop = el.offsetTop - container.clientHeight / 2 + el.clientHeight / 2;
  container.scrollTo({
    top: Math.max(0, targetTop),
    behavior: instant ? 'auto' : 'smooth',
  });
}

function handleSelectLyricCandidate() {
  const cand = lyricCandidates.value.find((c) => c.id === selectedCandidateId.value);
  if (cand) applyLyricCandidate(cand);
}

function applyLyricCandidate(cand: LyricCandidate) {
  lyricRawText.value = cand.lrc;
  lyricLines.value = parseLrc(cand.lrc);
  selectedCandidateId.value = cand.id;
  lyricSource.value = cand.source;
  lyricMatchedTitle.value = cand.artist ? `${cand.title} - ${cand.artist}` : cand.title;
  lyricOffsetSec.value = 0;
  activeLyricIndex.value = -1;
  userScrollingLyricUntil = 0;
  lastSentLyricKey = '';
  updateActiveLyric(currentTime.value);
  void scrollActiveLyricIntoView(true, true);
  void emitDesktopLyric(true);
}

async function loadLyricsForTrack(track: Track, forceRemote = false) {
  lyricLoading.value = true;
  lyricLines.value = [];
  lyricRawText.value = '';
  lyricCandidates.value = [];
  selectedCandidateId.value = '';
  lyricSource.value = '';
  lyricMatchedTitle.value = '';
  lyricOffsetSec.value = 0;
  activeLyricIndex.value = -1;
  lastSentLyricKey = '';

  try {
    if (!forceRemote && track.localLrcPath) {
      const raw = await readLocalLrc(track.localLrcPath);
      const parsed = parseLrc(raw);
      if (parsed.length > 0) {
        lyricRawText.value = raw;
        lyricLines.value = parsed;
        lyricSource.value = '本地 LRC';
        lyricMatchedTitle.value = track.localLrcPath.split(/[\\/]/).pop() ?? '';
        updateActiveLyric(currentTime.value);
        await emitDesktopLyric(true);
        return;
      }
    }

    const res = await fetchAutoLyrics(
      track.title,
      track.artist,
      track.duration ?? null,
      extractBvid(track),
      track.aid ?? null,
      track.cid ?? null,
      extractYtId(track),
    );
    lyricCandidates.value = res.candidates;
    if (res.best) applyLyricCandidate(res.best);
    else lyricSource.value = '未匹配';
  } catch {
    lyricSource.value = '获取失败';
  } finally {
    lyricLoading.value = false;
    updateActiveLyric(currentTime.value);
    await emitDesktopLyric(true);
  }
}

async function handleManualLyricSearch() {
  const kw = lyricManualKeyword.value.trim();
  if (!kw) return;
  lyricLoading.value = true;
  try {
    const res = await searchManualLyrics(kw, currentTrack.value?.duration ?? null);
    lyricCandidates.value = res.candidates;
    if (res.best) {
      applyLyricCandidate(res.best);
      showStatus(`已匹配歌词：${res.best.source}`, 'ok', 2000);
    } else {
      showStatus('未搜索到匹配歌词，请更换关键词', 'info');
    }
  } catch (err) {
    showStatus(String(err), 'error');
  } finally {
    lyricLoading.value = false;
  }
}

function attachLocalLrcPathToSavedTrack(trackId: string, lrcPath: string) {
  let changed = false;
  for (const pl of playlists.value) {
    for (const t of pl.tracks) {
      if (t.id === trackId) {
        t.localLrcPath = lrcPath;
        changed = true;
      }
    }
  }
  if (changed) void persistPlaylists();
}

async function handleLoadLocalLrc() {
  if (!currentTrack.value) {
    showStatus('请先播放一首歌曲后再加载歌词文件', 'info');
    return;
  }
  try {
    const filePath = await pickLrcFile();
    if (!filePath) return;
    const raw = await readLocalLrc(filePath);
    const parsed = parseLrc(raw);
    if (parsed.length === 0) {
      showStatus('该文件未包含有效的 LRC 时间戳歌词', 'error');
      return;
    }
    lyricRawText.value = raw;
    lyricLines.value = parsed;
    lyricSource.value = '本地 LRC';
    lyricMatchedTitle.value = filePath.split(/[\\/]/).pop() ?? '';
    currentTrack.value.localLrcPath = filePath;
    attachLocalLrcPathToSavedTrack(currentTrack.value.id, filePath);
    lastSentLyricKey = '';
    updateActiveLyric(currentTime.value);
    await emitDesktopLyric(true);
    showStatus('已加载本地 LRC 歌词', 'ok');
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

// Search & playback
async function handleSearch(resetPage = true) {
  const q = (resetPage ? searchQuery.value : lastSearchedQuery.value || searchQuery.value).trim();
  showSearchHistory.value = false;
  showSortDropdown.value = false;
  showDurationDropdown.value = false;
  if (!q) return;
  if (resetPage) {
    searchPage.value = 1;
    lastSearchedQuery.value = q;
    recordSearchHistory(q);
  }
  view.value = 'search';
  searching.value = true;
  try {
    const res = await searchTracksPaged(
      q,
      searchSource.value,
      searchPage.value,
      searchSort.value,
      searchDurationFilter.value,
    );
    searchResults.value = res.tracks;
    searchHasMore.value = res.hasMore;
    if (res.tracks.length === 0) {
      showStatus('未找到匹配结果，可更换关键词或调整筛选条件', 'info');
    } else if (resetPage && res.tracks.length === 1 && detectedSource.value !== null) {
      await playTrackFromList(res.tracks[0], res.tracks);
    }
  } catch (err) {
    showStatus(String(err), 'error', 6500);
  } finally {
    searching.value = false;
  }
}

function changeSearchPage(delta: number) {
  const next = searchPage.value + delta;
  if (next < 1) return;
  if (delta > 0 && !searchHasMore.value) return;
  searchPage.value = next;
  void handleSearch(false);
}

function selectSearchSort(val: SearchSort) {
  searchSort.value = val;
  showSortDropdown.value = false;
  if (lastSearchedQuery.value.trim()) {
    void handleSearch(true);
  }
}

function selectSearchDuration(val: SearchDurationFilter) {
  searchDurationFilter.value = val;
  showDurationDropdown.value = false;
  if (lastSearchedQuery.value.trim()) {
    void handleSearch(true);
  }
}

function clearSearch() {
  searchQuery.value = '';
  lastSearchedQuery.value = '';
  searchResults.value = [];
  searchPage.value = 1;
  searchHasMore.value = false;
  searchInputRef.value?.focus();
}

async function playTrackFromList(track: Track, list: Track[], isRoam = false) {
  roamActive.value = isRoam;
  queue.value = [...list];
  const idx = queue.value.findIndex((t) => t.id === track.id);
  currentIndex.value = idx >= 0 ? idx : 0;
  await playCurrentTrack(track, false);
}

// Roam Radio
async function loadRoam(sceneId: string, autoPlay = false) {
  roamScene.value = sceneId;
  roamLoading.value = true;
  try {
    const tracks = await fetchRoam(roamSource.value, sceneId);
    roamTracks.value = tracks;
    if (tracks.length === 0) {
      showStatus('当前场景暂未拉取到曲目，请点击「换一批」重试', 'info');
      return;
    }
    if (autoPlay) {
      await playTrackFromList(tracks[0], tracks, true);
    }
  } catch (err) {
    showStatus(String(err), 'error', 5000);
  } finally {
    roamLoading.value = false;
  }
}

function switchRoamSource(next: AudioSource) {
  if (roamSource.value === next) return;
  roamSource.value = next;
  void loadRoam(roamScene.value, false);
}

async function startRoam(sceneId?: string) {
  const target = sceneId ?? roamScene.value;
  if (roamActive.value && target === roamScene.value && currentTrack.value) {
    await togglePlay();
    return;
  }
  if (roamTracks.value.length > 0 && target === roamScene.value) {
    await playTrackFromList(roamTracks.value[0], roamTracks.value, true);
  } else {
    await loadRoam(target, true);
  }
}

async function appendMoreRoamTracks() {
  if (roamFetchingMore.value) return;
  roamFetchingMore.value = true;
  try {
    const more = await fetchRoam(roamSource.value, roamScene.value);
    const existing = new Set(queue.value.map((t) => t.id));
    const fresh = more.filter((t) => !existing.has(t.id));
    if (fresh.length > 0) {
      queue.value = [...queue.value, ...fresh];
      roamTracks.value = [...roamTracks.value, ...fresh].slice(-45);
    }
  } catch {
    // silent
  } finally {
    roamFetchingMore.value = false;
  }
}

// Charts
async function loadChart(chartId: string) {
  activeChartId.value = chartId;
  chartLoading.value = true;
  try {
    chartTracks.value = await fetchChart(chartSource.value, chartId);
  } catch (err) {
    showStatus(String(err), 'error', 5500);
  } finally {
    chartLoading.value = false;
  }
}

function switchChartSource(next: AudioSource) {
  if (chartSource.value === next) return;
  chartSource.value = next;
  const firstChart = next === 'bilibili' ? BILI_CHART_LIST[0].id : YT_CHART_LIST[0].id;
  void loadChart(firstChart);
}

// History
async function handleRemoveHistory(trackId: string) {
  try {
    playHistory.value = await removeHistoryItem(trackId);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handleClearHistory() {
  try {
    await clearPlayHistory();
    playHistory.value = [];
    showStatus('已清空最近播放记录', 'info', 2000);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

// Queue helpers & Context menu
async function insertPlayNext(track: Track) {
  if (queue.value.length === 0 || currentIndex.value < 0) {
    await playTrackFromList(track, [track]);
    return;
  }
  const existingIdx = queue.value.findIndex((t) => t.id === track.id);
  if (existingIdx === currentIndex.value) {
    showStatus('当前正在播放该曲目', 'info', 1600);
    return;
  }
  if (existingIdx >= 0) {
    queue.value.splice(existingIdx, 1);
    if (existingIdx < currentIndex.value) currentIndex.value -= 1;
  }
  queue.value.splice(currentIndex.value + 1, 0, { ...track });
  showStatus(`已设为下一首：${track.title}`, 'ok', 2000);
}

function addToQueueEnd(track: Track) {
  if (queue.value.some((t) => t.id === track.id)) {
    showStatus('该曲目已在播放队列中', 'info', 1600);
    return;
  }
  queue.value.push({ ...track });
  showStatus(`已加入播放队列：${track.title}`, 'ok', 1800);
}

async function copyTrackInfo(track: Track) {
  const text = track.artist ? `${track.title} - ${track.artist}` : track.title;
  try {
    await navigator.clipboard.writeText(text);
    showStatus('已复制歌曲信息', 'ok', 1600);
  } catch {
    showStatus('复制失败，请检查剪贴板权限', 'error', 2000);
  }
}

async function addTrackToPlaylistById(track: Track, plId: string) {
  const pl = playlists.value.find((p) => p.id === plId);
  if (!pl) return;
  if (pl.tracks.some((t) => t.id === track.id)) {
    showStatus(`「${track.title}」已在歌单「${pl.name}」中`, 'info');
    return;
  }
  pl.tracks.push({ ...track });
  await persistPlaylists();
  showStatus(`已加入歌单「${pl.name}」`, 'ok', 2200);
}

function closeCtxMenu() {
  ctxMenu.visible = false;
  ctxShowPlaylistSub.value = false;
}

async function positionCtxMenu(x: number, y: number) {
  ctxMenu.x = x;
  ctxMenu.y = y;
  ctxMenu.visible = true;
  ctxShowPlaylistSub.value = false;
  ctxSubFlipLeft.value = false;
  await nextTick();
  const el = ctxMenuRef.value;
  if (!el) return;
  const w = el.offsetWidth || 180;
  const h = el.offsetHeight || 220;
  if (x + w > window.innerWidth - 8) {
    ctxMenu.x = Math.max(8, window.innerWidth - w - 8);
  }
  if (y + h > window.innerHeight - 8) {
    ctxMenu.y = Math.max(8, window.innerHeight - h - 8);
  }
  ctxSubFlipLeft.value = ctxMenu.x + w + 168 > window.innerWidth - 8;
}

function handleGlobalContextMenu(e: MouseEvent) {
  const target = e.target as HTMLElement | null;
  if (
    target?.closest('input, textarea, [contenteditable="true"]')
  ) {
    return;
  }
  e.preventDefault();
  ctxMenu.mode = 'blank';
  ctxMenu.track = null;
  ctxMenu.trackList = [];
  ctxMenu.playlist = null;
  ctxMenu.sourceView = view.value;
  void positionCtxMenu(e.clientX, e.clientY);
}

function openTrackContextMenu(
  e: MouseEvent,
  track: Track,
  list: Track[],
  sourceView = '',
) {
  ctxMenu.mode = 'track';
  ctxMenu.track = track;
  ctxMenu.trackList = list;
  ctxMenu.playlist = null;
  ctxMenu.sourceView = sourceView;
  void positionCtxMenu(e.clientX, e.clientY);
}

function openPlaylistContextMenu(e: MouseEvent, pl: Playlist) {
  ctxMenu.mode = 'playlist';
  ctxMenu.track = null;
  ctxMenu.trackList = [];
  ctxMenu.playlist = pl;
  ctxMenu.sourceView = 'sidebar-playlist';
  void positionCtxMenu(e.clientX, e.clientY);
}

async function playQueueItem(idx: number) {
  const track = queue.value[idx];
  if (!track) return;
  currentIndex.value = idx;
  await playCurrentTrack(track, false);
}

function removeQueueItem(idx: number) {
  if (idx < 0 || idx >= queue.value.length) return;
  queue.value.splice(idx, 1);
  if (idx < currentIndex.value) currentIndex.value -= 1;
  else if (idx === currentIndex.value) currentIndex.value = -1;
}

function clearQueue() {
  queue.value = [];
  currentIndex.value = -1;
}

async function playCurrentTrack(track: Track, forceRefresh = false) {
  if (!forceRefresh) retriedCurrentTrack = false;
  let workingTrack = { ...track };

  // Auto-index unlinked imported tracks (NetEase / QQ / Plain Text) on Bilibili or YouTube
  if (!workingTrack.pageUrl || !workingTrack.pageUrl.trim()) {
    isResolving.value = true;
    currentTrack.value = workingTrack;
    showStatus(`正在为「${workingTrack.title}」索引可用音频源...`, 'info', 3000);
    try {
      workingTrack = await autoMatchTrack(workingTrack, workingTrack.source || 'bilibili');
      // Sync updated track into playlists and queue
      for (const pl of playlists.value) {
        for (let i = 0; i < pl.tracks.length; i++) {
          if (pl.tracks[i].id === workingTrack.id) pl.tracks[i] = { ...workingTrack };
        }
      }
      for (let i = 0; i < queue.value.length; i++) {
        if (queue.value[i].id === workingTrack.id) queue.value[i] = { ...workingTrack };
      }
    } catch (err) {
      isResolving.value = false;
      showStatus(
        String(err),
        'error',
        6000,
        '手动换源',
        () => openMatchModal(workingTrack),
      );
      return;
    }
  }

  const localHit = workingTrack.localAudioPath || completedDownloadMap.value.get(workingTrack.id) || null;
  const trackToResolve: Track = localHit ? { ...workingTrack, localAudioPath: localHit } : { ...workingTrack };

  currentTrack.value = trackToResolve;
  isResolving.value = true;
  fromCache.value = false;
  isLocalPlaying.value = false;
  if (!forceRefresh) {
    currentTime.value = 0;
    duration.value = workingTrack.duration ?? 0;
  }
  updateMediaSessionMetadata(trackToResolve);

  try {
    const resolved = await resolveAudio(trackToResolve, forceRefresh);
    if (currentTrack.value?.id !== workingTrack.id) return;

    // Update enriched track (contains resolved cid/aid for exact Bilibili CC subtitle!)
    currentTrack.value = resolved.track;
    fromCache.value = resolved.fromCache;
    isLocalPlaying.value = resolved.isLocal;
    if (!forceRefresh) {
      void loadLyricsForTrack(resolved.track);
      void ensureEpisodesLoaded(resolved.track);
    }

    const audio = audioRef.value;
    if (audio) {
      audio.src = resolved.playableUrl;
      audio.volume = settings.volume;
      if (pendingResumePosition !== null && pendingResumePosition > 1) {
        const resumeAt = pendingResumePosition;
        pendingResumePosition = null;
        audio.addEventListener(
          'loadedmetadata',
          () => {
            if (audio.duration && resumeAt < audio.duration - 3) {
              audio.currentTime = resumeAt;
              currentTime.value = resumeAt;
              updateActiveLyric(resumeAt);
            }
          },
          { once: true },
        );
      } else {
        pendingResumePosition = null;
      }
      await audio.play();
      isPlaying.value = true;
      updateMediaSessionPlaybackState();
      updateMediaSessionPosition();
    }
    settings.lastTrack = resolved.track;
    settings.lastPosition = currentTime.value || 0;
    lastSavedPosAt = Date.now();
    void persistSettings();
    void refreshCacheCount();
    void recordPlayHistory(resolved.track)
      .then((h) => {
        playHistory.value = h;
      })
      .catch(() => {});
    if (roamActive.value && queue.value.length - 1 - currentIndex.value <= 2) {
      void appendMoreRoamTracks();
    }
    const prefix = resolved.isLocal ? '离线播放：' : resolved.fromCache ? '命中缓存：' : '纯音频播放：';
    if (!forceRefresh) {
      showStatus(`${prefix}${resolved.track.title}`, 'ok', 2200);
    }
  } catch (err) {
    if (currentTrack.value?.id === workingTrack.id) {
      const msg = String(err);
      const isSourceErr =
        msg.includes('NotSupportedError') ||
        msg.includes('no supported source') ||
        msg.includes('MEDIA_ERR');
      if (isSourceErr && !isLocalPlaying.value && !forceRefresh && !retriedCurrentTrack) {
        retriedCurrentTrack = true;
        pendingResumePosition = currentTime.value > 1 ? currentTime.value : pendingResumePosition;
        await playCurrentTrack(workingTrack, true);
        return;
      }
      isPlaying.value = false;
      updateMediaSessionPlaybackState();
      const friendlyMsg = isSourceErr
        ? '音频源已失效或格式不支持，请点击重播或切换音源'
        : msg;
      const isYtBot = workingTrack.source === 'youtube' && (msg.includes('人机验证') || msg.includes('登录') || msg.includes('设备码'));
      if (isYtBot && settings.youtubeAutoBiliFallback) {
        const switched = await playOnBilibiliFallback(workingTrack, true);
        if (switched) return;
      }
      if (isYtBot) {
        showStatus(friendlyMsg, 'error', 9000, '用 B站同曲播', () => {
          void playOnBilibiliFallback(workingTrack, false);
        });
      } else {
        const isAuthIssue = msg.includes('登录') || msg.includes('账号') || msg.includes('验证');
        showStatus(
          friendlyMsg,
          'error',
          8500,
          isAuthIssue ? '去设置登录' : '换源',
          isAuthIssue ? () => { view.value = 'settings'; } : () => { openMatchModal(workingTrack); },
        );
      }
    }
  } finally {
    if (currentTrack.value?.id === workingTrack.id) isResolving.value = false;
  }
}

async function playOnBilibiliFallback(track: Track, isAuto = false): Promise<boolean> {
  if (!isAuto) {
    showStatus(`正在 B站 搜索「${track.title}」同曲...`, 'info', 2500);
  }
  try {
    const cands = await matchTrackCandidates(track.title, track.artist, track.duration, 'bilibili');
    if (cands.length === 0) {
      if (!isAuto) showStatus('B站暂未找到匹配曲目', 'info');
      return false;
    }
    if (isAuto) {
      showStatus(
        'YouTube 触发人机验证，已自动为你切换 B站同曲播放',
        'info',
        4800,
        '设置',
        () => { view.value = 'settings'; },
      );
    }
    await playTrackFromList(cands[0], cands);
    return true;
  } catch (err) {
    if (!isAuto) showStatus(String(err), 'error');
    return false;
  }
}

// External playlist import & source switching
async function handleImportPlaylist() {
  const input = importInput.value.trim();
  if (!input) return;
  importing.value = true;
  try {
    const pl = await importExternalPlaylist(input, importPreferSource.value);
    playlists.value.push(pl);
    activePlaylistId.value = pl.id;
    view.value = 'playlist';
    showImportModal.value = false;
    importInput.value = '';
    showStatus(`已导入歌单「${pl.name}」（共 ${pl.tracks.length} 首）`, 'ok', 3500);
  } catch (err) {
    showStatus(String(err), 'error', 7000);
  } finally {
    importing.value = false;
  }
}

async function openMatchModal(track: Track, targetSource?: AudioSource) {
  matchModalTrack.value = track;
  matchSource.value = targetSource ?? (track.source === 'bilibili' ? 'bilibili' : 'youtube');
  await refreshMatchCandidates();
}

async function refreshMatchCandidates() {
  const t = matchModalTrack.value;
  if (!t) return;
  matchLoading.value = true;
  matchCandidates.value = [];
  try {
    matchCandidates.value = await matchTrackCandidates(
      t.title,
      t.artist,
      t.duration,
      matchSource.value,
    );
  } catch (err) {
    showStatus(String(err), 'error');
  } finally {
    matchLoading.value = false;
  }
}

async function applyMatchedCandidate(cand: Track) {
  const target = matchModalTrack.value;
  if (!target) return;
  const updated: Track = {
    ...target,
    source: cand.source,
    pageUrl: cand.pageUrl,
    duration: cand.duration ?? target.duration,
    cover: target.cover || cand.cover,
    cid: cand.cid ?? null,
    aid: cand.aid ?? null,
    badge: cand.source === 'bilibili' ? '已索引·B站' : '已索引·YT',
  };

  let changed = false;
  for (const pl of playlists.value) {
    for (let i = 0; i < pl.tracks.length; i++) {
      if (pl.tracks[i].id === target.id) {
        pl.tracks[i] = { ...updated };
        changed = true;
      }
    }
  }
  if (changed) void persistPlaylists();
  for (let i = 0; i < queue.value.length; i++) {
    if (queue.value[i].id === target.id) queue.value[i] = { ...updated };
  }

  matchModalTrack.value = null;
  await playCurrentTrack(updated, true);
}

async function togglePlay() {
  const audio = audioRef.value;
  if (!currentTrack.value) {
    if (queue.value.length > 0) {
      currentIndex.value = 0;
      await playCurrentTrack(queue.value[0]);
    } else if (displayedDiscoverTracks.value.length > 0) {
      await playTrackFromList(displayedDiscoverTracks.value[0], displayedDiscoverTracks.value);
    }
    return;
  }
  if (!audio) return;
  if (audio.paused) {
    const pausedTooLong = pausedAtMs !== null && Date.now() - pausedAtMs > LONG_PAUSE_REFRESH_MS;
    const needsRefresh =
      !isLocalPlaying.value &&
      (pausedTooLong || audio.error !== null || audio.readyState === 0 || !audio.currentSrc);

    if (needsRefresh) {
      const resumePos = currentTime.value || audio.currentTime || 0;
      pendingResumePosition = resumePos > 1 ? resumePos : null;
      pausedAtMs = null;
      retriedCurrentTrack = true;
      await playCurrentTrack(currentTrack.value, true);
      return;
    }

    try {
      await audio.play();
      pausedAtMs = null;
      isPlaying.value = true;
      updateMediaSessionPlaybackState();
    } catch (err) {
      // 暂停过久或直链失效时自动静默刷新直链并从断点恢复
      if (!isLocalPlaying.value) {
        const resumePos = currentTime.value || audio.currentTime || 0;
        pendingResumePosition = resumePos > 1 ? resumePos : null;
        pausedAtMs = null;
        retriedCurrentTrack = true;
        await playCurrentTrack(currentTrack.value, true);
        return;
      }
      showStatus(`无法继续播放：${String(err)}`, 'error');
    }
  } else {
    audio.pause();
    pausedAtMs = Date.now();
    isPlaying.value = false;
    settings.lastTrack = currentTrack.value;
    settings.lastPosition = currentTime.value || audio.currentTime || 0;
    void persistSettings();
    updateMediaSessionPlaybackState();
  }
}

async function ensureEpisodesLoaded(track: Track | null): Promise<BiliVideoPages | null> {
  if (!track || track.source !== 'bilibili') return null;
  const bvid = extractBvid(track);
  if (!bvid) return null;
  if (popoverEpisodes.value?.bvid === bvid && popoverEpisodes.value.pages.length > 0) {
    return popoverEpisodes.value;
  }
  try {
    const detail = await getBiliPages(bvid);
    // 仅在仍处于同一视频时更新共享浮窗缓存，避免快速切歌覆盖
    const curBvid = currentTrack.value ? extractBvid(currentTrack.value) : null;
    if (curBvid === bvid) {
      popoverEpisodes.value = detail;
    }
    return detail;
  } catch {
    return null;
  }
}

function findCurrentEpisodeIndex(epData: BiliVideoPages, track: Track): number {
  if (track.cid) {
    const byCid = epData.pages.findIndex((p) => p.cid === track.cid);
    if (byCid >= 0) return byCid;
  }
  if (track.partIndex) {
    const byPart = epData.pages.findIndex((p) => p.page === track.partIndex);
    if (byPart >= 0) return byPart;
  }
  return 0;
}

async function playNext(fromEnded = false) {
  if (fromEnded && settings.playMode === 'loop' && audioRef.value) {
    audioRef.value.currentTime = 0;
    await audioRef.value.play().catch(() => {});
    return;
  }

  // 优先默认按当前 B站视频的多 P 分集连续播放，不打断外部播放队列
  const cur = currentTrack.value;
  if (cur && cur.source === 'bilibili') {
    const epData = await ensureEpisodesLoaded(cur);
    if (epData && epData.pages.length > 1) {
      const curEpIdx = findCurrentEpisodeIndex(epData, cur);
      const isQueueEpisodes =
        queue.value.length === epData.pages.length &&
        queue.value.every((t) => extractBvid(t) === epData.bvid);

      if (settings.playMode === 'shuffle' && epData.pages.length > 1) {
        let nextEpIdx = curEpIdx;
        do {
          nextEpIdx = Math.floor(Math.random() * epData.pages.length);
        } while (nextEpIdx === curEpIdx);
        if (isQueueEpisodes) currentIndex.value = nextEpIdx;
        await playCurrentTrack(buildEpisodeTrack(epData, epData.pages[nextEpIdx]), false);
        return;
      }

      if (curEpIdx + 1 < epData.pages.length) {
        const nextEpIdx = curEpIdx + 1;
        if (isQueueEpisodes) currentIndex.value = nextEpIdx;
        await playCurrentTrack(buildEpisodeTrack(epData, epData.pages[nextEpIdx]), false);
        return;
      }
      // 最后一集播完，若外部队列里有其他歌曲则顺延切到队列下一首
    }
  }

  const list = queue.value;
  if (list.length === 0) return;
  let nextIdx = currentIndex.value;
  if (settings.playMode === 'shuffle' && list.length > 1) {
    do {
      nextIdx = Math.floor(Math.random() * list.length);
    } while (nextIdx === currentIndex.value);
  } else {
    nextIdx = (currentIndex.value + 1) % list.length;
  }
  currentIndex.value = nextIdx;
  await playCurrentTrack(list[nextIdx]);
}

async function playPrev() {
  const audio = audioRef.value;
  if (audio && audio.currentTime > 4) {
    audio.currentTime = 0;
    return;
  }

  // 若当前 B站视频为多 P 且不是第 1 集，优先切到上一集
  const cur = currentTrack.value;
  if (cur && cur.source === 'bilibili') {
    const epData = await ensureEpisodesLoaded(cur);
    if (epData && epData.pages.length > 1) {
      const curEpIdx = findCurrentEpisodeIndex(epData, cur);
      if (curEpIdx > 0) {
        const prevEpIdx = curEpIdx - 1;
        const isQueueEpisodes =
          queue.value.length === epData.pages.length &&
          queue.value.every((t) => extractBvid(t) === epData.bvid);
        if (isQueueEpisodes) currentIndex.value = prevEpIdx;
        await playCurrentTrack(buildEpisodeTrack(epData, epData.pages[prevEpIdx]), false);
        return;
      }
    }
  }

  const list = queue.value;
  if (list.length === 0) return;
  const prevIdx = currentIndex.value <= 0 ? list.length - 1 : currentIndex.value - 1;
  currentIndex.value = prevIdx;
  await playCurrentTrack(list[prevIdx]);
}

function cyclePlayMode() {
  const modes: PlayMode[] = ['order', 'loop', 'shuffle'];
  const i = modes.indexOf(settings.playMode);
  settings.playMode = modes[(i + 1) % modes.length];
  void persistSettings();
  showStatus(`已切换为：${playModeLabel.value}`, 'info', 1600);
}

function handleTimeUpdate() {
  const audio = audioRef.value;
  if (!audio || isSeeking.value) return;
  currentTime.value = audio.currentTime || 0;
  updateActiveLyric(currentTime.value);
  updateMediaSessionPosition();
  const now = Date.now();
  if (currentTrack.value && now - lastSavedPosAt > 10000) {
    lastSavedPosAt = now;
    settings.lastTrack = currentTrack.value;
    settings.lastPosition = currentTime.value;
    void persistSettings();
  }
}

function handleLoadedMetadata() {
  const audio = audioRef.value;
  if (!audio) return;
  if (Number.isFinite(audio.duration) && audio.duration > 0) {
    duration.value = audio.duration;
    updateMediaSessionPosition();
  }
}

function handleAudioError() {
  const track = currentTrack.value;
  if (!track) return;
  // 非本地离线文件时，自动静默强制重解析一次并从当前断点恢复，避免弹窗打扰
  if (!isLocalPlaying.value && !retriedCurrentTrack) {
    retriedCurrentTrack = true;
    const resumePos = currentTime.value > 1 ? currentTime.value : 0;
    pendingResumePosition = resumePos > 1 ? resumePos : null;
    void playCurrentTrack(track, true);
    return;
  }
  isPlaying.value = false;
  updateMediaSessionPlaybackState();
  showStatus(
    track.source === 'youtube'
      ? 'YouTube 音频流加载失败，请确认代理可用或前往「设置」登录授权'
      : '音频流加载失败，请检查网络或尝试换源',
    'error',
    7000,
    track.source === 'youtube' ? '检查设置' : '换源',
    () => {
      if (track.source === 'youtube') view.value = 'settings';
      else openMatchModal(track);
    },
  );
}

function handleSeekInput(e: Event) {
  isSeeking.value = true;
  seekDraft.value = Number((e.target as HTMLInputElement).value);
}

function handleSeekCommit(e: Event) {
  const val = Number((e.target as HTMLInputElement).value);
  isSeeking.value = false;
  const audio = audioRef.value;
  if (audio && Number.isFinite(val)) {
    audio.currentTime = val;
    currentTime.value = val;
    updateActiveLyric(val);
    updateMediaSessionPosition();
  }
}

function handleLyricClick(line: LyricLine) {
  const audio = audioRef.value;
  if (!audio) return;
  userScrollingLyricUntil = 0;
  const targetTime = Math.max(0, line.time - lyricOffsetSec.value);
  audio.currentTime = targetTime;
  currentTime.value = targetTime;
  updateActiveLyric(targetTime);
  void scrollActiveLyricIntoView(false, true);
  updateMediaSessionPosition();
}

function setVolume(v: number) {
  const clamped = Math.max(0, Math.min(1, Number(v.toFixed(2))));
  if (clamped > 0) prevVolume.value = clamped;
  settings.volume = clamped;
  if (audioRef.value) audioRef.value.volume = clamped;
  void persistSettings();
}

function handleVolumeInput(e: Event) {
  setVolume(Number((e.target as HTMLInputElement).value));
}

function toggleMute() {
  if (settings.volume > 0) {
    prevVolume.value = settings.volume;
    setVolume(0);
  } else {
    setVolume(prevVolume.value > 0 ? prevVolume.value : 0.85);
  }
}

// Playlists
async function createPlaylist() {
  const name = newPlaylistName.value.trim();
  if (!name) return;
  const id = `pl-${Date.now()}`;
  playlists.value.push({ id, name, tracks: [] });
  activePlaylistId.value = id;
  playlistFilter.value = '';
  newPlaylistName.value = '';
  showNewPlaylistInput.value = false;
  view.value = 'playlist';
  await persistPlaylists();
}

function startRenamePlaylist(pl: Playlist) {
  renamingPlaylistId.value = pl.id;
  renameText.value = pl.name;
}

async function confirmRenamePlaylist() {
  const pl = playlists.value.find((p) => p.id === renamingPlaylistId.value);
  if (pl && renameText.value.trim()) {
    pl.name = renameText.value.trim();
    await persistPlaylists();
  }
  renamingPlaylistId.value = null;
  renameText.value = '';
}

async function deletePlaylist(id: string) {
  if (playlists.value.length <= 1) {
    showStatus('至少保留一个歌单', 'info');
    return;
  }
  playlists.value = playlists.value.filter((p) => p.id !== id);
  if (activePlaylistId.value === id) activePlaylistId.value = playlists.value[0].id;
  await persistPlaylists();
}

async function addTrackToPlaylist(track: Track, event: Event) {
  const select = event.target as HTMLSelectElement;
  const plId = select.value;
  select.value = '';
  if (!plId) return;
  const pl = playlists.value.find((p) => p.id === plId);
  if (!pl) return;
  if (pl.tracks.some((t) => t.id === track.id)) {
    showStatus(`「${track.title}」已在歌单「${pl.name}」中`, 'info');
    return;
  }
  pl.tracks.push({ ...track });
  await persistPlaylists();
  showStatus(`已加入歌单「${pl.name}」`, 'ok', 2200);
}

async function removeTrackFromPlaylist(plId: string, trackId: string) {
  const pl = playlists.value.find((p) => p.id === plId);
  if (!pl) return;
  pl.tracks = pl.tracks.filter((t) => t.id !== trackId);
  await persistPlaylists();
}

// Lyric window & style
async function handleToggleLyricWindow() {
  try {
    lyricVisible.value = await toggleLyricWindow();
    if (lyricVisible.value) await emitDesktopLyric(true);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function handleToggleLyricLock() {
  try {
    lyricLocked.value = await setLyricLocked(!lyricLocked.value);
    showStatus(lyricLocked.value ? '桌面歌词已锁定（鼠标穿透）' : '桌面歌词已解锁，可拖动位置', 'ok', 2400);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

async function applyLyricStyle(fontSize: number, color: string) {
  settings.lyricFontSize = Math.max(18, Math.min(40, fontSize));
  settings.lyricColor = color;
  try {
    await persistSettings();
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

// Settings
function resetDefaultShortcuts() {
  settings.globalShortcutsEnabled = true;
  settings.shortcutPlayPause = 'Ctrl+Alt+P';
  settings.shortcutPrev = 'Ctrl+Alt+Left';
  settings.shortcutNext = 'Ctrl+Alt+Right';
  settings.shortcutLyric = 'Ctrl+Alt+L';
}

async function handlePickYtDlp() {
  const selected = await pickYtDlpExecutable();
  if (selected) settings.ytDlpPath = selected;
}

async function handleDownloadYtDlp() {
  downloadingYtDlp.value = true;
  ytDlpStatus.value = { ok: true, text: '正在下载最新 yt-dlp.exe，请稍候...' };
  try {
    const savedPath = await downloadYtDlp();
    settings.ytDlpPath = savedPath;
    ytDlpStatus.value = { ok: true, text: `下载完成：${savedPath}` };
    showStatus('yt-dlp.exe 已下载并自动配置路径', 'ok', 3200);
  } catch (err) {
    ytDlpStatus.value = { ok: false, text: String(err) };
    showStatus(`下载失败：${String(err)}`, 'error', 6000);
  } finally {
    downloadingYtDlp.value = false;
  }
}

async function handleCheckYtDlp(silent = false) {
  if (!silent) ytDlpStatus.value = null;
  try {
    const info = await checkYtDlp(settings.ytDlpPath);
    ytDlpStatus.value = { ok: true, text: `已配置 · ${info}` };
  } catch (err) {
    if (!silent) ytDlpStatus.value = { ok: false, text: String(err) };
  }
}

async function handleUpdateYtDlp() {
  updatingYtDlp.value = true;
  ytDlpStatus.value = null;
  try {
    const summary = await updateYtDlp();
    ytDlpStatus.value = { ok: true, text: summary };
    showStatus('yt-dlp 更新检查完成', 'ok', 2800);
  } catch (err) {
    ytDlpStatus.value = { ok: false, text: String(err) };
    showStatus(`更新失败：${String(err)}`, 'error', 5000);
  } finally {
    updatingYtDlp.value = false;
  }
}

async function handleCheckAppUpdate(silent = false) {
  if (checkingUpdate.value || installingUpdate.value) return;
  checkingUpdate.value = true;
  if (!silent) {
    updateStatusOk.value = true;
    updateStatusText.value = '正在检查更新...';
  }
  try {
    const update = await check();
    if (update) {
      pendingUpdate = update;
      updateStatusOk.value = true;
      updateStatusText.value = `发现新版本 v${update.version}，点击「立即更新并重启」即可自动升级`;
      showStatus(
        `发现新版本 SoundSail v${update.version}`,
        'info',
        9000,
        '立即更新',
        () => { void handleInstallAppUpdate(); },
      );
    } else {
      pendingUpdate = null;
      if (!silent) {
        updateStatusOk.value = true;
        updateStatusText.value = `当前已是最新版本（v${appVersion.value}）`;
        showStatus(`当前已是最新版本 v${appVersion.value}`, 'ok', 2400);
      }
    }
  } catch (err) {
    if (!silent) {
      updateStatusOk.value = false;
      updateStatusText.value = `检查更新失败：${String(err)}`;
      showStatus(`检查更新失败：${String(err)}`, 'error', 5000);
    }
  } finally {
    checkingUpdate.value = false;
  }
}

async function handleInstallAppUpdate() {
  if (!pendingUpdate || installingUpdate.value) return;
  installingUpdate.value = true;
  updateDownloadPct.value = 0;
  updateStatusOk.value = true;
  updateStatusText.value = `正在下载 v${pendingUpdate.version}...`;
  try {
    let totalBytes = 0;
    let downloadedBytes = 0;
    await pendingUpdate.downloadAndInstall((event) => {
      if (event.event === 'Started') {
        totalBytes = event.data.contentLength ?? 0;
        downloadedBytes = 0;
        updateDownloadPct.value = 0;
      } else if (event.event === 'Progress') {
        downloadedBytes += event.data.chunkLength;
        if (totalBytes > 0) {
          updateDownloadPct.value = Math.min(100, Math.round((downloadedBytes / totalBytes) * 100));
          updateStatusText.value = `正在下载 v${pendingUpdate?.version ?? ''}（${updateDownloadPct.value}%）...`;
        } else {
          updateStatusText.value = `正在下载更新（${(downloadedBytes / 1024 / 1024).toFixed(1)} MB）...`;
        }
      } else if (event.event === 'Finished') {
        updateDownloadPct.value = 100;
        updateStatusText.value = '下载完成，正在安装并重启应用...';
      }
    });
    await relaunch();
  } catch (err) {
    updateStatusOk.value = false;
    updateStatusText.value = `更新失败：${String(err)}`;
    showStatus(`更新失败：${String(err)}`, 'error', 6500);
  } finally {
    installingUpdate.value = false;
  }
}

async function handleSaveSettings(silent = false) {
  settings.cacheTtlHours = Math.max(1, Math.min(168, Number(settings.cacheTtlHours) || 6));
  savingSettings.value = true;
  try {
    await persistSettings();
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, '0');
    const mm = String(now.getMinutes()).padStart(2, '0');
    const ss = String(now.getSeconds()).padStart(2, '0');
    settingsSavedAt.value = `已自动保存 ${hh}:${mm}:${ss}`;
    if (!silent) {
      showStatus('设置已保存并生效', 'ok', 2000);
    }
  } catch (err) {
    settingsSavedAt.value = '保存失败';
    showStatus(String(err), 'error');
  } finally {
    savingSettings.value = false;
  }
}

watch(
  () => [
    settings.startupPlayMode,
    settings.theme,
    settings.lyricFontSize,
    settings.lyricColor,
    settings.cacheTtlHours,
    settings.globalShortcutsEnabled,
    settings.shortcutPlayPause,
    settings.shortcutPrev,
    settings.shortcutNext,
    settings.shortcutLyric,
    settings.youtubeProxy,
    settings.youtubeFallbackApi,
    settings.youtubeAutoBiliFallback,
    settings.ytDlpPath,
  ],
  () => {
    if (!settingsReady) return;
    if (autoSaveTimer !== null) window.clearTimeout(autoSaveTimer);
    autoSaveTimer = window.setTimeout(() => {
      autoSaveTimer = null;
      void handleSaveSettings(true);
    }, 450);
  },
);

async function handleClearCache() {
  try {
    await clearAudioCache();
    await refreshCacheCount();
    showStatus('已清空音频直链缓存', 'ok', 2400);
  } catch (err) {
    showStatus(String(err), 'error');
  }
}

watch(view, (v) => {
  if (v === 'search') {
    void nextTick(() => searchInputRef.value?.focus());
  }
  if (v === 'discover' && discoverResults.value.length === 0 && !discoverLoading.value) {
    void loadDiscover(false);
  }
  if (v === 'settings') void refreshCacheCount();
  if (v === 'lyrics') void scrollActiveLyricIntoView(true, true);
  if (v === 'roam' && roamTracks.value.length === 0) void loadRoam(roamScene.value, false);
  if (v === 'charts' && chartTracks.value.length === 0) void loadChart(activeChartId.value);
  if (v === 'history') {
    void getPlayHistory()
      .then((h) => {
        playHistory.value = h;
      })
      .catch(() => {});
  }
  if (v === 'accounts') void refreshAccountStatus();
  if (v !== 'accounts') {
    stopQrPolling();
    stopYtDevicePolling();
  }
});

watch(
  [currentTrack, isPlaying, () => settings.volume, () => settings.playMode],
  () => {
    syncTrayStatus();
  },
);

watch(activePlaylistId, () => {
  playlistFilter.value = '';
});

const handleSystemThemeChange = () => {
  if (settings.theme === 'system') applyTheme('system');
};

onMounted(async () => {
  systemThemeMq = window.matchMedia('(prefers-color-scheme: dark)');
  systemThemeMq.addEventListener('change', handleSystemThemeChange);

  try {
    const saved = await getSettings();
    Object.assign(settings, saved);
    if (saved.volume > 0) prevVolume.value = saved.volume;
    if (audioRef.value) audioRef.value.volume = settings.volume;
  } catch {
    // defaults
  }
  applyTheme(settings.theme);
  void nextTick(() => {
    settingsReady = true;
  });

  try {
    const loaded = await getPlaylists();
    playlists.value = loaded;
    if (loaded.length > 0) activePlaylistId.value = loaded[0].id;
  } catch {
    // ignore
  }

  try {
    downloads.value = await getDownloads();
  } catch {
    // ignore
  }

  try {
    playHistory.value = await getPlayHistory();
  } catch {
    // ignore
  }

  try {
    const ls = await getLyricState();
    lyricVisible.value = ls.visible;
    lyricLocked.value = ls.locked;
  } catch {
    // ignore
  }

  setupMediaSessionHandlers();
  window.addEventListener('keydown', handleGlobalKeydown);
  window.addEventListener('click', closeAllPopovers);
  window.addEventListener('scroll', closeCtxMenu, true);
  void refreshCacheCount();
  void refreshAccountStatus();
  void handleCheckYtDlp(true);
  void getVersion().then((v) => { appVersion.value = v; }).catch(() => {});
  window.setTimeout(() => { void handleCheckAppUpdate(true); }, 6000);
  await loadDiscover(false);
  syncTrayStatus();

  // Startup playback policy: first-run preset link > resume > random
  void (async () => {
    try {
      const presetUrl = (settings.firstRunTrackUrl || '').trim();
      if (!settings.firstRunPlayed && presetUrl) {
        settings.firstRunPlayed = true;
        void persistSettings();
        const tracks = await searchTracks(presetUrl, 'bilibili');
        if (tracks.length > 0) {
          await playTrackFromList(tracks[0], tracks);
          return;
        }
      }
      if (settings.startupPlayMode === 'resume') {
        const resumeTrack = settings.lastTrack ?? playHistory.value[0] ?? null;
        if (resumeTrack) {
          pendingResumePosition = settings.lastTrack ? (settings.lastPosition || 0) : 0;
          const list = playHistory.value.length > 0 ? playHistory.value : [resumeTrack];
          await playTrackFromList(resumeTrack, list);
        }
      } else if (settings.startupPlayMode === 'random') {
        const pool = discoverResults.value.length > 0 ? discoverResults.value : playHistory.value;
        if (pool.length > 0) {
          const picked = pool[Math.floor(Math.random() * pool.length)];
          await playTrackFromList(picked, pool);
        }
      }
    } catch {
      pendingResumePosition = null;
    }
  })();

  unlisteners.push(
    await listen<string>('tray-action', (event) => {
      if (event.payload === 'toggle-play') void togglePlay();
      if (event.payload === 'prev') void playPrev();
      if (event.payload === 'next') void playNext();
      if (event.payload === 'toggle-mute') toggleMute();
      if (event.payload === 'open-lyrics') view.value = 'lyrics';
      if (event.payload === 'mode-order' || event.payload === 'mode-loop' || event.payload === 'mode-shuffle') {
        settings.playMode = event.payload.replace('mode-', '') as PlayMode;
        void persistSettings();
      }
    }),
  );

  unlisteners.push(
    await listen<string>('account-updated', (event) => {
      void refreshAccountStatus();
      showStatus(
        event.payload === 'youtube'
          ? 'YouTube 登录成功，已自动保存凭证并关闭登录窗口'
          : 'B站登录成功，已自动保存并关闭登录窗口',
        'ok',
        3200,
      );
    }),
  );

  unlisteners.push(
    await listen<boolean>('lyric-visible-changed', (event) => {
      lyricVisible.value = Boolean(event.payload);
      if (lyricVisible.value) void emitDesktopLyric(true);
    }),
  );

  unlisteners.push(
    await listen<boolean>('lyric-lock-changed', (event) => {
      lyricLocked.value = Boolean(event.payload);
    }),
  );

  unlisteners.push(
    await listen<LyricStylePayload>('lyric-style-changed', (event) => {
      if (event.payload.fontSize) settings.lyricFontSize = event.payload.fontSize;
      if (event.payload.color) settings.lyricColor = event.payload.color;
    }),
  );

  unlisteners.push(
    await listen<DownloadItem>('download-updated', (event) => {
      const updated = event.payload;
      const idx = downloads.value.findIndex((d) => d.id === updated.id);
      if (idx >= 0) downloads.value[idx] = updated;
      else downloads.value.unshift(updated);

      if (updated.status === 'completed') {
        showStatus(`下载完成：${updated.track.title}`, 'ok', 2800);
        for (const pl of playlists.value) {
          for (const t of pl.tracks) {
            if (t.id === updated.track.id && updated.filePath) {
              t.localAudioPath = updated.filePath;
            }
          }
        }
      } else if (updated.status === 'failed' && updated.error) {
        showStatus(`下载失败：${updated.error}`, 'error', 5000);
      }
    }),
  );
});

onUnmounted(() => {
  stopQrPolling();
  stopYtDevicePolling();
  window.removeEventListener('keydown', handleGlobalKeydown);
  window.removeEventListener('click', closeAllPopovers);
  window.removeEventListener('scroll', closeCtxMenu, true);
  if (lrcCloseTimer !== null) window.clearTimeout(lrcCloseTimer);
  if (autoSaveTimer !== null) window.clearTimeout(autoSaveTimer);
  systemThemeMq?.removeEventListener('change', handleSystemThemeChange);
  for (const fn of unlisteners) fn();
});
</script>

<template>
  <div class="app-shell" @contextmenu="handleGlobalContextMenu">
    <audio
      ref="audioRef"
      preload="auto"
      @timeupdate="handleTimeUpdate"
      @loadedmetadata="handleLoadedMetadata"
      @ended="playNext(true)"
      @play="isPlaying = true; updateMediaSessionPlaybackState()"
      @pause="isPlaying = false; updateMediaSessionPlaybackState()"
      @error="handleAudioError"
    />

    <!-- Floating Toast Notifications -->
    <div v-if="toasts.length > 0" class="toast-stack">
      <div v-for="t in toasts" :key="t.id" class="toast" :class="t.kind">
        <span>{{ t.text }}</span>
        <div class="header-actions" style="gap: 4px">
          <button
            v-if="t.actionLabel && t.onAction"
            class="btn btn-primary btn-sm"
            style="padding: 2px 8px; font-size: 11px"
            type="button"
            @click="t.onAction(); dismissToast(t.id)"
          >
            {{ t.actionLabel }}
          </button>
          <button class="icon-mini-btn" type="button" @click="dismissToast(t.id)">×</button>
        </div>
      </div>
    </div>

    <div class="workspace">
      <!-- Left Sidebar -->
      <aside class="sidebar">
        <nav class="nav-section">
          <button class="nav-btn" :class="{ active: view === 'search' }" type="button" @click="view = 'search'">
            <Search :size="15" />
            <span>搜索</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'discover' }" type="button" @click="view = 'discover'">
            <Compass :size="15" />
            <span>发现精选</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'roam' }" type="button" @click="view = 'roam'">
            <Radio :size="15" />
            <span>随心漫游</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'charts' }" type="button" @click="view = 'charts'">
            <TrendingUp :size="15" />
            <span>音乐榜单</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'history' }" type="button" @click="view = 'history'">
            <History :size="15" />
            <span class="text-ellipsis">最近播放</span>
            <span class="nav-count">{{ playHistory.length }}</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'lyrics' }" type="button" @click="view = 'lyrics'">
            <FileText :size="15" />
            <span>歌词面板</span>
          </button>

          <button class="nav-btn" :class="{ active: view === 'downloads' }" type="button" @click="view = 'downloads'">
            <Download :size="15" />
            <span class="text-ellipsis">下载管理</span>
            <span v-if="activeDownloadCount > 0" class="nav-pill">{{ activeDownloadCount }}</span>
            <span v-else class="nav-count">{{ downloads.length }}</span>
          </button>
        </nav>

        <div class="nav-label">
          <span>我的歌单</span>
          <div style="display: inline-flex; gap: 2px">
            <button class="icon-mini-btn" type="button" title="导入外部歌单（网易云 / QQ / B站收藏夹 / 文本）" @click="showImportModal = true">
              <Download :size="13" />
            </button>
            <button class="icon-mini-btn" type="button" title="新建歌单" @click="showNewPlaylistInput = !showNewPlaylistInput">
              <Plus :size="14" />
            </button>
          </div>
        </div>

        <div v-if="showNewPlaylistInput" class="new-playlist-box">
          <input v-model="newPlaylistName" class="input input-sm" placeholder="歌单名称" @keyup.enter="createPlaylist" />
          <button class="btn btn-primary btn-sm" type="button" @click="createPlaylist">创建</button>
        </div>

        <div class="playlists-scroll">
          <button
            v-for="pl in playlists"
            :key="pl.id"
            class="nav-btn"
            :class="{ active: view === 'playlist' && activePlaylistId === pl.id }"
            type="button"
            @click="activePlaylistId = pl.id; view = 'playlist'"
            @contextmenu.prevent.stop="openPlaylistContextMenu($event, pl)"
          >
            <Heart v-if="pl.id === 'favorites'" :size="14" />
            <ListMusic v-else :size="14" />
            <span class="text-ellipsis">{{ pl.name }}</span>
            <span class="nav-count">{{ pl.tracks.length }}</span>
          </button>
        </div>

        <div class="sidebar-bottom">
          <div class="account-card-btn" :class="{ active: view === 'settings' }" @click="view = 'settings'">
            <div class="avatar-circle">
              <img v-if="account.bili.face" :src="account.bili.face" alt="" referrerpolicy="no-referrer" />
              <span v-else>{{ account.bili.loggedIn ? account.bili.uname.slice(0, 1) : '账' }}</span>
            </div>
            <div class="account-card-info">
              <div class="account-card-name">{{ account.bili.loggedIn ? account.bili.uname : '账号与设置' }}</div>
              <div class="account-card-sub">
                <span :class="{ 'dot-ok': account.bili.loggedIn }">B站{{ account.bili.loggedIn ? '已连' : '未连' }}</span>
                <span :class="{ 'dot-ok': ytSignedIn }">YT{{ ytSignedIn ? '已连' : '免登' }}</span>
              </div>
            </div>
            <button
              class="account-settings-btn"
              :class="{ active: view === 'settings' }"
              type="button"
              title="设置"
              @click.stop="view = 'settings'"
            >
              <Settings :size="15" />
            </button>
          </div>
        </div>
      </aside>

      <!-- Main Area -->
      <main class="main-area">
        <!-- Body Views -->
        <div class="content-body">
          <!-- Dedicated Search View -->
          <section v-if="view === 'search'">
            <div class="section-header">
              <div>
                <h1 class="section-title">搜索 / 链接解析</h1>
                <div class="section-sub">输入关键词搜索，或粘贴 BV 号、B站链接、YouTube 链接直达播放（Ctrl+K）</div>
              </div>
            </div>

            <form class="search-bar search-page-bar" @submit.prevent="handleSearch(true)">
              <div class="source-switch">
                <button type="button" class="source-pill bili" :class="{ active: searchSource === 'bilibili' }" @click="searchSource = 'bilibili'; if (lastSearchedQuery) handleSearch(true)">
                  B站
                </button>
                <button type="button" class="source-pill yt" :class="{ active: searchSource === 'youtube' }" @click="searchSource = 'youtube'; if (lastSearchedQuery) handleSearch(true)">
                  YouTube
                </button>
              </div>
              <div class="search-input-wrap" @click.stop>
                <input
                  ref="searchInputRef"
                  v-model="searchQuery"
                  class="input"
                  placeholder="输入歌名、歌手，或粘贴 BV 号 / B站链接 / YouTube 链接"
                  @focus="showSearchHistory = settings.searchHistory.length > 0"
                />
                <span v-if="detectedSource" class="detect-tag" :class="detectedSource">
                  {{ detectedSource === 'bilibili' ? 'B站' : 'YT' }}
                </span>
                <button v-if="searchQuery" type="button" class="search-clear-btn" title="清空" @click="clearSearch">
                  ×
                </button>

                <div
                  v-if="showSearchHistory && settings.searchHistory.length > 0"
                  class="search-history-dropdown"
                >
                  <div class="search-history-dd-head">
                    <span>最近搜索</span>
                    <button type="button" class="icon-mini-btn" style="width: auto; padding: 0 6px" @click="clearAllSearchHistory">
                      清空
                    </button>
                  </div>
                  <div
                    v-for="term in settings.searchHistory"
                    :key="term"
                    class="search-history-dd-item"
                    @click="useHistorySearch(term)"
                  >
                    <span class="text-ellipsis">{{ term }}</span>
                    <button type="button" title="删除" @click.stop="removeSearchHistoryItem(term)">×</button>
                  </div>
                </div>
              </div>
              <button class="btn btn-primary" type="submit" :disabled="searching">
                <span v-if="searching" class="spinner" />
                <span>{{ searching ? '解析中' : '搜索 / 解析' }}</span>
              </button>
            </form>

            <div class="search-filter-bar">
              <div class="custom-select" @click.stop>
                <button
                  type="button"
                  class="custom-select-trigger"
                  :class="{ open: showSortDropdown }"
                  @click="showSortDropdown = !showSortDropdown; showDurationDropdown = false"
                >
                  <span class="custom-select-label">排序：{{ currentSortLabel }}</span>
                  <span class="custom-select-arrow">▾</span>
                </button>
                <div v-if="showSortDropdown" class="custom-select-panel">
                  <button
                    v-for="opt in SEARCH_SORT_OPTIONS"
                    :key="opt.value"
                    type="button"
                    class="custom-select-option"
                    :class="{ active: searchSort === opt.value }"
                    @click="selectSearchSort(opt.value)"
                  >
                    <span>{{ opt.label }}</span>
                    <Check v-if="searchSort === opt.value" :size="13" />
                  </button>
                </div>
              </div>

              <div class="custom-select" @click.stop>
                <button
                  type="button"
                  class="custom-select-trigger"
                  :class="{ open: showDurationDropdown }"
                  @click="showDurationDropdown = !showDurationDropdown; showSortDropdown = false"
                >
                  <span class="custom-select-label">时长：{{ currentDurationLabel }}</span>
                  <span class="custom-select-arrow">▾</span>
                </button>
                <div v-if="showDurationDropdown" class="custom-select-panel">
                  <button
                    v-for="opt in SEARCH_DURATION_OPTIONS"
                    :key="opt.value"
                    type="button"
                    class="custom-select-option"
                    :class="{ active: searchDurationFilter === opt.value }"
                    @click="selectSearchDuration(opt.value)"
                  >
                    <span>{{ opt.label }}</span>
                    <Check v-if="searchDurationFilter === opt.value" :size="13" />
                  </button>
                </div>
              </div>

              <span v-if="searchResults.length > 0" class="section-sub" style="margin-left: auto">
                第 {{ searchPage }} 页 · 本页 {{ searchResults.length }} 首
              </span>
            </div>

            <div v-if="searching" class="empty-state">
              <div class="empty-state-title">正在搜索并解析...</div>
            </div>

            <div v-else-if="searchResults.length === 0" class="empty-state">
              <div class="empty-state-title">{{ searchQuery.trim() ? '暂无搜索结果' : '输入关键词或粘贴链接开始搜索' }}</div>
              <div>支持 B站关键词、BV号、分集合集链接与 YouTube 歌曲链接</div>
            </div>

            <div v-else>
              <div class="section-sub" style="margin-bottom: 10px">共找到 {{ searchResults.length }} 首结果</div>
              <div class="track-list">
                <div
                  v-for="track in searchResults"
                  :key="track.id"
                  class="track-row"
                  :class="{ playing: currentTrack?.id === track.id }"
                  @dblclick="playTrackFromList(track, searchResults)"
                  @contextmenu.prevent.stop="openTrackContextMenu($event, track, searchResults, 'search')"
                >
                  <div
                    class="ypm-track-thumb"
                    @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, searchResults)"
                  >
                    <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                    <Music2 v-else :size="16" />
                    <div class="ypm-thumb-overlay">
                      <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                        <span /><span /><span />
                      </div>
                      <Play v-else :size="14" fill="currentColor" />
                    </div>
                  </div>
                  <div class="track-meta" @click="playTrackFromList(track, searchResults)">
                    <div class="track-title">{{ track.title }}</div>
                    <div class="track-sub">
                      <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                      <span v-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                      <span v-if="completedDownloadMap.has(track.id)" class="lrc-badge">已下载</span>
                      <span>{{ track.artist }}</span>
                    </div>
                  </div>
                  <button class="heart-btn" :class="{ liked: isLiked(track.id) }" type="button" @click="toggleFavorite(track)">
                    <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                      <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                    </svg>
                  </button>
                  <button class="dl-btn" :class="{ done: completedDownloadMap.has(track.id) }" type="button" @click="handleDownloadTrack(track)">
                    <svg v-if="completedDownloadMap.has(track.id)" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
                      <path d="M20 6 9 17l-5-5" />
                    </svg>
                    <svg v-else width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                      <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                    </svg>
                  </button>
                  <span class="track-duration">{{ formatTime(track.duration) }}</span>
                  <div class="track-actions-group">
                    <button
                      v-if="track.source === 'bilibili'"
                      class="btn btn-sm"
                      style="padding: 3px 7px; font-size: 11px"
                      type="button"
                      @click="openEpisodesModal(track)"
                    >
                      选集
                    </button>
                    <select class="select-mini" value="" @change="addTrackToPlaylist(track, $event)">
                      <option value="">+ 歌单</option>
                      <option v-for="pl in playlists" :key="pl.id" :value="pl.id">{{ pl.name }}</option>
                    </select>
                  </div>
                </div>
              </div>
              <div v-if="searchPage > 1 || searchHasMore" class="pagination-bar">
                <button class="btn btn-sm" type="button" :disabled="searchPage <= 1 || searching" @click="changeSearchPage(-1)">
                  上一页
                </button>
                <span class="section-sub">第 {{ searchPage }} 页</span>
                <button class="btn btn-sm" type="button" :disabled="!searchHasMore || searching" @click="changeSearchPage(1)">
                  下一页
                </button>
              </div>
            </div>
          </section>

          <!-- Discover View -->
          <section v-else-if="view === 'discover'">
            <div class="section-header">
              <div>
                <h1 class="section-title">发现精选</h1>
                <div class="section-sub">
                  {{ discoverSource === 'bilibili' ? '精选纯音频畅听 · 零视频流量 · 每次随机不重样' : '精选纯音频畅听 · 每次随机换一批' }}
                </div>
              </div>
              <div class="header-actions">
                <div class="ypm-view-toggle">
                  <button
                    type="button"
                    class="ypm-view-btn"
                    :class="{ active: discoverLayout === 'grid' }"
                    title="卡片视图"
                    @click="discoverLayout = 'grid'"
                  >
                    <LayoutGrid :size="14" />
                  </button>
                  <button
                    type="button"
                    class="ypm-view-btn"
                    :class="{ active: discoverLayout === 'list' }"
                    title="列表视图"
                    @click="discoverLayout = 'list'"
                  >
                    <List :size="14" />
                  </button>
                </div>
                <div class="source-switch">
                  <button type="button" class="source-pill bili" :class="{ active: discoverSource === 'bilibili' }" @click="switchDiscoverSource('bilibili')">
                    B站
                  </button>
                  <button type="button" class="source-pill yt" :class="{ active: discoverSource === 'youtube' }" @click="switchDiscoverSource('youtube')">
                    YouTube
                  </button>
                </div>
                <button
                  class="btn btn-primary btn-sm"
                  type="button"
                  :disabled="discoverLoading"
                  @click="loadDiscover(true)"
                >
                  <span v-if="discoverLoading" class="spinner" />
                  <span>{{ discoverLoading ? '刷新中' : '换一批' }}</span>
                </button>
              </div>
            </div>

            <!-- Category Chips -->
            <div class="chip-row">
              <button
                v-for="cat in categories"
                :key="cat.id"
                type="button"
                class="chip"
                :class="{ active: discoverCategory === cat.id }"
                @click="selectCategory(cat.id)"
              >
                {{ cat.label }}
              </button>
            </div>

            <!-- Bilibili Personalized Recommendation Keyword Filter -->
            <div v-if="discoverSource === 'bilibili' && discoverCategory === 'rcmd'" class="kw-box">
              <div class="section-sub">
                按以下关键词从{{ account.bili.loggedIn ? '你的 B站系统推荐' : 'B站推荐（登录账号后更精准）' }}中筛选适合听的内容：
              </div>
              <div class="kw-tags">
                <span v-for="kw in settings.recommendKeywords" :key="kw" class="kw-tag">
                  {{ kw }}
                  <button type="button" title="移除关键词" @click="removeRecommendKeyword(kw)">×</button>
                </span>
                <form class="kw-add" @submit.prevent="addRecommendKeyword">
                  <input v-model="newKeyword" class="input input-sm" placeholder="添加关键词..." />
                  <button class="btn btn-sm" type="submit">添加</button>
                </form>
              </div>
            </div>

            <div v-if="discoverLoading && displayedDiscoverTracks.length === 0" class="empty-state">
              <div class="empty-state-title">正在随机挑选热门好歌...</div>
            </div>

            <div v-else-if="displayedDiscoverTracks.length === 0" class="empty-state">
              <div class="empty-state-title">暂无内容</div>
              <div>可点击「换一批」或切换平台试试</div>
            </div>

            <div v-else-if="discoverLayout === 'grid'" class="ypm-cover-grid">
              <div
                v-for="track in displayedDiscoverTracks"
                :key="track.id"
                class="ypm-cover-card"
                :class="{ playing: currentTrack?.id === track.id }"
                @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, displayedDiscoverTracks)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, displayedDiscoverTracks, 'discover')"
              >
                <div class="ypm-cover-media">
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <div v-else class="ypm-cover-placeholder">
                    <Music2 :size="28" />
                  </div>
                  <span class="ypm-cover-badge" :class="track.source">
                    {{ track.source === 'bilibili' ? 'B站' : 'YT' }}
                  </span>
                  <div class="ypm-cover-corner-actions">
                    <button
                      type="button"
                      class="ypm-corner-btn"
                      :class="{ liked: isLiked(track.id) }"
                      :title="isLiked(track.id) ? '取消喜欢' : '喜欢'"
                      @click.stop="toggleFavorite(track)"
                    >
                      <Heart :size="13" :fill="isLiked(track.id) ? 'currentColor' : 'none'" />
                    </button>
                    <button
                      type="button"
                      class="ypm-corner-btn"
                      :class="{ done: completedDownloadMap.has(track.id) }"
                      :title="completedDownloadMap.has(track.id) ? '已下载' : '下载纯音频'"
                      @click.stop="handleDownloadTrack(track)"
                    >
                      <Check v-if="completedDownloadMap.has(track.id)" :size="13" />
                      <Download v-else :size="13" />
                    </button>
                  </div>
                  <div class="ypm-cover-play">
                    <div class="ypm-cover-play-circle">
                      <Pause v-if="currentTrack?.id === track.id && isPlaying" :size="18" fill="currentColor" />
                      <Play v-else :size="18" fill="currentColor" style="margin-left: 2px" />
                    </div>
                  </div>
                </div>
                <div class="ypm-cover-title">{{ track.title }}</div>
                <div class="ypm-cover-sub">{{ track.artist }}<template v-if="track.duration"> · {{ formatTime(track.duration) }}</template></div>
              </div>
            </div>

            <div v-else class="track-list">
              <div
                v-for="track in displayedDiscoverTracks"
                :key="track.id"
                class="track-row"
                :class="{ playing: currentTrack?.id === track.id }"
                @dblclick="playTrackFromList(track, displayedDiscoverTracks)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, displayedDiscoverTracks, 'discover')"
              >
                <div
                  class="ypm-track-thumb"
                  @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, displayedDiscoverTracks)"
                >
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <Music2 v-else :size="16" />
                  <div class="ypm-thumb-overlay">
                    <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                      <span /><span /><span />
                    </div>
                    <Play v-else :size="14" fill="currentColor" />
                  </div>
                </div>

                <div class="track-meta" @click="playTrackFromList(track, displayedDiscoverTracks)">
                  <div class="track-title">{{ track.title }}</div>
                  <div class="track-sub">
                    <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                    <span v-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                    <span v-if="completedDownloadMap.has(track.id)" class="lrc-badge">已下载</span>
                    <span>{{ track.artist }}</span>
                  </div>
                </div>

                <button
                  class="heart-btn"
                  :class="{ liked: isLiked(track.id) }"
                  type="button"
                  :title="isLiked(track.id) ? '取消喜欢' : '喜欢'"
                  @click="toggleFavorite(track)"
                >
                  <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                    <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                  </svg>
                </button>

                <button
                  class="dl-btn"
                  :class="{ done: completedDownloadMap.has(track.id) }"
                  type="button"
                  :title="completedDownloadMap.has(track.id) ? '已下载到本地' : '下载纯音频'"
                  @click="handleDownloadTrack(track)"
                >
                  <svg v-if="completedDownloadMap.has(track.id)" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
                    <path d="M20 6 9 17l-5-5" />
                  </svg>
                  <svg v-else width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                  </svg>
                </button>

                <span class="track-duration">{{ formatTime(track.duration) }}</span>

                <div class="track-actions-group">
                  <button
                    v-if="track.source === 'bilibili'"
                    class="btn btn-sm"
                    style="padding: 3px 7px; font-size: 11px"
                    type="button"
                    title="查看并选择分集（多P合集）"
                    @click="openEpisodesModal(track)"
                  >
                    选集
                  </button>
                  <select class="select-mini" value="" @change="addTrackToPlaylist(track, $event)">
                    <option value="">+ 歌单</option>
                    <option v-for="pl in playlists" :key="pl.id" :value="pl.id">{{ pl.name }}</option>
                  </select>
                </div>
              </div>
            </div>
          </section>

          <!-- Roam Radio View (Compact Player Card) -->
          <section v-else-if="view === 'roam'">
            <div class="section-header">
              <div>
                <h1 class="section-title">随心漫游</h1>
                <div class="section-sub">选择心情频道一键开播，播至队尾自动续播新曲</div>
              </div>
              <div class="source-switch">
                <button type="button" class="source-pill bili" :class="{ active: roamSource === 'bilibili' }" @click="switchRoamSource('bilibili')">
                  B站
                </button>
                <button type="button" class="source-pill yt" :class="{ active: roamSource === 'youtube' }" @click="switchRoamSource('youtube')">
                  YouTube
                </button>
              </div>
            </div>

            <div class="roam-player-card">
              <div
                v-if="roamPreviewTrack?.cover"
                class="roam-fm-bg"
                :style="{ backgroundImage: `url(${roamPreviewTrack.cover})` }"
              />
              <div class="roam-cover" :title="roamActive && isPlaying ? '暂停' : '点击播放'" @click="startRoam()">
                <img v-if="roamPreviewTrack?.cover" :src="roamPreviewTrack.cover" alt="" referrerpolicy="no-referrer" />
                <Music2 v-else :size="34" />
                <div class="roam-cover-overlay">
                  <Pause v-if="roamActive && isPlaying" :size="24" fill="currentColor" />
                  <Play v-else :size="24" fill="currentColor" style="margin-left: 2px" />
                </div>
              </div>

              <div class="roam-player-main">
                <div class="roam-player-badge-row">
                  <span class="roam-hero-pill">{{ roamActive ? '正在漫游' : '电台就绪' }} · {{ currentRoamSceneMeta.label }}</span>
                  <span class="source-badge" :class="roamSource">{{ roamSource === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                </div>
                <div class="roam-player-title">
                  {{ roamPreviewTrack?.title ?? currentRoamSceneMeta.desc }}
                </div>
                <div class="roam-player-sub">
                  {{ roamPreviewTrack?.artist ?? '点击播放按钮开启随心听' }}
                </div>
                <div class="roam-player-actions">
                  <button class="roam-play-circle" type="button" :disabled="roamLoading" :title="roamActive && isPlaying ? '暂停' : '播放'" @click="startRoam()">
                    <span v-if="roamLoading" class="spinner" />
                    <Pause v-else-if="roamActive && isPlaying" :size="18" fill="currentColor" />
                    <Play v-else :size="18" fill="currentColor" style="margin-left: 2px" />
                  </button>
                  <button class="btn btn-sm" type="button" :disabled="queue.length < 2 && roamTracks.length < 2" @click="roamActive ? playNext(false) : startRoam()">
                    下一首
                  </button>
                  <button class="btn btn-sm" type="button" :disabled="roamLoading" @click="loadRoam(roamScene, false)">
                    换一批
                  </button>
                  <button
                    v-if="roamPreviewTrack"
                    class="btn btn-sm"
                    type="button"
                    @click="toggleFavorite(roamPreviewTrack)"
                  >
                    {{ isLiked(roamPreviewTrack.id) ? '已喜欢' : '喜欢' }}
                  </button>
                </div>
              </div>
            </div>

            <div class="chip-row roam-scene-chips">
              <button
                v-for="sc in ROAM_SCENES"
                :key="sc.id"
                type="button"
                class="chip"
                :class="{ active: roamScene === sc.id }"
                :title="sc.desc"
                @click="loadRoam(sc.id, true)"
              >
                {{ sc.label }}
              </button>
            </div>

            <div class="section-sub" style="margin-bottom: 8px">当前频道曲单（{{ roamTracks.length }} 首 · 双击或右键操作）</div>

            <div v-if="roamLoading && roamTracks.length === 0" class="empty-state">
              <div class="empty-state-title">正在为你挑选「{{ currentRoamSceneMeta.label }}」曲目...</div>
            </div>

            <div v-else class="track-list">
              <div
                v-for="track in roamTracks"
                :key="track.id"
                class="track-row"
                :class="{ playing: currentTrack?.id === track.id }"
                @dblclick="playTrackFromList(track, roamTracks, true)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, roamTracks, 'roam')"
              >
                <div
                  class="ypm-track-thumb"
                  @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, roamTracks, true)"
                >
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <Music2 v-else :size="16" />
                  <div class="ypm-thumb-overlay">
                    <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                      <span /><span /><span />
                    </div>
                    <Play v-else :size="14" fill="currentColor" />
                  </div>
                </div>
                <div class="track-meta" @click="playTrackFromList(track, roamTracks, true)">
                  <div class="track-title">{{ track.title }}</div>
                  <div class="track-sub">
                    <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                    <span v-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                    <span>{{ track.artist }}</span>
                  </div>
                </div>
                <button class="heart-btn" :class="{ liked: isLiked(track.id) }" type="button" @click="toggleFavorite(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                    <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                  </svg>
                </button>
                <button class="dl-btn" :class="{ done: completedDownloadMap.has(track.id) }" type="button" @click="handleDownloadTrack(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                  </svg>
                </button>
                <span class="track-duration">{{ formatTime(track.duration) }}</span>
              </div>
            </div>
          </section>

          <!-- Charts View -->
          <section v-else-if="view === 'charts'">
            <div class="section-header">
              <div>
                <h1 class="section-title">音乐榜单</h1>
                <div class="section-sub">汇总热门排行与飙升新歌，点击即播（部分榜单首次播放自动匹配音源）</div>
              </div>
              <div class="header-actions">
                <div class="source-switch">
                  <button type="button" class="source-pill bili" :class="{ active: chartSource === 'bilibili' }" @click="switchChartSource('bilibili')">
                    B站
                  </button>
                  <button type="button" class="source-pill yt" :class="{ active: chartSource === 'youtube' }" @click="switchChartSource('youtube')">
                    YouTube
                  </button>
                </div>
                <button
                  class="btn btn-primary btn-sm"
                  type="button"
                  :disabled="chartTracks.length === 0"
                  @click="playTrackFromList(chartTracks[0], chartTracks)"
                >
                  播放全部
                </button>
                <button class="btn btn-sm" type="button" :disabled="chartLoading" @click="loadChart(activeChartId)">
                  {{ chartLoading ? '刷新中' : '刷新' }}
                </button>
              </div>
            </div>

            <div class="chip-row">
              <button
                v-for="ch in currentChartList"
                :key="ch.id"
                type="button"
                class="chip"
                :class="{ active: activeChartId === ch.id }"
                @click="loadChart(ch.id)"
              >
                {{ ch.label }}
              </button>
            </div>

            <div v-if="chartLoading" class="empty-state">
              <div class="empty-state-title">正在拉取最新榜单...</div>
            </div>

            <div v-else-if="chartTracks.length === 0" class="empty-state">
              <div class="empty-state-title">暂无榜单数据</div>
              <div>请点击「刷新」重试</div>
            </div>

            <div v-else class="track-list">
              <div
                v-for="(track, idx) in chartTracks"
                :key="track.id"
                class="track-row"
                :class="{ playing: currentTrack?.id === track.id }"
                @dblclick="playTrackFromList(track, chartTracks)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, chartTracks, 'charts')"
              >
                <span class="chart-rank" :class="{ top: idx < 3 }">{{ idx + 1 }}</span>
                <div
                  class="ypm-track-thumb"
                  @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, chartTracks)"
                >
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <Music2 v-else :size="16" />
                  <div class="ypm-thumb-overlay">
                    <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                      <span /><span /><span />
                    </div>
                    <Play v-else :size="14" fill="currentColor" />
                  </div>
                </div>
                <div class="track-meta" @click="playTrackFromList(track, chartTracks)">
                  <div class="track-title">{{ track.title }}</div>
                  <div class="track-sub">
                    <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                    <span v-if="track.badge === '待索引'" class="pending-badge">待索引</span>
                    <span v-else-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                    <span>{{ track.artist }}</span>
                  </div>
                </div>
                <button class="heart-btn" :class="{ liked: isLiked(track.id) }" type="button" @click="toggleFavorite(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                    <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                  </svg>
                </button>
                <button class="dl-btn" :class="{ done: completedDownloadMap.has(track.id) }" type="button" @click="handleDownloadTrack(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                  </svg>
                </button>
                <span class="track-duration">{{ formatTime(track.duration) }}</span>
              </div>
            </div>
          </section>

          <!-- Play History View -->
          <section v-else-if="view === 'history'">
            <div class="section-header">
              <div>
                <h1 class="section-title">最近播放</h1>
                <div class="section-sub">自动保留最近听过的 {{ playHistory.length }} 首曲目（最多 100 首）</div>
              </div>
              <div class="header-actions">
                <button
                  class="btn btn-primary btn-sm"
                  type="button"
                  :disabled="playHistory.length === 0"
                  @click="playTrackFromList(playHistory[0], playHistory)"
                >
                  播放全部
                </button>
                <button class="btn btn-sm btn-danger" type="button" :disabled="playHistory.length === 0" @click="handleClearHistory">
                  清空记录
                </button>
              </div>
            </div>

            <div v-if="playHistory.length === 0" class="empty-state">
              <div class="empty-state-title">还没有播放记录</div>
              <div>去「发现精选」「随心漫游」或「音乐榜单」听几首吧</div>
            </div>

            <div v-else class="track-list">
              <div
                v-for="track in playHistory"
                :key="track.id"
                class="track-row"
                :class="{ playing: currentTrack?.id === track.id }"
                @dblclick="playTrackFromList(track, playHistory)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, playHistory, 'history')"
              >
                <div
                  class="ypm-track-thumb"
                  @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, playHistory)"
                >
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <Music2 v-else :size="16" />
                  <div class="ypm-thumb-overlay">
                    <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                      <span /><span /><span />
                    </div>
                    <Play v-else :size="14" fill="currentColor" />
                  </div>
                </div>
                <div class="track-meta" @click="playTrackFromList(track, playHistory)">
                  <div class="track-title">{{ track.title }}</div>
                  <div class="track-sub">
                    <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                    <span v-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                    <span>{{ track.artist }}</span>
                  </div>
                </div>
                <button class="heart-btn" :class="{ liked: isLiked(track.id) }" type="button" @click="toggleFavorite(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                    <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                  </svg>
                </button>
                <button class="dl-btn" :class="{ done: completedDownloadMap.has(track.id) }" type="button" @click="handleDownloadTrack(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                  </svg>
                </button>
                <span class="track-duration">{{ formatTime(track.duration) }}</span>
                <button class="btn btn-sm" type="button" @click="handleRemoveHistory(track.id)">移除</button>
              </div>
            </div>
          </section>

          <!-- Playlist View -->
          <section v-else-if="view === 'playlist' && activePlaylist">
            <div class="section-header">
              <div>
                <h1 class="section-title">{{ activePlaylist.name }}</h1>
                <div class="section-sub">
                  {{ activePlaylist.tracks.length }} 首曲目
                  <template v-if="playlistFilter.trim()"> · 匹配 {{ filteredPlaylistTracks.length }} 首</template>
                </div>
              </div>
              <div class="header-actions">
                <input v-model="playlistFilter" class="input input-sm filter-input" placeholder="筛选歌单曲目..." />
                <button
                  class="btn btn-primary btn-sm"
                  type="button"
                  :disabled="filteredPlaylistTracks.length === 0"
                  @click="playTrackFromList(filteredPlaylistTracks[0], filteredPlaylistTracks)"
                >
                  播放全部
                </button>
                <button class="btn btn-sm" type="button" @click="showImportModal = true">导入歌单</button>
                <button class="btn btn-sm" type="button" @click="startRenamePlaylist(activePlaylist)">重命名</button>
                <button class="btn btn-sm btn-danger" type="button" :disabled="playlists.length <= 1" @click="deletePlaylist(activePlaylist.id)">
                  删除
                </button>
              </div>
            </div>

            <div v-if="filteredPlaylistTracks.length === 0" class="empty-state">
              <div class="empty-state-title">{{ playlistFilter.trim() ? '未找到匹配曲目' : '歌单还是空的' }}</div>
              <div>{{ playlistFilter.trim() ? '尝试清空筛选关键词' : '在「发现与热门」中点击红心或加入此歌单' }}</div>
            </div>

            <div v-else class="track-list">
              <div
                v-for="track in filteredPlaylistTracks"
                :key="track.id"
                class="track-row"
                :class="{ playing: currentTrack?.id === track.id }"
                @dblclick="playTrackFromList(track, filteredPlaylistTracks)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, track, filteredPlaylistTracks, 'playlist')"
              >
                <div
                  class="ypm-track-thumb"
                  @click="currentTrack?.id === track.id ? togglePlay() : playTrackFromList(track, filteredPlaylistTracks)"
                >
                  <img v-if="track.cover" :src="track.cover" alt="" referrerpolicy="no-referrer" />
                  <Music2 v-else :size="16" />
                  <div class="ypm-thumb-overlay">
                    <div v-if="currentTrack?.id === track.id" class="eq-bars" :class="{ paused: !isPlaying }">
                      <span /><span /><span />
                    </div>
                    <Play v-else :size="14" fill="currentColor" />
                  </div>
                </div>

                <div class="track-meta" @click="playTrackFromList(track, filteredPlaylistTracks)">
                  <div class="track-title">{{ track.title }}</div>
                  <div class="track-sub">
                    <span class="source-badge" :class="track.source">{{ track.source === 'bilibili' ? 'B站' : 'YouTube' }}</span>
                    <span v-if="track.badge === '待索引'" class="pending-badge">待索引</span>
                    <span v-else-if="track.badge" class="mini-badge">{{ track.badge }}</span>
                    <span>{{ track.artist }}</span>
                    <span v-if="track.localAudioPath || completedDownloadMap.has(track.id)" class="lrc-badge">本地</span>
                    <span v-if="track.localLrcPath" class="lrc-badge">歌词</span>
                  </div>
                </div>

                <button class="heart-btn" :class="{ liked: isLiked(track.id) }" type="button" @click="toggleFavorite(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" :fill="isLiked(track.id) ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="2">
                    <path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78L12 21.23l8.84-8.84a5.5 5.5 0 0 0 0-7.78z" />
                  </svg>
                </button>

                <button class="dl-btn" :class="{ done: completedDownloadMap.has(track.id) }" type="button" title="下载" @click="handleDownloadTrack(track)">
                  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M12 3v12m0 0-4-4m4 4 4-4M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
                  </svg>
                </button>

                <span class="track-duration">{{ formatTime(track.duration) }}</span>

                <div class="track-actions-group">
                  <button
                    class="btn btn-sm"
                    style="padding: 3px 7px; font-size: 11px"
                    type="button"
                    title="在 B站 / YouTube 索引或切换音频源"
                    @click="openMatchModal(track)"
                  >
                    换源
                  </button>
                  <button class="btn btn-sm btn-danger" type="button" @click="removeTrackFromPlaylist(activePlaylist.id, track.id)">
                    移除
                  </button>
                </div>
              </div>
            </div>
          </section>

          <!-- Immersive Split Lyrics View (YesPlayMusic Ambient Blur) -->
          <section v-else-if="view === 'lyrics'" class="immersive-lyric-layout">
            <div
              v-if="currentTrack?.cover"
              class="lyric-ambient-bg"
              :style="{ backgroundImage: `url(${currentTrack.cover})` }"
            />
            <div class="lyric-stage-left">
              <div class="lyric-cover-wrap" :class="{ playing: isPlaying }">
                <img v-if="currentTrack?.cover" :src="currentTrack.cover" alt="" referrerpolicy="no-referrer" />
                <Music2 v-else :size="56" />
              </div>
              <div class="lyric-stage-title">{{ currentTrack?.title ?? '暂无播放曲目' }}</div>
              <div class="lyric-stage-artist">{{ currentTrack?.artist ?? 'SoundSail 纯音频播放器' }}</div>
            </div>

            <div class="lyric-stage-right">
              <div
                class="lyric-lrc-fab-wrap"
                @mouseenter="openLrcPopover"
                @mouseleave="scheduleCloseLrcPopover"
              >
                <button
                  class="lrc-fab-btn"
                  :class="{ active: showLrcPopover }"
                  type="button"
                  title="歌词匹配、搜索、偏移与本地 .lrc"
                  @click.stop="toggleLrcPopover"
                >
                  LRC
                </button>
                <div
                  v-if="showLrcPopover"
                  class="lyric-lrc-popover"
                  @click.stop
                >
                  <div class="lrc-pop-row">
                    <span class="lrc-pop-label">词源</span>
                    <select
                      v-if="lyricCandidates.length > 0"
                      v-model="selectedCandidateId"
                      class="lyric-cand-select"
                      @change="handleSelectLyricCandidate"
                    >
                      <option
                        v-for="cand in lyricCandidates"
                        :key="cand.id"
                        :value="cand.id"
                      >
                        {{ cand.source }} · {{ cand.title }}{{ cand.artist ? ` - ${cand.artist}` : '' }}{{ cand.duration ? ` (${formatTime(cand.duration)})` : '' }}
                      </option>
                    </select>
                    <span v-else class="lyric-source-empty">
                      {{ lyricSource || '暂未匹配歌词' }}
                    </span>
                  </div>
                  <form class="lrc-pop-row" @submit.prevent="handleManualLyricSearch">
                    <input
                      v-model="lyricManualKeyword"
                      class="input input-sm"
                      placeholder="手动搜歌名/歌手"
                      @focus="lrcInputFocused = true"
                      @blur="lrcInputFocused = false; scheduleCloseLrcPopover()"
                    />
                    <button class="btn btn-primary btn-sm" type="submit" :disabled="lyricLoading">搜词</button>
                  </form>
                  <div class="lrc-pop-row" style="justify-content: space-between">
                    <div class="lyric-offset-group">
                      <button class="btn btn-sm" type="button" title="歌词提前 0.5 秒" @click="adjustLyricOffset(-0.5)">-0.5s</button>
                      <button class="offset-value-btn" type="button" title="点击归零" @click="resetLyricOffset">
                        {{ lyricOffsetSec >= 0 ? `+${lyricOffsetSec.toFixed(1)}` : lyricOffsetSec.toFixed(1) }}s
                      </button>
                      <button class="btn btn-sm" type="button" title="歌词延后 0.5 秒" @click="adjustLyricOffset(0.5)">+0.5s</button>
                    </div>
                    <div style="display: inline-flex; gap: 5px">
                      <button class="btn btn-sm" type="button" :disabled="!currentTrack || lyricLoading" @click="currentTrack && loadLyricsForTrack(currentTrack, true)">
                        重匹配
                      </button>
                      <button class="btn btn-sm" type="button" :disabled="!currentTrack" @click="handleLoadLocalLrc">
                        本地.lrc
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              <div v-if="lyricLines.length === 0" class="empty-state" style="flex: 1">
                <div class="empty-state-title">{{ lyricLoading ? '正在匹配字幕与歌词...' : '暂无同步歌词' }}</div>
                <div>
                  {{ currentTrack?.duration && currentTrack.duration > 720
                    ? '当前音频为长合集且未检测到字幕或章节歌单，可悬浮右上角 LRC 手动搜词或导入本地 .lrc'
                    : '可悬浮右上角 LRC 手动搜歌名，或导入本地 .lrc 文件' }}
                </div>
              </div>

              <div
                v-else
                ref="lyricScrollRef"
                class="lyric-scroll-immersive"
                @wheel="handleLyricWheel"
              >
                <div
                  v-for="(line, idx) in lyricLines"
                  :key="`${line.time}-${idx}`"
                  class="lyric-line-row"
                  :class="{ active: idx === activeLyricIndex }"
                  @click="handleLyricClick(line)"
                >
                  <span class="lyric-line-time">{{ formatTime(line.time) }}</span>
                  <span class="lyric-line-text">{{ line.text }}</span>
                </div>
              </div>
            </div>
          </section>

          <!-- Downloads View -->
          <section v-else-if="view === 'downloads'">
            <div class="section-header">
              <div>
                <h1 class="section-title">下载管理</h1>
                <div class="section-sub">保存目录：{{ settings.downloadDir || '应用默认下载目录' }}</div>
              </div>
              <div class="header-actions">
                <button class="btn btn-sm" type="button" @click="handlePickDownloadDir">更改目录</button>
                <button class="btn btn-sm" type="button" @click="openDownloadFolder(null)">打开目录</button>
                <button class="btn btn-sm btn-danger" type="button" :disabled="downloads.length === 0" @click="handleClearDownloads">
                  清理已完成
                </button>
              </div>
            </div>

            <div v-if="downloads.length === 0" class="empty-state">
              <div class="empty-state-title">还没有下载任务</div>
              <div>在列表或歌单中点击下载按钮即可离线保存纯音频与同步歌词</div>
            </div>

            <div v-else class="dl-list">
              <div v-for="item in downloads" :key="item.id" class="dl-card">
                <div class="dl-card-top">
                  <div class="dl-card-meta">
                    <div class="dl-card-title">{{ item.track.title }}</div>
                    <div class="dl-card-sub">
                      <span class="source-badge" :class="item.track.source">
                        {{ item.track.source === 'bilibili' ? 'B站' : 'YouTube' }}
                      </span>
                      <span>{{ item.track.artist }}</span>
                      <span v-if="item.status === 'downloading'">{{ item.progress.toFixed(1) }}% {{ item.speed }}</span>
                      <span v-else-if="item.status === 'completed'" class="hint-ok">已完成 · {{ formatBytes(item.fileSize) }}</span>
                      <span v-else-if="item.status === 'failed'" class="hint-err">{{ item.error || '下载失败' }}</span>
                    </div>
                  </div>
                  <div class="header-actions">
                    <button
                      v-if="item.status === 'completed' && item.filePath"
                      class="btn btn-primary btn-sm"
                      type="button"
                      @click="playTrackFromList({ ...item.track, localAudioPath: item.filePath }, [{ ...item.track, localAudioPath: item.filePath }])"
                    >
                      播放
                    </button>
                    <button v-if="item.status === 'completed' && item.filePath" class="btn btn-sm" type="button" @click="openDownloadFolder(item.filePath)">
                      位置
                    </button>
                    <button v-if="item.status === 'failed'" class="btn btn-sm" type="button" @click="handleDownloadTrack(item.track)">
                      重试
                    </button>
                    <button class="btn btn-sm" type="button" @click="handleDeleteDownload(item, false)">移出</button>
                    <button v-if="item.filePath" class="btn btn-sm btn-danger" type="button" @click="handleDeleteDownload(item, true)">
                      删文件
                    </button>
                  </div>
                </div>
                <div v-if="item.status === 'downloading'" class="dl-progress-track">
                  <div class="dl-progress-fill" :style="{ width: `${item.progress}%` }" />
                </div>
              </div>
            </div>
          </section>

          <!-- Settings View (Clean Grouped Layout) -->
          <section v-else-if="view === 'settings'" class="settings-page">
            <div class="section-header">
              <div>
                <h1 class="section-title">设置</h1>
                <div class="section-sub">账号登录、播放与外观、快捷键、网络与更新</div>
              </div>
              <span class="settings-status-pill" :class="{ ok: !savingSettings }">
                {{ savingSettings ? '正在保存...' : (settingsSavedAt || '改动自动保存') }}
              </span>
            </div>

            <div class="settings-sections">
              <!-- Group 1: Accounts -->
              <div class="settings-group">
                <div class="settings-group-label">账号连接</div>
                <div class="settings-row-split">
                  <div class="settings-card">
                    <div class="settings-card-title">
                      <span>B站账号</span>
                      <span class="settings-status-pill" :class="account.bili.loggedIn ? 'ok' : ''">
                        {{ account.bili.loggedIn ? '已登录' : '未登录' }}
                      </span>
                    </div>
                    <div class="settings-card-desc">
                      获取个性推荐流、高码率纯音频及官方 CC 字幕歌词。
                    </div>

                    <div v-if="account.bili.loggedIn" class="settings-account-row">
                      <div class="account-profile">
                        <div class="avatar-circle">
                          <img v-if="account.bili.face" :src="account.bili.face" alt="" referrerpolicy="no-referrer" />
                          <span v-else>{{ account.bili.uname.slice(0, 1) }}</span>
                        </div>
                        <div>
                          <div style="font-weight: 600">{{ account.bili.uname }}</div>
                          <div class="section-sub">UID：{{ account.bili.mid }}</div>
                        </div>
                      </div>
                      <button class="btn btn-sm btn-danger" type="button" @click="handleBiliLogout">退出登录</button>
                    </div>

                    <template v-else>
                      <div class="settings-row">
                        <button class="btn btn-primary btn-sm" type="button" :disabled="qrLoading" @click="startBiliQrLogin">
                          {{ qrDataUrl ? '刷新二维码' : '扫码登录' }}
                        </button>
                        <button class="btn btn-sm" type="button" @click="handleOpenBiliWindowLogin">
                          窗口登录
                        </button>
                        <button class="btn btn-sm" type="button" :disabled="biliSyncing" @click="handleSyncBiliWindowLogin">
                          {{ biliSyncing ? '同步中...' : '同步态' }}
                        </button>
                        <div class="custom-select" @click.stop>
                          <button
                            type="button"
                            class="custom-select-trigger"
                            :class="{ open: showBiliBrowserMenu }"
                            :disabled="biliBrowserImporting"
                            @click="showBiliBrowserMenu = !showBiliBrowserMenu"
                          >
                            <span class="custom-select-label">{{ biliBrowserImporting ? '读取中...' : '浏览器导入' }}</span>
                            <span class="custom-select-arrow">▾</span>
                          </button>
                          <div v-if="showBiliBrowserMenu" class="custom-select-panel">
                            <button type="button" class="custom-select-option" @click="handleImportBiliBrowser('firefox')">
                              <span>Firefox（推荐）</span>
                            </button>
                            <button type="button" class="custom-select-option" @click="handleImportBiliBrowser('edge')">
                              <span>Edge（旧版）</span>
                            </button>
                            <button type="button" class="custom-select-option" @click="handleImportBiliBrowser('chrome')">
                              <span>Chrome（旧版）</span>
                            </button>
                          </div>
                        </div>
                      </div>
                      <div v-if="qrDataUrl" class="qr-panel">
                        <img :src="qrDataUrl" alt="B站登录二维码" class="qr-img" />
                        <div>
                          <div style="font-weight: 600; margin-bottom: 4px">{{ qrMessage }}</div>
                          <div class="section-sub">打开手机哔哩哔哩 App → 扫一扫</div>
                        </div>
                      </div>
                    </template>

                    <details class="advanced-fold" style="margin-top: auto; padding-top: 6px">
                      <summary>手动设置 B站 Cookie（备用）</summary>
                      <div class="settings-row">
                        <textarea
                          v-if="showManualBiliCookie"
                          v-model="manualBiliCookie"
                          class="input textarea"
                          placeholder="粘贴包含 SESSDATA=...; buvid3=...; 的 B站 Cookie"
                        />
                        <input
                          v-else
                          v-model="manualBiliCookie"
                          type="password"
                          class="input"
                          placeholder="粘贴包含 SESSDATA=...; buvid3=...; 的 B站 Cookie"
                        />
                        <button class="btn btn-sm" type="button" @click="showManualBiliCookie = !showManualBiliCookie">
                          {{ showManualBiliCookie ? '隐藏' : '显示' }}
                        </button>
                        <button class="btn btn-primary btn-sm" type="button" :disabled="savingBiliCookie" @click="handleSaveManualBiliCookie">
                          {{ savingBiliCookie ? '验证中...' : '保存验证' }}
                        </button>
                      </div>
                    </details>
                  </div>

                  <div class="settings-card">
                    <div class="settings-card-title">
                      <span>YouTube 账号（可选）</span>
                      <span class="settings-status-pill" :class="ytSignedIn ? 'ok' : ''">
                        {{ account.youtubeOauthSignedIn ? '已授权' : account.youtubeHasCookies ? '已同步' : '免登直连' }}
                      </span>
                    </div>
                    <div class="settings-card-desc">
                      遇人机验证时可在可见「官方登录窗」亲自验证后同步合法会话；程序不自动绕过验证。
                    </div>

                    <div v-if="ytDevice" class="device-code-box">
                      <div>
                        <div class="section-sub">在浏览器打开激活页输入 8 位授权码：</div>
                        <div class="device-code-value">{{ ytDevice.userCode }}</div>
                        <div class="section-sub" style="margin-top: 4px">{{ ytDeviceMsg }}</div>
                      </div>
                      <div class="header-actions">
                        <button class="btn btn-primary btn-sm" type="button" @click="openExternalUrl(ytDevice.verificationUrl)">
                          打开激活页
                        </button>
                        <button class="btn btn-sm" type="button" @click="stopYtDevicePolling(); ytDevice = null">取消</button>
                      </div>
                    </div>

                    <div class="settings-btn-grid">
                      <button class="btn btn-primary btn-sm" type="button" @click="handleOpenYoutubeLogin">
                        官方登录窗（推荐）
                      </button>
                      <button class="btn btn-sm" type="button" :disabled="ytSyncing" @click="handleSyncYoutubeCookies">
                        {{ ytSyncing ? '同步中...' : '同步窗口态' }}
                      </button>
                      <button class="btn btn-sm" type="button" @click="startYtDeviceLogin">
                        设备码授权
                      </button>
                      <button v-if="ytSignedIn" class="btn btn-sm btn-danger" type="button" @click="handleYoutubeLogout">
                        清除登录态
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              <!-- Group 2: Playback & Appearance -->
              <div class="settings-group">
                <div class="settings-group-label">播放与外观</div>
                <div class="settings-row-split">
                  <div class="settings-card">
                    <div class="settings-field-block">
                      <div class="settings-card-title">启动播放</div>
                      <div class="theme-switch settings-full-switch">
                        <button
                          type="button"
                          class="theme-pill"
                          :class="{ active: settings.startupPlayMode === 'resume' }"
                          @click="settings.startupPlayMode = 'resume'"
                        >
                          继续上次播放
                        </button>
                        <button
                          type="button"
                          class="theme-pill"
                          :class="{ active: settings.startupPlayMode === 'random' }"
                          @click="settings.startupPlayMode = 'random'"
                        >
                          随机播放
                        </button>
                      </div>
                    </div>

                    <div class="settings-divider" />

                    <div class="settings-field-block">
                      <div class="settings-card-title">界面主题</div>
                      <div class="theme-switch settings-full-switch">
                        <button type="button" class="theme-pill" :class="{ active: settings.theme === 'system' }" @click="setTheme('system')">跟随系统</button>
                        <button type="button" class="theme-pill" :class="{ active: settings.theme === 'light' }" @click="setTheme('light')">浅色</button>
                        <button type="button" class="theme-pill" :class="{ active: settings.theme === 'dark' }" @click="setTheme('dark')">深色</button>
                      </div>
                    </div>
                  </div>

                  <div class="settings-card">
                    <div class="settings-field-block">
                      <div class="settings-card-title">
                        <span>桌面歌词外观</span>
                        <span class="section-sub">{{ settings.lyricFontSize }}px</span>
                      </div>
                      <div class="settings-lyric-row">
                        <input
                          class="slider"
                          type="range"
                          min="18"
                          max="40"
                          step="1"
                          :value="settings.lyricFontSize"
                          :style="{ '--pct': `${((settings.lyricFontSize - 18) / 22) * 100}%` }"
                          @input="applyLyricStyle(Number(($event.target as HTMLInputElement).value), settings.lyricColor)"
                        />
                        <div class="color-choice-group">
                          <button
                            v-for="item in LYRIC_PALETTE"
                            :key="item.color"
                            type="button"
                            class="color-choice-btn"
                            :class="{ active: settings.lyricColor === item.color }"
                            :style="{ background: item.color }"
                            :title="item.label"
                            @click="applyLyricStyle(settings.lyricFontSize, item.color)"
                          />
                        </div>
                      </div>
                    </div>

                    <div class="settings-divider" />

                    <div class="settings-field-block">
                      <div class="settings-card-title">
                        <span>音频直链缓存</span>
                        <span class="section-sub">当前 {{ cacheCount }} 条</span>
                      </div>
                      <div class="settings-cache-row">
                        <div class="chip-row settings-cache-chips">
                          <button
                            v-for="h in CACHE_PRESETS"
                            :key="h"
                            type="button"
                            class="chip"
                            :class="{ active: settings.cacheTtlHours === h }"
                            @click="settings.cacheTtlHours = h"
                          >
                            {{ h }}h
                          </button>
                        </div>
                        <input
                          v-model.number="settings.cacheTtlHours"
                          class="input input-sm"
                          style="width: 60px; text-align: center"
                          type="number"
                          min="1"
                          max="168"
                          title="自定义缓存小时数（1-168）"
                        />
                        <button class="btn btn-sm" type="button" @click="handleClearCache">清空</button>
                      </div>
                    </div>
                  </div>
                </div>
              </div>

              <!-- Group 3: Global Shortcuts -->
              <div class="settings-group">
                <div class="settings-group-label">快捷键</div>
                <div class="settings-card">
                  <div class="settings-card-title">
                    <span>系统全局快捷键</span>
                    <div class="settings-inline-actions">
                      <label class="settings-check-inline">
                        <input v-model="settings.globalShortcutsEnabled" type="checkbox" />
                        <span>启用全局热键</span>
                      </label>
                      <button class="btn btn-sm" type="button" @click="resetDefaultShortcuts">恢复默认</button>
                    </div>
                  </div>
                  <div class="settings-card-desc">点击任意按键框进入录制模式，直接按下目标组合键即可录入（Escape 取消，Backspace 清空），自动保存生效。</div>
                  <div class="hotkey-grid">
                    <div class="hotkey-field">
                      <span>播放 / 暂停</span>
                      <button
                        type="button"
                        class="hotkey-capture-btn"
                        :class="{ recording: recordingShortcut === 'shortcutPlayPause' }"
                        @click="recordingShortcut = recordingShortcut === 'shortcutPlayPause' ? null : 'shortcutPlayPause'"
                      >
                        {{ recordingShortcut === 'shortcutPlayPause' ? '请按下快捷键...' : (settings.shortcutPlayPause || '点击录制') }}
                      </button>
                    </div>
                    <div class="hotkey-field">
                      <span>上一首</span>
                      <button
                        type="button"
                        class="hotkey-capture-btn"
                        :class="{ recording: recordingShortcut === 'shortcutPrev' }"
                        @click="recordingShortcut = recordingShortcut === 'shortcutPrev' ? null : 'shortcutPrev'"
                      >
                        {{ recordingShortcut === 'shortcutPrev' ? '请按下快捷键...' : (settings.shortcutPrev || '点击录制') }}
                      </button>
                    </div>
                    <div class="hotkey-field">
                      <span>下一首</span>
                      <button
                        type="button"
                        class="hotkey-capture-btn"
                        :class="{ recording: recordingShortcut === 'shortcutNext' }"
                        @click="recordingShortcut = recordingShortcut === 'shortcutNext' ? null : 'shortcutNext'"
                      >
                        {{ recordingShortcut === 'shortcutNext' ? '请按下快捷键...' : (settings.shortcutNext || '点击录制') }}
                      </button>
                    </div>
                    <div class="hotkey-field">
                      <span>显示 / 隐藏桌面歌词</span>
                      <button
                        type="button"
                        class="hotkey-capture-btn"
                        :class="{ recording: recordingShortcut === 'shortcutLyric' }"
                        @click="recordingShortcut = recordingShortcut === 'shortcutLyric' ? null : 'shortcutLyric'"
                      >
                        {{ recordingShortcut === 'shortcutLyric' ? '请按下快捷键...' : (settings.shortcutLyric || '点击录制') }}
                      </button>
                    </div>
                  </div>
                </div>
              </div>

              <!-- Group 4: Network, Tools & Updates -->
              <div class="settings-group">
                <div class="settings-group-label">网络与组件</div>
                <div class="settings-row-split">
                  <div class="settings-card">
                    <div class="settings-card-title">YouTube 播放策略与代理</div>
                    <div class="settings-field-label">代理地址（仅作用于 YouTube，留空跟随系统）</div>
                    <input
                      v-model="settings.youtubeProxy"
                      class="input input-sm"
                      placeholder="http://127.0.0.1:7890 或 socks5://127.0.0.1:10808"
                    />
                    <div class="settings-field-label">第三方解析 API（可选，Piped / Invidious / Cobalt）</div>
                    <input
                      v-model="settings.youtubeFallbackApi"
                      class="input input-sm"
                      placeholder="https://api.piped.yt 或自建实例地址"
                    />
                    <label class="settings-check-inline" style="margin-top: 2px">
                      <input v-model="settings.youtubeAutoBiliFallback" type="checkbox" />
                      <span>遇人机验证风控时自动切换 B站同曲播放</span>
                    </label>
                  </div>

                  <div class="settings-card">
                    <div class="settings-card-title">
                      <span>yt-dlp.exe 外置组件</span>
                      <span v-if="ytDlpStatus?.ok" class="settings-status-pill ok">已配置</span>
                    </div>
                    <div class="settings-card-desc">
                      用于 YouTube 搜索兜底与音频下载；自动探测同级目录、resources 与系统 PATH。
                    </div>
                    <input v-model="settings.ytDlpPath" class="input input-sm" placeholder="留空自动探测本地 yt-dlp.exe" />
                    <div class="settings-btn-grid">
                      <button class="btn btn-sm" type="button" @click="handlePickYtDlp">浏览</button>
                      <button class="btn btn-sm" type="button" @click="handleCheckYtDlp(false)">检测</button>
                      <button class="btn btn-primary btn-sm" type="button" :disabled="downloadingYtDlp" @click="handleDownloadYtDlp">
                        {{ downloadingYtDlp ? '下载中...' : '下载' }}
                      </button>
                      <button class="btn btn-sm" type="button" :disabled="updatingYtDlp" @click="handleUpdateYtDlp">
                        {{ updatingYtDlp ? '更新中...' : '在线更新' }}
                      </button>
                    </div>
                    <div v-if="ytDlpStatus" class="settings-status-text" :class="ytDlpStatus.ok ? 'hint-ok' : 'hint-err'">
                      {{ ytDlpStatus.text }}
                    </div>
                  </div>
                </div>

                <!-- Compact Version & Auto-Update Footer Bar -->
                <div class="settings-card settings-update-bar">
                  <div class="settings-update-info">
                    <div class="settings-update-title">
                      <span>SoundSail</span>
                      <span class="settings-status-pill ok">v{{ appVersion }}</span>
                    </div>
                    <div class="section-sub" :class="updateStatusText ? (updateStatusOk ? 'hint-ok' : 'hint-err') : ''">
                      {{ updateStatusText || '支持自动检查签名更新包并一键升级重启。' }}
                    </div>
                  </div>
                  <div class="settings-inline-actions">
                    <button
                      class="btn btn-sm"
                      type="button"
                      :disabled="checkingUpdate || installingUpdate"
                      @click="handleCheckAppUpdate(false)"
                    >
                      {{ checkingUpdate ? '检查中...' : '检查更新' }}
                    </button>
                    <button
                      v-if="pendingUpdate"
                      class="btn btn-primary btn-sm"
                      type="button"
                      :disabled="installingUpdate"
                      @click="handleInstallAppUpdate"
                    >
                      {{ installingUpdate ? `更新中 ${updateDownloadPct}%` : '立即更新并重启' }}
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </section>
        </div>
      </main>
    </div>

    <!-- Bottom Player Bar (YesPlayMusic Frosted Glass + Edge-to-Edge Top Progress) -->
    <footer class="player-bar">
      <div class="player-top-progress">
        <input
          class="slider player-top-slider"
          type="range"
          min="0"
          :max="duration || 0"
          step="0.5"
          :value="displayProgress"
          :style="{ '--pct': progressPct }"
          :disabled="!currentTrack || duration <= 0"
          @input="handleSeekInput"
          @change="handleSeekCommit"
        />
      </div>

      <div class="now-playing">
        <div class="now-cover" title="打开歌词面板" @click="view = 'lyrics'">
          <img v-if="currentTrack?.cover" :src="currentTrack.cover" alt="" referrerpolicy="no-referrer" />
          <Music2 v-else :size="18" />
        </div>
        <div class="now-info" title="打开歌词面板" @click="view = 'lyrics'">
          <div class="now-title">{{ currentTrack?.title ?? '未在播放' }}</div>
          <div class="now-artist">
            <span v-if="currentTrack" class="source-badge" :class="currentTrack.source">
              {{ currentTrack.source === 'bilibili' ? 'B站' : 'YouTube' }}
            </span>
            <span class="now-artist-name">{{ currentTrack?.artist ?? 'SoundSail 纯音频播放器' }}</span>
            <button
              v-if="currentTrack"
              class="player-mini-pill"
              type="button"
              title="在 B站 / YouTube 换源"
              @click.stop="openMatchModal(currentTrack)"
            >
              换源
            </button>
            <span v-if="isLocalPlaying && currentTrack" class="cache-tag">离线</span>
            <span v-else-if="fromCache && currentTrack" class="cache-tag">缓存</span>
          </div>
        </div>
        <button v-if="currentTrack" class="heart-btn" :class="{ liked: isLiked(currentTrack.id) }" type="button" :title="isLiked(currentTrack.id) ? '取消喜欢' : '喜欢'" @click="toggleFavorite(currentTrack)">
          <Heart :size="15" :fill="isLiked(currentTrack.id) ? 'currentColor' : 'none'" />
        </button>
        <button
          v-if="currentTrack"
          class="dl-btn"
          :class="{ done: completedDownloadMap.has(currentTrack.id) }"
          type="button"
          :title="completedDownloadMap.has(currentTrack.id) ? '已下载到本地' : '下载纯音频'"
          @click="handleDownloadTrack(currentTrack)"
        >
          <Check v-if="completedDownloadMap.has(currentTrack.id)" :size="15" />
          <Download v-else :size="15" />
        </button>
      </div>

      <div class="player-center">
        <div class="controls-row">
          <button class="ctrl-btn" type="button" :title="`上一首（${settings.shortcutPrev}）`" @click="playPrev">
            <SkipBack :size="17" fill="currentColor" />
          </button>

          <button class="ctrl-btn ctrl-play" type="button" :title="`${isPlaying ? '暂停' : '播放'}（${settings.shortcutPlayPause}）`" @click="togglePlay">
            <span v-if="isResolving" class="spinner" />
            <Pause v-else-if="isPlaying" :size="18" fill="currentColor" />
            <Play v-else :size="18" fill="currentColor" style="margin-left: 2px" />
          </button>

          <button class="ctrl-btn" type="button" :title="`下一首（${settings.shortcutNext}）`" @click="playNext(false)">
            <SkipForward :size="17" fill="currentColor" />
          </button>
        </div>
      </div>

      <div class="player-right">
        <span class="time-label">{{ formatTime(displayProgress) }} / {{ formatTime(duration) }}</span>

        <button class="ctrl-btn" :class="{ active: settings.playMode !== 'order' }" type="button" :title="`切换播放模式（当前：${playModeLabel}）`" @click="cyclePlayMode">
          <Repeat1 v-if="settings.playMode === 'loop'" :size="15" />
          <Shuffle v-else-if="settings.playMode === 'shuffle'" :size="15" />
          <Repeat v-else :size="15" />
        </button>

        <button class="ctrl-btn" :class="{ active: lyricVisible }" type="button" :title="`${lyricVisible ? '隐藏' : '显示'}桌面歌词（${settings.shortcutLyric}）`" @click="handleToggleLyricWindow">
          词
        </button>

        <button class="ctrl-btn" :class="{ active: lyricLocked }" type="button" :title="lyricLocked ? '解锁桌面歌词' : '锁定桌面歌词（鼠标穿透）'" @click="handleToggleLyricLock">
          <Lock v-if="lyricLocked" :size="14" />
          <Unlock v-else :size="14" />
        </button>

        <div v-if="currentTrack?.source === 'bilibili'" class="popover-anchor">
          <button
            class="ctrl-btn p-icon-btn"
            :class="{ active: showEpisodesPopover }"
            type="button"
            title="选集 / 分集列表"
            @click.stop="toggleEpisodesPopover"
          >
            P
            <span
              v-if="(popoverEpisodes && popoverEpisodes.bvid === extractBvid(currentTrack!) && popoverEpisodes.pages.length > 0) || (currentTrack.pageCount && currentTrack.pageCount > 1)"
              class="queue-badge"
            >
              {{ (popoverEpisodes && popoverEpisodes.bvid === extractBvid(currentTrack!) && popoverEpisodes.pages.length > 0) ? popoverEpisodes.pages.length : currentTrack.pageCount }}
            </span>
          </button>
          <div v-if="showEpisodesPopover" class="player-popover episodes-popover" @click.stop>
            <div class="popover-head">
              <span class="popover-title">
                分集列表
                <template v-if="popoverEpisodes?.pages.length">（{{ popoverEpisodes.pages.length }}）</template>
              </span>
              <button
                v-if="popoverEpisodes && popoverEpisodes.pages.length > 0"
                class="btn btn-primary btn-sm"
                style="padding: 2px 8px; font-size: 11px"
                type="button"
                @click="queueAllEpisodes(popoverEpisodes); showEpisodesPopover = false"
              >
                全部入队
              </button>
            </div>
            <div v-if="popoverEpisodesLoading" class="empty-state" style="padding: 22px 0">
              <div>读取分集中...</div>
            </div>
            <div v-else-if="!popoverEpisodes || popoverEpisodes.pages.length === 0" class="empty-state" style="padding: 22px 0">
              <div>暂无分集信息</div>
            </div>
            <div v-else class="popover-scroll">
              <div
                v-for="p in popoverEpisodes.pages"
                :key="p.cid"
                class="ep-row"
                :class="{ active: currentTrack?.cid === p.cid }"
                @click="playEpisode(popoverEpisodes, p); showEpisodesPopover = false"
              >
                <span class="ep-idx">P{{ p.page }}</span>
                <span class="ep-title">{{ p.part }}</span>
                <span class="track-duration">{{ formatTime(p.duration) }}</span>
              </div>
            </div>
          </div>
        </div>

        <div class="popover-anchor">
          <button
            class="ctrl-btn"
            :class="{ active: showQueueDrawer }"
            type="button"
            title="播放队列"
            @click.stop="toggleQueuePopover"
          >
            <ListMusic :size="15" />
            <span v-if="queue.length > 0" class="queue-badge">{{ queue.length }}</span>
          </button>
          <div v-if="showQueueDrawer" class="player-popover queue-popover" @click.stop>
            <div class="popover-head">
              <span class="popover-title">播放队列（{{ queue.length }}）</span>
              <button class="btn btn-sm btn-danger" style="padding: 2px 8px; font-size: 11px" type="button" :disabled="queue.length === 0" @click="clearQueue">
                清空
              </button>
            </div>
            <div v-if="queue.length === 0" class="empty-state" style="padding: 22px 0">
              <div>队列为空</div>
            </div>
            <div v-else class="popover-scroll">
              <div
                v-for="(item, idx) in queue"
                :key="`${item.id}-${idx}`"
                class="queue-item"
                :class="{ active: idx === currentIndex }"
                @click="playQueueItem(idx)"
                @contextmenu.prevent.stop="openTrackContextMenu($event, item, queue, 'queue')"
              >
                <div class="queue-item-meta">
                  <div class="queue-item-title">{{ item.title }}</div>
                  <div class="queue-item-artist">{{ item.artist }}</div>
                </div>
                <button class="icon-mini-btn" type="button" @click.stop="removeQueueItem(idx)">×</button>
              </div>
            </div>
          </div>
        </div>

        <button class="ctrl-btn" type="button" :title="settings.volume > 0 ? '静音' : '恢复音量'" @click="toggleMute">
          <VolumeX v-if="settings.volume <= 0" :size="15" />
          <Volume2 v-else :size="15" />
        </button>

        <input
          class="slider volume-slider"
          type="range"
          min="0"
          max="1"
          step="0.01"
          :value="settings.volume"
          :style="{ '--pct': volumePct }"
          @input="handleVolumeInput"
        />
      </div>
    </footer>

    <!-- Bilibili Multi-Part Episodes Modal -->
    <div v-if="episodesModal" class="modal-backdrop" @click.self="episodesModal = null">
      <div class="modal-card episodes-modal">
        <div class="section-header" style="margin-bottom: 0">
          <div style="min-width: 0; flex: 1">
            <div class="modal-title" style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap">
              {{ episodesModal.title }}
            </div>
            <div class="section-sub">{{ episodesModal.artist }} · 共 {{ episodesModal.pages.length }} 集</div>
          </div>
          <div class="header-actions">
            <button
              class="btn btn-primary btn-sm"
              type="button"
              :disabled="episodesModal.pages.length === 0"
              @click="queueAllEpisodes(episodesModal)"
            >
              全部加入队列并播放
            </button>
            <button class="icon-mini-btn" type="button" @click="episodesModal = null">×</button>
          </div>
        </div>

        <div v-if="episodesLoading" class="empty-state" style="padding: 28px 0">
          <div>正在读取分集列表...</div>
        </div>
        <div v-else class="episodes-list">
          <div
            v-for="p in episodesModal.pages"
            :key="p.cid"
            class="ep-row"
            @click="playEpisode(episodesModal, p)"
          >
            <span class="ep-idx">P{{ p.page }}</span>
            <span class="ep-title">{{ p.part }}</span>
            <span class="track-duration">{{ formatTime(p.duration) }}</span>
            <button
              class="icon-mini-btn"
              type="button"
              title="下载该分集"
              @click.stop="handleDownloadTrack(buildEpisodeTrack(episodesModal, p))"
            >
              ↓
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Import External Playlist Modal -->
    <div v-if="showImportModal" class="modal-backdrop" @click.self="showImportModal = false">
      <div class="modal-card episodes-modal">
        <div class="section-header" style="margin-bottom: 0">
          <div>
            <div class="modal-title">导入外部歌单</div>
            <div class="section-sub">支持网易云歌单、QQ音乐歌单、B站收藏夹或纯文本列表</div>
          </div>
          <button class="icon-mini-btn" type="button" @click="showImportModal = false">×</button>
        </div>

        <div class="settings-row">
          <span class="section-sub">默认索引平台：</span>
          <div class="source-switch">
            <button type="button" class="source-pill bili" :class="{ active: importPreferSource === 'bilibili' }" @click="importPreferSource = 'bilibili'">
              优先 B站
            </button>
            <button type="button" class="source-pill yt" :class="{ active: importPreferSource === 'youtube' }" @click="importPreferSource = 'youtube'">
              优先 YouTube
            </button>
          </div>
        </div>

        <textarea
          v-model="importInput"
          class="input textarea"
          style="min-height: 120px"
          placeholder="粘贴链接或输入文本，例如：&#10;https://music.163.com/#/playlist?id=3778678&#10;https://y.qq.com/n/ryqq/playlist/8423180756&#10;https://space.bilibili.com/xxx/favlist?fid=123456&#10;或每行一首：晴天 - 周杰伦"
        />

        <div class="modal-actions">
          <button class="btn btn-sm" type="button" @click="showImportModal = false">取消</button>
          <button class="btn btn-primary btn-sm" type="button" :disabled="importing || !importInput.trim()" @click="handleImportPlaylist">
            {{ importing ? '导入中...' : '立即导入' }}
          </button>
        </div>
      </div>
    </div>

    <!-- Match / Switch Source Modal -->
    <div v-if="matchModalTrack" class="modal-backdrop" @click.self="matchModalTrack = null">
      <div class="modal-card episodes-modal">
        <div class="section-header" style="margin-bottom: 0">
          <div style="min-width: 0; flex: 1">
            <div class="modal-title" style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap">
              索引 / 换源：{{ matchModalTrack.title }}
            </div>
            <div class="section-sub">{{ matchModalTrack.artist }} · 点击候选即绑定并播放</div>
          </div>
          <button class="icon-mini-btn" type="button" @click="matchModalTrack = null">×</button>
        </div>

        <div class="settings-row">
          <div class="source-switch">
            <button type="button" class="source-pill bili" :class="{ active: matchSource === 'bilibili' }" @click="matchSource = 'bilibili'; refreshMatchCandidates()">
              B站搜索
            </button>
            <button type="button" class="source-pill yt" :class="{ active: matchSource === 'youtube' }" @click="matchSource = 'youtube'; refreshMatchCandidates()">
              YouTube 搜索
            </button>
          </div>
          <button class="btn btn-sm" type="button" :disabled="matchLoading" @click="refreshMatchCandidates">重新搜索</button>
        </div>

        <div v-if="matchLoading" class="empty-state" style="padding: 24px 0">
          <div>正在检索最优音频源...</div>
        </div>
        <div v-else-if="matchCandidates.length === 0" class="empty-state" style="padding: 24px 0">
          <div>当前平台未找到匹配曲目，可切换另一平台重试</div>
        </div>
        <div v-else class="episodes-list">
          <div
            v-for="cand in matchCandidates"
            :key="cand.id"
            class="ep-row"
            @click="applyMatchedCandidate(cand)"
          >
            <span class="source-badge" :class="cand.source">{{ cand.source === 'bilibili' ? 'B站' : 'YT' }}</span>
            <span class="ep-title">{{ cand.title }}</span>
            <span class="section-sub" style="max-width: 110px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{{ cand.artist }}</span>
            <span class="track-duration">{{ formatTime(cand.duration) }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Rename Playlist Modal -->
    <div v-if="renamingPlaylistId" class="modal-backdrop" @click.self="renamingPlaylistId = null">
      <div class="modal-card">
        <div class="modal-title">重命名歌单</div>
        <input v-model="renameText" class="input" @keyup.enter="confirmRenamePlaylist" />
        <div class="modal-actions">
          <button class="btn btn-sm" type="button" @click="renamingPlaylistId = null">取消</button>
          <button class="btn btn-primary btn-sm" type="button" @click="confirmRenamePlaylist">保存</button>
        </div>
      </div>
    </div>

    <!-- Custom Global Context Menu -->
    <div
      v-if="ctxMenu.visible"
      ref="ctxMenuRef"
      class="ctx-menu"
      :style="{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }"
      @click.stop
      @contextmenu.prevent
    >
      <template v-if="ctxMenu.mode === 'track' && ctxMenu.track">
        <button class="ctx-item" type="button" @click="playTrackFromList(ctxMenu.track, ctxMenu.trackList.length ? ctxMenu.trackList : [ctxMenu.track]); closeCtxMenu()">
          立即播放
        </button>
        <button class="ctx-item" type="button" @click="insertPlayNext(ctxMenu.track); closeCtxMenu()">
          下一首播放
        </button>
        <button class="ctx-item" type="button" @click="addToQueueEnd(ctxMenu.track); closeCtxMenu()">
          加入播放队列
        </button>
        <div class="ctx-sep" />
        <button class="ctx-item" type="button" @click="toggleFavorite(ctxMenu.track); closeCtxMenu()">
          {{ isLiked(ctxMenu.track.id) ? '取消喜欢' : '喜欢' }}
        </button>
        <div
          class="ctx-item ctx-has-sub"
          @mouseenter="ctxShowPlaylistSub = true"
          @mouseleave="ctxShowPlaylistSub = false"
          @click="ctxShowPlaylistSub = !ctxShowPlaylistSub"
        >
          <span>添加到歌单</span>
          <span class="ctx-arrow">▸</span>
          <div v-if="ctxShowPlaylistSub" class="ctx-submenu" :class="{ flip: ctxSubFlipLeft }">
            <button
              v-for="pl in playlists"
              :key="pl.id"
              class="ctx-item"
              type="button"
              @click.stop="addTrackToPlaylistById(ctxMenu.track!, pl.id); closeCtxMenu()"
            >
              {{ pl.name }}
            </button>
          </div>
        </div>
        <button
          v-if="ctxMenu.track.source === 'bilibili'"
          class="ctx-item"
          type="button"
          @click="openEpisodesModal(ctxMenu.track); closeCtxMenu()"
        >
          查看分集
        </button>
        <button class="ctx-item" type="button" @click="openMatchModal(ctxMenu.track); closeCtxMenu()">
          索引 / 换源
        </button>
        <button class="ctx-item" type="button" @click="handleDownloadTrack(ctxMenu.track); closeCtxMenu()">
          下载纯音频
        </button>
        <div class="ctx-sep" />
        <button class="ctx-item" type="button" @click="copyTrackInfo(ctxMenu.track); closeCtxMenu()">
          复制歌名与歌手
        </button>
        <button
          v-if="ctxMenu.sourceView === 'playlist' && activePlaylist"
          class="ctx-item danger"
          type="button"
          @click="removeTrackFromPlaylist(activePlaylist.id, ctxMenu.track.id); closeCtxMenu()"
        >
          从歌单移除
        </button>
        <button
          v-if="ctxMenu.sourceView === 'history'"
          class="ctx-item danger"
          type="button"
          @click="handleRemoveHistory(ctxMenu.track.id); closeCtxMenu()"
        >
          从历史移除
        </button>
      </template>

      <template v-else-if="ctxMenu.mode === 'playlist' && ctxMenu.playlist">
        <button
          class="ctx-item"
          type="button"
          :disabled="ctxMenu.playlist.tracks.length === 0"
          @click="playTrackFromList(ctxMenu.playlist.tracks[0], ctxMenu.playlist.tracks); closeCtxMenu()"
        >
          播放全部
        </button>
        <button class="ctx-item" type="button" @click="startRenamePlaylist(ctxMenu.playlist); closeCtxMenu()">
          重命名歌单
        </button>
        <button
          v-if="playlists.length > 1"
          class="ctx-item danger"
          type="button"
          @click="deletePlaylist(ctxMenu.playlist.id); closeCtxMenu()"
        >
          删除歌单
        </button>
      </template>

      <template v-else>
        <button
          v-if="view === 'discover'"
          class="ctx-item"
          type="button"
          @click="loadDiscover(true); closeCtxMenu()"
        >
          刷新推荐列表
        </button>
        <button
          v-if="view === 'roam'"
          class="ctx-item"
          type="button"
          @click="loadRoam(roamScene, false); closeCtxMenu()"
        >
          刷新当前场景
        </button>
        <button
          v-if="view === 'charts'"
          class="ctx-item"
          type="button"
          @click="loadChart(activeChartId); closeCtxMenu()"
        >
          刷新当前榜单
        </button>
        <button
          v-if="currentTrack"
          class="ctx-item"
          type="button"
          @click="togglePlay(); closeCtxMenu()"
        >
          {{ isPlaying ? '暂停播放' : '继续播放' }}
        </button>
        <button
          v-if="queue.length > 0"
          class="ctx-item"
          type="button"
          @click="playNext(false); closeCtxMenu()"
        >
          下一首
        </button>
        <div class="ctx-sep" />
        <button class="ctx-item" type="button" @click="showNewPlaylistInput = true; closeCtxMenu()">
          新建歌单
        </button>
        <button class="ctx-item" type="button" @click="showImportModal = true; closeCtxMenu()">
          导入外部歌单
        </button>
        <button class="ctx-item" type="button" @click="handleToggleLyricWindow(); closeCtxMenu()">
          {{ lyricVisible ? '隐藏桌面歌词' : '显示桌面歌词' }}
        </button>
      </template>
    </div>
  </div>
</template>
