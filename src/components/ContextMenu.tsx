import React, { useEffect, useRef } from 'react';
import {
  ClipboardPaste,
  Copy,
  Download,
  Edit3,
  ExternalLink,
  FolderPlus,
  FilePlus,
  Info,
  RotateCcw,
  Scissors,
  Send,
  Trash2,
} from 'lucide-react';
import type { FsNode, KdeDevice } from '../types/fs';
import { isTrashPath } from '../utils/fsHelpers';

interface ContextMenuProps {
  x: number;
  y: number;
  targetNode: FsNode | null;
  currentPath: string;
  hasClipboard: boolean;
  devices: KdeDevice[];
  onClose: () => void;
  onOpen: () => void;
  onOpenInNewTab: () => void;
  onRename: () => void;
  onCut: () => void;
  onCopy: () => void;
  onPaste: () => void;
  onCopyPath: () => void;
  onDownload: () => void;
  onSendToDevice: (deviceId: string) => void;
  onTrash: () => void;
  onRestore: () => void;
  onDeletePermanent: () => void;
  onNewFolder: () => void;
  onNewFile: () => void;
  onProperties: () => void;
}

const itemCls =
  'w-full flex items-center gap-2.5 px-3 h-7 text-[12px] text-[var(--win-fg)] hover:bg-[var(--win-active)] transition-colors cursor-pointer text-left';

export const ContextMenu: React.FC<ContextMenuProps> = ({
  x,
  y,
  targetNode,
  currentPath,
  hasClipboard,
  devices,
  onClose,
  onOpen,
  onOpenInNewTab,
  onRename,
  onCut,
  onCopy,
  onPaste,
  onCopyPath,
  onDownload,
  onSendToDevice,
  onTrash,
  onRestore,
  onDeletePermanent,
  onNewFolder,
  onNewFile,
  onProperties,
}) => {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', onKey);
    };
  }, [onClose]);

  const inTrash = isTrashPath(currentPath);
  const clampedX = Math.min(x, window.innerWidth - 230);
  const clampedY = Math.min(y, window.innerHeight - 360);
  const onlineDevices = devices.filter((d) => d.online);

  return (
    <div
      ref={ref}
      style={{ left: Math.max(8, clampedX), top: Math.max(8, clampedY) }}
      className="fixed z-50 w-52 py-1 rounded-none fm-popover select-none"
    >
      {targetNode ? (
        <>
          <button type="button" onClick={() => { onOpen(); onClose(); }} className={itemCls}>
            <ExternalLink size={13} className="text-[var(--win-fg-muted)]" />
            <span>Open</span>
          </button>
          {targetNode.kind === 'folder' && !inTrash && (
            <button type="button" onClick={() => { onOpenInNewTab(); onClose(); }} className={itemCls}>
              <ExternalLink size={13} className="text-[var(--win-fg-muted)]" />
              <span>Open in New Tab</span>
            </button>
          )}
          <div className="my-1 border-t border-[var(--win-border)]" />

          {inTrash ? (
            <>
              <button type="button" onClick={() => { onRestore(); onClose(); }} className={itemCls}>
                <RotateCcw size={13} className="text-[var(--win-fg-muted)]" />
                <span>Restore</span>
              </button>
              <button
                type="button"
                onClick={() => { onDeletePermanent(); onClose(); }}
                className={`${itemCls} text-red-700 dark:text-red-300`}
              >
                <Trash2 size={13} />
                <span>Delete Permanently</span>
              </button>
            </>
          ) : (
            <>
              <button type="button" onClick={() => { onRename(); onClose(); }} className={itemCls}>
                <Edit3 size={13} className="text-[var(--win-fg-muted)]" />
                <span>Rename</span>
                <span className="ml-auto text-[10.5px] text-[var(--win-fg-muted)] font-mono-tabular">F2</span>
              </button>
              <button type="button" onClick={() => { onCut(); onClose(); }} className={itemCls}>
                <Scissors size={13} className="text-[var(--win-fg-muted)]" />
                <span>Cut</span>
                <span className="ml-auto text-[10.5px] text-[var(--win-fg-muted)] font-mono-tabular">Ctrl+X</span>
              </button>
              <button type="button" onClick={() => { onCopy(); onClose(); }} className={itemCls}>
                <Copy size={13} className="text-[var(--win-fg-muted)]" />
                <span>Copy</span>
                <span className="ml-auto text-[10.5px] text-[var(--win-fg-muted)] font-mono-tabular">Ctrl+C</span>
              </button>
              <button type="button" onClick={() => { onCopyPath(); onClose(); }} className={itemCls}>
                <Copy size={13} className="text-[var(--win-fg-muted)]" />
                <span>Copy Path</span>
              </button>
              {targetNode.kind === 'file' && (
                <button type="button" onClick={() => { onDownload(); onClose(); }} className={itemCls}>
                  <Download size={13} className="text-[var(--win-fg-muted)]" />
                  <span>Download</span>
                </button>
              )}

              {onlineDevices.length > 0 && (
                <>
                  <div className="my-1 border-t border-[var(--win-border)]" />
                  <div className="px-3 py-0.5 text-[10.5px] text-[var(--win-fg-muted)]">
                    Send via KDE Connect
                  </div>
                  {onlineDevices.map((dev) => (
                    <button
                      key={dev.id}
                      type="button"
                      onClick={() => {
                        onSendToDevice(dev.id);
                        onClose();
                      }}
                      className={itemCls}
                    >
                      <Send size={12} className="text-[var(--win-accent)]" />
                      <span className="truncate">{dev.name}</span>
                    </button>
                  ))}
                </>
              )}

              <div className="my-1 border-t border-[var(--win-border)]" />
              <button
                type="button"
                onClick={() => { onTrash(); onClose(); }}
                className={`${itemCls} text-red-700 dark:text-red-300`}
              >
                <Trash2 size={13} />
                <span>Move to Trash</span>
                <span className="ml-auto text-[10.5px] opacity-70 font-mono-tabular">Del</span>
              </button>
            </>
          )}

          <div className="my-1 border-t border-[var(--win-border)]" />
          <button type="button" onClick={() => { onProperties(); onClose(); }} className={itemCls}>
            <Info size={13} className="text-[var(--win-fg-muted)]" />
            <span>Properties</span>
          </button>
        </>
      ) : (
        <>
          <button type="button" onClick={() => { onNewFolder(); onClose(); }} className={itemCls}>
            <FolderPlus size={13} className="text-[var(--win-fg-muted)]" />
            <span>New Folder</span>
          </button>
          <button type="button" onClick={() => { onNewFile(); onClose(); }} className={itemCls}>
            <FilePlus size={13} className="text-[var(--win-fg-muted)]" />
            <span>New Empty File</span>
          </button>
          {hasClipboard && !inTrash && (
            <button type="button" onClick={() => { onPaste(); onClose(); }} className={itemCls}>
              <ClipboardPaste size={13} className="text-[var(--win-fg-muted)]" />
              <span>Paste</span>
              <span className="ml-auto text-[10.5px] text-[var(--win-fg-muted)] font-mono-tabular">Ctrl+V</span>
            </button>
          )}
          <div className="my-1 border-t border-[var(--win-border)]" />
          <button type="button" onClick={() => { onCopyPath(); onClose(); }} className={itemCls}>
            <Copy size={13} className="text-[var(--win-fg-muted)]" />
            <span>Copy Current Path</span>
          </button>
        </>
      )}
    </div>
  );
};
