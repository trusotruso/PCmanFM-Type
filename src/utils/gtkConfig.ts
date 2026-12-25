import type { GtkSettings } from '../types/fs';

export const DEFAULT_GTK_INI = `[Settings]
gtk-theme-name=Adwaita
gtk-application-prefer-dark-theme=auto
gtk-font-name=system-ui 13
gtk-icon-theme-name=Papirus
gtk-cursor-theme-name=Bibata-Modern-Classic
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_ICONS
gtk-xft-antialias=1
gtk-decoration-layout=icon:minimize,maximize,close
`;

export function parseGtkIni(raw: string): GtkSettings {
  const map: Record<string, string> = {};
  for (const rawLine of raw.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith(';') || line.startsWith('[')) {
      continue;
    }
    const eq = line.indexOf('=');
    if (eq === -1) continue;
    const key = line.slice(0, eq).trim().toLowerCase();
    const val = line.slice(eq + 1).trim();
    map[key] = val;
  }

  const themeName = map['gtk-theme-name'] || 'Adwaita';
  const darkRaw = (map['gtk-application-prefer-dark-theme'] || 'auto').toLowerCase();
  let preferDarkTheme: boolean | null = null;
  if (darkRaw === '1' || darkRaw === 'true' || darkRaw === 'yes') {
    preferDarkTheme = true;
  } else if (darkRaw === '0' || darkRaw === 'false' || darkRaw === 'no') {
    preferDarkTheme = false;
  } else if (themeName.toLowerCase().includes('dark')) {
    preferDarkTheme = true;
  }

  const fontRaw = map['gtk-font-name'] || 'system-ui 13';
  const sizeMatch = fontRaw.match(/(\d+(?:\.\d+)?)\s*$/);
  const parsedSize = sizeMatch ? Math.min(16, Math.max(11, Math.round(parseFloat(sizeMatch[1])))) : 13;
  const fontName = sizeMatch ? fontRaw.slice(0, sizeMatch.index).trim() || 'system-ui' : fontRaw;

  const animRaw = (map['gtk-enable-animations'] || 'true').toLowerCase();
  const enableAnimations = !(animRaw === '0' || animRaw === 'false' || animRaw === 'no');

  const tbRaw = (map['gtk-toolbar-style'] || 'icons').toLowerCase();
  let toolbarStyle: GtkSettings['toolbarStyle'] = 'icons';
  if (tbRaw.includes('both')) toolbarStyle = 'both-horiz';
  else if (tbRaw === 'text' || tbRaw.includes('gtk_toolbar_text')) toolbarStyle = 'text';

  const compactDensity =
    (map['gtk-compact-mode'] || '').toLowerCase() === 'true' ||
    themeName.toLowerCase().includes('compact');

  // Theme-matched accent colors modeled after common Linux GTK themes
  const lowerTheme = themeName.toLowerCase();
  let accentColor = '';
  if (lowerTheme.includes('adwaita')) accentColor = '#3584e4';
  else if (lowerTheme.includes('breeze')) accentColor = '#3daee9';
  else if (lowerTheme.includes('nord')) accentColor = '#5e81ac';
  else if (lowerTheme.includes('gruvbox')) accentColor = '#d79921';
  else if (lowerTheme.includes('catppuccin')) accentColor = '#89b4fa';
  else if (lowerTheme.includes('mint') || lowerTheme.includes('yaru')) accentColor = '#e95420';
  else if (lowerTheme.includes('dracula')) accentColor = '#bd93f9';
  else if (map['gtk-accent-color']) accentColor = map['gtk-accent-color'];

  return {
    themeName,
    preferDarkTheme,
    fontName,
    fontSizePx: parsedSize,
    iconThemeName: map['gtk-icon-theme-name'] || 'Papirus',
    cursorThemeName: map['gtk-cursor-theme-name'] || 'default',
    enableAnimations,
    toolbarStyle,
    compactDensity,
    accentColor,
    rawIni: raw,
  };
}

export function serializeGtkFontFamily(fontName: string): string {
  const clean = fontName.replace(/['"]/g, '').trim();
  if (!clean || clean.toLowerCase() === 'system-ui') {
    return 'ui-sans-serif, system-ui, -apple-system, "Cantarell", "Noto Sans", "Ubuntu", sans-serif';
  }
  return `"${clean}", ui-sans-serif, system-ui, -apple-system, "Cantarell", "Noto Sans", sans-serif`;
}
