# 牛角（oxhorn）

> 原名「章序 Chapterly」，现更名 **牛角（oxhorn）**；应用图标是透明背景上的 Obsidian 紫渐变弯牛角。

用 Rust 开发的本地优先桌面软件：把提交的文档目录自动整理成章节树，为每个章节检索并归类 B 站 / YouTube 视频知识点，并支持跨文档的知识点标注与悬浮难懂点卡片。

## 文档

- [docs/prd-chapterly.md](docs/prd-chapterly.md)：产品需求文档 v0.2（Markdown，便于编辑）
- [docs/prd-chapterly.html](docs/prd-chapterly.html)：产品需求文档 v0.2（HTML 阅读版）
- [BUGLIST.md](BUGLIST.md)：本轮全面测试发现的 BUG、修复记录与已知限制

## 当前状态

M0 原型已可运行（Windows MVP 第一版）：

- 文档导入与章节解析：文件夹 / 单文件 / 多文件，支持 MD、TXT、PDF、DOCX、EPUB、MOBI / AZW3、FB2
- 章节管理：章节树、重命名、合并下一章、按段落拆分、删除、学习状态（未学 / 学习中 / 已掌握）
- 知识点：本地规则自动识别 + 选中正文手动创建 / 关联已有知识点，正文高亮
- 难懂点标注与悬浮卡片：悬浮 / 点击 / 键盘聚焦打开，Esc 关闭，标注挂在知识点上跨文档共享
- 全文检索：标题与正文关键词，结果可定位到章节并定位到首次出现位置
- 视频匹配：B 站搜索 Provider（WBI 签名）+ 手动粘贴链接兜底，候选视频排序、绑定 / 解绑 / 屏蔽
- 本地存储：SQLite（rusqlite），默认在 `%APPDATA%\com.chapterly.app\chapterly.db`

## 如何启动试用

> 本机已配置好：MinGW-w64 在 `C:\tools\mingw64`（已加入用户 PATH），Cargo 在 `C:\Users\Administrator\.cargo\bin`（已加入用户 PATH），Cargo 使用 rsproxy 镜像。构建产物目录为 `D:\desktop\oxhorn\src-tauri\target`。

### 方式一：直接运行已构建好的独立可执行文件（推荐试用）

双击或运行：

```
D:\desktop\oxhorn\Oxhorn.exe
```

首次打开是空文档库。点击右上角「导入文件夹」，选择 `D:\desktop\oxhorn\samples` 即可看到示例章节树、自动高亮的知识点、难懂点悬浮卡片、全文检索、视频绑定等全部功能。

