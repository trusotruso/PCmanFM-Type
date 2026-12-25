import React, { useEffect, useRef, useState } from 'react';
import { ChevronRight, Edit3, HardDrive, Smartphone, Trash2 } from 'lucide-react';
import { getBreadcrumbSegments, isKdePath, isTrashPath } from '../utils/fsHelpers';

interface BreadcrumbBarProps {
  path: string;
  isActivePane: boolean;
  editing: boolean;
  onStartEdit: () => void;
  onCancelEdit: () => void;
  onNavigate: (path: string) => void;
  onFocusPane: () => void;
}

export const BreadcrumbBar: React.FC<BreadcrumbBarProps> = ({
  path,
  isActivePane,
  editing,
  onStartEdit,
  onCancelEdit,
  onNavigate,
  onFocusPane,
}) => {
  const [draft, setDraft] = useState(path);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setDraft(path);
  }, [path, editing]);

  useEffect(() => {
    if (editing && inputRef.current) {
      inputRef.current.focus();
      inputRef.current.select();
    }
  }, [editing]);

  const segments = getBreadcrumbSegments(path);
  const kde = isKdePath(path);
  const trash = isTrashPath(path);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onNavigate(draft.trim() || '/home/user');
    onCancelEdit();
  };

  return (
    <div
      onMouseDown={onFocusPane}
      className={`flex items-center gap-1 px-2 h-8 border-b transition-colors shrink-0 ${
        isActivePane
          ? 'border-[var(--win-accent)]/70 bg-[var(--win-active)]/35'
          : 'border-[var(--win-border)] bg-transparent'
      }`}
    >
      {editing ? (
        <form onSubmit={handleSubmit} className="flex-1 flex items-center gap-1">
          <input
            ref={inputRef}
            type="text"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => onCancelEdit()}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.stopPropagation();
                setDraft(path);
                onCancelEdit();
              }
            }}
            className="flex-1 h-6 px-2 rounded bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-accent)] text-[12px] font-mono-tabular text-[var(--win-fg)] outline-none"
            aria-label="Location path input"
          />
        </form>
      ) : (
        <div
          className="flex-1 flex items-center gap-0.5 min-w-0 overflow-x-auto fm-scroll cursor-text"
          onClick={(e) => {
            if (e.target === e.currentTarget) {
              onStartEdit();
            }
          }}
        >
          <span className="inline-flex items-center justify-center w-5 h-5 text-[var(--win-fg-muted)] shrink-0">
            {trash ? (
              <Trash2 size={13} />
            ) : kde ? (
              <Smartphone size={13} className="text-[var(--win-accent)]" />
            ) : (
              <HardDrive size={13} />
            )}
          </span>
          {segments.map((seg, idx) => (
            <React.Fragment key={seg.path}>
              {idx > 0 && (
                <ChevronRight size={12} className="text-[var(--win-fg-muted)] opacity-60 shrink-0" />
              )}
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onNavigate(seg.path);
                }}
                className={`px-1.5 py-0.5 rounded text-[12px] whitespace-nowrap shrink-0 cursor-pointer transition-colors ${
                  idx === segments.length - 1
                    ? 'font-semibold text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                    : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                }`}
              >
                {seg.label}
              </button>
            </React.Fragment>
          ))}
        </div>
      )}

      {!editing && (
        <button
          type="button"
          onClick={onStartEdit}
          className="inline-flex items-center justify-center h-6 w-6 rounded text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)] shrink-0 cursor-pointer"
          title="Edit Path (Ctrl+L)"
          aria-label="Edit Path"
        >
          <Edit3 size={12} />
        </button>
      )}
    </div>
  );
};
