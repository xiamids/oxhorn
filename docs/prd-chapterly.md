# 章序：按章节管理文档，为每个知识点匹配视频

**产品需求文档 v0.1 · 虾米匠 · 2026 年 12 月 24 日**

一款用 Rust 开发的本地优先桌面软件，把提交的文档目录自动整理成章节树，并为每个章节从 B 站、YouTube 等平台检索、归类相关视频知识点。首版聚焦个人学习与资料整理，目标在 8 周内交付可用的 Windows 桌面 MVP。

## 1. 背景与问题

用户把资料按文件夹交进来，但真正的章节结构藏在 PDF 书签、Word 标题样式或 Markdown 标题里。想找对应视频，只能复制关键词到视频平台反复搜索，看完也没有和原章节建立联系。

现有笔记和网盘工具能存文件，却不理解章节；视频平台能搜视频，却不知道用户正在学哪一章。两者之间缺少一层“章节 ↔ 知识点 ↔ 视频”的映射，这正是本产品要补上的位置。

## 2. 产品目标与非目标

以下指标为首版目标值，需在 M1 结束后用真实文档集校准。

| 指标 | 目标值 | 口径 |
| --- | --- | --- |
| 章节识别准确率 | ≥ 90% | 人工抽检 100 个章节 |
| 视频 Top3 相关率 | ≥ 80% | 用户标记“相关”的比例 |
| 悬浮卡片响应 | P95 < 100ms | 含跨文档标注加载 |
| 100 篇文档导入 | < 60s | 含切章与建索引 |

**非目标（首版不做）：** 在线多人协作与评论、视频下载或转码、内容社区与推荐流、移动端 App、云端同步服务。文档与索引默认全部保存在本机。

## 3. 目标用户与核心场景

- **自学者**：手里有教材 PDF、课程讲义和一堆收藏视频。希望按章学习时，直接看到这一章对应的讲解视频和进度。
- **教师与培训师**：需要把课程大纲拆成章节，为每节挑选合适的公开视频作为补充材料，并导出成清单发给学员。
- **技术写作者与研究者**：维护多份长文档，需要按章节检索资料、记录时间戳笔记，并在写作时快速回看对应视频片段。

## 4. 核心概念与信息架构

产品围绕五层对象组织：文档库 → 文档 → 章节 → 知识点 → 视频。章节是管理主轴，知识点是搜索、标注与归类的桥梁，视频和难懂点标注都挂在知识点上，并可跨文档复用。

处理流程：导入文档 → 解析目录与切章 → 章节树 → 抽取知识点 → 搜索视频 → 匹配打分 → 归类到章节 → 学习与笔记（含标注与悬浮卡片）。

**目录映射规则：** 导入文件夹时，一级文件夹映射为一级章节，文件名映射为二级章节，文档内标题映射为三级章节；单文件导入时，文档内目录直接作为章节树。若文档没有可用目录，依次回退到 PDF 书签、Word/Markdown 标题样式、字号与加粗启发式规则，最后由可选的 LLM 切分。

## 5. 功能需求

优先级定义：P0 为 MVP 必须交付，P1 为首版尽量交付，P2 为后续版本。

