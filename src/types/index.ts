export type AudioSource = 'bilibili' | 'youtube';
export type PlayMode = 'order' | 'loop' | 'shuffle';
export type ThemeMode = 'system' | 'dark' | 'light';
export type StartupPlayMode = 'resume' | 'random';
export type SearchSort = 'relevance' | 'latest' | 'popular' | 'duration_desc' | 'duration_asc';
export type SearchDurationFilter = 'all' | 'short' | 'medium' | 'long';

export interface AppSettings {
  ytDlpPath: string;
  youtubeProxy: string;
  bilibiliCookie: string;
  volume: number;
  playMode: PlayMode;
  lyricFontSize: number;
  lyricColor: string;
  theme: ThemeMode;
  youtubeBrowserCookies: string;
  recommendKeywords: string[];
  downloadDir: string;
  cacheTtlHours: number;
  searchHistory: string[];
  globalShortcutsEnabled: boolean;
  shortcutPlayPause: string;
  shortcutPrev: string;
  shortcutNext: string;
  shortcutLyric: string;
  youtubeFallbackApi: string;
  youtubeAutoBiliFallback: boolean;
  startupPlayMode: StartupPlayMode;
  firstRunTrackUrl: string;
  firstRunPlayed: boolean;
  lastTrack?: Track | null;
  lastPosition: number;
}

export interface SearchResultPage {
  tracks: Track[];
  page: number;
  pageSize: number;
  hasMore: boolean;
}

export interface Track {
  id: string;
  source: AudioSource;
  title: string;
  artist: string;
  duration?: number | null;
  cover?: string | null;
  pageUrl: string;
  localLrcPath?: string | null;
  localAudioPath?: string | null;
  badge?: string | null;
  cid?: number | null;
  aid?: number | null;
  partIndex?: number | null;
  pageCount?: number | null;
}

export interface BiliPage {
  page: number;
  cid: number;
  part: string;
  duration: number;
}

export interface BiliVideoPages {
  bvid: string;
  aid: number;
  title: string;
  artist: string;
  cover?: string | null;
  pages: BiliPage[];
}

export interface Playlist {
  id: string;
  name: string;
  tracks: Track[];
}

export interface ResolvedStream {
  playableUrl: string;
  directUrl: string;
  fromCache: boolean;
  isLocal: boolean;
  expiresInSecs: number;
  track: Track;
}

export interface LyricCandidate {
  id: string;
  source: string;
  title: string;
  artist: string;
  duration?: number | null;
  lrc: string;
  score: number;
}

export interface LyricSearchResult {
  best?: LyricCandidate | null;
  candidates: LyricCandidate[];
}

export interface LyricLine {
  time: number;
  text: string;
}

export interface LyricPayload {
  current: string;
  next: string;
  title: string;
}

export interface LyricState {
  visible: boolean;
  locked: boolean;
}

export interface LyricStylePayload {
  fontSize: number;
  color: string;
}

export interface BiliQrCode {
  url: string;
  qrcodeKey: string;
}

export interface BiliUserInfo {
  loggedIn: boolean;
  uname: string;
  face: string;
  mid: string;
}

export interface BiliQrPollResult {
  code: number;
  message: string;
  user?: BiliUserInfo | null;
}

export interface YtDeviceCode {
  deviceCode: string;
  userCode: string;
  verificationUrl: string;
  interval: number;
}

export interface YtDevicePollResult {
  status: 'pending' | 'approved' | 'slow_down' | 'error';
  message: string;
}

export interface AccountStatus {
  bili: BiliUserInfo;
  youtubeHasCookies: boolean;
  youtubeOauthSignedIn: boolean;
  youtubeBrowser: string;
}

export interface DownloadItem {
  id: string;
  track: Track;
  status: 'queued' | 'downloading' | 'completed' | 'failed';
  progress: number;
  speed: string;
  filePath?: string | null;
  fileSize: number;
  error?: string | null;
  createdAt: number;
}
