import React from 'react';
import {
  BatteryCharging,
  Download,
  ExternalLink,
  Radio,
  Send,
  Smartphone,
  Trash2,
  X,
} from 'lucide-react';
import type { FsNode, KdeDevice } from '../types/fs';
import {
  computeFolderStats,
  formatBytes,
  formatDate,
  isKdePath,
  isTextEditable,
  mimeLabel,
} from '../utils/fsHelpers';
import { FileIcon } from './FileIcon';

interface InfoPanelProps {
  width: number;
  selectedNodes: FsNode[];
  currentPath: string;
  fsMap: Record<string, FsNode>;
  devices: KdeDevice[];
  onClose: () => void;
  onOpenNode: (node: FsNode) => void;
  onDownloadNode: (node: FsNode) => void;
  onTrashSelected: () => void;
  onSendToDevice: (deviceId: string, paths: string[]) => void;
  onPingDevice: (deviceId: string) => void;
}

export const InfoPanel: React.FC<InfoPanelProps> = ({
  width,
  selectedNodes,
  currentPath,
  fsMap,
  devices,
  onClose,
  onOpenNode,
  onDownloadNode,
  onTrashSelected,
  onSendToDevice,
  onPingDevice,
}) => {
  const single = selectedNodes.length === 1 ? selectedNodes[0] : null;
  const currentDevice = isKdePath(currentPath)
    ? devices.find((d) => currentPath.startsWith(d.mountPath)) ?? null
    : null;
  const folderStats =
    single?.kind === 'folder' ? computeFolderStats(fsMap, single.path) : null;
  const multiSize = selectedNodes.reduce((acc, n) => acc + (n.kind === 'file' ? n.size : 0), 0);
  const onlineDevices = devices.filter((d) => d.online);

  return (
    <aside
      style={{ width: `${width}px` }}
      className="fm-sidebar shrink-0 border-l border-[var(--win-border)] flex flex-col min-h-0"
    >
      <div className="flex items-center justify-between px-3 h-8 border-b border-[var(--win-border)] shrink-0">
        <span className="text-[12px] font-semibold">Information</span>
        <button
          type="button"
          onClick={onClose}
          className="p-0.5 rounded hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
          aria-label="Close Information Panel"
        >
          <X size={13} />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto fm-scroll p-3 space-y-4">
        {single ? (
          <>
            {/* Preview frame */}
            <div className="rounded-md overflow-hidden border border-[var(--win-border)] bg-[rgb(var(--win-surface-rgb))]/70 flex items-center justify-center min-h-[120px]">
              {single.imageUrl ? (
                <img
                  src={single.imageUrl}
                  alt={single.name}
                  referrerPolicy="no-referrer"
                  className="w-full max-h-48 object-cover"
                />
              ) : isTextEditable(single) && single.content ? (
                <pre className="w-full p-2.5 text-[10.5px] leading-relaxed font-mono-tabular text-[var(--win-fg)] whitespace-pre-wrap break-words max-h-44 overflow-hidden">
                  {single.content.slice(0, 620)}
                  {single.content.length > 620 ? '\n…' : ''}
                </pre>
              ) : (
                <div className="py-6 flex flex-col items-center gap-2 text-[var(--win-fg-muted)]">
                  <FileIcon mime={single.mime} name={single.name} size={42} />
                  <span className="text-[11px]">{mimeLabel(single)}</span>
                </div>
              )}
            </div>

            <div>
              <div className="text-[13px] font-semibold break-words leading-snug">
                {single.name}
              </div>
              <div className="text-[11.5px] text-[var(--win-fg-muted)] mt-0.5">
                {mimeLabel(single)}
                {single.imageDimensions ? ` · ${single.imageDimensions}` : ''}
              </div>
            </div>

            <dl className="space-y-1.5 text-[12px] border-t border-[var(--win-border)] pt-3">
              <div className="flex justify-between gap-2">
                <dt className="text-[var(--win-fg-muted)]">Size</dt>
                <dd className="font-mono-tabular text-right">
                  {single.kind === 'folder' && folderStats
                    ? `${folderStats.items} items · ${formatBytes(folderStats.totalBytes)}`
                    : formatBytes(single.size)}
                </dd>
              </div>
              <div className="flex justify-between gap-2">
                <dt className="text-[var(--win-fg-muted)]">Modified</dt>
                <dd className="font-mono-tabular text-right">{formatDate(single.modified)}</dd>
              </div>
              <div className="flex justify-between gap-2">
                <dt className="text-[var(--win-fg-muted)]">Permissions</dt>
                <dd className="font-mono-tabular text-right">{single.permissions}</dd>
              </div>
              <div className="flex justify-between gap-2">
                <dt className="text-[var(--win-fg-muted)]">Owner</dt>
                <dd className="font-mono-tabular text-right">
                  {single.owner}:{single.group}
                </dd>
              </div>
              <div className="flex justify-between gap-2">
                <dt className="text-[var(--win-fg-muted)] shrink-0">Location</dt>
                <dd className="font-mono-tabular text-right truncate" title={single.parentPath}>
                  {single.parentPath}
                </dd>
              </div>
            </dl>

            <div className="space-y-1.5 border-t border-[var(--win-border)] pt-3">
              <button
                type="button"
                onClick={() => onOpenNode(single)}
                className="w-full inline-flex items-center justify-center gap-1.5 h-7.5 rounded-md bg-[var(--win-accent)] hover:bg-[var(--win-accent-hover)] text-[var(--win-accent-fg)] text-[12px] font-medium cursor-pointer transition-colors"
              >
                <ExternalLink size={13} />
                {single.kind === 'folder' ? 'Open Folder' : 'Open / Preview'}
              </button>

              {single.kind === 'file' && (
                <button
                  type="button"
                  onClick={() => onDownloadNode(single)}
                  className="w-full inline-flex items-center justify-center gap-1.5 h-7.5 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[var(--win-fg)] text-[12px] cursor-pointer transition-colors"
                >
                  <Download size={13} />
                  Download
                </button>
              )}

              {single.kind === 'file' && onlineDevices.length > 0 && (
                <div className="pt-1 space-y-1">
                  <div className="text-[11px] text-[var(--win-fg-muted)]">Send via KDE Connect</div>
                  {onlineDevices.map((dev) => (
                    <button
                      key={dev.id}
                      type="button"
                      onClick={() => onSendToDevice(dev.id, [single.path])}
                      className="w-full flex items-center justify-between px-2.5 h-7 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer transition-colors"
                    >
                      <span className="truncate">{dev.name}</span>
                      <Send size={12} className="text-[var(--win-accent)] shrink-0" />
                    </button>
                  ))}
                </div>
              )}

              <button
                type="button"
                onClick={onTrashSelected}
                className="w-full inline-flex items-center justify-center gap-1.5 h-7.5 rounded-md text-red-700 dark:text-red-300 hover:bg-red-600/15 text-[12px] cursor-pointer transition-colors"
              >
                <Trash2 size={13} />
                Move to Trash
              </button>
            </div>
          </>
        ) : selectedNodes.length > 1 ? (
          <div className="space-y-3">
            <div className="py-4 flex flex-col items-center text-center gap-1.5">
              <FileIcon mime="folder" size={38} />
              <div className="text-[13px] font-semibold">
                {selectedNodes.length} items selected
              </div>
              <div className="font-mono-tabular text-[12px] text-[var(--win-fg-muted)]">
                {formatBytes(multiSize)}
              </div>
            </div>
            {onlineDevices.length > 0 && (
              <div className="space-y-1 border-t border-[var(--win-border)] pt-3">
                <div className="text-[11px] text-[var(--win-fg-muted)]">Send selection via KDE Connect</div>
                {onlineDevices.map((dev) => (
                  <button
                    key={dev.id}
                    type="button"
                    onClick={() =>
                      onSendToDevice(
                        dev.id,
                        selectedNodes.map((n) => n.path)
                      )
                    }
                    className="w-full flex items-center justify-between px-2.5 h-7 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer"
                  >
                    <span>{dev.name}</span>
                    <Send size={12} className="text-[var(--win-accent)]" />
                  </button>
                ))}
              </div>
            )}
            <button
              type="button"
              onClick={onTrashSelected}
              className="w-full inline-flex items-center justify-center gap-1.5 h-7.5 rounded-md text-red-700 dark:text-red-300 hover:bg-red-600/15 text-[12px] cursor-pointer"
            >
              <Trash2 size={13} />
              Move {selectedNodes.length} to Trash
            </button>
          </div>
        ) : currentDevice ? (
          <div className="space-y-3">
            <div className="py-4 flex flex-col items-center text-center gap-2 border-b border-[var(--win-border)]">
              <Smartphone size={36} className="text-[var(--win-accent)]" />
              <div className="text-[13px] font-semibold">{currentDevice.name}</div>
              <div className="text-[11.5px] text-[var(--win-fg-muted)]">
                {currentDevice.reachableVia} · {currentDevice.ip}
              </div>
            </div>
            <dl className="space-y-1.5 text-[12px]">
              <div className="flex justify-between">
                <dt className="text-[var(--win-fg-muted)]">Status</dt>
                <dd>{currentDevice.online ? 'Connected' : 'Offline'}</dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-[var(--win-fg-muted)]">Battery</dt>
                <dd className="font-mono-tabular flex items-center gap-1">
                  {currentDevice.charging && <BatteryCharging size={12} className="text-emerald-500" />}
                  {currentDevice.battery}%
                </dd>
              </div>
              <div className="flex justify-between">
                <dt className="text-[var(--win-fg-muted)]">Storage</dt>
                <dd>{currentDevice.mounted ? 'Mounted (SFTP)' : 'Unmounted'}</dd>
              </div>
            </dl>
            <button
              type="button"
              onClick={() => onPingDevice(currentDevice.id)}
              className="w-full inline-flex items-center justify-center gap-1.5 h-7.5 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer"
            >
              <Radio size={13} />
              Send Ping / Ring
            </button>
          </div>
        ) : (
          <div className="py-8 text-center text-[12px] text-[var(--win-fg-muted)] space-y-2">
            <p className="text-[var(--win-fg)] font-medium">Select a file or folder</p>
            <p>
              Start typing inside any file pane to jump directly to a matching filename, Windows-style.
            </p>
          </div>
        )}
      </div>
    </aside>
  );
};