| 模块 | 需求 | 优先级 | 说明 |
| --- | --- | --- | --- |
| F1 文档导入 | 文件夹批量导入与单文件导入 | P0 | 支持 PDF、DOCX、MD、TXT、EPUB；保留原始路径与修改时间 |
| F2 章节解析 | 自动生成章节树 | P0 | 目录/书签/标题样式/启发式/LLM 五级回退，可手动修正 |
| F3 章节管理 | 树形浏览、拖拽排序、合并与拆分 | P0 | 章节可重命名、加标签、设置学习状态 |
| F4 全文检索 | 标题与正文检索 | P0 | 中文分词，结果高亮并定位到章节 |
| F5 知识点抽取 | 抽取关键词并跨文档归一 | P0 | 本地规则默认开启，LLM 抽取为可选项；同名知识点合并 |
| F6 视频搜索 | 多平台 Provider 检索 | P0 | B 站与 YouTube 首批接入，结果本地缓存 |
| F7 匹配打分 | 候选视频相关性排序 | P0 | 标题、简介、标签、时长、播放量加权，展示 Top 5 |
| F8 视频归类 | 绑定、解绑、屏蔽与标签 | P0 | 一个视频可挂多个知识点，支持自定义标签体系 |
| F9 学习笔记 | 时间戳笔记与学习进度 | P1 | 点击时间戳跳转到视频对应位置 |
| F10 导出备份 | 导出 Markdown/JSON 与数据库备份 | P1 | 导出章节与视频清单，便于分享或迁移 |
| F11 复习提醒 | 待学队列与间隔复习 | P2 | 按章节学习状态生成每日队列 |
| F12 知识点标注 | 难懂点标注与悬浮卡片 | P0 | 正文高亮知识点，悬浮或键盘聚焦打开卡片，跨文档共享 |

### 5.1 文档导入与章节解析

导入时先复制或登记文件路径，再在后台线程解析。解析结果写入章节表，并保留原文页码或字符偏移，保证点击章节能回到原文位置。解析失败的文档进入“待处理”列表，允许用户手动指定目录页或直接编辑章节树。

### 5.2 视频搜索与匹配

每个章节先由知识点抽取生成 1 到 3 条查询词，再并发请求已启用的视频 Provider。候选视频按以下维度打分并取 Top 5：标题与查询词的语义/字面重合度（40%）、简介与标签重合度（25%）、时长与章节篇幅匹配度（15%）、播放量与互动量（10%）、平台与语言偏好（10%）。用户手动绑定或屏蔽的行为会作为本地反馈，调整后续排序权重。

### 5.3 视频知识库与学习

视频以“平台 + 视频 ID”唯一标识，只保存标题、UP 主、时长、封面地址、链接和匹配分，不下载视频文件。章节页右侧展示已绑定的视频列表，支持按知识点、标签、平台筛选；视频详情内可记录带时间戳的笔记，并回写章节的学习进度。

## 6. 知识点标注与悬浮卡片

同一个知识点会出现在不同文档里。标注挂在知识点而不是单个文件上，因此在任意文档中悬浮该知识点，都能看到同一份难懂点解释、关联章节与视频。

### 6.1 标注与展示

- 阅读视图自动识别并高亮已收录的知识点，高亮样式可区分“已有标注”和“仅识别”。
- 鼠标悬浮或键盘聚焦高亮词，弹出悬浮卡片，展示难懂点说明、示例、易错提示、关联章节与推荐视频。
- 卡片支持固定（点击钉住）、快速编辑和“标记为已理解”，不打断阅读位置。
- 用户可选中任意文本手动创建知识点与标注，也可把已有标注关联到新知识点。

### 6.2 跨文档关联

知识点以归一化名称加别名表作为唯一标识，同一知识点在不同文档中的出现位置记录在出现表中。在文档 A 中补充的难懂点标注，打开文档 B 的同一知识点时立即可见；标注可设置作用范围（全局、指定文档、仅当前章节）。

### 6.3 交互规则

悬浮卡片在 100 毫秒内出现，移出后延迟 200 毫秒关闭，避免误触闪烁；卡片内可滚动，不遮挡当前段落。触屏与键盘用户通过点击或 Enter 打开卡片，Esc 关闭。标注内容本地保存，支持导出为 Markdown。

## 7. 非功能需求

- **本地优先与隐私**：文档、章节、笔记与索引全部保存在本机；只有用户主动触发视频搜索或 LLM 抽取时才发起网络请求，并在设置中明确提示。
- **性能与离线**：导入与索引在后台执行，不阻塞界面；悬浮卡片在 100 毫秒内渲染；已缓存的视频结果和全部本地功能在断网时可用。
- **跨平台与安装**：首版支持 Windows 10/11，架构上兼容 macOS 与 Linux；安装包目标小于 30 MB，提供绿色版。
- **安全与可访问性**：API Key 与平台 Cookie 存入系统钥匙串；界面支持键盘操作、高对比度与 125% 以上缩放。

