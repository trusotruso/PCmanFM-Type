import React, { useState } from 'react';
import {
  BatteryCharging,
  ChevronDown,
  ChevronRight,
  Code2,
  Download,
  FileText,
  Folder,
  FolderTree,
  Gamepad2,
  Home,
  Image as ImageIcon,
  Laptop,
  Monitor,
  Music,
  Plug,
  Radio,
  Smartphone,
  Tablet,
  Trash2,
  Video,
} from 'lucide-react';
import type { FsNode, KdeDevice, PcmanfmPrefs, SidebarMode } from '../types/fs';
import { TRASH_PATH } from '../utils/fsHelpers';

interface SidebarProps {
  width: number;
  mode: SidebarMode;
  onChangeMode: (mode: SidebarMode) => void;
  activePath: string;
  onNavigate: (path: string) => void;
  localFs: Record<string, FsNode>;
  showHidden: boolean;
  trashCount: number;
  devices: KdeDevice[];
  onToggleDeviceMount: (deviceId: string) => void;
  onPingDevice: (deviceId: string) => void;
  onDropFilesOnPath: (targetPath: string, sourcePaths: string[]) => void;
  onDropFilesOnDevice: (deviceId: string, sourcePaths: string[]) => void;
  prefs?: PcmanfmPrefs;
}

const PLACES = [
  { label: 'Home', path: '/home/user', icon: Home },
  { label: 'Desktop', path: '/home/user/Desktop', icon: Monitor },
  { label: 'Documents', path: '/home/user/Documents', icon: FileText },
  { label: 'Downloads', path: '/home/user/Downloads', icon: Download },
  { label: 'Pictures', path: '/home/user/Pictures', icon: ImageIcon },
  { label: 'Music', path: '/home/user/Music', icon: Music },
  { label: 'Videos', path: '/home/user/Videos', icon: Video },
  { label: 'Projects', path: '/home/user/Projects', icon: Code2 },
];

function DeviceIcon({ type, size = 14 }: { type: KdeDevice['type']; size?: number }) {
  switch (type) {
    case 'laptop':
      return <Laptop size={size} className="shrink-0" />;
    case 'tablet':
      return <Tablet size={size} className="shrink-0" />;
    case 'handheld':
      return <Gamepad2 size={size} className="shrink-0" />;
    default:
      return <Smartphone size={size} className="shrink-0" />;
  }
}

