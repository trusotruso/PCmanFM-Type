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
  rawIni: string;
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
