import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { getCurrentWindow } from '@tauri-apps/api/window';
import logoUrl from '../assets/oxhorn-logo.png';
import { api, ChapterDetail, ChapterNode, DocumentTree, ImportReport, SearchHit } from './api';
import ChapterTree from './components/ChapterTree';
import KpCard from './components/KpCard';
import Reader, { CardAnchor } from './components/Reader';
import RightPanel from './components/RightPanel';

interface CardState {
  kpId: number;
  anchor: CardAnchor;
  pinned: boolean;
}

type ModalState =
  | { type: 'rename'; title: string }
  | { type: 'split' }
  | { type: 'deleteChapter'; title: string }
  | { type: 'deleteDocs'; ids: number[]; titles: string[] }
  | null;

interface ToastState {
  msg: string;
  kind: 'info' | 'success' | 'error';
  id: number;
}

const SIDEBAR_MIN = 236;
const SIDEBAR_MAX = 520;
const SIDEBAR_DEFAULT = 260;
const PANEL_MIN = 272;
const PANEL_MAX = 560;
const PANEL_DEFAULT = 300;
const MAIN_MIN = 460;

function readStoredWidth(key: string, fallback: number): number {
  try {
    const raw = window.localStorage.getItem(key);
    const n = raw ? Number(raw) : NaN;
    return Number.isFinite(n) && n > 0 ? Math.round(n) : fallback;
  } catch {
    return fallback;
  }
}

function storeWidth(key: string, value: number) {
  try {
    window.localStorage.setItem(key, String(Math.round(value)));
  } catch {
    /* 忽略：本地存储不可用时只保留当前会话 */
  }
}

function readStoredFlag(key: string, fallback: boolean): boolean {
  try {
    const raw = window.localStorage.getItem(key);
    return raw === null ? fallback : raw === '1';
  } catch {
    return fallback;
  }
}

function storeFlag(key: string, value: boolean) {
  try {
    window.localStorage.setItem(key, value ? '1' : '0');
  } catch {
    /* 忽略：本地存储不可用时只保留当前会话 */
  }
}


function PanelIcon({ side }: { side: 'left' | 'right' }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="1.6" y="2.6" width="12.8" height="10.8" rx="2" stroke="currentColor" strokeWidth="1.2" />
      {side === 'left' ? (
        <rect x="2.9" y="3.9" width="3.5" height="8.2" rx="0.9" fill="currentColor" />
      ) : (
        <rect x="9.6" y="3.9" width="3.5" height="8.2" rx="0.9" fill="currentColor" />
      )}
    </svg>
  );
}

function collectExpandable(nodes: ChapterNode[], out: Set<number>) {
  for (const n of nodes) {
    if (n.children.length > 0) {
      out.add(n.id);
      collectExpandable(n.children, out);
    }
  }
}

function firstContentId(nodes: ChapterNode[]): number | null {
  for (const n of nodes) {
    if (n.has_content) return n.id;
    const c = firstContentId(n.children);
    if (c != null) return c;
  }
  return null;
}