export const Sidebar: React.FC<SidebarProps> = ({
  width,
  mode,
  onChangeMode,
  activePath,
  onNavigate,
  localFs,
  showHidden,
  trashCount,
  devices,
  onToggleDeviceMount,
  onPingDevice,
  onDropFilesOnPath,
  onDropFilesOnDevice,
  prefs,
}) => {
  const iconSz = prefs?.iconSizeSidePane ?? 14;
  const visiblePlaces = PLACES.filter((item) => {
    if (!prefs) return true;
    if (item.path === '/home/user') return prefs.placesShowHome;
    if (item.path === '/home/user/Desktop') return prefs.placesShowDesktop;
    if (item.path === '/home/user/Projects') return prefs.placesShowProjects;
    return true;
  });
  const [expandedTree, setExpandedTree] = useState<string[]>([
    '/',
    '/home',
    '/home/user',
    '/home/user/Projects',
  ]);
  const [dragOverKey, setDragOverKey] = useState<string | null>(null);

  const toggleExpand = (p: string) => {
    setExpandedTree((prev) =>
      prev.includes(p) ? prev.filter((x) => x !== p) : [...prev, p]
    );
  };

  const handleDragOver = (e: React.DragEvent, key: string) => {
    if (e.dataTransfer.types.includes('application/x-pcmanfm-paths')) {
      e.preventDefault();
      e.dataTransfer.dropEffect = 'move';
      setDragOverKey(key);
    }
  };

  const handleDropPath = (e: React.DragEvent, targetPath: string) => {
    setDragOverKey(null);
    const raw = e.dataTransfer.getData('application/x-pcmanfm-paths');
    if (!raw) return;
    e.preventDefault();
    try {
      const paths = JSON.parse(raw) as string[];
      if (paths.length > 0) onDropFilesOnPath(targetPath, paths);
    } catch {
      // ignore malformed payload
    }
  };

  const handleDropDevice = (e: React.DragEvent, deviceId: string) => {
    setDragOverKey(null);
    const raw = e.dataTransfer.getData('application/x-pcmanfm-paths');
    if (!raw) return;
    e.preventDefault();
    try {
      const paths = JSON.parse(raw) as string[];
      if (paths.length > 0) onDropFilesOnDevice(deviceId, paths);
    } catch {
      // ignore malformed payload
    }
  };

  const renderTree = (parentPath: string, depth: number): React.ReactNode => {
    const folders = Object.values(localFs)
      .filter(
        (n) =>
          n.kind === 'folder' &&
          n.parentPath === parentPath &&
          (showHidden || (!n.hidden && !n.name.startsWith('.')))
      )
      .sort((a, b) => a.name.localeCompare(b.name));

    return folders.map((folder) => {
      const isExpanded = expandedTree.includes(folder.path);
      const isActive = activePath === folder.path;
      const hasChildren = Object.values(localFs).some(
        (n) =>
          n.kind === 'folder' &&
          n.parentPath === folder.path &&
          (showHidden || (!n.hidden && !n.name.startsWith('.')))
      );

      return (
        <div key={folder.path}>
          <div
            onClick={() => onNavigate(folder.path)}
            onDragOver={(e) => handleDragOver(e, folder.path)}
            onDragLeave={() => setDragOverKey(null)}
            onDrop={(e) => handleDropPath(e, folder.path)}
            style={{ paddingLeft: `${8 + depth * 12}px` }}
            className={`flex items-center gap-1 pr-2 h-7 rounded-md text-[12px] cursor-pointer transition-colors ${
              dragOverKey === folder.path
                ? 'bg-[var(--win-active-strong)] ring-1 ring-[var(--win-accent)]'
                : isActive
                ? 'bg-[var(--win-active)] text-[var(--win-fg)] font-semibold'
                : 'text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
          >
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                toggleExpand(folder.path);
              }}
              className={`w-4 h-4 inline-flex items-center justify-center shrink-0 text-[var(--win-fg-muted)] ${
                hasChildren || !prefs?.hideEmptyExpanders
                  ? 'visible hover:text-[var(--win-fg)]'
                  : 'invisible'
              }`}
              aria-label={`Expand ${folder.name}`}
            >
              {isExpanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
            </button>
            <Folder size={Math.max(12, iconSz - 1)} className="shrink-0 text-blue-600 dark:text-blue-400" fill="currentColor" fillOpacity={0.14} />
            <span className="truncate">{folder.name}</span>
          </div>
          {isExpanded && renderTree(folder.path, depth + 1)}
        </div>
      );
    });
  };

  return (
    <aside
      style={{ width: `${width}px` }}
      className="fm-sidebar shrink-0 border-r border-[var(--win-border)] flex flex-col min-h-0 select-none"
    >
      {/* PCManFM sidebar mode switcher: Places vs Directory Tree */}
      <div className="flex items-center gap-1 p-1.5 border-b border-[var(--win-border)] shrink-0">
        <button
          type="button"
          onClick={() => onChangeMode('places')}
          className={`flex-1 inline-flex items-center justify-center gap-1.5 h-6.5 rounded text-[12px] transition-colors cursor-pointer whitespace-nowrap ${
            mode === 'places'
              ? 'bg-[var(--win-active)] text-[var(--win-accent)] font-semibold'
              : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
          }`}
        >
          <Home size={12} />
          <span>Places</span>
        </button>
        <button
          type="button"
          onClick={() => onChangeMode('tree')}
          className={`flex-1 inline-flex items-center justify-center gap-1.5 h-6.5 rounded text-[12px] transition-colors cursor-pointer whitespace-nowrap ${
            mode === 'tree'
              ? 'bg-[var(--win-active)] text-[var(--win-accent)] font-semibold'
              : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
          }`}
        >
          <FolderTree size={12} />
          <span>Tree</span>
        </button>
      </div>

      <div className="flex-1 overflow-y-auto fm-scroll p-2 space-y-4">
        {mode === 'places' ? (
          <>
            <div>
              <div className="px-2 pb-1 text-[11px] font-semibold text-[var(--win-fg-muted)]">
                Places
              </div>
              <div className="space-y-0.5">
                {visiblePlaces.map((item) => {
                  const Icon = item.icon;
                  const active = activePath === item.path;
                  return (
                    <button
                      key={item.path}
                      type="button"
                      onClick={() => onNavigate(item.path)}
                      onDragOver={(e) => handleDragOver(e, item.path)}
                      onDragLeave={() => setDragOverKey(null)}
                      onDrop={(e) => handleDropPath(e, item.path)}
                      className={`w-full flex items-center gap-2 px-2 h-7 rounded-md text-[12px] transition-colors cursor-pointer ${
                        dragOverKey === item.path
                          ? 'bg-[var(--win-active-strong)] ring-1 ring-[var(--win-accent)]'
                          : active
                          ? 'bg-[var(--win-active)] text-[var(--win-fg)] font-semibold'
                          : 'text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                      }`}
                    >
                      <Icon
                        size={iconSz}
                        className={`shrink-0 ${
                          active ? 'text-[var(--win-accent)]' : 'text-[var(--win-fg-muted)]'
                        }`}
                      />
                      <span className="truncate">{item.label}</span>
                    </button>
                  );
                })}
                {(!prefs || prefs.placesShowRoot) && (
                  <button
                    type="button"
                    onClick={() => onNavigate('/')}
                    onDragOver={(e) => handleDragOver(e, '/')}
                    onDragLeave={() => setDragOverKey(null)}
                    onDrop={(e) => handleDropPath(e, '/')}
                    className={`w-full flex items-center gap-2 px-2 h-7 rounded-md text-[12px] transition-colors cursor-pointer ${
                      dragOverKey === '/'
                        ? 'bg-[var(--win-active-strong)] ring-1 ring-[var(--win-accent)]'
                        : activePath === '/'
                        ? 'bg-[var(--win-active)] text-[var(--win-fg)] font-semibold'
                        : 'text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                    }`}
                  >
                    <Folder
                      size={iconSz}
                      className={`shrink-0 ${
                        activePath === '/' ? 'text-[var(--win-accent)]' : 'text-[var(--win-fg-muted)]'
                      }`}
                    />
                    <span className="truncate">Filesystem</span>
                  </button>
                )}
                {(!prefs || prefs.placesShowTrash) && (
                <button
                  type="button"
                  onClick={() => onNavigate(TRASH_PATH)}
                  onDragOver={(e) => handleDragOver(e, TRASH_PATH)}
                  onDragLeave={() => setDragOverKey(null)}
                  onDrop={(e) => handleDropPath(e, TRASH_PATH)}
                  className={`w-full flex items-center justify-between gap-2 px-2 h-7 rounded-md text-[12px] transition-colors cursor-pointer ${
                    dragOverKey === TRASH_PATH
                      ? 'bg-[var(--win-active-strong)] ring-1 ring-[var(--win-accent)]'
                      : activePath === TRASH_PATH
                      ? 'bg-[var(--win-active)] text-[var(--win-fg)] font-semibold'
                      : 'text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                  }`}
                >
                  <span className="flex items-center gap-2 min-w-0">
                    <Trash2
                      size={iconSz}
                      className={`shrink-0 ${
                        activePath === TRASH_PATH
                          ? 'text-[var(--win-accent)]'
                          : 'text-[var(--win-fg-muted)]'
                      }`}
                    />
                    <span className="truncate">Trash</span>
                  </span>
                  {trashCount > 0 && (
                    <span className="font-mono-tabular text-[11px] text-[var(--win-fg-muted)]">
                      {trashCount}
                    </span>
                  )}
                </button>
                )}
              </div>
            </div>

            {/* KDE Connect section */}
            {(!prefs || prefs.placesShowKdeConnect) && (
            <div>
              <div className="px-2 pb-1 flex items-center justify-between text-[11px] font-semibold text-[var(--win-fg-muted)]">
                <span>KDE Connect</span>
                <span className="font-mono-tabular font-normal">
                  {devices.filter((d) => d.online).length}/{devices.length}
                </span>
              </div>
              <div className="space-y-1">
                {devices.map((dev) => {
                  const active = activePath.startsWith(dev.mountPath);
                  const isDropTarget = dragOverKey === `dev:${dev.id}`;
                  return (
                    <div
                      key={dev.id}
                      onDragOver={(e) => handleDragOver(e, `dev:${dev.id}`)}
                      onDragLeave={() => setDragOverKey(null)}
                      onDrop={(e) => handleDropDevice(e, dev.id)}
                      className={`group rounded-md px-2 py-1.5 transition-colors ${
                        isDropTarget
                          ? 'bg-[var(--win-active-strong)] ring-1 ring-[var(--win-accent)]'
                          : active
                          ? 'bg-[var(--win-active)]'
                          : 'hover:bg-[var(--win-hover)]'
                      }`}
                    >
                      <button
                        type="button"
                        onClick={() => {
                          if (!dev.online) {
                            onPingDevice(dev.id);
                          } else {
                            if (!dev.mounted) onToggleDeviceMount(dev.id);
                            onNavigate(dev.mountPath);
                          }
                        }}
                        className="w-full flex items-center justify-between gap-2 text-left cursor-pointer"
                      >
                        <span className="flex items-center gap-2 min-w-0">
                          <DeviceIcon type={dev.type} size={14} />
                          <span className={`text-[12px] truncate ${active ? 'font-semibold' : ''}`}>
                            {dev.name}
                          </span>
                        </span>
                        <span className="flex items-center gap-1 shrink-0">
                          {dev.charging && <BatteryCharging size={11} className="text-emerald-600 dark:text-emerald-400" />}
                          <span className="font-mono-tabular text-[11px] text-[var(--win-fg-muted)]">
                            {dev.battery}%
                          </span>
                        </span>
                      </button>

                      <div className="mt-1 pl-5.5 flex items-center justify-between text-[11px] text-[var(--win-fg-muted)]">
                        <span className="truncate">
                          {dev.online ? (dev.mounted ? 'Mounted' : 'Online') : 'Offline'}
                        </span>
                        <div className="flex items-center gap-1 opacity-75 group-hover:opacity-100">
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onPingDevice(dev.id);
                            }}
                            className="p-0.5 rounded hover:bg-[var(--win-hover)] hover:text-[var(--win-fg)] cursor-pointer"
                            title={dev.online ? `Ping ${dev.name}` : `Reconnect ${dev.name}`}
                            aria-label={`Ping ${dev.name}`}
                          >
                            <Radio size={11} />
                          </button>
                          {dev.online && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                onToggleDeviceMount(dev.id);
                              }}
                              className="p-0.5 rounded hover:bg-[var(--win-hover)] hover:text-[var(--win-fg)] cursor-pointer"
                              title={dev.mounted ? 'Unmount device storage' : 'Mount device storage'}
                              aria-label={dev.mounted ? `Unmount ${dev.name}` : `Mount ${dev.name}`}
                            >
                              <Plug size={11} className={dev.mounted ? 'text-[var(--win-accent)]' : ''} />
                            </button>
                          )}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
              <p className="px-2 pt-1.5 text-[10px] leading-snug text-[var(--win-fg-muted)]">
                Drop files on a device to send via KDE Connect.
              </p>
            </div>
            )}
          </>
        ) : (
          <div>
            <div className="px-2 pb-1 text-[11px] font-semibold text-[var(--win-fg-muted)]">
              Filesystem
            </div>
            <div
              onClick={() => onNavigate('/')}
              className={`flex items-center gap-1.5 px-2 h-7 rounded-md text-[12px] cursor-pointer ${
                activePath === '/'
                  ? 'bg-[var(--win-active)] font-semibold'
                  : 'hover:bg-[var(--win-hover)]'
              }`}
            >
              <Folder size={13} className="text-blue-600 dark:text-blue-400" fill="currentColor" fillOpacity={0.14} />
              <span>/</span>
            </div>
            {renderTree('/', 0)}
          </div>
        )}
      </div>
    </aside>
  );
};
