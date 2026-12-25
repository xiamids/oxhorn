import { invoke } from '@tauri-apps/api/core';

export interface DocumentSummary {
  id: number;
  title: string;
  source_path: string;
  format: string;
  imported_at: string;
  chapter_count: number;
}

export interface ChapterNode {
  id: number;
  document_id: number;
  parent_id: number | null;
  title: string;
  level: number;
  order_index: number;
  status: string;
  has_content: boolean;
  children: ChapterNode[];
}

export interface DocumentTree {
  document: DocumentSummary;
  chapters: ChapterNode[];
}

export interface Segment {
  text: string;
  kp_id: number | null;
  term: string | null;
  annotated: boolean;
  understood: boolean;
}

export interface Breadcrumb {
  id: number;
  title: string;
}

export interface ChapterDetail {
  id: number;
  document_id: number;
  parent_id: number | null;
  title: string;
  level: number;
  order_index: number;
  status: string;
  content: string;
  locator: string | null;
  document_title: string;
  document_format: string;
  source_path: string;
  breadcrumbs: Breadcrumb[];
  segments: Segment[];
  paragraphs: string[];
  videos: ChapterVideo[];
}

export interface KnowledgePoint {
  id: number;
  term: string;
  normalized: string;
  source: string;
  understood: boolean;
  alias_count: number;
  occurrence_count: number;
}

export interface Annotation {
  id: number;
  knowledge_point_id: number;
  kind: string;
  body: string;
  scope: string;
  document_id: number | null;
  chapter_id: number | null;
  created_at: string;
  updated_at: string;
}

export interface ChapterRef {
  chapter_id: number;
  title: string;
  document_id: number;
  document_title: string;
}

export interface Video {
  id: number;
  platform: string;
  platform_video_id: string;
  title: string;
  author: string | null;
  duration_sec: number | null;
  url: string;
  cover: string | null;
  description: string | null;
  play_count: number | null;
}

export interface VideoCandidate {
  platform: string;
  platform_video_id: string;
  title: string;
  author: string | null;
  duration_sec: number | null;
  url: string;
  cover: string | null;
  description: string | null;
  play_count: number | null;
  score: number;
  resolved: boolean;
  note: string | null;
}

export interface ChapterVideo {
  video: Video;
  state: string;
  match_score: number;
}

export interface KpCard {
  kp: KnowledgePoint;
  annotations: Annotation[];
  related_chapters: ChapterRef[];
  videos: Video[];
}

export interface SearchHit {
  chapter_id: number;
  chapter_title: string;
  document_id: number;
  document_title: string;
  snippet: string;
  match_field: string;
  score: number;
}

export interface ImportReport {
  imported: string[];
  chapters: number;
  skipped: string[];
  errors: string[];
}

export interface VideoSearchResult {
  queries: string[];
  candidates: VideoCandidate[];
  provider: string;
  errors: string[];
}

export const api = {
  importPaths: (paths: string[]) => invoke<ImportReport>('import_paths', { paths }),
  getTrees: () => invoke<DocumentTree[]>('get_trees'),
  getChapter: (id: number) => invoke<ChapterDetail>('get_chapter', { id }),
  renameChapter: (id: number, title: string) => invoke<void>('rename_chapter', { id, title }),
  setChapterStatus: (id: number, status: string) => invoke<void>('set_chapter_status', { id, status }),
  mergeChapterWithNext: (id: number) => invoke<number>('merge_chapter_with_next', { id }),
  splitChapter: (id: number, paragraphIndex: number) => invoke<number>('split_chapter', { id, paragraphIndex }),
  deleteChapter: (id: number) => invoke<void>('delete_chapter', { id }),
  deleteDocument: (id: number) => invoke<void>('delete_document', { id }),
  deleteDocuments: (ids: number[]) => invoke<number>('delete_documents', { ids }),
  listKps: (query?: string) => invoke<KnowledgePoint[]>('list_kps', { query: query ?? null }),
  listChapterKps: (chapterId: number, query?: string) =>
    invoke<KnowledgePoint[]>('list_chapter_kps', { chapterId, query: query ?? null }),
  createKpFromSelection: (chapterId: number, text: string, linkTo?: number | null) =>
    invoke<KnowledgePoint>('create_kp_from_selection', { chapterId, text, linkTo: linkTo ?? null }),
  getKpCard: (kpId: number, chapterId: number) => invoke<KpCard>('get_kp_card', { kpId, chapterId }),
  addAnnotation: (kpId: number, kind: string, body: string, scope: string, chapterId?: number | null) =>
    invoke<Annotation>('add_annotation', { kpId, kind, body, scope, chapterId: chapterId ?? null }),
  updateAnnotation: (id: number, body: string) => invoke<Annotation>('update_annotation', { id, body }),
  deleteAnnotation: (id: number) => invoke<void>('delete_annotation', { id }),
  setKpUnderstood: (kpId: number, understood: boolean) => invoke<KnowledgePoint>('set_kp_understood', { kpId, understood }),
  searchChapters: (query: string) => invoke<SearchHit[]>('search_chapters', { query }),
  searchVideos: (chapterId: number, query?: string | null) =>
    invoke<VideoSearchResult>('search_videos', { chapterId, query: query ?? null }),
  resolveVideo: (input: string) => invoke<VideoCandidate>('resolve_video', { input }),
  bindVideo: (chapterId: number, candidate: VideoCandidate) => invoke<ChapterVideo>('bind_video', { chapterId, candidate }),
  setVideoState: (chapterId: number, videoId: number, stateName: string) =>
    invoke<void>('set_video_state', { chapterId, videoId, stateName }),
  removeChapterVideo: (chapterId: number, videoId: number) => invoke<void>('remove_chapter_video', { chapterId, videoId }),
};

export const STATUS_LABELS: Record<string, string> = {
  todo: '未学',
  learning: '学习中',
  mastered: '已掌握',
};

export const KIND_LABELS: Record<string, string> = {
  explain: '难懂点说明',
  example: '示例',
  pitfall: '易错提示',
};

export const SCOPE_LABELS: Record<string, string> = {
  global: '全局（跨文档可见）',
  document: '仅本文档',
  chapter: '仅本章',
};

export function formatDuration(sec: number | null | undefined): string {
  if (sec == null) return '';
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(r)}` : `${m}:${pad(r)}`;
}

export function formatPlay(n: number | null | undefined): string {
  if (n == null) return '';
  if (n >= 10000) return `${(n / 10000).toFixed(1)} 万播放`;
  return `${n} 播放`;
}