## 8. 技术方案

后端与核心逻辑全部使用 Rust。界面层在 Tauri 2 与纯 Rust 方案之间取舍：Tauri 的 WebView 更适合中文长文档排版和复杂树形交互，egui 则胜在单二进制与纯 Rust 技术栈。

| 维度 | Tauri 2（推荐） | egui / eframe | iced | Slint |
| --- | --- | --- | --- | --- |
| 界面写法 | HTML/CSS/TS + Rust 命令 | 纯 Rust 即时模式 | 纯 Rust Elm 架构 | .slint 标记 + Rust |
| 许可 | MIT / Apache-2.0 | MIT / Apache-2.0 | MIT | GPLv3 或商业授权 |
| 中文排版与富文本 | 强，复用 Web 生态 | 一般，需自绘 | 一般 | 较好 |
| 包体与内存 | 小，依赖系统 WebView | 很小 | 小 | 小 |
| 主要风险 | 需维护前端代码与三端 WebView 差异 | 复杂布局与长列表成本高 | 生态较新，组件偏少 | 许可条款需评估 |

版本与许可信息来自 2026 年 11 月的公开对比资料，立项前需复核。

**推荐栈：** Tauri 2 + Rust 核心 + React/TypeScript 前端；存储用 SQLite（rusqlite），全文检索用 Tantivy 或 SQLite FTS5；异步与网络用 tokio + reqwest；文档解析用 lopdf/pdf-extract、docx-rs、pulldown-cmark、epub；密钥用 keyring；打包用 Tauri bundler。

架构：前端界面（React + TypeScript）↔ Rust 核心（导入、切章、检索、匹配）↔ 本地存储（SQLite + Tantivy）与原始文档文件夹；Rust 核心按需调用外部服务（B 站、YouTube、LLM）。

## 9. 数据模型

核心表共八张，章节使用邻接表加路径字段，便于树形查询与全文索引关联；知识点出现表与标注表支撑跨文档悬浮卡片。

```sql
CREATE TABLE documents (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  source_path TEXT NOT NULL,
  format TEXT NOT NULL,
  imported_at TEXT NOT NULL
);

CREATE TABLE chapters (
  id INTEGER PRIMARY KEY,
  document_id INTEGER NOT NULL REFERENCES documents(id),
  parent_id INTEGER REFERENCES chapters(id),
  title TEXT NOT NULL,
  level INTEGER NOT NULL,
  order_index INTEGER NOT NULL,
  locator TEXT,
  status TEXT DEFAULT 'todo'
);

CREATE TABLE knowledge_points (
  id INTEGER PRIMARY KEY,
  chapter_id INTEGER NOT NULL REFERENCES chapters(id),
  term TEXT NOT NULL,
  source TEXT NOT NULL
);

CREATE TABLE videos (
  id INTEGER PRIMARY KEY,
  platform TEXT NOT NULL,
  platform_video_id TEXT NOT NULL,
  title TEXT NOT NULL,
  author TEXT,
  duration_sec INTEGER,
  url TEXT NOT NULL,
  metadata_json TEXT,
  UNIQUE(platform, platform_video_id)
);

CREATE TABLE chapter_videos (
  chapter_id INTEGER NOT NULL REFERENCES chapters(id),
  video_id INTEGER NOT NULL REFERENCES videos(id),
  match_score REAL NOT NULL,
  state TEXT DEFAULT 'candidate',
  PRIMARY KEY (chapter_id, video_id)
);

CREATE TABLE notes (
  id INTEGER PRIMARY KEY,
  video_id INTEGER REFERENCES videos(id),
  chapter_id INTEGER REFERENCES chapters(id),
  timestamp_sec INTEGER,
  body TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE knowledge_point_occurrences (
  id INTEGER PRIMARY KEY,
  knowledge_point_id INTEGER NOT NULL REFERENCES knowledge_points(id),
  chapter_id INTEGER NOT NULL REFERENCES chapters(id),
  locator TEXT NOT NULL,
  surface_text TEXT NOT NULL,
  UNIQUE(knowledge_point_id, chapter_id, locator)
);

CREATE TABLE annotations (
  id INTEGER PRIMARY KEY,
  knowledge_point_id INTEGER NOT NULL REFERENCES knowledge_points(id),
  kind TEXT NOT NULL,
  body TEXT NOT NULL,
  scope TEXT DEFAULT 'global',
  document_id INTEGER REFERENCES documents(id),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
```