export default function App() {
  const [trees, setTrees] = useState<DocumentTree[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [chapter, setChapter] = useState<ChapterDetail | null>(null);
  const [expanded, setExpanded] = useState<Set<number>>(new Set());
  const [collapsedDocs, setCollapsedDocs] = useState<Set<number>>(new Set());
  const [selectedDocs, setSelectedDocs] = useState<Set<number>>(new Set());
  const [docFilterOpen, setDocFilterOpen] = useState(false);
  const [docFilter, setDocFilter] = useState('');
  const docOrder = useMemo(() => trees.map((t) => t.document.id), [trees]);
  const filteredTrees = useMemo(() => {
    const q = docFilter.trim().toLowerCase();
    if (!q) return trees;
    return trees.filter((t) => t.document.title.toLowerCase().includes(q));
  }, [trees, docFilter]);
  const allDocsCollapsed = docOrder.length > 0 && docOrder.every((id) => collapsedDocs.has(id));
  const [docMenu, setDocMenu] = useState<{ x: number; y: number; docId: number } | null>(null);
  const docAnchorRef = useRef<number | null>(null);
  const [card, setCard] = useState<CardState | null>(null);
  const [modal, setModal] = useState<ModalState>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [booting, setBooting] = useState(true);
  const [importing, setImporting] = useState(false);
  const [reloadToken, setReloadToken] = useState(0);
  const [sidebarVisible, setSidebarVisible] = useState<boolean>(() => readStoredFlag('chapterly.sidebarVisible', true));
  const [panelVisible, setPanelVisible] = useState<boolean>(() => readStoredFlag('chapterly.panelVisible', true));
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => readStoredWidth('chapterly.sidebarWidth', 260));
  const [panelWidth, setPanelWidth] = useState<number>(() => readStoredWidth('chapterly.panelWidth', 300));
  const dragRef = useRef<{ side: 'left' | 'right'; startX: number; startWidth: number } | null>(null);

  const [searchQuery, setSearchQuery] = useState('');
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searching, setSearching] = useState(false);
  const [searchExpanded, setSearchExpanded] = useState(false);
  const [importMenu, setImportMenu] = useState(false);
  const searchWrapRef = useRef<HTMLDivElement>(null);

  const [renameValue, setRenameValue] = useState('');
  const [splitIndex, setSplitIndex] = useState(1);
  const [modalError, setModalError] = useState<string | null>(null);
  const [modalBusy, setModalBusy] = useState(false);

  const closeTimer = useRef<number | null>(null);
  const toastTimer = useRef<number | null>(null);

  const showToast = useCallback((msg: string, kind: 'info' | 'success' | 'error' = 'info') => {
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    setToast({ msg, kind, id: Date.now() });
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  const clampSidebar = useCallback(
    (w: number) => {
      const reserved = chapter && panelVisible ? panelWidth : 0;
      const max = Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, window.innerWidth - MAIN_MIN - reserved));
      return Math.round(Math.min(max, Math.max(SIDEBAR_MIN, w)));
    },
    [chapter, panelVisible, panelWidth],
  );

  const clampPanel = useCallback(
    (w: number) => {
      const reserved = sidebarVisible ? sidebarWidth : 0;
      const max = Math.min(PANEL_MAX, Math.max(PANEL_MIN, window.innerWidth - MAIN_MIN - reserved));
      return Math.round(Math.min(max, Math.max(PANEL_MIN, w)));
    },
    [sidebarVisible, sidebarWidth],
  );

  useEffect(() => {
    storeWidth('chapterly.sidebarWidth', sidebarWidth);
  }, [sidebarWidth]);

  useEffect(() => {
    storeWidth('chapterly.panelWidth', panelWidth);
  }, [panelWidth]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'F12') {
        e.preventDefault();
        import('@tauri-apps/api/core').then(({ invoke }) => invoke('open_devtools').catch(() => undefined));
        return;
      }
      if (!(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey) return;
      const key = e.key.toLowerCase();
      if (key === 'b') {
        e.preventDefault();
        setSidebarVisible((v) => !v);
      } else if (key === 'u') {
        e.preventDefault();
        setPanelVisible((v) => !v);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  // 文档多选：Delete 删除所选、Ctrl+A 在侧栏内全选、Esc 清空
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing =
        !!target &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
      if (e.key === 'Escape') {
        setDocMenu(null);
        if (!typing && selectedDocs.size > 0) setSelectedDocs(new Set());
        return;
      }
      if (typing || modal) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
        const inSidebar = !!target && !!target.closest('.sidebar');
        if (inSidebar || selectedDocs.size > 0) {
          e.preventDefault();
          setSelectedDocs(new Set(docOrder));
        }
        return;
      }
      if ((e.key === 'Delete' || e.key === 'Backspace') && selectedDocs.size > 0) {
        e.preventDefault();
        openDeleteDocsModal([...selectedDocs]);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [docOrder, selectedDocs, modal, trees]);

  // 点击空白关闭右键菜单
  useEffect(() => {
    if (!docMenu) return;
    const close = () => setDocMenu(null);
    window.addEventListener('mousedown', close);
    window.addEventListener('scroll', close, true);
    return () => {
      window.removeEventListener('mousedown', close);
      window.removeEventListener('scroll', close, true);
    };
  }, [docMenu]);

  // 文档列表变化后，清掉已经不存在的选中项
  useEffect(() => {
    setSelectedDocs((prev) => {
      if (prev.size === 0) return prev;
      const alive = new Set(docOrder);
      const next = new Set([...prev].filter((id) => alive.has(id)));
      return next.size === prev.size ? prev : next;
    });
  }, [docOrder]);

  useEffect(() => {
    storeFlag('chapterly.sidebarVisible', sidebarVisible);
  }, [sidebarVisible]);

  useEffect(() => {
    storeFlag('chapterly.panelVisible', panelVisible);
  }, [panelVisible]);

  useEffect(() => {
    const onResize = () => {
      setSidebarWidth((w) => clampSidebar(w));
      setPanelWidth((w) => clampPanel(w));
    };
    onResize();
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, [clampSidebar, clampPanel]);

  function beginDrag(side: 'left' | 'right') {
    return (e: ReactPointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.currentTarget.setPointerCapture(e.pointerId);
      dragRef.current = { side, startX: e.clientX, startWidth: side === 'left' ? sidebarWidth : panelWidth };
      document.body.classList.add('resizing');
    };
  }

  function moveDrag(e: ReactPointerEvent<HTMLDivElement>) {
    const d = dragRef.current;
    if (!d) return;
    const dx = e.clientX - d.startX;
    if (d.side === 'left') setSidebarWidth(clampSidebar(d.startWidth + dx));
    else setPanelWidth(clampPanel(d.startWidth - dx));
  }

  function endDrag(e: ReactPointerEvent<HTMLDivElement>) {
    if (!dragRef.current) return;
    dragRef.current = null;
    document.body.classList.remove('resizing');
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* 忽略：指针已释放 */
    }
  }

  const refreshTrees = useCallback(async () => {
    try {
      const list = await api.getTrees();
      setTrees(list);
      setExpanded((prev) => {
        const next = new Set(prev);
        for (const t of list) collectExpandable(t.chapters, next);
        return next;
      });
      return list;
    } catch (e) {
      showToast(`读取文档库失败：${e}`, 'error');
      return [] as DocumentTree[];
    }
  }, [showToast]);

  const selectChapter = useCallback(
    async (id: number | null) => {
      setCard(null);
      setSelectedId(id);
      if (id == null) {
        setChapter(null);
        return;
      }
      try {
        const detail = await api.getChapter(id);
        setChapter(detail);
      } catch (e) {
        showToast(`打开章节失败：${e}`, 'error');
      }
    },
    [showToast],
  );

  const refreshChapter = useCallback(async () => {
    if (selectedId == null) return;
    try {
      const detail = await api.getChapter(selectedId);
      setChapter(detail);
      setReloadToken((n) => n + 1);
    } catch (e) {
      showToast(`刷新章节失败：${e}`, 'error');
    }
  }, [selectedId, showToast]);

  const refreshAfterChange = useCallback(async () => {
    await refreshChapter();
    await refreshTrees();
  }, [refreshChapter, refreshTrees]);

  useEffect(() => {
    (async () => {
      const list = await refreshTrees();
      setBooting(false);
      if (list.length > 0) {
        let first: number | null = null;
        for (const t of list) {
          first = firstContentId(t.chapters);
          if (first != null) break;
        }
        if (first != null) selectChapter(first);
      }
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 点击空白关闭固定卡片
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (target.closest('.kp-card') || target.closest('.kp') || target.closest('.kp-row')) return;
      setCard((c) => (c && c.pinned ? null : c));
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, []);

  // 点击空白关闭搜索下拉
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && searchWrapRef.current && !searchWrapRef.current.contains(target)) {
        setSearchOpen(false);
        setSearchExpanded(false);
        setImportMenu(false);
      }
    };
    document.addEventListener('mousedown', onDown);
    return () => document.removeEventListener('mousedown', onDown);
  }, []);

  // 搜索防抖
  useEffect(() => {
    const q = searchQuery.trim();
    if (!q) {
      setSearchHits([]);
      setSearching(false);
      return;
    }
    setSearching(true);
    const timer = window.setTimeout(async () => {
      try {
        const hits = await api.searchChapters(q);
        setSearchHits(hits);
        setSearchOpen(true);
      } catch (e) {
        showToast(`搜索失败：${e}`, 'error');
      } finally {
        setSearching(false);
      }
    }, 320);
    return () => window.clearTimeout(timer);
  }, [searchQuery, showToast]);

  const docCount = trees.length;
  const chapterCount = useMemo(
    () => trees.reduce((sum, t) => sum + t.document.chapter_count, 0),
    [trees],
  );

  async function handleImportReport(report: ImportReport) {
    const parts: string[] = [];
    if (report.imported.length > 0) parts.push(`已导入 ${report.imported.length} 个文档，新增 ${report.chapters} 个章节`);
    if (report.skipped.length > 0) parts.push(`跳过 ${report.skipped.length} 个已导入文档`);
    if (report.errors.length > 0) parts.push(`${report.errors.length} 个失败：${report.errors[0]}`);
    showToast(parts.join('；') || '没有可导入的内容', report.errors.length > 0 ? 'error' : 'success');
    const list = await refreshTrees();
    if (selectedId == null) {
      for (const t of list) {
        const id = firstContentId(t.chapters);
        if (id != null) {
          await selectChapter(id);
          break;
        }
      }
    }
  }

  async function importFolder() {
    if (importing) return;
    try {
      const dir = await open({ directory: true, multiple: false, title: '选择要导入的文档文件夹' });
      if (!dir) return;
      const path = Array.isArray(dir) ? dir[0] : dir;
      if (!path) return;
      setImporting(true);
      const report = await api.importPaths([path]);
      await handleImportReport(report);
    } catch (e) {
      showToast(`导入失败：${e}`, 'error');
    } finally {
      setImporting(false);
    }
  }

  async function importFiles() {
    if (importing) return;
    try {
      const files = await open({
        multiple: true,
        title: '选择要导入的文档',
        filters: [{ name: '文档与电子书（MD / TXT / PDF / DOCX / EPUB / MOBI / AZW3 / FB2）', extensions: ['md', 'markdown', 'txt', 'pdf', 'docx', 'epub', 'mobi', 'azw3', 'fb2'] }],
      });
      if (!files) return;
      const paths = Array.isArray(files) ? files : [files];
      if (paths.length === 0) return;
      setImporting(true);
      const report = await api.importPaths(paths);
      await handleImportReport(report);
    } catch (e) {
      showToast(`导入失败：${e}`, 'error');
    } finally {
      setImporting(false);
    }
  }

  async function submitRename() {
    if (!chapter) return;
    const title = renameValue.trim();
    if (!title) {
      setModalError('章节标题不能为空');
      return;
    }
    setModalBusy(true);
    try {
      await api.renameChapter(chapter.id, title);
      setModal(null);
      await refreshAfterChange();
      showToast('章节已重命名', 'success');
    } catch (e) {
      setModalError(String(e));
    } finally {
      setModalBusy(false);
    }
  }

  async function submitSplit() {
    if (!chapter) return;
    setModalBusy(true);
    try {
      const newId = await api.splitChapter(chapter.id, splitIndex);
      setModal(null);
      await refreshTrees();
      await selectChapter(newId);
      showToast('章节已拆分，新章节为「原标题（续）」', 'success');
    } catch (e) {
      setModalError(String(e));
    } finally {
      setModalBusy(false);
    }
  }

  async function submitDeleteChapter() {
    if (!chapter) return;
    setModalBusy(true);
    try {
      const id = chapter.id;
      await api.deleteChapter(id);
      setModal(null);
      setChapter(null);
      setSelectedId(null);
      const list = await refreshTrees();
      for (const t of list) {
        const first = firstContentId(t.chapters);
        if (first != null) {
          await selectChapter(first);
          break;
        }
      }
      showToast('章节已删除', 'info');
    } catch (e) {
      setModalError(String(e));
    } finally {
      setModalBusy(false);
    }
  }

  async function submitDeleteDocs(ids: number[]) {
    if (ids.length === 0) return;
    setModalBusy(true);
    try {
      const removed = await api.deleteDocuments(ids);
      setModal(null);
      setSelectedDocs(new Set());
      docAnchorRef.current = null;
      const currentGone = !!chapter && ids.includes(chapter.document_id);
      if (currentGone) {
        setChapter(null);
        setSelectedId(null);
      }
      const list = await refreshTrees();
      if (currentGone || !chapter) {
        for (const t of list) {
          const first = firstContentId(t.chapters);
          if (first != null) {
            await selectChapter(first);
            break;
          }
        }
      }
      showToast(removed > 1 ? `已移除 ${removed} 个文档` : '文档已从文档库移除', 'info');
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      setModalBusy(false);
    }
  }

  async function handleMerge() {
    if (!chapter) return;
    try {
      await api.mergeChapterWithNext(chapter.id);
      await refreshAfterChange();
      showToast('已与下一章合并', 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function handleStatus(status: string) {
    if (!chapter) return;
    try {
      await api.setChapterStatus(chapter.id, status);
      await refreshAfterChange();
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function handleSelectionCreate(text: string, linkTo: number | null) {
    if (!chapter) return;
    try {
      const kp = await api.createKpFromSelection(chapter.id, text, linkTo);
      await refreshChapter();
      setReloadToken((n) => n + 1);
      showToast(linkTo ? `已将「${text}」关联到知识点「${kp.term}」` : `已创建知识点「${kp.term}」`, 'success');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  function openKpCardFromPanel(kpId: number) {
    setCard({
      kpId,
      anchor: { left: window.innerWidth / 2 - 190, top: 120 },
      pinned: true,
    });
  }

  const cancelCloseCard = useCallback(() => {
    if (closeTimer.current) {
      window.clearTimeout(closeTimer.current);
      closeTimer.current = null;
    }
  }, []);

  const scheduleCloseCard = useCallback(() => {
    cancelCloseCard();
    closeTimer.current = window.setTimeout(() => {
      closeTimer.current = null;
      setCard((c) => (c && !c.pinned ? null : c));
    }, 200);
  }, [cancelCloseCard]);

  const hoverKp = useCallback(
    (kpId: number, anchor: CardAnchor) => {
      cancelCloseCard();
      setCard((c) => {
        if (c?.pinned) return c;
        if (c && c.kpId === kpId && !c.pinned) return c;
        return { kpId, anchor, pinned: false };
      });
    },
    [cancelCloseCard],
  );

  const pinnedKp = useCallback(
    (kpId: number, anchor: CardAnchor) => {
      cancelCloseCard();
      setCard({ kpId, anchor, pinned: true });
    },
    [cancelCloseCard],
  );

  function openSearchHit(hit: SearchHit) {
    setSearchOpen(false);
    setSearchExpanded(false);
    const q = searchQuery.trim();
    selectChapter(hit.chapter_id).then(() => {
      if (q) {
        window.setTimeout(() => {
          try {
            (window as unknown as { find?: (s: string) => boolean }).find?.(q);
          } catch {
            /* 忽略：部分 WebView 不支持 window.find */
          }
        }, 220);
      }
    });
  }

  function openDeleteDocsModal(ids: number[]) {
    const titles = trees.filter((t) => ids.includes(t.document.id)).map((t) => t.document.title);
    setModalError(null);
    setModal({ type: 'deleteDocs', ids, titles });
  }

  function openDeleteDocModal(docId: number, title: string) {
    const known = trees.some((t) => t.document.id === docId);
    if (!known) {
      setModalError(null);
      setModal({ type: 'deleteDocs', ids: [docId], titles: [title] });
      return;
    }
    openDeleteDocsModal([docId]);
  }

  function handleDocClick(docId: number, e: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) {
    setDocMenu(null);
    if (e.shiftKey && docAnchorRef.current != null) {
      const a = docOrder.indexOf(docAnchorRef.current);
      const b = docOrder.indexOf(docId);
      if (a >= 0 && b >= 0) {
        const [lo, hi] = a < b ? [a, b] : [b, a];
        setSelectedDocs(new Set(docOrder.slice(lo, hi + 1)));
        return;
      }
    }
    if (e.ctrlKey || e.metaKey) {
      setSelectedDocs((prev) => {
        const next = new Set(prev);
        if (next.has(docId)) next.delete(docId);
        else next.add(docId);
        return next;
      });
      docAnchorRef.current = docId;
      return;
    }
    setSelectedDocs(new Set([docId]));
    docAnchorRef.current = docId;
    setCollapsedDocs((prev) => {
      const next = new Set(prev);
      if (next.has(docId)) next.delete(docId);
      else next.add(docId);
      return next;
    });
  }

  const toolsNode = (
          <div
            className="mini-tools"
            ref={searchWrapRef}
          >
            <div className="mini-toolbar">
              <button
                className={`mini-btn ${searchExpanded ? 'active' : ''}`}
                onClick={() => {
                  setImportMenu(false);
                  setSearchExpanded((v) => !v);
                }}
                title="搜索章节标题与正文 (Ctrl+F)"
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <circle cx="7" cy="7" r="4.1" stroke="currentColor" strokeWidth="1.3" />
                  <path d="M10.1 10.1 L13.8 13.8" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
                </svg>
              </button>
              <button
                className={`mini-btn ${importMenu ? 'active' : ''}`}
                disabled={importing}
                onClick={() => {
                  setSearchExpanded(false);
                  setImportMenu((v) => !v);
                }}
                title="导入文档"
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M8 3.2 V12.8 M3.2 8 H12.8" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
                </svg>
              </button>
            </div>

            {searchExpanded && (
              <div className="global-search mini-search">
                <span className="search-icon">⌕</span>
                <input
                  className="search-input"
                  autoFocus
                  placeholder="搜索章节标题与正文关键词…"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  onFocus={() => searchQuery.trim() && setSearchOpen(true)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      setSearchOpen(false);
                      setSearchExpanded(false);
                    }
                    if (e.key === 'Enter' && searchHits.length > 0) openSearchHit(searchHits[0]);
                  }}
                />
                {searching && <span className="search-spinner">…</span>}
                {searchOpen && searchQuery.trim() && (
                  <div className="search-results">
                    {searchHits.length === 0 && !searching && (
                      <div className="search-empty">没有找到包含「{searchQuery.trim()}」的章节</div>
                    )}
                    {searchHits.map((h) => (
                      <button key={h.chapter_id} className="search-hit" onClick={() => openSearchHit(h)}>
                        <div className="search-hit-head">
                          <span className="search-hit-title">{h.chapter_title}</span>
                          <span className={`chip ${h.match_field === 'title' ? 'chip-manual' : 'chip-plain'}`}>
                            {h.match_field === 'title' ? '标题匹配' : '正文匹配'}
                          </span>
                        </div>
                        <div className="search-hit-doc">{h.document_title}</div>
                        <div className="search-hit-snippet">{h.snippet}</div>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}

            {importMenu && (
              <div className="mini-panel">
                <button
                  className="mini-menu-item"
                  disabled={importing}
                  onClick={() => {
                    setImportMenu(false);
                    importFolder();
                  }}
                >
                  📁 导入文件夹
                </button>
                <button
                  className="mini-menu-item"
                  disabled={importing}
                  onClick={() => {
                    setImportMenu(false);
                    importFiles();
                  }}
                >
                  ＋ 导入单个/多个文档
                </button>
              </div>
            )}
          </div>
  );

  return (
    <div className="app">
      <div className="win-controls">
        <button className="win-btn" title="最小化" onClick={() => getCurrentWindow().minimize()}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M3.5 8 H12.5" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
          </svg>
        </button>
        <button className="win-btn" title="最大化 / 还原" onClick={() => getCurrentWindow().toggleMaximize()}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <rect x="3.6" y="3.6" width="8.8" height="8.8" rx="1.2" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
        <button className="win-btn close" title="关闭" onClick={() => getCurrentWindow().close()}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M4 4 L12 12 M12 4 L4 12" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
          </svg>
        </button>
      </div>

      <div className="workspace">
        {!sidebarVisible && (
          <div className="sidebar-rail">
            <button
              className="panel-rail-btn"
              onClick={() => setSidebarVisible(true)}
              title="展开文档库 (Ctrl+B)"
            >
              <PanelIcon side="left" />
              <span className="panel-rail-label">文档库</span>
            </button>
          </div>
        )}

        {sidebarVisible && (
          <>
        <aside className="sidebar" style={{ width: sidebarWidth }}>
          <div className="sidebar-head" data-tauri-drag-region>
            <div className="sidebar-brand" title="牛角" data-tauri-drag-region>
              <img src={logoUrl} alt="牛角" draggable={false} />
            </div>
            <span className="sidebar-title" data-tauri-drag-region>文档库</span>
            <div className="sidebar-tools">
              <button
                className="icon-btn"
                onClick={() => setCollapsedDocs(allDocsCollapsed ? new Set() : new Set(docOrder))}
                title={allDocsCollapsed ? '展开全部文档' : '折叠全部文档'}
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M4 6.2 L8 2.6 L12 6.2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
                  <path d="M4 9.8 L8 13.4 L12 9.8" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
              </button>
              <button
                className={`icon-btn ${docFilterOpen ? 'active' : ''}`}
                onClick={() => {
                  setDocFilterOpen((v) => {
                    if (v) setDocFilter('');
                    return !v;
                  });
                }}
                title="按书名查找文档"
              >
                <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <circle cx="7" cy="7" r="4.1" stroke="currentColor" strokeWidth="1.3" />
                  <path d="M10.1 10.1 L13.8 13.8" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
                </svg>
              </button>
              <button
                className="icon-btn sidebar-collapse"
                onClick={() => setSidebarVisible(false)}
                title="收起文档库 (Ctrl+B)"
              >
                <PanelIcon side="left" />
              </button>
            </div>
          </div>
          {docFilterOpen && (
            <div className="doc-filter">
              <input
                autoFocus
                className="input input-sm"
                placeholder="按书名查找文档…"
                value={docFilter}
                onChange={(e) => setDocFilter(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Escape') {
                    setDocFilter('');
                    setDocFilterOpen(false);
                  }
                }}
              />
              {docFilter.trim() && (
                <span className="doc-filter-count">{filteredTrees.length} 篇</span>
              )}
            </div>
          )}
          {selectedDocs.size > 1 && (
            <div className="tree-selbar">
              <span className="tree-selbar-text">已选 {selectedDocs.size} 个文档</span>
              <button className="btn btn-xs btn-danger" onClick={() => openDeleteDocsModal([...selectedDocs])}>
                删除
              </button>
              <button
                className="link-btn"
                onClick={() => {
                  setSelectedDocs(new Set());
                  docAnchorRef.current = null;
                }}
              >
                取消
              </button>
            </div>
          )}
          <div className="sidebar-body">
            {booting ? (
              <div className="empty-hint">正在加载…</div>
            ) : trees.length === 0 ? (
              <div className="sidebar-empty">
                <p>文档库还是空的。</p>
                <p className="muted">点击右上角「导入文件夹」或「导入文档」开始，支持 MD / TXT / PDF / DOCX / EPUB / MOBI / AZW3 / FB2。</p>
              </div>
            ) : filteredTrees.length === 0 ? (
              <div className="sidebar-empty">
                <p>没有匹配「{docFilter.trim()}」的文档。</p>
                <p className="muted">试试更短的书名关键词，或清空查找框。</p>
              </div>
            ) : (
              <ChapterTree
                trees={filteredTrees}
                selectedId={selectedId}
                expanded={expanded}
                collapsedDocs={docFilter.trim() ? new Set() : collapsedDocs}
                selectedDocs={selectedDocs}
                onToggleNode={(id) =>
                  setExpanded((prev) => {
                    const next = new Set(prev);
                    if (next.has(id)) next.delete(id);
                    else next.add(id);
                    return next;
                  })
                }
                onDocClick={handleDocClick}
                onSelect={(id) => selectChapter(id)}
                onDeleteDoc={openDeleteDocModal}
                onContextMenuDoc={(docId, x, y) => setDocMenu({ x, y, docId })}
              />
            )}
          </div>
        </aside>
        <div
          className="splitter"
          role="separator"
          aria-orientation="vertical"
          title="拖拽调整目录宽度，双击恢复默认"
          onPointerDown={beginDrag('left')}
          onPointerMove={moveDrag}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          onDoubleClick={() => setSidebarWidth(SIDEBAR_DEFAULT)}
        />
          </>
        )}

        <div className={`content-col ${chapter && panelVisible ? '' : 'win-inset'}`}>


        <main className="main">
          {chapter ? (
            <Reader
              chapter={chapter}
              toolbar={toolsNode}
              activeKpId={card?.kpId ?? null}
              onOpenKp={pinnedKp}
              onHoverKp={hoverKp}
              onLeaveKp={scheduleCloseCard}
              onJump={(id) => selectChapter(id)}
              onStatus={handleStatus}
              onRename={() => {
                setRenameValue(chapter.title);
                setModalError(null);
                setModal({ type: 'rename', title: chapter.title });
              }}
              onMerge={handleMerge}
              onSplit={() => {
                setSplitIndex(1);
                setModalError(null);
                setModal({ type: 'split' });
              }}
              onDelete={() => {
                setModalError(null);
                setModal({ type: 'deleteChapter', title: chapter.title });
              }}
              onSelectionCreate={handleSelectionCreate}
            />
          ) : (
            <>
              <div className="mini-tools-host">{toolsNode}</div>
              <div className="welcome">
              <div className="welcome-card">
                <img className="welcome-logo" src={logoUrl} alt="牛角" draggable={false} />
                <h1>把资料变成可学习的章节</h1>
                <p className="welcome-desc">
                  导入 Markdown、TXT、PDF 或 DOCX 文档，目录与标题会自动整理成章节树。在正文里高亮知识点、悬浮查看跨文档共享的难懂点标注，并为每个章节匹配 B 站讲解视频。
                </p>
                <div className="welcome-actions">
                  <button className="btn btn-primary btn-lg" disabled={importing} onClick={importFolder}>
                    📁 导入文件夹
                  </button>
                  <button className="btn btn-ghost btn-lg" disabled={importing} onClick={importFiles}>
                    ＋ 导入单个/多个文档
                  </button>
                </div>
                <div className="welcome-features">
                  <div><b>章节树</b><span>文件夹 → 文件 → 标题自动分层</span></div>
                  <div><b>知识点标注</b><span>悬浮卡片，跨文档共享同一份难懂点</span></div>
                  <div><b>全文检索</b><span>标题与正文关键词，一键定位章节</span></div>
                  <div><b>视频匹配</b><span>B 站搜索与手动链接绑定</span></div>
                </div>
                {trees.length > 0 && (
                  <p className="muted welcome-tip">也可以从左侧选择一个章节开始阅读。</p>
                )}
              </div>
              </div>
            </>
          )}
        </main>
        </div>

        {chapter && !panelVisible && (
          <div className="panel-rail">
            <button
              className="panel-rail-btn"
              onClick={() => setPanelVisible(true)}
              title="展开视频与知识点 (Ctrl+U)"
            >
              <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <rect x="1.6" y="2.6" width="12.8" height="10.8" rx="2" stroke="currentColor" strokeWidth="1.2" />
                <rect x="9.6" y="3.9" width="3.5" height="8.2" rx="0.9" fill="currentColor" />
              </svg>
              <span className="panel-rail-label">视频 · 知识点</span>
            </button>
          </div>
        )}

        {chapter && panelVisible && (
          <>
            <div
              className="splitter right"
              role="separator"
              aria-orientation="vertical"
              title="拖拽调整面板宽度，双击恢复默认"
              onPointerDown={beginDrag('right')}
              onPointerMove={moveDrag}
              onPointerUp={endDrag}
              onPointerCancel={endDrag}
              onDoubleClick={() => setPanelWidth(PANEL_DEFAULT)}
            />
            <RightPanel
              chapter={chapter}
              reloadToken={reloadToken}
              open={panelVisible}
              width={panelWidth}
              onClose={() => setPanelVisible(false)}
              onRefresh={refreshAfterChange}
              onOpenKpCard={openKpCardFromPanel}
              onToast={showToast}
            />
          </>
        )}
      </div>

      {card && chapter && (
        <KpCard
          kpId={card.kpId}
          chapterId={chapter.id}
          anchor={card.anchor}
          pinned={card.pinned}
          onClose={() => {
            cancelCloseCard();
            setCard(null);
          }}
          onChanged={() => {
            refreshAfterChange();
            setReloadToken((n) => n + 1);
          }}
          onJump={(id) => selectChapter(id)}
          onCardEnter={cancelCloseCard}
          onCardLeave={scheduleCloseCard}
        />
      )}

      {docMenu && (
        <div
          className="ctx-menu"
          style={{ left: Math.min(docMenu.x, window.innerWidth - 200), top: Math.min(docMenu.y, window.innerHeight - 120) }}
          onMouseDown={(e) => e.stopPropagation()}
        >
          {selectedDocs.has(docMenu.docId) && selectedDocs.size > 1 ? (
            <button
              className="ctx-item danger"
              onClick={() => {
                const ids = [...selectedDocs];
                setDocMenu(null);
                openDeleteDocsModal(ids);
              }}
            >
              删除所选的 {selectedDocs.size} 个文档
            </button>
          ) : (
            <button
              className="ctx-item danger"
              onClick={() => {
                const id = docMenu.docId;
                setDocMenu(null);
                openDeleteDocModal(id, '');
              }}
            >
              删除文档
            </button>
          )}
          <button
            className="ctx-item"
            onClick={() => {
              setDocMenu(null);
              setSelectedDocs(new Set(docOrder));
            }}
          >
            全选文档
          </button>
          {selectedDocs.size > 0 && (
            <button
              className="ctx-item"
              onClick={() => {
                setDocMenu(null);
                setSelectedDocs(new Set());
              }}
            >
              取消选择
            </button>
          )}
        </div>
      )}

      {toast && (
        <div key={toast.id} className={`toast toast-${toast.kind}`}>
          {toast.msg}
        </div>
      )}

      {modal && (
        <div className="modal-mask" onClick={() => !modalBusy && setModal(null)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            {modal.type === 'rename' && (
              <>
                <div className="modal-title">重命名章节</div>
                <input
                  autoFocus
                  className="input"
                  value={renameValue}
                  onChange={(e) => setRenameValue(e.target.value)}
                  onKeyDown={(e) => e.key === 'Enter' && submitRename()}
                />
                {modalError && <div className="modal-error">{modalError}</div>}
                <div className="modal-actions">
                  <button className="btn btn-ghost" disabled={modalBusy} onClick={() => setModal(null)}>取消</button>
                  <button className="btn btn-primary" disabled={modalBusy} onClick={submitRename}>保存</button>
                </div>
              </>
            )}

            {modal.type === 'split' && chapter && (
              <>
                <div className="modal-title">拆分章节</div>
                <p className="modal-desc">
                  选择从哪一段开始成为新章节「{chapter.title}（续）」。前半部分保留在本章。
                </p>
                <div className="split-list">
                  {chapter.paragraphs.slice(1).map((p, i) => {
                    const idx = i + 1;
                    return (
                      <label key={idx} className={`split-item ${splitIndex === idx ? 'selected' : ''}`}>
                        <input
                          type="radio"
                          name="split-index"
                          checked={splitIndex === idx}
                          onChange={() => setSplitIndex(idx)}
                        />
                        <span className="split-idx">第 {idx + 1} 段</span>
                        <span className="split-preview">{p.length > 90 ? `${p.slice(0, 90)}…` : p}</span>
                      </label>
                    );
                  })}
                </div>
                {modalError && <div className="modal-error">{modalError}</div>}
                <div className="modal-actions">
                  <button className="btn btn-ghost" disabled={modalBusy} onClick={() => setModal(null)}>取消</button>
                  <button className="btn btn-primary" disabled={modalBusy} onClick={submitSplit}>确认拆分</button>
                </div>
              </>
            )}

            {modal.type === 'deleteChapter' && (
              <>
                <div className="modal-title">删除章节</div>
                <p className="modal-desc">
                  确定删除「{modal.title}」吗？其下所有子章节也会一并删除，且无法恢复。
                </p>
                {modalError && <div className="modal-error">{modalError}</div>}
                <div className="modal-actions">
                  <button className="btn btn-ghost" disabled={modalBusy} onClick={() => setModal(null)}>取消</button>
                  <button className="btn btn-danger" disabled={modalBusy} onClick={submitDeleteChapter}>确认删除</button>
                </div>
              </>
            )}

            {modal.type === 'deleteDocs' && (
              <>
                <div className="modal-title">
                  {modal.ids.length > 1 ? `移除 ${modal.ids.length} 个文档` : '移除文档'}
                </div>
                {modal.ids.length > 1 ? (
                  <>
                    <p className="modal-desc">
                      确定把以下 {modal.ids.length} 个文档从文档库移除吗？它们的章节、出现记录会被删除；知识点与已写的标注会保留。
                    </p>
                    <ul className="modal-doc-list">
                      {modal.titles.slice(0, 8).map((t, i) => (
                        <li key={i} title={t}>{t}</li>
                      ))}
                      {modal.titles.length > 8 && <li className="muted">… 以及另外 {modal.titles.length - 8} 个文档</li>}
                    </ul>
                  </>
                ) : (
                  <p className="modal-desc">
                    确定把「{modal.titles[0] ?? ''}」从文档库移除吗？它的章节、出现记录会被删除；知识点与已写的标注会保留。
                  </p>
                )}
                <div className="modal-actions">
                  <button className="btn btn-ghost" disabled={modalBusy} onClick={() => setModal(null)}>取消</button>
                  <button className="btn btn-danger" disabled={modalBusy} onClick={() => submitDeleteDocs(modal.ids)}>
                    {modal.ids.length > 1 ? `确认移除 ${modal.ids.length} 个` : '确认移除'}
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
