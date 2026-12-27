import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  RotateCcw,
  Trash2,
  X,
} from 'lucide-react';
import type { FsNode, PaneState, PcmanfmPrefs, SortField } from '../types/fs';
import {
  formatBytes,
  formatDate,
  getChildrenOf,
  isTrashPath,
  mimeLabel,
  resolveTypeAheadJump,
  sortNodes,
} from '../utils/fsHelpers';
import { FileIcon } from './FileIcon';
import { BreadcrumbBar } from './BreadcrumbBar';

interface FilePaneProps {
  pane: PaneState;
  isActivePane: boolean;
  fsMap: Record<string, FsNode>;
  showHidden: boolean;
  dirsFirst: boolean;
  compactDensity: boolean;
  onFocus: () => void;
  onNavigate: (path: string) => void;
  onStartEditPath: () => void;
  onCancelEditPath: () => void;
  onSelect: (paths: string[], anchor?: string | null) => void;
  onOpenNode: (node: FsNode) => void;
  onToggleExpand: (folderPath: string) => void;
  onSortChange: (field: SortField) => void;
  onFilterChange: (text: string) => void;
  onCloseFilter: () => void;
  onRenameCommit: (oldPath: string, newName: string) => void;
  onRenameCancel: () => void;
  onContextMenu: (e: React.MouseEvent, targetNode: FsNode | null) => void;
  onDropInternal: (targetDir: string, sourcePaths: string[]) => void;
  onDropExternalFiles: (targetDir: string, files: FileList) => void;
  onEmptyTrash: () => void;
  onRestoreSelected: () => void;
  cutPaths: Set<string>;
  prefs?: PcmanfmPrefs;
}

interface FlatRow {
  node: FsNode;
  depth: number;
}

