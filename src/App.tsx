import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { DEFAULT_PCMANFM_PREFS } from './types/fs';
import type {
  ClipboardState,
  FsNode,
  GtkSettings,
  KdeDevice,
  PaneState,
  PcmanfmPrefs,
  SidebarMode,
  SortField,
  TabState,
  ThemeMode,
  ToastMessage,
  TransferItem,
  UndoEntry,
  ViewMode,
  WallpaperMode,
} from './types/fs';
import {
  INITIAL_KDE_DEVICES,
  WALLPAPER_DARK_URL,
  WALLPAPER_LIGHT_URL,
  createInitialDeviceFs,
  createInitialLocalFs,
} from './data/initialFs';
import {
  DEFAULT_GTK_CSS,
  DEFAULT_GTK_INI,
  hexToRgba,
  parseGtkIni,
  resolveEffectiveGtkPalette,
  serializeGtkFontFamily,
} from './utils/gtkConfig';
import {
  TRASH_PATH,
  basename,
  detectMimeCategory,
  formatBytes,
  getChildrenOf,
  getKdeDeviceRoot,
  isKdePath,
  isTrashPath,
  joinPath,
  normalizePath,
  parentPath,
  triggerNodeDownload,
} from './utils/fsHelpers';
import { Toolbar } from './components/Toolbar';
import { TabBar } from './components/TabBar';
import { Sidebar } from './components/Sidebar';
import { FilePane } from './components/FilePane';
import { InfoPanel } from './components/InfoPanel';
import { TerminalDrawer } from './components/TerminalDrawer';
import { ContextMenu } from './components/ContextMenu';
import { PreferencesModal } from './components/PreferencesModal';
import { FileViewerModal } from './components/FileViewerModal';
import { PropertiesModal } from './components/PropertiesModal';
import { TransferToasts } from './components/TransferToasts';
import { ResizeHandle } from './components/ResizeHandle';

const STORAGE_KEY = 'pcmanfm_dolphin_state_v2';

function makePane(id: 'left' | 'right', path = '/home/user', viewMode: ViewMode = 'details'): PaneState {
  return {
    id,
    path,
    history: [path],
    historyIndex: 0,
    viewMode,
    sortField: 'name',
    sortDir: 'asc',
    selectedPaths: [],
    anchorPath: null,
    filterText: '',
    showFilter: false,
    expandedFolders: [],
    editingPath: false,
    renamingPath: null,
  };
}

function makeTab(id: string, path = '/home/user', viewMode: ViewMode = 'details'): TabState {
  return {
    id,
    splitView: false,
    activePaneId: 'left',
    left: makePane('left', path, viewMode),
    right: makePane('right', '/home/user/Documents', viewMode),
  };
}

function getDeviceIdFromPath(p: string): string | null {
  if (!isKdePath(p)) return null;
  const root = getKdeDeviceRoot(p);
  return root ? root.slice('kdeconnect://'.length) : null;
}

function loadSavedPrefs() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

