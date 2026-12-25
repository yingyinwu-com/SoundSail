# SoundSail

极致轻量、低内存占用的 Windows 桌面纯音频播放器，基于 **Tauri 2.0 + Vue 3 + TypeScript + Vite** 构建。专注精致、极简、低开销的纯音频聆听体验。

## 核心特性

- **真正只加载纯音频流（零视频流量）**：
  - **B站**（汲取 `BiliSail` 与 `Jmiao11/bili-music`）：通过官方 `/x/frontend/finger/spi` 游客标识 + WBI 签名直调 `/x/player/wbi/playurl`，仅取 `dash.audio` 纯音频轨（优先标准 AAC 192K/132K/64K 与非 PCDN 正规节点探活）；本地代理避开浏览器禁用端口并自动将 `video/mp4` / `application/octet-stream` 规范化为 `audio/mp4`，彻底解决 `NotSupportedError`。
  - **YouTube 主站音乐视频（仅播放纯音频）**：全面切换为直连 **YouTube 主站（`www.youtube.com`）** InnerTube `WEB` 检索接口拉取音乐视频（不走 YouTube Music），播放时仅提取纯音频流；兜底调用外置 `yt-dlp` 时自动探测本机 `deno`/`node`/`bun` 并传入 `--js-runtimes` 解决签名挑战。
- **随心漫游电台、音乐榜单与最近播放**：
  - **独立搜索页**：搜索框与链接解析独立为侧栏「搜索」页（`Ctrl+K` 自动直达），包含搜索历史标签云、平台切换与结果列表，其余页面保持清爽无冗余搜索栏。
  - **随心漫游**：紧凑电台播放器卡片样式（封面点击即播/暂停、下一首、换一批、喜欢），下方 8 个频道胶囊（深夜助眠、专注工作、通勤提神、华语经典、翻唱宝藏、二次元燃曲、现场 Live、器乐独奏），支持 **B站 / YouTube 双平台切换** 与播至队尾自动续填不重复曲目。
  - **音乐榜单**：支持 **B站 / YouTube 双平台切换**（B站音乐/翻唱/演奏榜、全球热歌、华语热歌、欧美流行、日系 ACG、现场 Live、热歌榜/飙升榜/新歌榜 Top 50），点击即播并自动匹配可用音源。
  - **最近播放**：自动持久化最近听过的 100 首曲目（`history.json`），支持播放全部、单条移除与清空。
- **全局自定义右键菜单**：
  - 接管 WebView 默认右键菜单（输入框内保留原生复制/粘贴/剪切）：歌曲行支持立即播放、下一首播放、加入队列、喜欢、添加到指定歌单、查看分集、索引/换源、下载纯音频、复制歌名与歌手、移出歌单/历史；侧栏歌单与空白区亦提供快捷操作菜单，自动边界避让。
- **各大音乐平台歌单导入 & 智能索引换源**：
  - 一键导入 **网易云音乐歌单**、**QQ音乐歌单**、**B站收藏夹** 或 **多行纯文本歌单（`歌名 - 歌手`）**。
  - 未带播放链接的导入曲目，点击播放时自动在 B站 / YouTube 检索并按「标题 + 歌手 + 时长」智能评分索引、持久化绑定；任意曲目支持随时点击「换源」手动切换平台与候选。
- **YesPlayMusic 风格全局改版（`lucide-vue-next` 线性图标）**：
  - 浅色通透苹果风（`#ffffff` / `#f5f5f7` / `#335eea`）与深色毛玻璃主题（`#1c1c1e` / `#161618` / `#4c7bf4`），统一使用 `lucide-vue-next` 线性图标。
  - **发现精选**默认采用圆角封面卡片网格（支持一键切换列表视图）；**搜索 / 榜单 / 最近播放 / 歌单**统一升级带 `42×42` 圆角封面缩略图曲目行；**随心漫游**采用封面模糊柔光 FM 电台卡片。
  - **通栏顶部进度条毛玻璃底部播放栏**：进度条紧贴播放栏最顶部横贯全宽（悬停加粗显示滑块），三段式精简播控布局。