export const FilePane: React.FC<FilePaneProps> = ({
  pane,
  isActivePane,
  fsMap,
  showHidden,
  dirsFirst,
  compactDensity,
  onFocus,
  onNavigate,
  onStartEditPath,
  onCancelEditPath,
  onSelect,
  onOpenNode,
  onToggleExpand,
  onSortChange,
  onFilterChange,
  onCloseFilter,
  onRenameCommit,
  onRenameCancel,
  onContextMenu,
  onDropInternal,
  onDropExternalFiles,
  onEmptyTrash,
  onRestoreSelected,
  cutPaths,
  prefs,
}) => {
  const paneRef = useRef<HTMLDivElement>(null);
  const filterRef = useRef<HTMLInputElement>(null);
  const renameRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef<Record<string, HTMLElement | null>>({});

  // Windows-style type-ahead jump buffer (never opens search!)
  const typeAheadRef = useRef({ prefix: '', lastTime: 0 });
  const [jumpIndicator, setJumpIndicator] = useState<string>('');
  const jumpTimerRef = useRef<number | null>(null);

  const [renameDraft, setRenameDraft] = useState('');
  const [dragOverPath, setDragOverPath] = useState<string | null>(null);

  useEffect(() => {
    if (pane.showFilter && filterRef.current) {
      filterRef.current.focus();
    }
  }, [pane.showFilter]);

  useEffect(() => {
    if (pane.renamingPath) {
      const node = fsMap[pane.renamingPath];
      setRenameDraft(node ? node.name : '');
      requestAnimationFrame(() => {
        if (renameRef.current) {
          renameRef.current.focus();
          const dot = renameRef.current.value.lastIndexOf('.');
          if (node?.kind === 'file' && dot > 0) {
            renameRef.current.setSelectionRange(0, dot);
          } else {
            renameRef.current.select();
          }
        }
      });
    }
  }, [pane.renamingPath, fsMap]);

  const hideBackups = (prefs?.hideBackupFiles ?? true) && !showHidden;
  const shadowHidden = prefs?.shadowHidden ?? true;
  const singleClick = prefs?.singleClick ?? false;
  const showThumbnails = prefs?.showThumbnails ?? true;
  const smallIconPx = Math.max(13, Math.min(22, Math.round((prefs?.iconSizeSmall ?? 20) * 0.78)));
  const bigIconPx = Math.max(24, Math.min(56, Math.round((prefs?.iconSizeBig ?? 48) * 0.72)));
  const typeAheadEnabled = prefs?.typeAheadEnabled ?? true;
  const typeAheadTimeoutMs = prefs?.typeAheadTimeoutMs ?? 800;

  const directNodes = useMemo(() => {
    const raw = getChildrenOf(fsMap, pane.path, showHidden, pane.filterText);
    const children = hideBackups ? raw.filter((n) => !n.name.endsWith('~')) : raw;
    return sortNodes(children, pane.sortField, pane.sortDir, dirsFirst);
  }, [fsMap, pane.path, showHidden, hideBackups, pane.filterText, pane.sortField, pane.sortDir, dirsFirst]);

  // Flatten details tree when folders are expanded inline (Dolphin feature)
  const flatRows: FlatRow[] = useMemo(() => {
    if (pane.viewMode !== 'details') {
      return directNodes.map((node) => ({ node, depth: 0 }));
    }
    const expandedSet = new Set(pane.expandedFolders);
    const out: FlatRow[] = [];
    const walk = (nodes: FsNode[], depth: number) => {
      for (const node of nodes) {
        out.push({ node, depth });
        if (node.kind === 'folder' && expandedSet.has(node.path) && depth < 5) {
          const rawKids = getChildrenOf(fsMap, node.path, showHidden, pane.filterText);
          const filteredKids = hideBackups ? rawKids.filter((n) => !n.name.endsWith('~')) : rawKids;
          const kids = sortNodes(filteredKids, pane.sortField, pane.sortDir, dirsFirst);
          walk(kids, depth + 1);
        }
      }
    };
    walk(directNodes, 0);
    return out;
  }, [directNodes, fsMap, pane.expandedFolders, pane.filterText, pane.sortDir, pane.sortField, pane.viewMode, showHidden, hideBackups, dirsFirst]);

  const selectedSet = useMemo(() => new Set(pane.selectedPaths), [pane.selectedPaths]);
  const inTrash = isTrashPath(pane.path);

  const scrollToPath = (p: string) => {
    const el = itemRefs.current[p];
    if (el) el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  };

  const handleItemClick = (e: React.MouseEvent, node: FsNode, checkboxOnly = false) => {
    e.stopPropagation();
    onFocus();
    if (pane.renamingPath === node.path) return;

    const currentList = flatRows.map((r) => r.node.path);

    if (e.shiftKey && pane.anchorPath && currentList.includes(pane.anchorPath)) {
      const a = currentList.indexOf(pane.anchorPath);
      const b = currentList.indexOf(node.path);
      const [lo, hi] = a < b ? [a, b] : [b, a];
      onSelect(currentList.slice(lo, hi + 1), pane.anchorPath);
      return;
    }

    if (e.ctrlKey || e.metaKey || checkboxOnly) {
      if (selectedSet.has(node.path)) {
        onSelect(
          pane.selectedPaths.filter((p) => p !== node.path),
          node.path
        );
      } else {
        onSelect([...pane.selectedPaths, node.path], node.path);
      }
      return;
    }

    onSelect([node.path], node.path);
    if (singleClick) {
      onOpenNode(node);
    }
  };

  const handlePaneKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    if (
      target.tagName === 'INPUT' ||
      target.tagName === 'TEXTAREA' ||
      target.isContentEditable
    ) {
      return;
    }

    const visibleNodes = flatRows.map((r) => r.node);

    // Arrow navigation
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (visibleNodes.length === 0) return;
      const curIdx = pane.selectedPaths.length
        ? visibleNodes.findIndex((n) => n.path === pane.selectedPaths[pane.selectedPaths.length - 1])
        : -1;
      const nextIdx =
        e.key === 'ArrowDown'
          ? curIdx < visibleNodes.length - 1
            ? curIdx + 1
            : 0
          : curIdx > 0
          ? curIdx - 1
          : visibleNodes.length - 1;
      const nextNode = visibleNodes[nextIdx];
      onSelect([nextNode.path], nextNode.path);
      scrollToPath(nextNode.path);
      return;
    }

    if (e.key === 'Enter' && pane.selectedPaths.length === 1) {
      const node = fsMap[pane.selectedPaths[0]];
      if (node) {
        e.preventDefault();
        onOpenNode(node);
      }
      return;
    }

    // Windows-style type-ahead jump: printable single key WITHOUT modifiers
    if (
      typeAheadEnabled &&
      e.key.length === 1 &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      e.key !== '/' &&
      e.key !== ' '
    ) {
      e.preventDefault();
      const now = Date.now();
      const currentSelected =
        pane.selectedPaths.length > 0
          ? pane.selectedPaths[pane.selectedPaths.length - 1]
          : null;

      const res = resolveTypeAheadJump(
        e.key,
        visibleNodes,
        currentSelected,
        typeAheadRef.current.prefix,
        typeAheadRef.current.lastTime,
        now,
        typeAheadTimeoutMs
      );

      typeAheadRef.current = { prefix: res.nextPrefix, lastTime: res.lastTime };

      if (res.nextPrefix) {
        setJumpIndicator(res.nextPrefix);
        if (jumpTimerRef.current) window.clearTimeout(jumpTimerRef.current);
        jumpTimerRef.current = window.setTimeout(() => {
          setJumpIndicator('');
          typeAheadRef.current.prefix = '';
        }, typeAheadTimeoutMs + 50);
      }

      if (res.matchedPath) {
        onSelect([res.matchedPath], res.matchedPath);
        scrollToPath(res.matchedPath);
      }
    }
  };

  const handleDragStart = (e: React.DragEvent, node: FsNode) => {
    const dragPaths = selectedSet.has(node.path) ? pane.selectedPaths : [node.path];
    if (!selectedSet.has(node.path)) {
      onSelect([node.path], node.path);
    }
    e.dataTransfer.setData('application/x-pcmanfm-paths', JSON.stringify(dragPaths));
    e.dataTransfer.effectAllowed = 'copyMove';
  };

  const handlePaneDragOver = (e: React.DragEvent, targetDir: string) => {
    if (
      e.dataTransfer.types.includes('application/x-pcmanfm-paths') ||
      e.dataTransfer.types.includes('Files')
    ) {
      e.preventDefault();
      setDragOverPath(targetDir);
    }
  };

  const handlePaneDrop = (e: React.DragEvent, targetDir: string) => {
    setDragOverPath(null);
    e.preventDefault();
    e.stopPropagation();

    const raw = e.dataTransfer.getData('application/x-pcmanfm-paths');
    if (raw) {
      try {
        const paths = JSON.parse(raw) as string[];
        if (paths.length > 0) onDropInternal(targetDir, paths);
      } catch {
        // ignore
      }
      return;
    }

    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      onDropExternalFiles(targetDir, e.dataTransfer.files);
    }
  };

  const SortIndicator = ({ field }: { field: SortField }) => {
    if (pane.sortField !== field) return null;
    return pane.sortDir === 'asc' ? (
      <ArrowUp size={11} className="shrink-0" />
    ) : (
      <ArrowDown size={11} className="shrink-0" />
    );
  };

  const renderInlineRename = (node: FsNode) => (
    <input
      ref={renameRef}
      type="text"
      value={renameDraft}
      onClick={(e) => e.stopPropagation()}
      onChange={(e) => setRenameDraft(e.target.value)}
      onBlur={() => {
        const trimmed = renameDraft.trim();
        if (trimmed && trimmed !== node.name) {
          onRenameCommit(node.path, trimmed);
        } else {
          onRenameCancel();
        }
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'Enter') {
          const trimmed = renameDraft.trim();
          if (trimmed && trimmed !== node.name) {
            onRenameCommit(node.path, trimmed);
          } else {
            onRenameCancel();
          }
        } else if (e.key === 'Escape') {
          onRenameCancel();
        }
      }}
      className="w-full max-w-[260px] px-1.5 py-0.5 text-[12px] rounded bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-accent)] text-[var(--win-fg)] outline-none"
    />
  );

  const rowHeightClass = compactDensity ? 'h-6.5' : 'h-7.5';

  return (
    <div
      ref={paneRef}
      tabIndex={0}
      onMouseDown={onFocus}
      onKeyDown={handlePaneKeyDown}
      onContextMenu={(e) => {
        e.preventDefault();
        onFocus();
        onContextMenu(e, null);
      }}
      onDragOver={(e) => handlePaneDragOver(e, pane.path)}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDragOverPath(null);
      }}
      onDrop={(e) => handlePaneDrop(e, pane.path)}
      className={`relative flex-1 flex flex-col min-w-0 min-h-0 outline-none fm-surface transition-shadow ${
        dragOverPath === pane.path ? 'ring-2 ring-inset ring-[var(--win-accent)]' : ''
      }`}
    >
      <BreadcrumbBar
        path={pane.path}
        isActivePane={isActivePane}
        editing={pane.editingPath}
        onStartEdit={onStartEditPath}
        onCancelEdit={onCancelEditPath}
        onNavigate={onNavigate}
        onFocusPane={onFocus}
      />

      {/* Trash contextual action strip */}
      {inTrash && (
        <div className="flex items-center justify-between gap-2 px-3 py-1.5 border-b border-[var(--win-border)] bg-[var(--win-hover)] text-[12px] shrink-0">
          <span className="text-[var(--win-fg-muted)]">
            Items moved to Trash can be restored to their original location.
          </span>
          <div className="flex items-center gap-2 shrink-0">
            {pane.selectedPaths.length > 0 && (
              <button
                type="button"
                onClick={onRestoreSelected}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-[var(--win-active)] text-[var(--win-accent)] hover:bg-[var(--win-active-strong)] cursor-pointer"
              >
                <RotateCcw size={12} />
                Restore Selected
              </button>
            )}
            <button
              type="button"
              onClick={onEmptyTrash}
              disabled={directNodes.length === 0}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded bg-red-600/15 text-red-700 dark:text-red-300 hover:bg-red-600/25 disabled:opacity-40 cursor-pointer"
            >
              <Trash2 size={12} />
              Empty Trash
            </button>
          </div>
        </div>
      )}

      {/* Main file viewport */}
      <div
        className="flex-1 overflow-y-auto overflow-x-auto fm-scroll select-none"
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            onSelect([], null);
            paneRef.current?.focus();
          }
        }}
      >
        {flatRows.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center p-8 text-center text-[var(--win-fg-muted)]">
            <FileIcon mime="folder" size={32} className="opacity-35 mb-2" />
            <div className="text-[13px] font-medium text-[var(--win-fg)]">
              {pane.filterText
                ? `No items match "${pane.filterText}"`
                : inTrash
                ? 'Trash is empty'
                : 'This folder is empty'}
            </div>
            <div className="text-[12px] mt-1">
              {pane.filterText
                ? 'Clear the filter to see all files in this directory.'
                : 'Drop files here or use New Folder to add items.'}
            </div>
          </div>
        ) : pane.viewMode === 'details' ? (
          <table className="w-full border-collapse text-left">
            <thead className="sticky top-0 z-10 fm-chrome border-b border-[var(--win-border)] text-[11px] font-semibold text-[var(--win-fg-muted)]">
              <tr>
                <th className="py-1.5 pl-3 pr-2 w-[46%]">
                  <button
                    type="button"
                    onClick={() => onSortChange('name')}
                    className="inline-flex items-center gap-1 hover:text-[var(--win-fg)] cursor-pointer"
                  >
                    Name <SortIndicator field="name" />
                  </button>
                </th>
                <th className="py-1.5 px-2 text-right w-[13%]">
                  <button
                    type="button"
                    onClick={() => onSortChange('size')}
                    className="inline-flex items-center gap-1 hover:text-[var(--win-fg)] cursor-pointer ml-auto"
                  >
                    Size <SortIndicator field="size" />
                  </button>
                </th>
                <th className="py-1.5 px-2 w-[17%]">
                  <button
                    type="button"
                    onClick={() => onSortChange('type')}
                    className="inline-flex items-center gap-1 hover:text-[var(--win-fg)] cursor-pointer"
                  >
                    Type <SortIndicator field="type" />
                  </button>
                </th>
                <th className="py-1.5 pl-2 pr-3 text-right w-[24%]">
                  <button
                    type="button"
                    onClick={() => onSortChange('modified')}
                    className="inline-flex items-center gap-1 hover:text-[var(--win-fg)] cursor-pointer ml-auto"
                  >
                    Modified <SortIndicator field="modified" />
                  </button>
                </th>
              </tr>
            </thead>
            <tbody>
              {flatRows.map(({ node, depth }) => {
                const selected = selectedSet.has(node.path);
                const isExpanded = pane.expandedFolders.includes(node.path);
                const isCut = cutPaths.has(node.path);
                const isHiddenEntry = Boolean(node.hidden || node.name.startsWith('.'));
                const isDropTarget = node.kind === 'folder' && dragOverPath === node.path;

                return (
                  <tr
                    key={node.path}
                    ref={(el) => {
                      itemRefs.current[node.path] = el;
                    }}
                    draggable={pane.renamingPath !== node.path}
                    onDragStart={(e) => handleDragStart(e, node)}
                    onDragOver={(e) => {
                      if (node.kind === 'folder') {
                        e.stopPropagation();
                        handlePaneDragOver(e, node.path);
                      }
                    }}
                    onDragLeave={() => {
                      if (dragOverPath === node.path) setDragOverPath(null);
                    }}
                    onDrop={(e) => {
                      if (node.kind === 'folder') handlePaneDrop(e, node.path);
                    }}
                    onClick={(e) => handleItemClick(e, node)}
                    onDoubleClick={() => {
                      if (!singleClick) onOpenNode(node);
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      if (!selected) onSelect([node.path], node.path);
                      onContextMenu(e, node);
                    }}
                    className={`group border-b border-[var(--win-border)]/45 cursor-default transition-colors ${rowHeightClass} ${
                      isDropTarget
                        ? 'bg-[var(--win-active-strong)] ring-1 ring-inset ring-[var(--win-accent)]'
                        : selected
                        ? 'bg-[var(--win-active)] text-[var(--win-fg)]'
                        : 'hover:bg-[var(--win-hover)]'
                    } ${isCut ? 'opacity-50' : isHiddenEntry && shadowHidden ? 'opacity-55' : ''}`}
                  >
                    <td className="pl-2 pr-2 py-0.5">
                      <div
                        className="flex items-center gap-1.5 min-w-0"
                        style={{ paddingLeft: `${depth * 16}px` }}
                      >
                        {/* Dolphin hover/active checkbox */}
                        <button
                          type="button"
                          onClick={(e) => handleItemClick(e, node, true)}
                          className={`w-3.5 h-3.5 rounded-[3px] border flex items-center justify-center shrink-0 transition-opacity cursor-pointer ${
                            selected
                              ? 'opacity-100 bg-[var(--win-accent)] border-[var(--win-accent)] text-[var(--win-accent-fg)]'
                              : 'opacity-0 group-hover:opacity-100 border-[var(--win-border-strong)] bg-transparent'
                          }`}
                          aria-label={`Select ${node.name}`}
                        >
                          {selected && <Check size={10} strokeWidth={3} />}
                        </button>

                        {/* Inline tree expand arrow for folders (Dolphin feature) */}
                        {node.kind === 'folder' && !inTrash ? (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onToggleExpand(node.path);
                            }}
                            className="w-4 h-4 inline-flex items-center justify-center text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] shrink-0 cursor-pointer"
                            aria-label={isExpanded ? `Collapse ${node.name}` : `Expand ${node.name}`}
                          >
                            {isExpanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
                          </button>
                        ) : (
                          <span className="w-4 shrink-0" />
                        )}

                        <FileIcon mime={node.mime} name={node.name} size={smallIconPx} expanded={isExpanded} />

                        {pane.renamingPath === node.path ? (
                          renderInlineRename(node)
                        ) : (
                          <span className="text-[12.5px] truncate">{node.name}</span>
                        )}
                      </div>
                    </td>
                    <td className="px-2 text-right font-mono-tabular text-[11.5px] text-[var(--win-fg-muted)] whitespace-nowrap">
                      {node.kind === 'folder' ? '—' : formatBytes(node.size, prefs?.siUnits)}
                    </td>
                    <td className="px-2 text-[11.5px] text-[var(--win-fg-muted)] truncate whitespace-nowrap">
                      {mimeLabel(node)}
                    </td>
                    <td className="pl-2 pr-3 text-right font-mono-tabular text-[11.5px] text-[var(--win-fg-muted)] whitespace-nowrap">
                      {formatDate(node.modified, prefs?.isoDateFormat)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        ) : pane.viewMode === 'compact' ? (
          <div className="p-2 grid grid-cols-[repeat(auto-fill,minmax(190px,1fr))] gap-1">
            {flatRows.map(({ node }) => {
              const selected = selectedSet.has(node.path);
              const isCut = cutPaths.has(node.path);
              const isHiddenEntry = Boolean(node.hidden || node.name.startsWith('.'));
              return (
                <div
                  key={node.path}
                  ref={(el) => {
                    itemRefs.current[node.path] = el;
                  }}
                  draggable={pane.renamingPath !== node.path}
                  onDragStart={(e) => handleDragStart(e, node)}
                  onDragOver={(e) => {
                    if (node.kind === 'folder') {
                      e.stopPropagation();
                      handlePaneDragOver(e, node.path);
                    }
                  }}
                  onDrop={(e) => {
                    if (node.kind === 'folder') handlePaneDrop(e, node.path);
                  }}
                  onClick={(e) => handleItemClick(e, node)}
                  onDoubleClick={() => {
                    if (!singleClick) onOpenNode(node);
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    if (!selected) onSelect([node.path], node.path);
                    onContextMenu(e, node);
                  }}
                  className={`flex items-center gap-2 px-2 h-7.5 rounded-md cursor-default transition-colors ${
                    selected
                      ? 'bg-[var(--win-active)] ring-1 ring-[var(--win-accent)]/40'
                      : 'hover:bg-[var(--win-hover)]'
                  } ${isCut ? 'opacity-50' : isHiddenEntry && shadowHidden ? 'opacity-55' : ''}`}
                >
                  <FileIcon mime={node.mime} name={node.name} size={smallIconPx} />
                  {pane.renamingPath === node.path ? (
                    renderInlineRename(node)
                  ) : (
                    <span className="text-[12.5px] truncate">{node.name}</span>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          /* Icons grid view */
          <div className="p-3 grid grid-cols-[repeat(auto-fill,minmax(108px,1fr))] gap-2">
            {flatRows.map(({ node }) => {
              const selected = selectedSet.has(node.path);
              const isCut = cutPaths.has(node.path);
              const isHiddenEntry = Boolean(node.hidden || node.name.startsWith('.'));
              return (
                <div
                  key={node.path}
                  ref={(el) => {
                    itemRefs.current[node.path] = el;
                  }}
                  draggable={pane.renamingPath !== node.path}
                  onDragStart={(e) => handleDragStart(e, node)}
                  onDragOver={(e) => {
                    if (node.kind === 'folder') {
                      e.stopPropagation();
                      handlePaneDragOver(e, node.path);
                    }
                  }}
                  onDrop={(e) => {
                    if (node.kind === 'folder') handlePaneDrop(e, node.path);
                  }}
                  onClick={(e) => handleItemClick(e, node)}
                  onDoubleClick={() => {
                    if (!singleClick) onOpenNode(node);
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    if (!selected) onSelect([node.path], node.path);
                    onContextMenu(e, node);
                  }}
                  className={`group relative flex flex-col items-center p-2 rounded-lg cursor-default transition-colors text-center ${
                    selected
                      ? 'bg-[var(--win-active)] ring-1 ring-[var(--win-accent)]/50'
                      : 'hover:bg-[var(--win-hover)]'
                  } ${isCut ? 'opacity-50' : isHiddenEntry && shadowHidden ? 'opacity-55' : ''}`}
                >
                  <button
                    type="button"
                    onClick={(e) => handleItemClick(e, node, true)}
                    className={`absolute top-1.5 left-1.5 w-3.5 h-3.5 rounded-[3px] border flex items-center justify-center transition-opacity cursor-pointer ${
                      selected
                        ? 'opacity-100 bg-[var(--win-accent)] border-[var(--win-accent)] text-[var(--win-accent-fg)]'
                        : 'opacity-0 group-hover:opacity-100 border-[var(--win-border-strong)] bg-[rgb(var(--win-surface-rgb))]'
                    }`}
                    aria-label={`Select ${node.name}`}
                  >
                    {selected && <Check size={10} strokeWidth={3} />}
                  </button>

                  {showThumbnails && node.imageUrl ? (
                    <div className="w-16 h-12 rounded overflow-hidden border border-[var(--win-border)] mb-1.5 bg-[var(--win-hover)] flex items-center justify-center">
                      <img
                        src={node.imageUrl}
                        alt={node.name}
                        referrerPolicy="no-referrer"
                        className="w-full h-full object-cover"
                      />
                    </div>
                  ) : (
                    <div className="h-12 flex items-center justify-center mb-1.5">
                      <FileIcon mime={node.mime} name={node.name} size={bigIconPx} />
                    </div>
                  )}

                  {pane.renamingPath === node.path ? (
                    renderInlineRename(node)
                  ) : (
                    <span className="text-[12px] leading-tight line-clamp-2 break-all">
                      {node.name}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Subtle Windows-style type-ahead jump indicator */}
      {jumpIndicator && (
        <div className="pointer-events-none absolute bottom-3 right-3 px-2.5 py-1 rounded-md fm-popover text-[11.5px] font-mono-tabular text-[var(--win-fg)]">
          Jump: <span className="font-semibold text-[var(--win-accent)]">{jumpIndicator}</span>
        </div>
      )}

      {/* Dolphin-style collapsible bottom Filter Bar (Ctrl+I or /) */}
      {pane.showFilter && (
        <div className="fm-chrome flex items-center gap-2 px-2.5 h-8.5 border-t border-[var(--win-border)] shrink-0">
          <span className="text-[11.5px] text-[var(--win-fg-muted)] shrink-0">Filter:</span>
          <input
            ref={filterRef}
            type="text"
            value={pane.filterText}
            onChange={(e) => onFilterChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                onFilterChange('');
                onCloseFilter();
                paneRef.current?.focus();
              }
            }}
            placeholder="Filter current folder..."
            className="flex-1 h-6 px-2 rounded bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-border-strong)] focus:border-[var(--win-accent)] text-[12px] text-[var(--win-fg)] outline-none"
          />
          {pane.filterText && (
            <button
              type="button"
              onClick={() => onFilterChange('')}
              className="text-[11px] text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] cursor-pointer"
            >
              Clear
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              onCloseFilter();
              paneRef.current?.focus();
            }}
            className="p-0.5 rounded hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
            aria-label="Close filter bar"
          >
            <X size={13} />
          </button>
        </div>
      )}
    </div>
  );
};