## 10. 里程碑

| 时间 | 里程碑 | 交付内容 |
| --- | --- | --- |
| 第 1–2 周 | M0 技术原型 | 验证 Tauri 2 打包、PDF/DOCX 解析与章节树渲染 |
| 第 3–5 周 | M1 文档管理 MVP | 导入、切章、章节管理、全文检索、知识点标注与悬浮卡片可用 |
| 第 6–7 周 | M2 视频匹配 | 接入 B 站与 YouTube Provider，完成打分、绑定与缓存 |
| 第 8 周 | M3 打磨与发布 | 笔记、导出、安装包、性能与异常处理，发布 v0.1 |

## 11. 验收标准

- 导入一个含 50 篇文档、三级目录的文件夹，60 秒内完成解析并生成可浏览的章节树。
- 对 100 个抽检章节，章节标题与层级正确率不低于 90%，错误章节可手动修正并持久化。
- 在 1 万章节规模下，关键词检索 P95 响应低于 200 毫秒，结果可定位到原文位置。
- 为 20 个章节触发视频搜索，Top 3 中至少 16 个被用户标记为相关。
- 在文档 A 中为某知识点添加难懂点标注后，打开文档 B 的同一知识点，悬浮卡片在 100 毫秒内展示该标注。
- 悬浮卡片支持鼠标悬浮、键盘聚焦与触屏点击三种打开方式，Esc 可关闭且不改变阅读位置。
- 断网状态下可正常浏览、检索、编辑章节与已缓存视频；恢复网络后可继续搜索。
- API Key 与 Cookie 不出现在日志、导出文件和明文配置中。

## 12. 风险与合规

**平台接口风险：** B 站搜索接口并非官方开放 API，存在 WBI 签名校验与 Cookie 不足时的 -412 拦截；YouTube Data API 需要申请 Key 并受每日配额限制。产品需把 Provider 做成可插拔模块，接口失效时降级为“手动粘贴链接”，并允许用户配置自己的 Cookie 或 Key。

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| 平台接口变更或风控 | 视频搜索不可用 | Provider 插件化、请求限流与缓存、手动绑定兜底 |
| 章节识别不准 | 章节树混乱 | 多级回退解析、解析预览、手动编辑与合并拆分 |
| 知识点误识别或错误高亮 | 干扰阅读、标注挂错对象 | 高亮可一键关闭、误识别可移除、标注支持改绑知识点 |
| 版权与内容合规 | 法律风险 | 只保存元数据与链接，不下载视频、不转存内容 |
| LLM 成本与隐私 | 费用与数据外泄 | 默认关闭，明确提示，支持本地模型或用户自带 Key |

## 13. 开放问题

- 首版是否只做 Windows，还是同时交付 macOS？
- 知识点抽取是否默认接入 LLM，若接入优先哪家服务或本地模型？
- 视频平台除 B 站、YouTube 外，是否需要支持慕课网、Coursera 等课程站点？
- 是否需要多用户或团队共享章节与视频清单？
- 文档格式优先级：PDF 与 DOCX 之外，EPUB 是否进入 MVP？

---

*产品需求文档 v0.2，2026 年 12 月 24 日整理。技术版本与平台接口信息需在立项前复核。*
