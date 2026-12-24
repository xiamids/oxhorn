import { ChapterNode, DocumentTree, STATUS_LABELS } from '../api';

interface Props {
  trees: DocumentTree[];
  selectedId: number | null;
  expanded: Set<number>;
  collapsedDocs: Set<number>;
  onToggleNode: (id: number) => void;
  onToggleDoc: (id: number) => void;
  onSelect: (id: number) => void;
  onDeleteDoc: (docId: number, title: string) => void;
}

interface NodeProps {
  node: ChapterNode;
  depth: number;
  selectedId: number | null;
  expanded: Set<number>;
  onToggleNode: (id: number) => void;
  onSelect: (id: number) => void;
}

function TreeNode({ node, depth, selectedId, expanded, onToggleNode, onSelect }: NodeProps) {
  const hasChildren = node.children.length > 0;
  const open = expanded.has(node.id);
  const isContainer = !node.has_content && hasChildren;
  return (
    <div>
      <div
        className={`tree-row ${selectedId === node.id ? 'selected' : ''}`}
        style={{ paddingLeft: 8 + depth * 14 }}
        onClick={() => onSelect(node.id)}
        title={node.title}
      >
        {hasChildren ? (
          <button
            className="tree-caret"
            onClick={(e) => {
              e.stopPropagation();
              onToggleNode(node.id);
            }}
          >
            {open ? '▾' : '▸'}
          </button>
        ) : (
          <span className="tree-caret placeholder" />
        )}
        <span className={`status-dot ${node.status}`} title={STATUS_LABELS[node.status] ?? node.status} />
        <span className={`tree-title ${isContainer ? 'container' : ''}`}>{node.title}</span>
        {isContainer && <span className="tree-tag">目录</span>}
      </div>
      {hasChildren && open && (
        <div>
          {node.children.map((c) => (
            <TreeNode
              key={c.id}
              node={c}
              depth={depth + 1}
              selectedId={selectedId}
              expanded={expanded}
              onToggleNode={onToggleNode}
              onSelect={onSelect}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export default function ChapterTree({
  trees,
  selectedId,
  expanded,
  collapsedDocs,
  onToggleNode,
  onToggleDoc,
  onSelect,
  onDeleteDoc,
}: Props) {
  return (
    <div className="tree">
      {trees.map((tree) => {
        const docCollapsed = collapsedDocs.has(tree.document.id);
        return (
          <div key={tree.document.id} className="tree-doc">
            <div className="tree-doc-head" onClick={() => onToggleDoc(tree.document.id)}>
              <span className="tree-caret">{docCollapsed ? '▸' : '▾'}</span>
              <span className={`format-badge fmt-${tree.document.format}`}>{tree.document.format.toUpperCase()}</span>
              <span className="tree-doc-title" title={tree.document.source_path}>{tree.document.title}</span>
              <span className="tree-doc-count">{tree.document.chapter_count}</span>
              <button
                className="tree-doc-del"
                title="删除该文档"
                onClick={(e) => {
                  e.stopPropagation();
                  onDeleteDoc(tree.document.id, tree.document.title);
                }}
              >
                ✕
              </button>
            </div>
            {!docCollapsed && (
              <div className="tree-doc-body">
                {tree.chapters.map((n) => (
                  <TreeNode
                    key={n.id}
                    node={n}
                    depth={0}
                    selectedId={selectedId}
                    expanded={expanded}
                    onToggleNode={onToggleNode}
                    onSelect={onSelect}
                  />
                ))}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
