import React, { useState } from 'react';
import { Download, Save, X } from 'lucide-react';
import type { FsNode } from '../types/fs';
import { formatBytes, isTextEditable, mimeLabel, triggerNodeDownload } from '../utils/fsHelpers';
import { FileIcon } from './FileIcon';

interface FileViewerModalProps {
  node: FsNode;
  onSaveContent: (path: string, content: string) => void;
  onClose: () => void;
}

export const FileViewerModal: React.FC<FileViewerModalProps> = ({
  node,
  onSaveContent,
  onClose,
}) => {
  const editable = isTextEditable(node) && !node.readOnly;
  const [draft, setDraft] = useState(node.content ?? '');
  const dirty = editable && draft !== (node.content ?? '');

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fm-popover w-full max-w-3xl h-[78vh] rounded-xl overflow-hidden flex flex-col">
        <div className="flex items-center justify-between gap-3 px-4 h-11 border-b border-[var(--win-border)] shrink-0">
          <div className="flex items-center gap-2 min-w-0">
            <FileIcon mime={node.mime} name={node.name} size={16} />
            <span className="font-semibold text-[13px] truncate">{node.name}</span>
            <span className="text-[11px] text-[var(--win-fg-muted)] font-mono-tabular whitespace-nowrap shrink-0">
              {mimeLabel(node)} · {formatBytes(node.size)}
            </span>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            {editable && (
              <button
                type="button"
                disabled={!dirty}
                onClick={() => onSaveContent(node.path, draft)}
                className="inline-flex items-center gap-1.5 px-2.5 h-7 rounded-md bg-[var(--win-accent)] hover:bg-[var(--win-accent-hover)] disabled:opacity-40 text-white text-[12px] cursor-pointer"
              >
                <Save size={12} />
                Save
              </button>
            )}
            <button
              type="button"
              onClick={() => triggerNodeDownload(node)}
              className="inline-flex items-center gap-1.5 px-2.5 h-7 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer"
            >
              <Download size={12} />
              Download
            </button>
            <button
              type="button"
              onClick={onClose}
              className="p-1 rounded-md hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
              aria-label="Close file viewer"
            >
              <X size={15} />
            </button>
          </div>
        </div>

        <div className="flex-1 min-h-0 overflow-hidden bg-[rgb(var(--win-surface-rgb))]/75 flex items-center justify-center">
          {node.imageUrl ? (
            <img
              src={node.imageUrl}
              alt={node.name}
              referrerPolicy="no-referrer"
              className="max-w-full max-h-full object-contain p-3"
            />
          ) : editable ? (
            <textarea
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              spellCheck={false}
              className="w-full h-full p-4 bg-transparent outline-none resize-none font-mono-tabular text-[12px] leading-relaxed text-[var(--win-fg)] fm-scroll"
              aria-label={`Editor for ${node.name}`}
            />
          ) : (
            <div className="text-center text-[var(--win-fg-muted)] space-y-2 p-8">
              <FileIcon mime={node.mime} name={node.name} size={44} className="mx-auto" />
              <div className="text-[13px] font-medium text-[var(--win-fg)]">
                Binary preview unavailable
              </div>
              <div className="text-[12px]">{node.content || 'Use Download to inspect locally.'}</div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
