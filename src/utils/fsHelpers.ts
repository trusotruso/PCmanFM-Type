import type { FsMimeCategory, FsNode, SortDir, SortField } from '../types/fs';

export const TRASH_PATH = 'trash:///';

export function isKdePath(p: string): boolean {
  return p.startsWith('kdeconnect://');
}

export function isTrashPath(p: string): boolean {
  return p === TRASH_PATH || p.startsWith(TRASH_PATH);
}

export function getKdeDeviceRoot(p: string): string | null {
  if (!isKdePath(p)) return null;
  const rest = p.slice('kdeconnect://'.length);
  const slash = rest.indexOf('/');
  const id = slash === -1 ? rest : rest.slice(0, slash);
  return `kdeconnect://${id}`;
}

export function normalizePath(raw: string): string {
  if (!raw || raw.trim() === '') return '/home/user';
  const trimmed = raw.trim();
  if (trimmed === TRASH_PATH || trimmed === 'trash:' || trimmed === 'Trash') {
    return TRASH_PATH;
  }
  if (trimmed.startsWith('kdeconnect://')) {
    const rest = trimmed.slice('kdeconnect://'.length);
    const parts = rest.split('/').filter(Boolean);
    if (parts.length === 0) return '/home/user';
    const [deviceId, ...segs] = parts;
    const resolved: string[] = [];
    for (const seg of segs) {
      if (seg === '.' || seg === '') continue;
      if (seg === '..') resolved.pop();
      else resolved.push(seg);
    }
    return resolved.length > 0
      ? `kdeconnect://${deviceId}/${resolved.join('/')}`
      : `kdeconnect://${deviceId}`;
  }

  let path = trimmed;
  if (path === '~') path = '/home/user';
  else if (path.startsWith('~/')) path = '/home/user/' + path.slice(2);
  if (!path.startsWith('/')) path = '/' + path;

  const resolved: string[] = [];
  for (const seg of path.split('/')) {
    if (seg === '' || seg === '.') continue;
    if (seg === '..') resolved.pop();
    else resolved.push(seg);
  }
  return '/' + resolved.join('/');
}

export function parentPath(p: string): string {
  const norm = normalizePath(p);
  if (isTrashPath(norm)) return TRASH_PATH;
  if (isKdePath(norm)) {
    const root = getKdeDeviceRoot(norm)!;
    if (norm === root) return norm;
    const idx = norm.lastIndexOf('/');
    const parent = norm.slice(0, idx);
    return parent.length < root.length ? root : parent;
  }
  if (norm === '/') return '/';
  const idx = norm.lastIndexOf('/');
  return idx <= 0 ? '/' : norm.slice(0, idx);
}

export function joinPath(base: string, name: string): string {
  const cleanName = name.replace(/^\/+|\/+$/g, '');
  if (isTrashPath(base)) return `${TRASH_PATH}${cleanName}`;
  if (isKdePath(base)) {
    const norm = normalizePath(base);
    return `${norm}/${cleanName}`;
  }
  const norm = normalizePath(base);
  return norm === '/' ? `/${cleanName}` : `${norm}/${cleanName}`;
}

export function basename(p: string): string {
  if (isTrashPath(p) && p === TRASH_PATH) return 'Trash';
  if (isKdePath(p)) {
    const root = getKdeDeviceRoot(p)!;
    if (p === root) return p.slice('kdeconnect://'.length);
  }
  if (p === '/') return '/';
  const idx = p.lastIndexOf('/');
  return idx === -1 ? p : p.slice(idx + 1);
}

export function getExtension(name: string): string {
  if (name.startsWith('.') && name.indexOf('.', 1) === -1) return '';
  const idx = name.lastIndexOf('.');
  if (idx <= 0) return '';
  return name.slice(idx + 1).toLowerCase();
}

