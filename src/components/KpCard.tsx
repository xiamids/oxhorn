import { useCallback, useEffect, useRef, useState } from 'react';
import { api, KIND_LABELS, KpCard as KpCardData, SCOPE_LABELS } from '../api';
import type { CardAnchor } from './Reader';

interface Props {
  kpId: number;
  chapterId: number;
  anchor: CardAnchor;
  pinned: boolean;
  onClose: () => void;
  onChanged: () => void;
  onJump: (chapterId: number) => void;
  onCardEnter: () => void;
  onCardLeave: () => void;
}

const KINDS = ['explain', 'example', 'pitfall'];
const SCOPES = ['global', 'document', 'chapter'];

export default function KpCard({
  kpId,
  chapterId,
  anchor,
  pinned,
  onClose,
  onChanged,
  onJump,
  onCardEnter,
  onCardLeave,
}: Props) {
  const [card, setCard] = useState<KpCardData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [kind, setKind] = useState('explain');
  const [scope, setScope] = useState('global');
  const [body, setBody] = useState('');
  const [saving, setSaving] = useState(false);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editBody, setEditBody] = useState('');
  const cardRef = useRef<HTMLDivElement>(null);

  const load = useCallback(async () => {
    try {
      const data = await api.getKpCard(kpId, chapterId);
      setCard(data);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [kpId, chapterId]);

  useEffect(() => {
    setLoading(true);
    setCard(null);
    setFormOpen(false);
    setEditingId(null);
    load();
  }, [load]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const width = 388;
  const left = Math.min(Math.max(12, anchor.left - 20), Math.max(12, window.innerWidth - width - 12));
  const top = Math.min(Math.max(12, anchor.top), Math.max(12, window.innerHeight - 220));

  async function saveAnnotation() {
    if (!body.trim() || saving) return;
    setSaving(true);
    try {
      await api.addAnnotation(kpId, kind, body.trim(), scope, chapterId);
      setBody('');
      setFormOpen(false);
      await load();
      onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function saveEdit(id: number) {
    if (!editBody.trim()) return;
    try {
      await api.updateAnnotation(id, editBody.trim());
      setEditingId(null);
      await load();
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  }

  async function removeAnnotation(id: number) {
    try {
      await api.deleteAnnotation(id);
      await load();
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  }

  async function toggleUnderstood() {
    if (!card) return;
    try {
      await api.setKpUnderstood(kpId, !card.kp.understood);
      await load();
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div
      ref={cardRef}
      className={`kp-card ${pinned ? 'pinned' : ''}`}
      style={{ left, top, width }}
      onMouseEnter={onCardEnter}
      onMouseLeave={onCardLeave}
      onClick={(e) => e.stopPropagation()}
      onMouseUp={(e) => e.stopPropagation()}
    >
      {loading && <div className="kp-card-loading">正在加载知识点…</div>}
      {!loading && error && !card && <div className="kp-card-error">{error}</div>}
      {card && (
        <>
          <div className="kp-card-head">
            <div className="kp-card-title-wrap">
              <div className="kp-card-term">{card.kp.term}</div>
              <div className="kp-card-badges">
                <span className={`chip ${card.kp.source === 'manual' ? 'chip-manual' : 'chip-auto'}`}>
                  {card.kp.source === 'manual' ? '手动创建' : '自动识别'}
                </span>
                {card.kp.understood && <span className="chip chip-green">已理解</span>}
                {card.kp.occurrence_count > 0 && (
                  <span className="chip chip-plain">出现于 {card.kp.occurrence_count} 个章节</span>
                )}
              </div>
            </div>
            <div className="kp-card-head-actions">
              {pinned && <span className="pin-mark" title="已固定，按 Esc 或点击空白关闭">📌</span>}
              <button className="icon-btn" onClick={onClose} title="关闭 (Esc)">✕</button>
            </div>
          </div>

          <div className="kp-card-section-label">
            难懂点标注 <span className="count">{card.annotations.length}</span>
          </div>
          <div className="kp-card-annotations">
            {card.annotations.length === 0 && (
              <div className="kp-card-empty">
                还没有标注。添加一条说明，它会跟着这个知识点在所有文档中可见。
              </div>
            )}
            {card.annotations.map((a) => (
              <div key={a.id} className={`annotation kind-${a.kind}`}>
                <div className="annotation-head">
                  <span className={`chip chip-kind-${a.kind}`}>{KIND_LABELS[a.kind] ?? a.kind}</span>
                  <span className="chip chip-plain">{SCOPE_LABELS[a.scope] ?? a.scope}</span>
                  <span className="annotation-spacer" />
                  {editingId === a.id ? (
                    <>
                      <button className="link-btn" onClick={() => saveEdit(a.id)}>保存</button>
                      <button className="link-btn" onClick={() => setEditingId(null)}>取消</button>
                    </>
                  ) : (
                    <>
                      <button
                        className="link-btn"
                        onClick={() => {
                          setEditingId(a.id);
                          setEditBody(a.body);
                        }}
                      >
                        编辑
                      </button>
                      <button className="link-btn danger" onClick={() => removeAnnotation(a.id)}>删除</button>
                    </>
                  )}
                </div>
                {editingId === a.id ? (
                  <textarea
                    className="textarea"
                    rows={3}
                    value={editBody}
                    onChange={(e) => setEditBody(e.target.value)}
                  />
                ) : (
                  <div className="annotation-body">{a.body}</div>
                )}
              </div>
            ))}
          </div>

          {formOpen ? (
            <div className="annotation-form">
              <div className="form-row">
                {KINDS.map((k) => (
                  <button
                    key={k}
                    className={`seg-btn ${kind === k ? 'active' : ''}`}
                    onClick={() => setKind(k)}
                  >
                    {KIND_LABELS[k]}
                  </button>
                ))}
              </div>
              <textarea
                className="textarea"
                rows={3}
                autoFocus
                placeholder="写下这个知识点的说明、示例或易错点…"
                value={body}
                onChange={(e) => setBody(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) saveAnnotation();
                }}
              />
              <div className="form-row">
                <select className="select" value={scope} onChange={(e) => setScope(e.target.value)}>
                  {SCOPES.map((s) => (
                    <option key={s} value={s}>{SCOPE_LABELS[s]}</option>
                  ))}
                </select>
                <span className="annotation-spacer" />
                <button className="btn btn-ghost btn-sm" onClick={() => setFormOpen(false)}>取消</button>
                <button className="btn btn-primary btn-sm" disabled={saving || !body.trim()} onClick={saveAnnotation}>
                  {saving ? '保存中…' : '保存标注'}
                </button>
              </div>
            </div>
          ) : (
            <div className="kp-card-actions">
              <button className="btn btn-primary btn-sm" onClick={() => setFormOpen(true)}>＋ 添加难懂点标注</button>
              <button className="btn btn-ghost btn-sm" onClick={toggleUnderstood}>
                {card.kp.understood ? '取消已理解' : '✓ 标记为已理解'}
              </button>
            </div>
          )}

          {card.related_chapters.length > 0 && (
            <>
              <div className="kp-card-section-label">关联章节</div>
              <div className="kp-related">
                {card.related_chapters.map((c) => (
                  <button
                    key={c.chapter_id}
                    className="related-item"
                    onClick={() => {
                      onJump(c.chapter_id);
                      onClose();
                    }}
                    title={`${c.document_title} / ${c.title}`}
                  >
                    <span className="related-doc">{c.document_title}</span>
                    <span className="related-title">{c.title}</span>
                  </button>
                ))}
              </div>
            </>
          )}

          {card.videos.length > 0 && (
            <>
              <div className="kp-card-section-label">关联视频</div>
              <div className="kp-videos">
                {card.videos.map((v) => (
                  <a key={v.id} className="kp-video-item" href={v.url} target="_blank" rel="noreferrer">
                    ▶ {v.title}
                  </a>
                ))}
              </div>
            </>
          )}

          {error && card && <div className="kp-card-error inline">{error}</div>}
        </>
      )}
    </div>
  );
}