export default function App() {
  const saved = useMemo(() => loadSavedPrefs(), []);

  // Filesystems
  const [localFs, setLocalFs] = useState<Record<string, FsNode>>(
    () => saved?.localFs ?? createInitialLocalFs()
  );
  const [deviceFs, setDeviceFs] = useState<Record<string, Record<string, FsNode>>>(
    () => saved?.deviceFs ?? createInitialDeviceFs()
  );
  const [devices, setDevices] = useState<KdeDevice[]>(INITIAL_KDE_DEVICES);

  // Appearance & GTK Config
  const [systemDark, setSystemDark] = useState<boolean>(() =>
    typeof window !== 'undefined'
      ? window.matchMedia('(prefers-color-scheme: dark)').matches
      : true
  );
  const [themeMode, setThemeMode] = useState<ThemeMode>(saved?.themeMode ?? 'system');
  const [wallpaperMode, setWallpaperMode] = useState<WallpaperMode>(saved?.wallpaperMode ?? 'system');
  const [opacity, setOpacity] = useState<number>(
    typeof saved?.opacity === 'number' ? saved.opacity : 0.88
  );
  const [blurPx, setBlurPx] = useState<number>(
    typeof saved?.blurPx === 'number' ? saved.blurPx : 14
  );
  const [gtkSettings, setGtkSettings] = useState<GtkSettings>(() =>
    parseGtkIni(saved?.gtkRawIni ?? DEFAULT_GTK_INI, saved?.gtkRawCss ?? DEFAULT_GTK_CSS)
  );
  const [prefs, setPrefs] = useState<PcmanfmPrefs>(() => ({
    ...DEFAULT_PCMANFM_PREFS,
    ...(saved?.prefs ?? {}),
  }));

  // Layout & resizable pane dimensions
  const [showSidebar, setShowSidebar] = useState(true);
  const [sidebarMode, setSidebarMode] = useState<SidebarMode>('places');
  const [showHidden, setShowHidden] = useState<boolean>(saved?.showHidden ?? false);
  const [dirsFirst, setDirsFirst] = useState<boolean>(saved?.dirsFirst ?? true);
  const [showInfoPanel, setShowInfoPanel] = useState(true);
  const [showTerminal, setShowTerminal] = useState(false);

  const [sidebarWidth, setSidebarWidth] = useState<number>(
    typeof saved?.sidebarWidth === 'number' ? Math.max(160, Math.min(460, saved.sidebarWidth)) : 232
  );
  const [infoPanelWidth, setInfoPanelWidth] = useState<number>(
    typeof saved?.infoPanelWidth === 'number' ? Math.max(200, Math.min(480, saved.infoPanelWidth)) : 272
  );
  const [terminalHeight, setTerminalHeight] = useState<number>(
    typeof saved?.terminalHeight === 'number' ? Math.max(110, Math.min(480, saved.terminalHeight)) : 184
  );
  const [splitRatio, setSplitRatio] = useState<number>(
    typeof saved?.splitRatio === 'number' ? Math.max(0.2, Math.min(0.8, saved.splitRatio)) : 0.5
  );
  const splitContainerRef = useRef<HTMLDivElement>(null);
  const dragBaseRef = useRef({ sidebar: 232, info: 272, terminal: 184, split: 0.5, splitW: 800 });

  // Tabs & panes
  const [tabs, setTabs] = useState<TabState[]>(() => [makeTab('tab_1', '/home/user')]);
  const [activeTabId, setActiveTabId] = useState('tab_1');
  const [clipboard, setClipboard] = useState<ClipboardState | null>(null);
  const [undoStack, setUndoStack] = useState<UndoEntry[]>([]);

  // Modals / overlays
  const [showPrefs, setShowPrefs] = useState(false);
  const [viewerNodePath, setViewerNodePath] = useState<string | null>(null);
  const [propertiesNodePath, setPropertiesNodePath] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    paneId: 'left' | 'right';
    targetNode: FsNode | null;
  } | null>(null);

  // Transfers & toasts
  const [transfers, setTransfers] = useState<TransferItem[]>([]);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const uploadInputRef = useRef<HTMLInputElement>(null);

  const pushToast = useCallback((message: string, tone: ToastMessage['tone'] = 'info') => {
    const id = `t_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-3), { id, message, tone }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((x) => x.id !== id));
    }, 3400);
  }, []);

  // Listen to host OS color-scheme changes live ("Whatever config the system gives me")
  useEffect(() => {
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  const resolvedDark = useMemo(() => {
    if (themeMode === 'dark') return true;
    if (themeMode === 'light') return false;
    if (gtkSettings.preferDarkTheme !== null) return gtkSettings.preferDarkTheme;
    return systemDark;
  }, [themeMode, gtkSettings.preferDarkTheme, systemDark]);

  const activePalette = useMemo(
    () => resolveEffectiveGtkPalette(gtkSettings, resolvedDark),
    [gtkSettings, resolvedDark]
  );

  // Apply imported GTK palette, opacity, blur, and font variables onto root
  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle('dark', resolvedDark);
    root.classList.toggle('fm-animations-off', !gtkSettings.enableAnimations);
    root.style.setProperty('--win-alpha', String(opacity));
    root.style.setProperty('--win-blur', `${blurPx}px`);
    root.style.setProperty('--win-font', serializeGtkFontFamily(gtkSettings.fontName));
    root.style.setProperty('--win-font-size', `${gtkSettings.fontSizePx}px`);
    root.style.setProperty('--win-bg-rgb', activePalette.bgRgb);
    root.style.setProperty('--win-surface-rgb', activePalette.surfaceRgb);
    root.style.setProperty('--win-sidebar-rgb', activePalette.sidebarRgb);
    root.style.setProperty('--win-chrome-rgb', activePalette.chromeRgb);
    root.style.setProperty('--win-terminal-rgb', activePalette.terminalRgb);
    root.style.setProperty('--win-fg', activePalette.fg);
    root.style.setProperty('--win-fg-muted', activePalette.fgMuted);
    root.style.setProperty('--win-border', activePalette.border);
    root.style.setProperty('--win-border-strong', activePalette.borderStrong);
    root.style.setProperty('--win-hover', activePalette.hover);
    root.style.setProperty('--win-active', hexToRgba(activePalette.accent, resolvedDark ? 0.24 : 0.14));
    root.style.setProperty('--win-active-strong', hexToRgba(activePalette.accent, resolvedDark ? 0.36 : 0.24));
    root.style.setProperty('--win-accent', activePalette.accent);
    root.style.setProperty('--win-accent-hover', activePalette.accentHover);
    root.style.setProperty('--win-accent-fg', activePalette.accentFg);
  }, [resolvedDark, opacity, blurPx, gtkSettings.enableAnimations, gtkSettings.fontName, gtkSettings.fontSizePx, activePalette]);

  // Persist to localStorage (debounced gently)
  useEffect(() => {
    const timer = window.setTimeout(() => {
      try {
        localStorage.setItem(
          STORAGE_KEY,
          JSON.stringify({
            localFs,
            deviceFs,
            themeMode,
            wallpaperMode,
            opacity,
            blurPx,
            showHidden,
            dirsFirst,
            sidebarWidth,
            infoPanelWidth,
            terminalHeight,
            splitRatio,
            gtkRawIni: gtkSettings.rawIni,
            gtkRawCss: gtkSettings.rawCss,
            prefs,
          })
        );
      } catch {
        // ignore quota limits
      }
    }, 300);
    return () => window.clearTimeout(timer);
  }, [
    localFs,
    deviceFs,
    themeMode,
    wallpaperMode,
    opacity,
    blurPx,
    showHidden,
    dirsFirst,
    sidebarWidth,
    infoPanelWidth,
    terminalHeight,
    splitRatio,
    gtkSettings.rawIni,
    gtkSettings.rawCss,
    prefs,
  ]);

  // Active tab/pane helpers
  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId) ?? tabs[0],
    [tabs, activeTabId]
  );
  const activePane = activeTab.activePaneId === 'left' ? activeTab.left : activeTab.right;

  const getFsForPath = useCallback(
    (p: string): Record<string, FsNode> => {
      const devId = getDeviceIdFromPath(p);
      if (devId) return deviceFs[devId] ?? {};
      return localFs;
    },
    [deviceFs, localFs]
  );

  const pushUndo = useCallback(
    (label: string) => {
      setUndoStack((prev) => [
        ...prev.slice(-19),
        {
          label,
          snapshot: { ...localFs },
          deviceSnapshots: Object.fromEntries(
            Object.entries(deviceFs).map(([k, v]) => [k, { ...v }])
          ),
        },
      ]);
    },
    [localFs, deviceFs]
  );

  const handleUndo = useCallback(() => {
    setUndoStack((prev) => {
      if (prev.length === 0) {
        pushToast('Nothing to undo', 'info');
        return prev;
      }
      const last = prev[prev.length - 1];
      setLocalFs(last.snapshot);
      setDeviceFs(last.deviceSnapshots);
      pushToast(`Undid: ${last.label}`, 'info');
      return prev.slice(0, -1);
    });
  }, [pushToast]);

  const updatePane = useCallback(
    (paneId: 'left' | 'right', updater: (p: PaneState) => PaneState) => {
      setTabs((prev) =>
        prev.map((tab) => {
          if (tab.id !== activeTabId) return tab;
          return {
            ...tab,
            [paneId]: updater(tab[paneId]),
          };
        })
      );
    },
    [activeTabId]
  );

  const setActivePaneId = useCallback(
    (paneId: 'left' | 'right') => {
      setTabs((prev) =>
        prev.map((t) => (t.id === activeTabId ? { ...t, activePaneId: paneId } : t))
      );
    },
    [activeTabId]
  );

  const navigatePane = useCallback(
    (paneId: 'left' | 'right', rawTarget: string) => {
      const target = normalizePath(rawTarget);
      if (!isTrashPath(target)) {
        const fsMap = getFsForPath(target);
        const node = fsMap[target];
        if (!node || node.kind !== 'folder') {
          pushToast(`Location not found: ${target}`, 'error');
          return;
        }
      }
      updatePane(paneId, (p) => {
        if (p.path === target) return { ...p, editingPath: false };
        const nextHistory = [...p.history.slice(0, p.historyIndex + 1), target];
        return {
          ...p,
          path: target,
          history: nextHistory,
          historyIndex: nextHistory.length - 1,
          selectedPaths: [],
          anchorPath: null,
          filterText: '',
          editingPath: false,
          renamingPath: null,
        };
      });
    },
    [getFsForPath, pushToast, updatePane]
  );

  const goBack = useCallback(() => {
    if (activePane.historyIndex <= 0) return;
    updatePane(activePane.id, (p) => {
      const nextIdx = p.historyIndex - 1;
      return {
        ...p,
        path: p.history[nextIdx],
        historyIndex: nextIdx,
        selectedPaths: [],
        renamingPath: null,
      };
    });
  }, [activePane, updatePane]);

  const goForward = useCallback(() => {
    if (activePane.historyIndex >= activePane.history.length - 1) return;
    updatePane(activePane.id, (p) => {
      const nextIdx = p.historyIndex + 1;
      return {
        ...p,
        path: p.history[nextIdx],
        historyIndex: nextIdx,
        selectedPaths: [],
        renamingPath: null,
      };
    });
  }, [activePane, updatePane]);

  const goUp = useCallback(() => {
    const up = parentPath(activePane.path);
    if (up !== activePane.path) {
      navigatePane(activePane.id, up);
    }
  }, [activePane, navigatePane]);

  const mutateFsAt = useCallback(
    (
      pathRef: string,
      mutator: (map: Record<string, FsNode>) => Record<string, FsNode>
    ) => {
      const devId = getDeviceIdFromPath(pathRef);
      if (devId) {
        setDeviceFs((prev) => ({
          ...prev,
          [devId]: mutator({ ...(prev[devId] ?? {}) }),
        }));
      } else {
        setLocalFs((prev) => mutator({ ...prev }));
      }
    },
    []
  );

  const uniqueName = useCallback(
    (fsMap: Record<string, FsNode>, dirPath: string, desired: string) => {
      const target = joinPath(dirPath, desired);
      if (!fsMap[target]) return desired;
      const dot = desired.lastIndexOf('.');
      const stem = dot > 0 ? desired.slice(0, dot) : desired;
      const ext = dot > 0 ? desired.slice(dot) : '';
      let i = 1;
      while (fsMap[joinPath(dirPath, `${stem} (${i})${ext}`)]) i++;
      return `${stem} (${i})${ext}`;
    },
    []
  );

  const handleCreateFolder = useCallback(
    (customPath?: string) => {
      const targetDir = customPath ? parentPath(customPath) : activePane.path;
      if (isTrashPath(targetDir)) return;
      const fsMap = getFsForPath(targetDir);
      const name = customPath ? basename(customPath) : uniqueName(fsMap, targetDir, 'New Folder');
      const fullPath = joinPath(targetDir, name);
      if (fsMap[fullPath]) {
        pushToast(`Already exists: ${name}`, 'warning');
        return;
      }
      pushUndo(`Create folder ${name}`);
      mutateFsAt(targetDir, (map) => {
        map[fullPath] = {
          id: `n_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          name,
          path: fullPath,
          parentPath: targetDir,
          kind: 'folder',
          size: 4096,
          modified: Date.now(),
          permissions: 'drwxr-xr-x',
          owner: 'user',
          group: 'user',
          hidden: name.startsWith('.'),
          mime: 'folder',
        };
        return map;
      });
      if (!customPath) {
        updatePane(activePane.id, (p) => ({
          ...p,
          selectedPaths: [fullPath],
          anchorPath: fullPath,
          renamingPath: fullPath,
        }));
      }
    },
    [activePane, getFsForPath, mutateFsAt, pushToast, pushUndo, uniqueName, updatePane]
  );

  const handleCreateFile = useCallback(
    (customPath?: string, content = '') => {
      const targetDir = customPath ? parentPath(customPath) : activePane.path;
      if (isTrashPath(targetDir)) return;
      const fsMap = getFsForPath(targetDir);
      const name = customPath ? basename(customPath) : uniqueName(fsMap, targetDir, 'untitled.txt');
      const fullPath = joinPath(targetDir, name);
      pushUndo(`Create file ${name}`);
      mutateFsAt(targetDir, (map) => {
        map[fullPath] = {
          id: `n_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          name,
          path: fullPath,
          parentPath: targetDir,
          kind: 'file',
          size: new Blob([content]).size,
          modified: Date.now(),
          permissions: '-rw-r--r--',
          owner: 'user',
          group: 'user',
          hidden: name.startsWith('.'),
          mime: detectMimeCategory(name, 'file'),
          content,
        };
        return map;
      });
      if (!customPath) {
        updatePane(activePane.id, (p) => ({
          ...p,
          selectedPaths: [fullPath],
          anchorPath: fullPath,
          renamingPath: fullPath,
        }));
      }
    },
    [activePane, getFsForPath, mutateFsAt, pushUndo, uniqueName, updatePane]
  );

  const handleRenameCommit = useCallback(
    (oldPath: string, newNameRaw: string) => {
      const newName = newNameRaw.replace(/\//g, '').trim();
      updatePane(activePane.id, (p) => ({ ...p, renamingPath: null }));
      if (!newName) return;
      const parent = parentPath(oldPath);
      const newPath = joinPath(parent, newName);
      if (newPath === oldPath) return;
      const fsMap = getFsForPath(oldPath);
      if (fsMap[newPath]) {
        pushToast(`"${newName}" already exists`, 'error');
        return;
      }
      pushUndo(`Rename ${basename(oldPath)}`);
      mutateFsAt(oldPath, (map) => {
        const oldPrefix = oldPath + '/';
        const next: Record<string, FsNode> = {};
        for (const [k, node] of Object.entries(map)) {
          if (k === oldPath) {
            next[newPath] = {
              ...node,
              name: newName,
              path: newPath,
              hidden: newName.startsWith('.'),
              mime: detectMimeCategory(newName, node.kind),
              modified: Date.now(),
            };
          } else if (k.startsWith(oldPrefix)) {
            const movedPath = newPath + k.slice(oldPath.length);
            next[movedPath] = {
              ...node,
              path: movedPath,
              parentPath: parentPath(movedPath),
            };
          } else {
            next[k] = node;
          }
        }
        return next;
      });
      updatePane(activePane.id, (p) => ({
        ...p,
        selectedPaths: p.selectedPaths.map((sp) => (sp === oldPath ? newPath : sp)),
        anchorPath: p.anchorPath === oldPath ? newPath : p.anchorPath,
      }));
    },
    [activePane.id, getFsForPath, mutateFsAt, pushToast, pushUndo, updatePane]
  );

  const moveNodesToTrash = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      pushUndo(`Move ${paths.length} item(s) to Trash`);
      const targets = new Set(paths);

      // Local nodes move to trash:///; remote device nodes delete directly
      const localTargets = paths.filter((p) => !isKdePath(p));
      const kdeTargets = paths.filter((p) => isKdePath(p));

      if (localTargets.length > 0) {
        setLocalFs((prev) => {
          const next = { ...prev };
          for (const p of localTargets) {
            const node = next[p];
            if (!node || p === '/' || p === '/home' || p === '/home/user') continue;
            const trashName = uniqueName(next, TRASH_PATH, node.name);
            const trashPath = joinPath(TRASH_PATH, trashName);
            delete next[p];
            next[trashPath] = {
              ...node,
              name: trashName,
              path: trashPath,
              parentPath: TRASH_PATH,
              trashOrigin: p,
              modified: Date.now(),
            };
          }
          return next;
        });
      }

      if (kdeTargets.length > 0) {
        for (const p of kdeTargets) {
          mutateFsAt(p, (map) => {
            const prefix = p + '/';
            const next: Record<string, FsNode> = {};
            for (const [k, v] of Object.entries(map)) {
              if (k === p || k.startsWith(prefix)) continue;
              next[k] = v;
            }
            return next;
          });
        }
      }

      updatePane(activePane.id, (p) => ({
        ...p,
        selectedPaths: p.selectedPaths.filter((sp) => !targets.has(sp)),
      }));
      pushToast(
        localTargets.length > 0
          ? `Moved ${localTargets.length} item(s) to Trash`
          : `Removed ${kdeTargets.length} remote item(s)`,
        'info'
      );
    },
    [activePane.id, mutateFsAt, pushToast, pushUndo, uniqueName, updatePane]
  );

  const restoreFromTrash = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      pushUndo(`Restore ${paths.length} item(s)`);
      setLocalFs((prev) => {
        const next = { ...prev };
        for (const p of paths) {
          const node = next[p];
          if (!node || !isTrashPath(p)) continue;
          const orig = node.trashOrigin || joinPath('/home/user', node.name);
          const origDir = next[parentPath(orig)] ? parentPath(orig) : '/home/user';
          const restoreName = uniqueName(next, origDir, basename(orig));
          const restorePath = joinPath(origDir, restoreName);
          delete next[p];
          next[restorePath] = {
            ...node,
            name: restoreName,
            path: restorePath,
            parentPath: origDir,
            trashOrigin: undefined,
          };
        }
        return next;
      });
      updatePane(activePane.id, (p) => ({ ...p, selectedPaths: [] }));
      pushToast(`Restored ${paths.length} item(s)`, 'success');
    },
    [activePane.id, pushToast, pushUndo, uniqueName, updatePane]
  );

  const deletePermanent = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      pushUndo(`Delete ${paths.length} item(s) permanently`);
      setLocalFs((prev) => {
        const next = { ...prev };
        for (const p of paths) {
          delete next[p];
        }
        return next;
      });
      updatePane(activePane.id, (p) => ({ ...p, selectedPaths: [] }));
      pushToast('Deleted permanently', 'info');
    },
    [activePane.id, pushToast, pushUndo, updatePane]
  );

  const emptyTrash = useCallback(() => {
    const trashItems = Object.values(localFs)
      .filter((n) => n.parentPath === TRASH_PATH)
      .map((n) => n.path);
    if (trashItems.length === 0) return;
    deletePermanent(trashItems);
    pushToast('Trash emptied', 'success');
  }, [deletePermanent, localFs, pushToast]);

  const moveOrCopyNodes = useCallback(
    (sourcePaths: string[], targetDir: string, mode: 'move' | 'copy') => {
      if (isTrashPath(targetDir)) {
        moveNodesToTrash(sourcePaths);
        return;
      }
      const targetFs = getFsForPath(targetDir);
      pushUndo(`${mode === 'move' ? 'Move' : 'Copy'} ${sourcePaths.length} item(s)`);

      for (const srcPath of sourcePaths) {
        if (srcPath === targetDir || targetDir.startsWith(srcPath + '/')) continue;
        const srcFs = getFsForPath(srcPath);
        const srcNode = srcFs[srcPath];
        if (!srcNode) continue;

        const sameStore = getDeviceIdFromPath(srcPath) === getDeviceIdFromPath(targetDir);
        const newName =
          sameStore && srcNode.parentPath === targetDir && mode === 'move'
            ? srcNode.name
            : uniqueName(targetFs, targetDir, srcNode.name);
        if (sameStore && srcNode.parentPath === targetDir && mode === 'move') continue;

        const destPath = joinPath(targetDir, newName);
        const srcPrefix = srcPath + '/';
        const subtree = Object.values(srcFs).filter(
          (n) => n.path === srcPath || n.path.startsWith(srcPrefix)
        );

        mutateFsAt(targetDir, (map) => {
          for (const node of subtree) {
            const rel = node.path === srcPath ? '' : node.path.slice(srcPath.length);
            const np = destPath + rel;
            map[np] = {
              ...node,
              id: `n_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`,
              name: node.path === srcPath ? newName : node.name,
              path: np,
              parentPath: parentPath(np),
              modified: Date.now(),
            };
          }
          return map;
        });

        if (mode === 'move') {
          mutateFsAt(srcPath, (map) => {
            const next: Record<string, FsNode> = {};
            for (const [k, v] of Object.entries(map)) {
              if (k === srcPath || k.startsWith(srcPrefix)) continue;
              next[k] = v;
            }
            return next;
          });
        }
      }
      pushToast(
        `${mode === 'move' ? 'Moved' : 'Copied'} ${sourcePaths.length} item(s)`,
        'success'
      );
    },
    [getFsForPath, moveNodesToTrash, mutateFsAt, pushToast, pushUndo, uniqueName]
  );

  // KDE Connect file send with live transfer progress
  const sendToKdeDevice = useCallback(
    (deviceId: string, sourcePaths: string[]) => {
      const dev = devices.find((d) => d.id === deviceId);
      if (!dev) return;
      if (!dev.online) {
        pushToast(`${dev.name} is offline`, 'warning');
        return;
      }

      const targetDir = dev.id === 'pixel9'
        ? 'kdeconnect://pixel9/Download'
        : dev.mountPath;

      for (const srcPath of sourcePaths) {
        const srcNode = getFsForPath(srcPath)[srcPath];
        if (!srcNode) continue;

        const trId = `tr_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
        setTransfers((prev) => [
          ...prev,
          {
            id: trId,
            fileName: srcNode.name,
            direction: 'send',
            deviceName: dev.name,
            progress: 12,
            status: 'active',
            sizeBytes: srcNode.size,
          },
        ]);

        let pct = 12;
        const iv = window.setInterval(() => {
          pct = Math.min(100, pct + 22 + Math.random() * 18);
          if (pct >= 100) {
            window.clearInterval(iv);
            setDeviceFs((prev) => {
              const devMap = { ...(prev[dev.id] ?? {}) };
              const name = uniqueName(devMap, targetDir, srcNode.name);
              const destPath = joinPath(targetDir, name);
              devMap[destPath] = {
                ...srcNode,
                id: `n_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
                name,
                path: destPath,
                parentPath: targetDir,
                modified: Date.now(),
              };
              return { ...prev, [dev.id]: devMap };
            });
            setTransfers((prev) =>
              prev.map((t) => (t.id === trId ? { ...t, progress: 100, status: 'done' } : t))
            );
            window.setTimeout(() => {
              setTransfers((prev) => prev.filter((t) => t.id !== trId));
            }, 3500);
          } else {
            setTransfers((prev) =>
              prev.map((t) => (t.id === trId ? { ...t, progress: pct } : t))
            );
          }
        }, 220);
      }
    },
    [devices, getFsForPath, pushToast, uniqueName]
  );

  const handleToggleDeviceMount = useCallback(
    (deviceId: string) => {
      setDevices((prev) =>
        prev.map((d) => (d.id === deviceId ? { ...d, mounted: !d.mounted } : d))
      );
      const dev = devices.find((d) => d.id === deviceId);
      if (dev) {
        pushToast(
          dev.mounted ? `Unmounted ${dev.name}` : `Mounted ${dev.name} over SFTP`,
          'info'
        );
      }
    },
    [devices, pushToast]
  );

  const handlePingDevice = useCallback(
    (deviceId: string) => {
      const dev = devices.find((d) => d.id === deviceId);
      if (!dev) return;
      if (!dev.online) {
        setDevices((prev) =>
          prev.map((d) =>
            d.id === deviceId
              ? { ...d, online: true, mounted: true, lastSeen: 'Connected now', reachableVia: 'Wi-Fi LAN · TLS' }
              : d
          )
        );
        pushToast(`Reconnected to ${dev.name}`, 'success');
      } else {
        pushToast(`Ping sent to ${dev.name} (${dev.ip})`, 'success');
      }
    },
    [devices, pushToast]
  );

  // Upload real files from OS into active pane
  const ingestExternalFiles = useCallback(
    (targetDir: string, files: FileList) => {
      if (isTrashPath(targetDir)) return;
      const list = Array.from(files);
      if (list.length === 0) return;

      list.forEach((file) => {
        const mime = detectMimeCategory(file.name, 'file');
        const reader = new FileReader();
        reader.onload = () => {
          const result = reader.result;
          mutateFsAt(targetDir, (map) => {
            const name = uniqueName(map, targetDir, file.name);
            const fullPath = joinPath(targetDir, name);
            map[fullPath] = {
              id: `n_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
              name,
              path: fullPath,
              parentPath: targetDir,
              kind: 'file',
              size: file.size,
              modified: file.lastModified || Date.now(),
              permissions: '-rw-r--r--',
              owner: 'user',
              group: 'user',
              hidden: name.startsWith('.'),
              mime,
              imageUrl: mime === 'image' ? String(result) : undefined,
              content: mime !== 'image' ? String(result) : undefined,
            };
            return map;
          });
        };
        if (mime === 'image') reader.readAsDataURL(file);
        else reader.readAsText(file);
      });
      pushToast(`Imported ${list.length} file(s) into ${basename(targetDir)}`, 'success');
    },
    [mutateFsAt, pushToast, uniqueName]
  );

  // Optional real local folder mount via File System Access API
  const handleMountLocalFolder = useCallback(async () => {
    const picker = (window as unknown as {
      showDirectoryPicker?: () => Promise<FileSystemDirectoryHandle>;
    }).showDirectoryPicker;
    if (!picker) {
      pushToast(
        'Directory picker unavailable in this browser — use Upload or drag files in.',
        'warning'
      );
      return;
    }
    try {
      const dirHandle = await picker();
      const mountRoot = joinPath('/home/user', dirHandle.name);
      const imported: Record<string, FsNode> = {};
      let count = 0;

      const walk = async (handle: FileSystemDirectoryHandle, curPath: string, depth: number) => {
        if (depth > 2 || count > 120) return;
        for await (const [name, entry] of handle.entries()) {
          if (count > 120) break;
          const p = joinPath(curPath, name);
          if (entry.kind === 'directory') {
            imported[p] = {
              id: `real_${count++}`,
              name,
              path: p,
              parentPath: curPath,
              kind: 'folder',
              size: 4096,
              modified: Date.now(),
              permissions: 'drwxr-xr-x',
              owner: 'user',
              group: 'user',
              hidden: name.startsWith('.'),
              mime: 'folder',
            };
            await walk(entry as FileSystemDirectoryHandle, p, depth + 1);
          } else {
            const file = await (entry as FileSystemFileHandle).getFile();
            const mime = detectMimeCategory(name, 'file');
            let content: string | undefined;
            if (file.size < 120_000 && ['text', 'code', 'markdown', 'config', 'blood'].includes(mime)) {
              content = await file.text();
            }
            imported[p] = {
              id: `real_${count++}`,
              name,
              path: p,
              parentPath: curPath,
              kind: 'file',
              size: file.size,
              modified: file.lastModified,
              permissions: '-rw-r--r--',
              owner: 'user',
              group: 'user',
              hidden: name.startsWith('.'),
              mime,
              content,
            };
          }
        }
      };

      imported[mountRoot] = {
        id: `real_root_${Date.now()}`,
        name: dirHandle.name,
        path: mountRoot,
        parentPath: '/home/user',
        kind: 'folder',
        size: 4096,
        modified: Date.now(),
        permissions: 'drwxr-xr-x',
        owner: 'user',
        group: 'user',
        mime: 'folder',
      };
      await walk(dirHandle, mountRoot, 0);

      setLocalFs((prev) => ({ ...prev, ...imported }));
      navigatePane(activePane.id, mountRoot);
      pushToast(`Mounted "${dirHandle.name}" (${count} entries)`, 'success');
    } catch {
      // User cancelled picker
    }
  }, [activePane.id, navigatePane, pushToast]);

  const handleOpenNode = useCallback(
    (paneId: 'left' | 'right', node: FsNode) => {
      if (node.kind === 'folder') {
        navigatePane(paneId, node.path);
      } else {
        setViewerNodePath(node.path);
      }
    },
    [navigatePane]
  );

  // Global keyboard shortcuts (Dolphin + PCManFM)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      const inInput =
        target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.isContentEditable;

      if (e.key === 'F3') {
        e.preventDefault();
        setTabs((prev) =>
          prev.map((t) =>
            t.id === activeTabId ? { ...t, splitView: !t.splitView } : t
          )
        );
        return;
      }
      if (e.key === 'F4') {
        e.preventDefault();
        setShowTerminal((v) => !v);
        return;
      }
      if (e.key === 'F9') {
        e.preventDefault();
        setShowSidebar((v) => !v);
        return;
      }
      if (e.key === 'F10') {
        e.preventDefault();
        handleCreateFolder();
        return;
      }
      if (e.key === 'F11') {
        e.preventDefault();
        setShowInfoPanel((v) => !v);
        return;
      }

      if (inInput) return;

      if (e.key === 'F2' && activePane.selectedPaths.length === 1) {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({
          ...p,
          renamingPath: p.selectedPaths[0],
        }));
      } else if (e.key === 'Delete' && activePane.selectedPaths.length > 0) {
        e.preventDefault();
        if (isTrashPath(activePane.path) || !prefs.useTrash) {
          deletePermanent(activePane.selectedPaths);
        } else {
          moveNodesToTrash(activePane.selectedPaths);
        }
      } else if (e.key === 'Backspace') {
        e.preventDefault();
        goUp();
      } else if (e.altKey && e.key === 'Home') {
        e.preventDefault();
        navigatePane(activePane.id, prefs.customHomePath.trim() || '/home/user');
      } else if (e.key === '/') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, showFilter: true }));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'h') {
        e.preventDefault();
        setShowHidden((v) => !v);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'l') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, editingPath: true }));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'i') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, showFilter: !p.showFilter }));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, showFilter: true }));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 't') {
        e.preventDefault();
        const id = `tab_${Date.now()}`;
        setTabs((prev) => [...prev, makeTab(id, activePane.path, prefs.defaultViewMode)]);
        setActiveTabId(id);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'w' && tabs.length > 1) {
        e.preventDefault();
        const remaining = tabs.filter((t) => t.id !== activeTabId);
        setTabs(remaining);
        setActiveTabId(remaining[remaining.length - 1].id);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
        e.preventDefault();
        const all = getChildrenOf(
          getFsForPath(activePane.path),
          activePane.path,
          showHidden,
          activePane.filterText
        ).map((n) => n.path);
        updatePane(activePane.id, (p) => ({ ...p, selectedPaths: all }));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'c' && activePane.selectedPaths.length > 0) {
        e.preventDefault();
        setClipboard({ mode: 'copy', paths: activePane.selectedPaths });
        pushToast(`Copied ${activePane.selectedPaths.length} item(s)`, 'info');
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'x' && activePane.selectedPaths.length > 0) {
        e.preventDefault();
        setClipboard({ mode: 'cut', paths: activePane.selectedPaths });
        pushToast(`Cut ${activePane.selectedPaths.length} item(s)`, 'info');
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'v' && clipboard) {
        e.preventDefault();
        moveOrCopyNodes(
          clipboard.paths,
          activePane.path,
          clipboard.mode === 'cut' ? 'move' : 'copy'
        );
        if (clipboard.mode === 'cut') setClipboard(null);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        handleUndo();
      } else if ((e.ctrlKey || e.metaKey) && e.key === '1') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, viewMode: 'icons' }));
      } else if ((e.ctrlKey || e.metaKey) && e.key === '2') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, viewMode: 'compact' }));
      } else if ((e.ctrlKey || e.metaKey) && e.key === '3') {
        e.preventDefault();
        updatePane(activePane.id, (p) => ({ ...p, viewMode: 'details' }));
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    activePane,
    activeTabId,
    clipboard,
    deletePermanent,
    getFsForPath,
    goUp,
    handleCreateFolder,
    handleUndo,
    moveNodesToTrash,
    moveOrCopyNodes,
    navigatePane,
    prefs.customHomePath,
    prefs.defaultViewMode,
    prefs.useTrash,
    pushToast,
    showHidden,
    tabs,
    updatePane,
  ]);

  const activeFsMap = getFsForPath(activePane.path);
  const selectedNodes = useMemo(
    () => activePane.selectedPaths.map((p) => activeFsMap[p]).filter(Boolean),
    [activePane.selectedPaths, activeFsMap]
  );
  const activeDirItems = useMemo(
    () => getChildrenOf(activeFsMap, activePane.path, showHidden, activePane.filterText),
    [activeFsMap, activePane.path, showHidden, activePane.filterText]
  );
  const selectedBytes = selectedNodes.reduce(
    (acc, n) => acc + (n.kind === 'file' ? n.size : 0),
    0
  );
  const trashCount = useMemo(
    () => Object.values(localFs).filter((n) => n.parentPath === TRASH_PATH).length,
    [localFs]
  );
  const cutPaths = useMemo(
    () => new Set(clipboard?.mode === 'cut' ? clipboard.paths : []),
    [clipboard]
  );

  const wallpaperUrl = useMemo(() => {
    if (wallpaperMode === 'solid') return null;
    if (wallpaperMode === 'dark') return WALLPAPER_DARK_URL;
    if (wallpaperMode === 'light') return WALLPAPER_LIGHT_URL;
    return resolvedDark ? WALLPAPER_DARK_URL : WALLPAPER_LIGHT_URL;
  }, [wallpaperMode, resolvedDark]);

  const viewerNode = viewerNodePath ? getFsForPath(viewerNodePath)[viewerNodePath] ?? null : null;
  const propertiesNode = propertiesNodePath
    ? getFsForPath(propertiesNodePath)[propertiesNodePath] ?? null
    : null;

  const renderPane = (pane: PaneState) => {
    const paneFs = getFsForPath(pane.path);
    return (
      <FilePane
        key={pane.id}
        pane={pane}
        isActivePane={activeTab.activePaneId === pane.id}
        fsMap={paneFs}
        showHidden={showHidden}
        dirsFirst={dirsFirst}
        compactDensity={gtkSettings.compactDensity}
        onFocus={() => setActivePaneId(pane.id)}
        onNavigate={(p) => navigatePane(pane.id, p)}
        onStartEditPath={() => updatePane(pane.id, (prev) => ({ ...prev, editingPath: true }))}
        onCancelEditPath={() => updatePane(pane.id, (prev) => ({ ...prev, editingPath: false }))}
        onSelect={(paths, anchor) =>
          updatePane(pane.id, (prev) => ({
            ...prev,
            selectedPaths: paths,
            anchorPath: anchor === undefined ? prev.anchorPath : anchor,
          }))
        }
        onOpenNode={(node) => handleOpenNode(pane.id, node)}
        onToggleExpand={(folderPath) =>
          updatePane(pane.id, (prev) => ({
            ...prev,
            expandedFolders: prev.expandedFolders.includes(folderPath)
              ? prev.expandedFolders.filter((x) => x !== folderPath)
              : [...prev.expandedFolders, folderPath],
          }))
        }
        onSortChange={(field: SortField) =>
          updatePane(pane.id, (prev) => ({
            ...prev,
            sortField: field,
            sortDir: prev.sortField === field && prev.sortDir === 'asc' ? 'desc' : 'asc',
          }))
        }
        onFilterChange={(text) => updatePane(pane.id, (prev) => ({ ...prev, filterText: text }))}
        onCloseFilter={() => updatePane(pane.id, (prev) => ({ ...prev, showFilter: false }))}
        onRenameCommit={handleRenameCommit}
        onRenameCancel={() => updatePane(pane.id, (prev) => ({ ...prev, renamingPath: null }))}
        onContextMenu={(e, targetNode) =>
          setContextMenu({ x: e.clientX, y: e.clientY, paneId: pane.id, targetNode })
        }
        onDropInternal={(targetDir, sourcePaths) => moveOrCopyNodes(sourcePaths, targetDir, 'move')}
        onDropExternalFiles={ingestExternalFiles}
        onEmptyTrash={emptyTrash}
        onRestoreSelected={() => restoreFromTrash(pane.selectedPaths)}
        cutPaths={cutPaths}
        prefs={prefs}
      />
    );
  };

  return (
    <div
      className="relative h-full w-full flex items-center justify-center p-2 sm:p-4 lg:p-5 overflow-hidden bg-[rgb(var(--win-chrome-rgb))]"
      style={
        wallpaperUrl
          ? {
              backgroundImage: `url(${wallpaperUrl})`,
              backgroundSize: 'cover',
              backgroundPosition: 'center',
            }
          : undefined
      }
    >
      {/* Hidden upload input */}
      <input
        ref={uploadInputRef}
        type="file"
        multiple
        className="hidden"
        onChange={(e) => {
          if (e.target.files) {
            ingestExternalFiles(activePane.path, e.target.files);
            e.target.value = '';
          }
        }}
      />

      {/* Main translucent floating desktop window */}
      <div className="fm-window w-full h-full rounded-xl overflow-hidden flex flex-col">
        <Toolbar
          canGoBack={activePane.historyIndex > 0}
          canGoForward={activePane.historyIndex < activePane.history.length - 1}
          canGoUp={parentPath(activePane.path) !== activePane.path}
          onBack={goBack}
          onForward={goForward}
          onUp={goUp}
          onReload={() => pushToast('Refreshed directory', 'info')}
          showSidebar={showSidebar}
          onToggleSidebar={() => setShowSidebar((v) => !v)}
          splitView={activeTab.splitView}
          onToggleSplit={() =>
            setTabs((prev) =>
              prev.map((t) =>
                t.id === activeTabId ? { ...t, splitView: !t.splitView } : t
              )
            )
          }
          viewMode={activePane.viewMode}
          onChangeViewMode={(mode) =>
            updatePane(activePane.id, (p) => ({ ...p, viewMode: mode }))
          }
          showHidden={showHidden}
          onToggleHidden={() => setShowHidden((v) => !v)}
          showFilter={activePane.showFilter}
          onToggleFilter={() =>
            updatePane(activePane.id, (p) => ({ ...p, showFilter: !p.showFilter }))
          }
          showInfoPanel={showInfoPanel}
          onToggleInfoPanel={() => setShowInfoPanel((v) => !v)}
          showTerminal={showTerminal}
          onToggleTerminal={() => setShowTerminal((v) => !v)}
          onNewFolder={() => handleCreateFolder()}
          onUploadClick={() => uploadInputRef.current?.click()}
          onOpenLocalFolder={handleMountLocalFolder}
          onOpenPreferences={() => setShowPrefs(true)}
          gtkSettings={gtkSettings}
          activeTitle={activePane.path}
        />

        <TabBar
          tabs={tabs}
          activeTabId={activeTabId}
          alwaysShowTabs={prefs.alwaysShowTabs}
          hideTabClose={prefs.hideTabClose}
          maxTabChars={prefs.maxTabChars}
          onSelectTab={setActiveTabId}
          onCloseTab={(id) => {
            if (tabs.length <= 1) return;
            const remaining = tabs.filter((t) => t.id !== id);
            setTabs(remaining);
            if (activeTabId === id) {
              setActiveTabId(remaining[remaining.length - 1].id);
            }
          }}
          onNewTab={() => {
            const id = `tab_${Date.now()}`;
            setTabs((prev) => [...prev, makeTab(id, activePane.path, prefs.defaultViewMode)]);
            setActiveTabId(id);
          }}
        />

        {/* Workspace body with drag-resizable panes */}
        <div className="flex-1 flex min-h-0 overflow-hidden">
          {showSidebar && (
            <>
              <Sidebar
                width={sidebarWidth}
                mode={sidebarMode}
                onChangeMode={setSidebarMode}
                activePath={activePane.path}
                onNavigate={(p) => navigatePane(activePane.id, p)}
                localFs={localFs}
                showHidden={showHidden}
                trashCount={trashCount}
                devices={devices}
                prefs={prefs}
                onToggleDeviceMount={handleToggleDeviceMount}
                onPingDevice={handlePingDevice}
                onDropFilesOnPath={(targetPath, sourcePaths) =>
                  moveOrCopyNodes(sourcePaths, targetPath, 'move')
                }
                onDropFilesOnDevice={sendToKdeDevice}
              />
              <ResizeHandle
                orientation="vertical"
                title="Resize sidebar (double-click to reset)"
                onDragStart={() => {
                  dragBaseRef.current.sidebar = sidebarWidth;
                }}
                onDrag={(delta) =>
                  setSidebarWidth(Math.max(160, Math.min(460, dragBaseRef.current.sidebar + delta)))
                }
                onReset={() => setSidebarWidth(232)}
              />
            </>
          )}

          {/* Central panes + collapsible resizable terminal */}
          <div className="flex-1 flex flex-col min-w-0 min-h-0">
            <div ref={splitContainerRef} className="flex-1 flex min-h-0 overflow-hidden">
              {activeTab.splitView ? (
                <>
                  <div
                    className="flex min-w-[160px] min-h-0"
                    style={{ flexBasis: `${splitRatio * 100}%`, flexGrow: 0, flexShrink: 0 }}
                  >
                    {renderPane(activeTab.left)}
                  </div>
                  <ResizeHandle
                    orientation="vertical"
                    title="Resize split panes (double-click to reset)"
                    onDragStart={() => {
                      dragBaseRef.current.split = splitRatio;
                      dragBaseRef.current.splitW =
                        splitContainerRef.current?.getBoundingClientRect().width || 800;
                    }}
                    onDrag={(delta) => {
                      const ratio = dragBaseRef.current.split + delta / dragBaseRef.current.splitW;
                      setSplitRatio(Math.max(0.2, Math.min(0.8, ratio)));
                    }}
                    onReset={() => setSplitRatio(0.5)}
                  />
                  <div className="flex flex-1 min-w-[160px] min-h-0">
                    {renderPane(activeTab.right)}
                  </div>
                </>
              ) : (
                renderPane(activeTab.left)
              )}
            </div>

            {showTerminal && (
              <>
                <ResizeHandle
                  orientation="horizontal"
                  title="Resize terminal (double-click to reset)"
                  onDragStart={() => {
                    dragBaseRef.current.terminal = terminalHeight;
                  }}
                  onDrag={(delta) =>
                    setTerminalHeight(
                      Math.max(110, Math.min(480, dragBaseRef.current.terminal - delta))
                    )
                  }
                  onReset={() => setTerminalHeight(184)}
                />
                <TerminalDrawer
                  height={terminalHeight}
                  cwd={activePane.path}
                  fsMap={activeFsMap}
                  devices={devices}
                  gtkSettings={gtkSettings}
                  showHidden={showHidden}
                  onClose={() => setShowTerminal(false)}
                  onNavigate={(p) => navigatePane(activePane.id, p)}
                  onMkdir={(p) => handleCreateFolder(p)}
                  onTouch={(p, c) => handleCreateFile(p, c)}
                  onRemove={(p) => moveNodesToTrash([p])}
                  onPingDevice={handlePingDevice}
                  onSendFileToDevice={(devId, filePath) => sendToKdeDevice(devId, [filePath])}
                />
              </>
            )}
          </div>

          {showInfoPanel && (
            <>
              <ResizeHandle
                orientation="vertical"
                title="Resize info panel (double-click to reset)"
                onDragStart={() => {
                  dragBaseRef.current.info = infoPanelWidth;
                }}
                onDrag={(delta) =>
                  setInfoPanelWidth(
                    Math.max(200, Math.min(480, dragBaseRef.current.info - delta))
                  )
                }
                onReset={() => setInfoPanelWidth(272)}
              />
              <InfoPanel
                width={infoPanelWidth}
                selectedNodes={selectedNodes}
                currentPath={activePane.path}
                fsMap={activeFsMap}
                devices={devices}
                onClose={() => setShowInfoPanel(false)}
                onOpenNode={(n) => handleOpenNode(activePane.id, n)}
                onDownloadNode={triggerNodeDownload}
                onTrashSelected={() => moveNodesToTrash(activePane.selectedPaths)}
                onSendToDevice={sendToKdeDevice}
                onPingDevice={handlePingDevice}
              />
            </>
          )}
        </div>

        {/* Clean status bar */}
        <footer className="fm-chrome flex items-center justify-between gap-4 px-3 h-6.5 border-t border-[var(--win-border)] text-[11px] text-[var(--win-fg-muted)] shrink-0 select-none">
          <div className="flex items-center gap-2 min-w-0 truncate">
            <span className="font-mono-tabular">
              {activeDirItems.length} {activeDirItems.length === 1 ? 'item' : 'items'}
            </span>
            {selectedNodes.length > 0 && (
              <>
                <span aria-hidden="true">·</span>
                <span className="text-[var(--win-fg)] font-mono-tabular">
                  {selectedNodes.length} selected
                  {selectedBytes > 0 ? ` (${formatBytes(selectedBytes, prefs.siUnits)})` : ''}
                </span>
              </>
            )}
            {undoStack.length > 0 && (
              <>
                <span aria-hidden="true">·</span>
                <button
                  type="button"
                  onClick={handleUndo}
                  className="hover:text-[var(--win-fg)] cursor-pointer"
                >
                  Undo
                </button>
              </>
            )}
          </div>
          <div className="flex items-center gap-2 shrink-0 font-mono-tabular">
            <span>BG {Math.round(opacity * 100)}%</span>
          </div>
        </footer>
      </div>

      {/* Context Menu */}
      {contextMenu && (
        <ContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          targetNode={contextMenu.targetNode}
          currentPath={
            contextMenu.paneId === 'left' ? activeTab.left.path : activeTab.right.path
          }
          hasClipboard={Boolean(clipboard)}
          devices={devices}
          onClose={() => setContextMenu(null)}
          onOpen={() => {
            if (contextMenu.targetNode) {
              handleOpenNode(contextMenu.paneId, contextMenu.targetNode);
            }
          }}
          onOpenInNewTab={() => {
            if (contextMenu.targetNode?.kind === 'folder') {
              const id = `tab_${Date.now()}`;
              setTabs((prev) => [...prev, makeTab(id, contextMenu.targetNode!.path, prefs.defaultViewMode)]);
              setActiveTabId(id);
            }
          }}
          onRename={() => {
            if (contextMenu.targetNode) {
              updatePane(contextMenu.paneId, (p) => ({
                ...p,
                renamingPath: contextMenu.targetNode!.path,
              }));
            }
          }}
          onCut={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            setClipboard({ mode: 'cut', paths: pane.selectedPaths });
            pushToast(`Cut ${pane.selectedPaths.length} item(s)`, 'info');
          }}
          onCopy={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            setClipboard({ mode: 'copy', paths: pane.selectedPaths });
            pushToast(`Copied ${pane.selectedPaths.length} item(s)`, 'info');
          }}
          onPaste={() => {
            if (!clipboard) return;
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            moveOrCopyNodes(
              clipboard.paths,
              pane.path,
              clipboard.mode === 'cut' ? 'move' : 'copy'
            );
            if (clipboard.mode === 'cut') setClipboard(null);
          }}
          onCopyPath={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            const p = contextMenu.targetNode?.path ?? pane.path;
            navigator.clipboard?.writeText(p).catch(() => {});
            pushToast(`Copied path: ${p}`, 'info');
          }}
          onDownload={() => {
            if (contextMenu.targetNode) triggerNodeDownload(contextMenu.targetNode);
          }}
          onSendToDevice={(deviceId) => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            sendToKdeDevice(deviceId, pane.selectedPaths);
          }}
          onTrash={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            moveNodesToTrash(pane.selectedPaths);
          }}
          onRestore={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            restoreFromTrash(pane.selectedPaths);
          }}
          onDeletePermanent={() => {
            const pane = contextMenu.paneId === 'left' ? activeTab.left : activeTab.right;
            deletePermanent(pane.selectedPaths);
          }}
          onNewFolder={() => handleCreateFolder()}
          onNewFile={() => handleCreateFile()}
          onProperties={() => {
            if (contextMenu.targetNode) setPropertiesNodePath(contextMenu.targetNode.path);
          }}
        />
      )}

      {/* Modals */}
      {showPrefs && (
        <PreferencesModal
          prefs={prefs}
          onUpdatePrefs={(patch) => setPrefs((prev) => ({ ...prev, ...patch }))}
          currentPath={activePane.path}
          themeMode={themeMode}
          onChangeThemeMode={setThemeMode}
          wallpaperMode={wallpaperMode}
          onChangeWallpaperMode={setWallpaperMode}
          opacity={opacity}
          onOpacityChange={setOpacity}
          blurPx={blurPx}
          onBlurChange={setBlurPx}
          dirsFirst={dirsFirst}
          onToggleDirsFirst={() => setDirsFirst((v) => !v)}
          gtkSettings={gtkSettings}
          activePalette={activePalette}
          onApplyGtkConfig={(rawIni, rawCss) => {
            const parsed = parseGtkIni(rawIni, rawCss);
            setGtkSettings(parsed);
            // Keep ~/.config/gtk-4.0/{settings.ini,gtk.css} in sync inside the VFS
            setLocalFs((prev) => {
              const next = { ...prev };
              const iniPath = '/home/user/.config/gtk-4.0/settings.ini';
              if (next[iniPath]) {
                next[iniPath] = {
                  ...next[iniPath],
                  content: rawIni,
                  size: new Blob([rawIni]).size,
                  modified: Date.now(),
                };
              }
              const cssPath = '/home/user/.config/gtk-4.0/gtk.css';
              if (next[cssPath]) {
                next[cssPath] = {
                  ...next[cssPath],
                  content: rawCss,
                  size: new Blob([rawCss]).size,
                  modified: Date.now(),
                };
              }
              return next;
            });
            pushToast(`Applied GTK theme "${parsed.themeName}"`, 'success');
          }}
          onClose={() => setShowPrefs(false)}
        />
      )}

      {viewerNode && (
        <FileViewerModal
          node={viewerNode}
          onSaveContent={(filePath, content) => {
            mutateFsAt(filePath, (map) => {
              if (!map[filePath]) return map;
              map[filePath] = {
                ...map[filePath],
                content,
                size: new Blob([content]).size,
                modified: Date.now(),
              };
              return map;
            });
            if (filePath.endsWith('gtk-4.0/settings.ini') || filePath.endsWith('gtk-3.0/settings.ini')) {
              setGtkSettings((prev) => parseGtkIni(content, prev.rawCss));
            } else if (filePath.endsWith('gtk-4.0/gtk.css') || filePath.endsWith('gtk-3.0/gtk.css')) {
              setGtkSettings((prev) => parseGtkIni(prev.rawIni, content));
            }
            pushToast(`Saved ${basename(filePath)}`, 'success');
          }}
          onClose={() => setViewerNodePath(null)}
        />
      )}

      {propertiesNode && (
        <PropertiesModal
          node={propertiesNode}
          fsMap={getFsForPath(propertiesNode.path)}
          onUpdatePermissions={(filePath, perms) => {
            mutateFsAt(filePath, (map) => {
              if (!map[filePath]) return map;
              map[filePath] = { ...map[filePath], permissions: perms };
              return map;
            });
          }}
          onClose={() => setPropertiesNodePath(null)}
        />
      )}

      <TransferToasts
        transfers={transfers}
        toasts={toasts}
        onDismissToast={(id) => setToasts((prev) => prev.filter((x) => x.id !== id))}
        onDismissTransfer={(id) => setTransfers((prev) => prev.filter((x) => x.id !== id))}
      />
    </div>
  );
}