- **沉浸式氛围光歌词面板 & BiliSail 级字幕章节引擎**：
  - 动态提取当前封面高斯模糊氛围光铺底；左侧极简展示大圆角封面、歌名与歌手；右侧右上角提供 `LRC` 悬浮浮窗（词源下拉、搜词、偏移、重匹配、本地 `.lrc`）。
  - 单次 WBI `/x/player/wbi/v2` 请求完整复刻 BiliSail 元数据解析：全部字幕轨（人工中文优先 → AI 中文 → 其他字幕）、章节时间轴（`view_points` 转章节歌单，适合长合集跳转）与官方 `bgm_info`（自动去除「发现」前缀）；原生字幕与章节歌单权重绝对高于第三方词库，超过 12 分钟的长合集无原生字幕时不再错误套用 3 分钟单曲歌词。
- **分集（多P）浮窗 & 播放列表浮窗**：
  - 底部播放栏右侧在播放列表按钮前放置 `P` 分集图标按钮，点击即在按钮上方弹出**分集浮窗**与**播放队列浮窗**，支持点击任意空白自动隐藏。
- **配置化 `yt-dlp.exe`（不内嵌，按需下载）**：
  - 可执行文件保持极简轻巧体积（约 7 MB）。自动探测：手动指定路径 → `SoundSail.exe` 同级目录 → 应用数据目录 `bin/yt-dlp.exe` → `resources/yt-dlp.exe`（保留本地已有文件）→ 系统 `PATH`。
  - 设置页提供「手动下载 `yt-dlp.exe`」「浏览」「检测」「在线更新」。
- **多种免手填登录**：
  - **B站**：扫码登录、手机号/密码官方弹窗登录、从 Firefox 导入，以及「B站账号」卡片内折叠的手动 Cookie 保存与实时验证（服务端隔离保护登录态，常规设置保存不会覆盖清空；新版 Chrome / Edge 因 App-Bound DPAPI 系统级加密无法直接解密，已提供明确中文提示）。
  - **YouTube**：默认免登录播放；支持在设置页填写自建/可用的第三方解析 API（Piped / Invidious / Cobalt）及开启风控自动切换 B站同曲；也支持 **TV 设备码 OAuth 授权登录**（彻底告别 Chrome Cookie 数据库锁库报错）与官方登录窗同步。
- **系统全局快捷键、深浅色主题、搜索历史与可调缓存**：
  - 后台托盘同样生效的全局快捷键（默认 `Ctrl+Alt+P` / `Ctrl+Alt+Left` / `Ctrl+Alt+Right` / `Ctrl+Alt+L`），设置页支持开关与自定义。
  - 系统托盘右键菜单升级：顶部实时显示当前曲目与播放状态，支持播放/暂停、上一首、下一首、静音开关、播放模式子菜单（顺序/循环/随机）、桌面歌词显隐/鼠标穿透、打开主窗口/歌词面板与退出。
  - 深浅色主题跟随 Windows 系统（侧栏顶部品牌行右侧极简图标一键切换）；设置齿轮图标内嵌于侧栏底部账号卡片右侧。
  - 搜索框聚焦显示最近 20 条搜索历史；内存音频直链缓存时长支持 `1 ~ 168` 小时自由配置。
  - 支持下载纯音频并同步保存同名 `.lrc`，已完成曲目自动走 `/local` 离线 Range 秒播。
  - 全部设置、歌单、播放历史、下载记录均为应用数据目录 JSON 文件，无 SQLite。

## 构建产物与跨平台发版

- 支持 **Windows / macOS（Apple Silicon & Intel）/ Linux**，通过 `.github/workflows/release.yml` 在推送 `v*` 标签或手动触发时自动云端矩阵构建并发布到 GitHub Releases。
- 本地 Windows 发布构建后，唯一最新可执行文件位于：`dist-release/SoundSail.exe`（已加入 `.gitignore`）。

## 开发与构建命令