> 说明：项目根目录下的 `Oxhorn.exe` 是已内嵌前端资源的调试版单文件程序（约 360MB，程序名 oxhorn），同目录附带的 `WebView2Loader.dll` 与 `api-ms-win-core-winrt-error-l1-1-0.dll` 必须和 exe 放在一起（`release\` 目录保留了一份相同的副本）（Win10 19041 上 MinGW 链接产物缺少该 WinRT API 集转发 DLL，放在同目录即可运行）。

### 方式二：开发模式启动

```powershell
cd D:\desktop\oxhorn
npm install                 # 首次需要
npm run tauri dev           # 启动 Vite + 桌面窗口（首次编译依赖较慢）
```

如果 `npm run tauri dev` 报缺少 `api-ms-win-core-winrt-error-l1-1-0.dll`，把 `release` 目录里的该 DLL 复制到 `D:\desktop\oxhorn\src-tauri\target\debug\` 即可。

### 方式三：重新构建

```powershell
cd D:\desktop\oxhorn
npm run build                                        # 前端构建到 dist/
cd src-tauri
cargo clean -p chapterly                             # 确保重新嵌入最新的 dist 资源
cargo build --features tauri/custom-protocol         # 独立可执行文件：D:\desktop\oxhorn\src-tauri\target\debug\chapterly.exe
cargo test                                           # 运行单元测试（6）与集成测试（19）
```

把生成的 `oxhorn.exe` 复制为 `release\Oxhorn.exe`，并确保 `release\` 下有 `WebView2Loader.dll` 与 `api-ms-win-core-winrt-error-l1-1-0.dll` 即可。如需真正 release 优化体积，可加 `--release`（本次未在本机跑完 release 编译，因机器编译很慢且 D 盘空间紧张）。

#### 高效调试（改界面不用重建 exe）

```powershell
cd D:\desktop\oxhorn
npm run tauri dev      # 启动 Vite 开发服务器 + 桌面窗口
```

- 前端（`src/*.tsx`、`src/styles.css`）保存后立即热更新到打开的窗口（HMR），不需要 `npm run build`、不需要 `cargo build`、不需要复制 exe 或重启。
- 窗口内按 `F12` 打开 WebView2 开发者工具（命令 `open_devtools`），可以在 Elements 面板里直接试样式、改属性、看盒模型；改好后回到源码改。
- 只有改 Rust 端（`src-tauri/src/**`）才需要重新编译，`tauri dev` 会自动增量重编后端。
- 纯样式调完、确认无误后再走一次「重新构建」把资源内嵌进 `Oxhorn.exe`。

## 数据位置

- 默认数据库：`%APPDATA%\com.oxhorn.app\oxhorn.db`（首次启动会自动从旧版 `com.chapterly.app\chapterly.db` 复制一次）
- 可用环境变量 `OXHORN_DATA_DIR`（兼容旧的 `CHAPTERLY_DATA_DIR`）指定其他数据目录（例如做演示或测试时）
- 开发辅助：`cargo run --example import_cli -- <db_path> <文件或文件夹>` 可离线把文档导入指定数据库

## 已实现功能

| 模块 | 说明 |
| --- | --- |
| 文档导入 | 文件夹递归导入（一级文件夹 → 一级章节，文件名 → 二级章节，文档内标题 → 三级章节）；单文件 / 多文件导入；重复路径自动跳过 |
| 格式支持 | Markdown（`#` 标题）、TXT（第 X 章 / 第 X 节 / 数字编号 / Chapter 等启发式）、PDF（书签优先，回退正文标题启发式）、DOCX（标题样式 / outlineLvl，回退启发式）、EPUB（按 spine 顺序解析 XHTML，h1-h6 成章，无标题时回退 NCX 目录）、MOBI / AZW3（PalmDOC 解压 + HTML 文本提取，加密 DRM 会提示不支持）、FB2（XML section / title / p）；TXT 支持 UTF-8 与 GB18030 |
| 章节管理 | 左侧章节树、中间阅读视图、右侧视频 / 知识点面板；三栏可用分隔条拖拽调宽（宽度与折叠状态本地记忆）；窗口使用无边框自绘标题栏（`decorations: false`），三栏（文档库 / 阅读区 / 右侧面板）从窗口最顶端一直延伸到底部，标题栏拖拽区在侧栏标题、面包屑与面板标签栏上，右上角是自绘的最小化 / 最大化 / 关闭按钮，类似 Trae：活动栏图标 / 侧栏标题右侧 `«` / 面板标签栏右上角 `»` / `Ctrl+B`（目录）、`Ctrl+U`（右侧面板）都能一键完全收起，收起后仍留图标或竖向折叠条可随时展开；重命名、合并下一章、按段落拆分、删除、学习状态切换；阅读区头部两行化并在向下滚动时自动收成一条细标题栏，正文宽度上限 1080px |
| 知识点 | 导入时按本地规则抽取（反引号 / 加粗 / 引号 / 术语表 / 英文技术词）；正文中所有知识点（含别名）自动高亮，区分“仅识别”和“已有标注” |
| 标注与卡片 | 悬浮 / 点击 / Enter 打开卡片，移出延迟 200ms 关闭，Esc 关闭；卡片内新增、编辑、删除难懂点说明 / 示例 / 易错提示，可设全局 / 仅本文档 / 仅本章范围；标记已理解；显示关联章节与关联视频 |
| 跨文档共享 | 知识点全局唯一（归一化名称 + 别名表），标注挂在知识点上，文档 A 添加的全局标注在文档 B 的同一知识点卡片中可见 |
| 全文检索 | 顶部搜索框实时防抖搜索章节标题与正文，结果下拉展示并高亮匹配片段，点击跳转章节并定位 |
| 视频搜索 | 可插拔 Provider 接口，已实现 B 站 Provider（WBI 签名搜索，按查询词计算相关度）；失败时提示改用手动粘贴链接 |
| 视频绑定 | 解析 B 站链接 / BV 号 / AV 号（自动获取标题作者时长封面），获取不到时按 BV 号兜底保存；通用链接按普通链接保存；候选可绑定 / 屏蔽，已绑定可解绑 |
| 本地存储 | SQLite（rusqlite bundled），表结构包含 documents / chapters / knowledge_points / kp_aliases / knowledge_point_occurrences / annotations / videos / chapter_videos / notes |

## 尚未实现 / 后续计划

- 带 DRM 加密的 MOBI/AZW3 不支持；AZW3（KF8）为尽力提取文本；EPUB/AZW3 中的图片、样式不保留
- PDF 复杂版式与扫描件 OCR（目前提取不到文本会报错，书签仅按标题文本匹配定位）
- 学习笔记的时间戳记录 UI（`notes` 表已建好，界面未做）
- 视频匹配打分仅使用简单的字面重合 + 播放量 + 时长，未使用本地反馈调权；YouTube Provider 未接入
- 章节拖拽排序、章节标签、导出 Markdown/JSON、数据库备份
- 真正的悬浮卡片 100ms 性能指标压测、1 万章节检索压测
- 离线缓存候选视频的断网浏览（本地已保存的绑定视频可正常查看）
- 安装包（NSIS）打包与绿色版分发

## 本机开发环境

- Rust 1.100（GNU 工具链，位于 `C:\Users\Administrator\.cargo\bin`）
- MinGW-w64（WinLibs GCC 16.2，位于 `C:\tools\mingw64`）
- Node.js 22 / 24，npm 11
- WebView2 Runtime 已安装
- 包管理器：winget
- 品牌：oxhorn（牛角），图标源文件 `assets/oxhorn-logo.png`，生成脚本在 `C:/temp/make_logo.py`
- 代码托管：Gitee（账号 `xiamids`），不使用 GitHub