export function detectMimeCategory(name: string, kind: 'folder' | 'file'): FsMimeCategory {
  if (kind === 'folder') return 'folder';
  const ext = getExtension(name);
  if (ext === 'blood') return 'blood';
  if (['md', 'markdown', 'rst'].includes(ext)) return 'markdown';
  if (['ini', 'conf', 'cfg', 'toml', 'yaml', 'yml', 'env', 'desktop', 'service'].includes(ext) || name.startsWith('.')) {
    return 'config';
  }
  if (['ts', 'tsx', 'js', 'jsx', 'rs', 'c', 'h', 'cpp', 'py', 'sh', 'bash', 'zsh', 'go', 'json', 'css', 'html', 'xml', 'sql'].includes(ext)) {
    return 'code';
  }
  if (['png', 'jpg', 'jpeg', 'webp', 'gif', 'svg', 'bmp', 'avif'].includes(ext)) return 'image';
  if (['mp3', 'flac', 'ogg', 'wav', 'm4a', 'opus'].includes(ext)) return 'audio';
  if (['mp4', 'mkv', 'webm', 'mov', 'avi'].includes(ext)) return 'video';
  if (['zip', 'tar', 'gz', 'xz', 'bz2', '7z', 'rar', 'zst'].includes(ext)) return 'archive';
  if (ext === 'pdf') return 'pdf';
  if (['txt', 'log', 'csv', 'license', 'readme'].includes(ext) || name.toUpperCase() === 'README' || name.toUpperCase() === 'LICENSE') {
    return 'text';
  }
  return 'binary';
}

export function formatBytes(bytes: number, siUnits = false): string {
  if (bytes === 0) return '0 B';
  const k = siUnits ? 1000 : 1024;
  const units = siUnits ? ['B', 'KB', 'MB', 'GB', 'TB'] : ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(k)));
  const val = bytes / Math.pow(k, i);
  return i === 0 ? `${bytes} B` : `${val.toFixed(val >= 100 ? 0 : 1)} ${units[i]}`;
}

export function formatDate(epochMs: number, isoDateOnly = false): string {
  const d = new Date(epochMs);
  const year = d.getFullYear();
  const mon = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  if (isoDateOnly) return `${year}-${mon}-${day}`;
  const hr = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  return `${year}-${mon}-${day} ${hr}:${min}`;
}

export function mimeLabel(node: FsNode): string {
  if (node.kind === 'folder') return 'Folder';
  const ext = getExtension(node.name).toUpperCase();
  switch (node.mime) {
    case 'blood':
      return 'Blood source';
    case 'code':
      return ext ? `${ext} source` : 'Source file';
    case 'markdown':
      return 'Markdown document';
    case 'config':
      return ext ? `${ext} config` : 'Configuration file';
    case 'image':
      return ext ? `${ext} image` : 'Image';
    case 'audio':
      return ext ? `${ext} audio` : 'Audio';
    case 'video':
      return ext ? `${ext} video` : 'Video';
    case 'archive':
      return ext ? `${ext} archive` : 'Archive';
    case 'pdf':
      return 'PDF document';
    case 'text':
      return 'Plain text';
    default:
      return ext ? `${ext} file` : 'Binary file';
  }
}

export function sortNodes(
  nodes: FsNode[],
  sortField: SortField,
  sortDir: SortDir,
  dirsFirst: boolean
): FsNode[] {
  const mult = sortDir === 'asc' ? 1 : -1;
  return [...nodes].sort((a, b) => {
    if (dirsFirst && a.kind !== b.kind) {
      return a.kind === 'folder' ? -1 : 1;
    }
    let cmp = 0;
    switch (sortField) {
      case 'name':
        cmp = a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });
        break;
      case 'size':
        cmp = a.size - b.size;
        break;
      case 'modified':
        cmp = a.modified - b.modified;
        break;
      case 'type':
        cmp = mimeLabel(a).localeCompare(mimeLabel(b));
        if (cmp === 0) cmp = a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' });
        break;
    }
    return cmp * mult;
  });
}

export function getChildrenOf(
  fs: Record<string, FsNode>,
  dirPath: string,
  showHidden: boolean,
  filterText = ''
): FsNode[] {
  const norm = normalizePath(dirPath);
  const needle = filterText.trim().toLowerCase();
  return Object.values(fs).filter((node) => {
    if (node.parentPath !== norm) return false;
    if (!showHidden && (node.hidden || node.name.startsWith('.'))) return false;
    if (needle && !node.name.toLowerCase().includes(needle)) return false;
    return true;
  });
}

export function computeFolderStats(fs: Record<string, FsNode>, folderPath: string): { items: number; totalBytes: number } {
  const prefix = folderPath === '/' ? '/' : folderPath + '/';
  let items = 0;
  let totalBytes = 0;
  for (const node of Object.values(fs)) {
    if (node.parentPath === folderPath) items++;
    if (node.path.startsWith(prefix) && node.kind === 'file') {
      totalBytes += node.size;
    }
  }
  return { items, totalBytes };
}

