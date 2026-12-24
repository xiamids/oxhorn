import { useCallback, useEffect, useState } from 'react';
import {
  api,
  ChapterDetail,
  formatDuration,
  formatPlay,
  KnowledgePoint,
  VideoCandidate,
} from '../api';

interface Props {
  chapter: ChapterDetail;
  reloadToken: number;
  open: boolean;
  width?: number;
  onClose: () => void;
  onRefresh: () => void;
  onOpenKpCard: (kpId: number) => void;
  onToast: (msg: string, kind?: 'info' | 'error' | 'success') => void;
}

export default function RightPanel({ chapter, reloadToken, open, width, onClose, onRefresh, onOpenKpCard, onToast }: Props) {
  const [tab, setTab] = useState<'videos' | 'kps'>('videos');
  const [vQuery, setVQuery] = useState('');
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [searchInfo, setSearchInfo] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [manualInput, setManualInput] = useState('');
  const [manualBusy, setManualBusy] = useState(false);
  const [manualCandidate, setManualCandidate] = useState<VideoCandidate | null>(null);
  const [manualTitle, setManualTitle] = useState('');
  const [manualNote, setManualNote] = useState<string | null>(null);

  const [kpQuery, setKpQuery] = useState('');
  const [kps, setKps] = useState<KnowledgePoint[]>([]);
  const [kpLoading, setKpLoading] = useState(false);

  useEffect(() => {
    setSearchError(null);
    setSearchInfo(null);
    setVQuery('');
    setManualInput('');
    setManualCandidate(null);
    setManualTitle('');
    setManualNote(null);
  }, [chapter.id]);

  const loadKps = useCallback(async (q: string) => {
    setKpLoading(true);
    try {
      const list = await api.listChapterKps(chapter.id, q);
      setKps(list);
    } catch (e) {
      onToast(String(e), 'error');
    } finally {
      setKpLoading(false);
    }
  }, [onToast, chapter.id]);

  useEffect(() => {
    if (tab === 'kps') loadKps(kpQuery);
  }, [tab, kpQuery, loadKps, chapter.id, reloadToken]);

  const boundVideos = chapter.videos.filter((v) => v.state === 'bound');
  const candidateVideos = chapter.videos.filter((v) => v.state === 'candidate');

  async function runSearch() {
    if (searching) return;
    setSearching(true);
    setSearchError(null);
    setSearchInfo(null);
    try {
      const res = await api.searchVideos(chapter.id, vQuery.trim() || null);
      const qs = res.queries.map((q) => `「${q}」`).join('、');
      setSearchInfo(`按 ${qs} 搜索到 ${res.candidates.length} 个候选视频`);
      onRefresh();
    } catch (e) {
      setSearchError(String(e));
    } finally {
      setSearching(false);
    }
  }

  async function bindCandidate(c: VideoCandidate) {
    const key = `${c.platform}:${c.platform_video_id}`;
    setBusyId(key);
    try {
      await api.bindVideo(chapter.id, c);
      onToast(`已绑定视频：${c.title}`, 'success');
      setManualCandidate(null);
      setManualInput('');
      onRefresh();
    } catch (e) {
      onToast(String(e), 'error');
    } finally {
      setBusyId(null);
    }
  }

  async function unbind(videoId: number, title: string) {
    try {
      await api.removeChapterVideo(chapter.id, videoId);
      onToast(`已解绑：${title}`, 'info');
      onRefresh();
    } catch (e) {
      onToast(String(e), 'error');
    }
  }

  async function blockCandidate(videoId: number) {
    try {
      await api.setVideoState(chapter.id, videoId, 'blocked');
      onToast('已屏蔽该候选视频', 'info');
      onRefresh();
    } catch (e) {
      onToast(String(e), 'error');
    }
  }

  async function resolveManual() {
    const input = manualInput.trim();
    if (!input || manualBusy) return;
    setManualBusy(true);
    setManualNote(null);
    try {
      const c = await api.resolveVideo(input);
      setManualCandidate(c);
      setManualTitle(c.title);
      setManualNote(c.note ?? null);
    } catch (e) {
      onToast(String(e), 'error');
    } finally {
      setManualBusy(false);
    }
  }

  async function confirmManualBind() {
    if (!manualCandidate) return;
    await bindCandidate({ ...manualCandidate, title: manualTitle.trim() || manualCandidate.title });
  }

  return (
    <aside className={`right-panel ${open ? 'open' : ''}`} style={width ? { width } : undefined}>
      <div className="panel-tabs" data-tauri-drag-region>
        <button className={`panel-tab ${tab === 'videos' ? 'active' : ''}`} onClick={() => setTab('videos')}>
          章节视频 {boundVideos.length > 0 ? `(${boundVideos.length})` : ''}
        </button>
        <button className={`panel-tab ${tab === 'kps' ? 'active' : ''}`} onClick={() => setTab('kps')}>
          本章知识点
        </button>
        <button className="icon-btn panel-close" onClick={onClose} title="收起面板 (Ctrl+U)">
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <rect x="1.6" y="2.6" width="12.8" height="10.8" rx="2" stroke="currentColor" strokeWidth="1.2" />
            <rect x="9.6" y="3.9" width="3.5" height="8.2" rx="0.9" fill="currentColor" />
          </svg>
        </button>
      </div>

      {tab === 'videos' && (
        <div className="panel-body">
          <section className="panel-section">
            <div className="section-title">已绑定视频</div>
            {boundVideos.length === 0 ? (
              <div className="empty-hint">还没有绑定视频。搜索候选视频或手动粘贴 B 站链接。</div>
            ) : (
              <div className="video-list">
                {boundVideos.map(({ video }) => (
                  <div key={video.id} className="video-item bound">
                    {video.cover && <img className="video-cover" src={video.cover} alt="" referrerPolicy="no-referrer" />}
                    <div className="video-info">
                      <a className="video-title" href={video.url} target="_blank" rel="noreferrer">
                        {video.title}
                      </a>
                      <div className="video-meta">
                        {video.author && <span>{video.author}</span>}
                        {video.duration_sec != null && <span>{formatDuration(video.duration_sec)}</span>}
                        {video.play_count != null && <span>{formatPlay(video.play_count)}</span>}
                      </div>
                      <div className="video-actions">
                        <a className="link-btn" href={video.url} target="_blank" rel="noreferrer">打开视频 ↗</a>
                        <button className="link-btn danger" onClick={() => unbind(video.id, video.title)}>解绑</button>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="panel-section">
            <div className="section-title">搜索 B 站视频</div>
            <div className="search-row">
              <input
                className="input"
                placeholder="关键词（留空则用本章知识点）"
                value={vQuery}
                onChange={(e) => setVQuery(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && runSearch()}
              />
              <button className="btn btn-primary btn-sm" disabled={searching} onClick={runSearch}>
                {searching ? '搜索中…' : '搜索'}
              </button>
            </div>
            {searchInfo && <div className="info-box">{searchInfo}</div>}
            {searchError && (
              <div className="error-box">
                <div>搜索失败：{searchError}</div>
                <div className="muted">可在下方“手动粘贴链接”中直接绑定视频。</div>
              </div>
            )}
            {candidateVideos.length > 0 && (
              <div className="video-list candidates">
                {candidateVideos.map(({ video, match_score }) => {
                  const key = `${video.platform}:${video.platform_video_id}`;
                  const cand: VideoCandidate = {
                    platform: video.platform,
                    platform_video_id: video.platform_video_id,
                    title: video.title,
                    author: video.author,
                    duration_sec: video.duration_sec,
                    url: video.url,
                    cover: video.cover,
                    description: video.description,
                    play_count: video.play_count,
                    score: match_score,
                    resolved: true,
                    note: null,
                  };
                  return (
                    <div key={video.id} className="video-item">
                      {video.cover && <img className="video-cover" src={video.cover} alt="" referrerPolicy="no-referrer" />}
                      <div className="video-info">
                        <a className="video-title" href={video.url} target="_blank" rel="noreferrer">
                          {video.title}
                        </a>
                        <div className="video-meta">
                          {video.author && <span>{video.author}</span>}
                          {video.duration_sec != null && <span>{formatDuration(video.duration_sec)}</span>}
                          {video.play_count != null && <span>{formatPlay(video.play_count)}</span>}
                          <span className="score-badge">相关度 {match_score.toFixed(0)}</span>
                        </div>
                        <div className="video-actions">
                          <button
                            className="btn btn-primary btn-xs"
                            disabled={busyId === key}
                            onClick={() => bindCandidate(cand)}
                          >
                            绑定到本章
                          </button>
                          <button className="link-btn" onClick={() => blockCandidate(video.id)}>屏蔽</button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>

          <section className="panel-section">
            <div className="section-title">手动粘贴链接（兜底）</div>
            <div className="search-row">
              <input
                className="input"
                placeholder="粘贴 B 站链接或 BV 号"
                value={manualInput}
                onChange={(e) => setManualInput(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && resolveManual()}
              />
              <button className="btn btn-ghost btn-sm" disabled={manualBusy} onClick={resolveManual}>
                {manualBusy ? '解析中…' : '解析'}
              </button>
            </div>
            {manualNote && <div className="info-box">{manualNote}</div>}
            {manualCandidate && (
              <div className="manual-preview">
                <input
                  className="input"
                  placeholder="视频标题"
                  value={manualTitle}
                  onChange={(e) => setManualTitle(e.target.value)}
                />
                <div className="video-meta">
                  <span>{manualCandidate.platform === 'bilibili' ? 'B 站' : '外部链接'}</span>
                  <span>{manualCandidate.platform_video_id}</span>
                  {manualCandidate.author && <span>{manualCandidate.author}</span>}
                </div>
                <div className="video-actions">
                  <button
                    className="btn btn-primary btn-xs"
                    disabled={busyId !== null}
                    onClick={confirmManualBind}
                  >
                    确认绑定到本章
                  </button>
                  <button className="link-btn" onClick={() => setManualCandidate(null)}>取消</button>
                </div>
              </div>
            )}
          </section>
        </div>
      )}

      {tab === 'kps' && (
        <div className="panel-body">
          <div className="search-row">
            <input
              className="input"
              placeholder="搜索知识点…"
              value={kpQuery}
              onChange={(e) => setKpQuery(e.target.value)}
            />
          </div>
          <div className="kp-hint">只列出当前章节正文里出现的知识点；标注仍然跨文档共享。</div>
          {kpLoading && <div className="empty-hint">加载中…</div>}
          {!kpLoading && kps.length === 0 && (
            <div className="empty-hint">
              {kpQuery.trim() ? '本章没有匹配的知识点。' : '本章没有识别到知识点，可在正文中选中文字手动创建。'}
            </div>
          )}
          <div className="kp-list">
            {kps.map((k) => (
              <button key={k.id} className="kp-row" onClick={() => onOpenKpCard(k.id)}>
                <div className="kp-row-main">
                  <span className="kp-row-term">{k.term}</span>
                  <span className="kp-row-meta">
                    {k.occurrence_count} 处 · {k.source === 'manual' ? '手动' : '自动'}
                  </span>
                </div>
                {k.understood && <span className="chip chip-green">已理解</span>}
              </button>
            ))}
          </div>
        </div>
      )}
    </aside>
  );
}
