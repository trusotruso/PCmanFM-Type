export type FsNodeKind = 'folder' | 'file';

export type FsMimeCategory =
  | 'folder'
  | 'text'
  | 'code'
  | 'markdown'
  | 'config'
  | 'image'
  | 'audio'
  | 'video'
  | 'archive'
  | 'pdf'
  | 'binary'
  | 'blood';

export interface FsNode {
  id: string;
  name: string;
  path: string;
  parentPath: string;
  kind: FsNodeKind;
  size: number;
  modified: number; // epoch ms
  permissions: string; // e.g. 'drwxr-xr-x' or '-rw-r--r--'
  owner: string;
  group: string;
  hidden?: boolean;
  mime: FsMimeCategory;
  content?: string; // text content for text/code/config files
  imageUrl?: string; // data URL or bundled asset path for images
  imageDimensions?: string;
  trashOrigin?: string; // original path before moving to Trash
  isSymlink?: boolean;
  symlinkTarget?: string;
  readOnly?: boolean;
}

export type ViewMode = 'icons' | 'compact' | 'details';
export type SortField = 'name' | 'size' | 'modified' | 'type';
export type SortDir = 'asc' | 'desc';
export type SidebarMode = 'places' | 'tree';
export type ThemeMode = 'system' | 'light' | 'dark';
export type WallpaperMode = 'system' | 'dark' | 'light' | 'solid';

export interface PaneState {
  id: 'left' | 'right';
  path: string;
  history: string[];
  historyIndex: number;
  viewMode: ViewMode;
  sortField: SortField;
  sortDir: SortDir;
  selectedPaths: string[];
  anchorPath: string | null;
  filterText: string;
  showFilter: boolean;
  expandedFolders: string[];
  editingPath: boolean;
  renamingPath: string | null;
}

export interface TabState {
  id: string;
  splitView: boolean;
  activePaneId: 'left' | 'right';
  left: PaneState;
  right: PaneState;
}

export interface ClipboardState {
  mode: 'copy' | 'cut';
  paths: string[];
}

export interface KdeDevice {
  id: string;
  name: string;
  type: 'phone' | 'laptop' | 'tablet' | 'handheld';
  online: boolean;
  paired: boolean;
  mounted: boolean;
  battery: number;
  charging: boolean;
  ip: string;
  mountPath: string; // e.g. 'kdeconnect://pixel9'
  lastSeen: string;
  reachableVia: string;
}

export interface TransferItem {
  id: string;
  fileName: string;
  direction: 'send' | 'receive' | 'upload';
  deviceName: string;
  progress: number; // 0..100
  status: 'active' | 'done' | 'error' | 'cancelled';
  sizeBytes: number;
  error?: string;
}

export interface ToastMessage {
  id: string;
  message: string;
  tone: 'info' | 'success' | 'warning' | 'error';
}

export interface GtkPalette {
  bgRgb: string;
  surfaceRgb: string;
  sidebarRgb: string;
  chromeRgb: string;
  terminalRgb: string;
  fg: string;
  fgMuted: string;
  border: string;
  borderStrong: string;
  hover: string;
  accent: string;
  accentHover: string;
  accentFg: string;
}

export interface GtkSettings {
  themeName: string;
  preferDarkTheme: boolean | null; // null = follow OS prefers-color-scheme
  fontName: string;
  fontSizePx: number;
  iconThemeName: string;
  cursorThemeName: string;
  enableAnimations: boolean;
  toolbarStyle: 'icons' | 'both-horiz' | 'text';
  compactDensity: boolean;
  accentColor: string;
  definedColors: Record<string, string>;
  rawIni: string;
  rawCss: string;
}

export interface UndoEntry {
  label: string;
  snapshot: Record<string, FsNode>;
  deviceSnapshots: Record<string, Record<string, FsNode>>;
}

export interface RealMountInfo {
  name: string;
  mountPath: string; // 'local://' + id
  fileCount: number;
  handle: FileSystemDirectoryHandle;
}

export interface PcmanfmPrefs {
  // General (upstream `pref.glade` General tab)
  singleClick: boolean;
  confirmDelete: boolean;
  useTrash: boolean;
  bmOpenMethod: 'current-tab' | 'new-tab' | 'new-window';
  defaultDropAction: 'ask' | 'copy' | 'move';
  focusPrevious: boolean;
  defaultViewMode: ViewMode;
  // Navigation (TypeR)
  typeAheadEnabled: boolean;
  typeAheadTimeoutMs: number;

  // Display (upstream `pref.glade` Display tab)
  iconSizeBig: number;
  iconSizeSmall: number;
  iconSizeSidePane: number;
  showThumbnails: boolean;
  siUnits: boolean;
  isoDateFormat: boolean;
  hideBackupFiles: boolean;
  shadowHidden: boolean;

  // Layout (upstream `pref.glade` Layout tab)
  hideTabClose: boolean;
  alwaysShowTabs: boolean;
  maxTabChars: number;
  hideEmptyExpanders: boolean;
  placesShowHome: boolean;
  placesShowDesktop: boolean;
  placesShowTrash: boolean;
  placesShowRoot: boolean;
  placesShowProjects: boolean;
  placesShowKdeConnect: boolean;

  // Volume Management (upstream `pref.glade` Volume Management tab)
  mountOnStartup: boolean;
  mountRemovable: boolean;
  autorun: boolean;
  mediaInNewTab: boolean;
  closeOnUnmount: boolean;
  kdeAutoMount: boolean;
  kdeNotifyTransfers: boolean;

  // Advanced (upstream `pref.glade` Advanced tab)
  terminalCmd: string;
  suCmd: string;
  formatCmd: string;
  archiverCmd: string;
  customHomePath: string;
  deferContentType: boolean;
  userTemplatesOnly: boolean;

  // Modules (upstream `pref.glade` Modules tab)
  modulesBlacklist: string[];
  modulesWhitelist: string[];
}

export const DEFAULT_PCMANFM_PREFS: PcmanfmPrefs = {
  singleClick: false,
  confirmDelete: true,
  useTrash: true,
  bmOpenMethod: 'current-tab',
  defaultDropAction: 'move',
  focusPrevious: true,
  defaultViewMode: 'details',
  typeAheadEnabled: true,
  typeAheadTimeoutMs: 800,

  iconSizeBig: 48,
  iconSizeSmall: 20,
  iconSizeSidePane: 16,
  showThumbnails: true,
  siUnits: false,
  isoDateFormat: true,
  hideBackupFiles: true,
  shadowHidden: true,

  hideTabClose: false,
  alwaysShowTabs: true,
  maxTabChars: 32,
  hideEmptyExpanders: false,
  placesShowHome: true,
  placesShowDesktop: true,
  placesShowTrash: true,
  placesShowRoot: true,
  placesShowProjects: true,
  placesShowKdeConnect: true,

  mountOnStartup: true,
  mountRemovable: true,
  autorun: true,
  mediaInNewTab: false,
  closeOnUnmount: true,
  kdeAutoMount: true,
  kdeNotifyTransfers: true,

  terminalCmd: 'x-terminal-emulator %s',
  suCmd: 'pkexec %s',
  formatCmd: '',
  archiverCmd: 'file-roller',
  customHomePath: '',
  deferContentType: false,
  userTemplatesOnly: false,

  modulesBlacklist: [],
  modulesWhitelist: [],
};
