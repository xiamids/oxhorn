import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { api, ChapterDetail, KnowledgePoint, STATUS_LABELS } from '../api';

export interface CardAnchor {
  left: number;
  top: number;
}

interface Props {
  chapter: ChapterDetail;
  toolbar?: ReactNode;
  activeKpId: number | null;
  onOpenKp: (kpId: number, anchor: CardAnchor, pinned: boolean) => void;
  onHoverKp: (kpId: number, anchor: CardAnchor) => void;
  onLeaveKp: () => void;
  onJump: (id: number) => void;
  onStatus: (status: string) => void;
  onRename: () => void;
  onMerge: () => void;
  onSplit: () => void;
  onDelete: () => void;
  onSelectionCreate: (text: string, linkTo: number | null) => Promise<void>;
}

const STATUS_OPTIONS: { key: string; label: string }[] = [
  { key: 'todo', label: STATUS_LABELS.todo },
  { key: 'learning', label: STATUS_LABELS.learning },
  { key: 'mastered', label: STATUS_LABELS.mastered },
];

export default function Reader({
  chapter,
  toolbar,
  activeKpId,
  onOpenKp,
  onHoverKp,
  onLeaveKp,
  onJump,
  onStatus,
  onRename,
  onMerge,
  onSplit,
  onDelete,
  onSelectionCreate,
}: Props) {
  const bodyRef = useRef<HTMLDivElement>(null);
  const [sel, setSel] = useState<{ text: string; x: number; y: number } | null>(null);
  const [linkOpen, setLinkOpen] = useState(false);
  const [kpQuery, setKpQuery] = useState('');
  const [kpOptions, setKpOptions] = useState<KnowledgePoint[]>([]);
  const [busy, setBusy] = useState(false);
  const [scrolled, setScrolled] = useState(false);

  useEffect(() => {
    setSel(null);
    setLinkOpen(false);
    setScrolled(false);
    bodyRef.current?.scrollTo({ top: 0 });
  }, [chapter.id]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setSel(null);
        setLinkOpen(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  function anchorOf(el: Element): CardAnchor {
    const r = el.getBoundingClientRect();
    return { left: r.left, top: r.bottom + 8 };
  }

  function handleMouseUp() {
    const selection = window.getSelection();
    if (!selection || selection.isCollapsed) {
      setSel(null);
      return;
    }
    const text = selection.toString().replace(/\s+/g, ' ').trim();
    if (text.length < 2 || text.length > 40) {
      setSel(null);
      return;
    }
    const range = selection.getRangeAt(0);
    if (bodyRef.current && !bodyRef.current.contains(range.commonAncestorContainer)) {
      setSel(null);
      return;
    }
    const rect = range.getBoundingClientRect();
    setSel({
      text,
      x: Math.min(Math.max(12, rect.left + rect.width / 2 - 140), window.innerWidth - 320),
      y: Math.min(rect.bottom + 10, window.innerHeight - 70),
    });
    setLinkOpen(false);
  }

  async function createKp(linkTo: number | null) {
    if (!sel || busy) return;
    setBusy(true);
    try {
      await onSelectionCreate(sel.text, linkTo);
      window.getSelection()?.removeAllRanges();
      setSel(null);
      setLinkOpen(false);
      setKpQuery('');
    } finally {
      setBusy(false);
    }
  }

  async function toggleLinkPanel() {
    if (linkOpen) {
      setLinkOpen(false);
      return;
    }
    setLinkOpen(true);
    try {
      const list = await api.listKps('');
      setKpOptions(list);
    } catch {
      setKpOptions([]);
    }
  }

  const filteredOptions = kpOptions.filter(
    (k) => !kpQuery.trim() || k.term.toLowerCase().includes(kpQuery.trim().toLowerCase()),
  );

  return (
    <div className={`reader ${scrolled ? 'compact' : ''}`}>
      <div className="reader-header">
        <div className="reader-crumb-row" data-tauri-drag-region>
          <div className="breadcrumbs" data-tauri-drag-region>
            {chapter.breadcrumbs.map((b, i) => (
              <span key={b.id} className="crumb-wrap">
                {i > 0 && <span className="crumb-sep">/</span>}
                <button
                  className={`crumb ${b.id === chapter.id ? 'crumb-current' : ''}`}
                  onClick={() => b.id !== chapter.id && onJump(b.id)}
                >
                  {b.title}
                </button>
              </span>
            ))}
          </div>
          {toolbar}
          <div className="status-switch" role="group" aria-label="学习状态">
            {STATUS_OPTIONS.map((s) => (
              <button
                key={s.key}
                className={`status-btn ${s.key} ${chapter.status === s.key ? 'active' : ''}`}
                onClick={() => onStatus(s.key)}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>
        <div className="reader-title-row">
          <div className="reader-title-wrap" data-tauri-drag-region>
            <h1 className="reader-title" data-tauri-drag-region>{chapter.title}</h1>
            <div className="reader-meta" data-tauri-drag-region>
              <span className="meta-pill">{chapter.document_title}</span>
              <span className="meta-pill upper">{chapter.document_format}</span>
            </div>
          </div>
          <div className="reader-actions">
            <button className="btn btn-ghost" onClick={onRename}>重命名</button>
            <button className="btn btn-ghost" onClick={onMerge}>合并下一章</button>
            <button
              className="btn btn-ghost"
              onClick={onSplit}
              disabled={chapter.paragraphs.length < 2}
              title={chapter.paragraphs.length < 2 ? '正文至少需要两段才能拆分' : '选择段落位置拆分章节'}
            >
              拆分
            </button>
            <button className="btn btn-ghost danger" onClick={onDelete}>删除</button>
          </div>
        </div>
      </div>

      <div
        className="reader-body"
        ref={bodyRef}
        onMouseUp={handleMouseUp}
        onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 24)}
      >
        {chapter.segments.length === 0 ? (
          <div className="empty-chapter">
            <div className="empty-chapter-icon">📂</div>
            <p>这是一个目录章节（容器），没有正文内容。</p>
            <p className="muted">请从左侧选择具体小节阅读，或在此章节下导入内容。</p>
          </div>
        ) : (
          <div className="chapter-body">
            {chapter.segments.map((seg, i) => {
              if (seg.kp_id == null) {
                return <span key={i}>{seg.text}</span>;
              }
              const kpId = seg.kp_id;
              const cls = [
                'kp',
                seg.annotated ? 'kp-annotated' : 'kp-plain',
                seg.understood ? 'kp-understood' : '',
                activeKpId === kpId ? 'kp-active' : '',
              ]
                .filter(Boolean)
                .join(' ');
              return (
                <span
                  key={i}
                  className={cls}
                  tabIndex={0}
                  role="button"
                  data-kp-id={kpId}
                  onMouseEnter={(e) => onHoverKp(kpId, anchorOf(e.currentTarget))}
                  onMouseLeave={onLeaveKp}
                  onFocus={(e) => onOpenKp(kpId, anchorOf(e.currentTarget), true)}
                  onClick={(e) => {
                    e.stopPropagation();
                    onOpenKp(kpId, anchorOf(e.currentTarget), true);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      onOpenKp(kpId, anchorOf(e.currentTarget), true);
                    }
                  }}
                >
                  {seg.text}
                </span>
              );
            })}
          </div>
        )}
      </div>

      {sel && (
        <div className="selection-toolbar" style={{ left: sel.x, top: sel.y }}>
          <div className="sel-text" title={sel.text}>「{sel.text}」</div>
          <button className="btn btn-primary btn-sm" disabled={busy} onClick={() => createKp(null)}>
            {busy ? '保存中…' : '设为知识点'}
          </button>
          <button className="btn btn-ghost btn-sm" onClick={toggleLinkPanel}>
            关联已有 ▾
          </button>
          {linkOpen && (
            <div className="link-panel">
              <input
                autoFocus
                className="input input-sm"
                placeholder="搜索已有知识点…"
                value={kpQuery}
                onChange={(e) => setKpQuery(e.target.value)}
              />
              <div className="link-list">
                {filteredOptions.length === 0 && <div className="muted pad">没有匹配的知识点</div>}
                {filteredOptions.slice(0, 30).map((k) => (
                  <button key={k.id} className="link-item" disabled={busy} onClick={() => createKp(k.id)}>
                    <span>{k.term}</span>
                    <span className="muted">{k.occurrence_count} 处</span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