```bash
npm install
npm run tauri dev
npm run build
npx tauri build --no-bundle
```

## 目录结构

```text
SoundSail/
├── index.html
├── lyric.html
├── package.json
├── tsconfig.json
├── vite.config.ts
├── src/
│   ├── main.ts
│   ├── lyric-main.ts
│   ├── App.vue                 # 沉浸双栏歌词、分集播控、歌单导入换源、登录、下载、设置
│   ├── LyricApp.vue            # 独立透明桌面歌词窗
│   ├── types/index.ts
│   ├── utils/{api,lrc}.ts
│   └── styles/{main,lyric}.css # 深浅色主题变量与沉浸歌词舞台
└── src-tauri/
    ├── Cargo.toml
    ├── build.rs
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── icons/                  # 圆角玻璃风帆声波图标
    └── src/
        ├── main.rs
        ├── lib.rs
        ├── models.rs
        ├── storage.rs
        ├── ytdlp_config.rs     # 外置 yt-dlp 探测与手动下载
        ├── bili_wbi.rs         # B站 WBI 签名、DASH 纯音频、非 PCDN 探活、分集与字幕
        ├── yt_innertube.rs     # YouTube InnerTube 纯音频、字幕、第三方 API 回退与设备码 OAuth
        ├── playlist_import.rs  # 网易云/QQ/B站收藏夹/文本导入与智能索引
        ├── shortcuts.rs        # 系统全局快捷键
        ├── auth.rs             # B站扫码/手机号窗口/浏览器导入 & YouTube 登录
        ├── discover.rs         # 随机热门分类、随心漫游电台、热歌榜单与推荐关键词筛选
        ├── downloader.rs       # 音频下载进度与离线管理
        ├── proxy.rs            # 浏览器安全端口 /stream 代理（MIME 规范化）与 /local 离线流
        ├── resolver.rs         # 原生纯音频优先、可调缓存 TTL 与兜底解析
        ├── lyrics.rs           # 五级精准双语歌词引擎
        └── tray.rs             # 系统托盘与歌词窗控制
```

## 参考项目与设计借鉴

| 项目 | 主要借鉴与吸收的优点 |
| --- | --- |
| [qier222/YesPlayMusic](https://github.com/qier222/YesPlayMusic) | 通透浅深色苹果风视觉规范、圆角封面卡片网格、动态封面模糊氛围光歌词页、FM 电台卡片与通栏顶部进度条毛玻璃底部播放栏 |
| [CKopoer/BiliSail](https://github.com/CKopoer/BiliSail) | B站 WBI 签名算法、`dash.audio` 音质选择优先级、`/x/player/wbi/v2` 完整字幕轨（人工/AI 识别与优先级）、章节时间轴（`view_points`）与元数据链路 |
| [Avaneesh-Inamdar/Stream-Tube-Desktop](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) | YouTube InnerTube 匿名 `ANDROID_VR` / `IOS` / `VISIONOS` 客户端纯音频直连、`visitorData` 缓存与 TV 设备码 OAuth 授权流程 |
| [Jmiao11/bili-music](https://github.com/Jmiao11/bili-music) | 浏览器禁用端口黑名单、B站 `.m4s` 音轨 `Content-Type` 改写为 `audio/mp4`、官方 `/x/frontend/finger/spi` 游客标识、非 PCDN CDN 探活、沉浸式双栏歌词美学与按需缓存思路 |
| [NaivG/bilimusic](https://github.com/NaivG/bilimusic) | 专注纯音乐的极简信息架构、随机漫游发现、多端一致的轻量化歌单与曲库整理体验 |
| [ytmdesktop/ytmdesktop](https://github.com/ytmdesktop/ytmdesktop) | YouTube Music 桌面端系统托盘常驻、硬件媒体键与简洁播控栏交互规范 |
| [Venipa/ytmdesktop2](https://github.com/Venipa/ytmdesktop2) | 现代深浅色桌面视觉、精致的歌词播放页与系统托盘/全局快捷控制体验 |
