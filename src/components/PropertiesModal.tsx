import React from 'react';
import { X } from 'lucide-react';
import type { FsNode } from '../types/fs';
import {
  computeFolderStats,
  formatBytes,
  formatDate,
  mimeLabel,
  updatePermissionBit,
} from '../utils/fsHelpers';
import { FileIcon } from './FileIcon';

interface PropertiesModalProps {
  node: FsNode;
  fsMap: Record<string, FsNode>;
  onUpdatePermissions: (path: string, perms: string) => void;
  onClose: () => void;
}

export const PropertiesModal: React.FC<PropertiesModalProps> = ({
  node,
  fsMap,
  onUpdatePermissions,
  onClose,
}) => {
  const folderStats = node.kind === 'folder' ? computeFolderStats(fsMap, node.path) : null;
  const rows: { label: string; indices: [number, number, number] }[] = [
    { label: 'Owner', indices: [1, 2, 3] },
    { label: 'Group', indices: [4, 5, 6] },
    { label: 'Others', indices: [7, 8, 9] },
  ];
  const bits: [string, string][] = [
    ['r', 'Read'],
    ['w', 'Write'],
    ['x', 'Exec'],
  ];

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fm-popover w-full max-w-md rounded-xl overflow-hidden">
        <div className="flex items-center justify-between px-4 h-11 border-b border-[var(--win-border)]">
          <div className="flex items-center gap-2 min-w-0">
            <FileIcon mime={node.mime} name={node.name} size={16} />
            <span className="font-semibold text-[13px] truncate">Properties</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
            aria-label="Close properties"
          >
            <X size={15} />
          </button>
        </div>

        <div className="p-4 space-y-4 text-[12px]">
          <dl className="space-y-2">
            <div className="flex justify-between gap-3">
              <dt className="text-[var(--win-fg-muted)]">Name</dt>
              <dd className="font-medium text-right break-all">{node.name}</dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-[var(--win-fg-muted)]">Type</dt>
              <dd className="text-right">{mimeLabel(node)}</dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-[var(--win-fg-muted)]">Path</dt>
              <dd className="font-mono-tabular text-right break-all">{node.path}</dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-[var(--win-fg-muted)]">Size</dt>
              <dd className="font-mono-tabular text-right">
                {node.kind === 'folder' && folderStats
                  ? `${folderStats.items} items · ${formatBytes(folderStats.totalBytes)}`
                  : `${formatBytes(node.size)} (${node.size.toLocaleString()} bytes)`}
              </dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-[var(--win-fg-muted)]">Modified</dt>
              <dd className="font-mono-tabular text-right">{formatDate(node.modified)}</dd>
            </div>
            {node.trashOrigin && (
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--win-fg-muted)]">Trash Origin</dt>
                <dd className="font-mono-tabular text-right break-all">{node.trashOrigin}</dd>
              </div>
            )}
          </dl>

          <div className="border-t border-[var(--win-border)] pt-3 space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[var(--win-fg-muted)]">Permissions</span>
              <span className="font-mono-tabular text-[12px]">{node.permissions}</span>
            </div>
            <div className="grid grid-cols-4 gap-2 text-[11.5px]">
              <div />
              {bits.map(([, label]) => (
                <div key={label} className="text-center text-[var(--win-fg-muted)]">
                  {label}
                </div>
              ))}
              {rows.map((row) => (
                <React.Fragment key={row.label}>
                  <div className="text-[var(--win-fg-muted)] flex items-center">{row.label}</div>
                  {row.indices.map((idx, bi) => {
                    const ch = bits[bi][0];
                    const checked = node.permissions[idx] !== '-';
                    return (
                      <div key={idx} className="flex justify-center">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() =>
                            onUpdatePermissions(
                              node.path,
                              updatePermissionBit(node.permissions, idx, ch)
                            )
                          }
                          className="accent-[var(--win-accent)] cursor-pointer"
                          aria-label={`${row.label} ${bits[bi][1]}`}
                        />
                      </div>
                    );
                  })}
                </React.Fragment>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