/**
 * Windows Explorer-style type-ahead jump matcher.
 * - Pressing a single key repeatedly cycles forward through items starting with that letter.
 * - Typing multiple keys quickly matches a multi-character prefix.
 * - Never triggers search mode.
 */
export interface TypeAheadResult {
  matchedPath: string | null;
  nextPrefix: string;
  lastTime: number;
}

export function resolveTypeAheadJump(
  key: string,
  visibleNodes: FsNode[],
  currentSelectedPath: string | null,
  prevPrefix: string,
  prevTime: number,
  nowMs: number,
  resetMs = 800
): TypeAheadResult {
  if (visibleNodes.length === 0) {
    return { matchedPath: null, nextPrefix: '', lastTime: nowMs };
  }

  const lowerKey = key.toLowerCase();
  const expired = nowMs - prevTime > resetMs;
  const isRepeatSingle = !expired && prevPrefix === lowerKey && lowerKey.length === 1;

  const prefix = expired || isRepeatSingle ? lowerKey : prevPrefix + lowerKey;
  const currentIdx = currentSelectedPath
    ? visibleNodes.findIndex((n) => n.path === currentSelectedPath)
    : -1;

  const searchWrap = (needle: string, startIdx: number): FsNode | null => {
    for (let offset = 0; offset < visibleNodes.length; offset++) {
      const idx = (startIdx + offset) % visibleNodes.length;
      if (visibleNodes[idx].name.toLowerCase().startsWith(needle)) {
        return visibleNodes[idx];
      }
    }
    return null;
  };

  if (isRepeatSingle) {
    const start = currentIdx === -1 ? 0 : (currentIdx + 1) % visibleNodes.length;
    const hit = searchWrap(lowerKey, start);
    return {
      matchedPath: hit ? hit.path : null,
      nextPrefix: lowerKey,
      lastTime: nowMs,
    };
  }

  const hit = searchWrap(prefix, 0);
  if (hit) {
    return { matchedPath: hit.path, nextPrefix: prefix, lastTime: nowMs };
  }

  // Fallback: start fresh jump on the newest key alone
  if (prefix.length > 1) {
    const start = currentIdx === -1 ? 0 : (currentIdx + 1) % visibleNodes.length;
    const fallback = searchWrap(lowerKey, start);
    return {
      matchedPath: fallback ? fallback.path : null,
      nextPrefix: fallback ? lowerKey : '',
      lastTime: nowMs,
    };
  }

  return { matchedPath: null, nextPrefix: '', lastTime: nowMs };
}

export function triggerNodeDownload(node: FsNode): void {
  if (node.kind !== 'file') return;
  const a = document.createElement('a');
  if (node.imageUrl) {
    a.href = node.imageUrl;
  } else {
    const blob = new Blob([node.content ?? ''], { type: 'text/plain;charset=utf-8' });
    a.href = URL.createObjectURL(blob);
    setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  }
  a.download = node.name;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
}

export function updatePermissionBit(perms: string, index: number, char: string): string {
  const arr = perms.split('');
  arr[index] = arr[index] === '-' ? char : '-';
  return arr.join('');
}

export function isTextEditable(node: FsNode): boolean {
  return ['text', 'code', 'markdown', 'config', 'blood'].includes(node.mime);
}

export function getBreadcrumbSegments(p: string): { label: string; path: string }[] {
  if (isTrashPath(p)) {
    return [{ label: 'Trash', path: TRASH_PATH }];
  }
  if (isKdePath(p)) {
    const root = getKdeDeviceRoot(p)!;
    const deviceId = root.slice('kdeconnect://'.length);
    const rest = p.slice(root.length).split('/').filter(Boolean);
    const segs = [{ label: deviceId, path: root }];
    let acc = root;
    for (const part of rest) {
      acc += '/' + part;
      segs.push({ label: part, path: acc });
    }
    return segs;
  }
  if (p === '/') {
    return [{ label: '/', path: '/' }];
  }
  const parts = p.split('/').filter(Boolean);
  const segs = [{ label: '/', path: '/' }];
  let acc = '';
  for (const part of parts) {
    acc += '/' + part;
    segs.push({ label: part, path: acc });
  }
  return segs;
}
