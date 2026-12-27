import type { GtkPalette, GtkSettings } from '../types/fs';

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

export const DEFAULT_GTK_CSS = `/* Optional overrides from ~/.config/gtk-4.0/gtk.css
 * Paste your system @define-color rules here or pick a GTK theme preset.
 */
/* Example (uncomment to override the active GTK theme palette):
@define-color accent_bg_color #3584e4;
@define-color window_bg_color #242424;
@define-color view_bg_color #1e1e1e;
@define-color headerbar_bg_color #303030;
@define-color sidebar_bg_color #2a2a2a;
@define-color window_fg_color #ffffff;
*/
`;

interface ParsedRgb {
  r: number;
  g: number;
  b: number;
  a: number;
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

function parseCssColorToRgb(raw: string): ParsedRgb | null {
  const s = raw.trim().toLowerCase();
  if (!s) return null;

  const hex3 = s.match(/^#([0-9a-f]{3})$/);
  if (hex3) {
    const h = hex3[1];
    return {
      r: parseInt(h[0] + h[0], 16),
      g: parseInt(h[1] + h[1], 16),
      b: parseInt(h[2] + h[2], 16),
      a: 1,
    };
  }

  const hex6 = s.match(/^#([0-9a-f]{6})([0-9a-f]{2})?$/);
  if (hex6) {
    const h = hex6[1];
    return {
      r: parseInt(h.slice(0, 2), 16),
      g: parseInt(h.slice(2, 4), 16),
      b: parseInt(h.slice(4, 6), 16),
      a: hex6[2] ? parseInt(hex6[2], 16) / 255 : 1,
    };
  }

  const rgbMatch = s.match(
    /^rgba?\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*,\s*([0-9.]+)(?:\s*,\s*([0-9.]+))?\s*\)$/
  );
  if (rgbMatch) {
    return {
      r: clampByte(parseFloat(rgbMatch[1])),
      g: clampByte(parseFloat(rgbMatch[2])),
      b: clampByte(parseFloat(rgbMatch[3])),
      a: rgbMatch[4] !== undefined ? Math.max(0, Math.min(1, parseFloat(rgbMatch[4]))) : 1,
    };
  }

  return null;
}

function rgbTuple(c: ParsedRgb): string {
  return `${c.r}, ${c.g}, ${c.b}`;
}

function rgbHex(c: ParsedRgb): string {
  const h = (v: number) => clampByte(v).toString(16).padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
}

function adjustHex(hex: string, amount: number): string {
  const c = parseCssColorToRgb(hex);
  if (!c) return hex;
  return rgbHex({
    r: c.r + amount,
    g: c.g + amount,
    b: c.b + amount,
    a: 1,
  });
}

function rgbaStr(c: ParsedRgb, alpha: number): string {
  return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
}

/**
 * Parses GTK 3/4 & libadwaita `@define-color name value;` declarations
 * while stripping block comments and resolving `@ref` indirections.
 */
export function parseGtkCss(rawCss: string): Record<string, string> {
  const stripped = rawCss.replace(/\/\*[\s\S]*?\*\//g, '');
  const rawMap: Record<string, string> = {};
  const re = /@define-color\s+([A-Za-z0-9_-]+)\s+([^;]+);/g;
  let match: RegExpExecArray | null;
  while ((match = re.exec(stripped)) !== null) {
    rawMap[match[1].toLowerCase()] = match[2].trim();
  }

  const resolved: Record<string, string> = {};
  const resolveValue = (val: string, depth = 0): string => {
    if (depth > 4) return val;
    if (val.startsWith('@')) {
      const refKey = val.slice(1).trim().toLowerCase();
      if (rawMap[refKey]) return resolveValue(rawMap[refKey], depth + 1);
    }
    return val;
  };

  for (const [k, v] of Object.entries(rawMap)) {
    resolved[k] = resolveValue(v);
  }
  return resolved;
}

const ADWAITA_LIGHT: GtkPalette = {
  bgRgb: '250, 250, 251',
  surfaceRgb: '255, 255, 255',
  sidebarRgb: '235, 235, 237',
  chromeRgb: '235, 235, 237',
  terminalRgb: '30, 30, 30',
  fg: '#1e1e1e',
  fgMuted: '#5e5c64',
  border: 'rgba(30, 30, 30, 0.14)',
  borderStrong: 'rgba(30, 30, 30, 0.24)',
  hover: 'rgba(30, 30, 30, 0.065)',
  accent: '#3584e4',
  accentHover: '#1c71d8',
  accentFg: '#ffffff',
};

const ADWAITA_DARK: GtkPalette = {
  bgRgb: '34, 34, 38',
  surfaceRgb: '29, 29, 32',
  sidebarRgb: '46, 46, 50',
  chromeRgb: '46, 46, 50',
  terminalRgb: '18, 18, 22',
  fg: '#ffffff',
  fgMuted: '#a6a6ae',
  border: 'rgba(255, 255, 255, 0.12)',
  borderStrong: 'rgba(255, 255, 255, 0.22)',
  hover: 'rgba(255, 255, 255, 0.075)',
  accent: '#3584e4',
  accentHover: '#62a0ea',
  accentFg: '#ffffff',
};

const BREEZE_LIGHT: GtkPalette = {
  bgRgb: '239, 240, 241',
  surfaceRgb: '252, 252, 252',
  sidebarRgb: '227, 229, 231',
  chromeRgb: '222, 224, 226',
  terminalRgb: '35, 38, 41',
  fg: '#232629',
  fgMuted: '#616569',
  border: 'rgba(35, 38, 41, 0.16)',
  borderStrong: 'rgba(35, 38, 41, 0.28)',
  hover: 'rgba(61, 174, 233, 0.12)',
  accent: '#3daee9',
  accentHover: '#2980b9',
  accentFg: '#ffffff',
};

const BREEZE_DARK: GtkPalette = {
  bgRgb: '32, 35, 38',
  surfaceRgb: '20, 22, 24',
  sidebarRgb: '39, 43, 47',
  chromeRgb: '49, 54, 59',
  terminalRgb: '16, 18, 20',
  fg: '#fcfcfc',
  fgMuted: '#a1a9b1',
  border: 'rgba(252, 252, 252, 0.13)',
  borderStrong: 'rgba(252, 252, 252, 0.24)',
  hover: 'rgba(61, 174, 233, 0.14)',
  accent: '#3daee9',
  accentHover: '#5cbef0',
  accentFg: '#ffffff',
};

const NORDIC_DARK: GtkPalette = {
  bgRgb: '46, 52, 64',
  surfaceRgb: '59, 66, 82',
  sidebarRgb: '43, 48, 59',
  chromeRgb: '36, 41, 51',
  terminalRgb: '30, 34, 42',
  fg: '#eceff4',
  fgMuted: '#aeb7c7',
  border: 'rgba(216, 222, 233, 0.12)',
  borderStrong: 'rgba(216, 222, 233, 0.22)',
  hover: 'rgba(136, 192, 208, 0.11)',
  accent: '#88c0d0',
  accentHover: '#8fbcbb',
  accentFg: '#2e3440',
};

const GRUVBOX_DARK: GtkPalette = {
  bgRgb: '40, 40, 40',
  surfaceRgb: '29, 32, 33',
  sidebarRgb: '50, 48, 47',
  chromeRgb: '60, 56, 54',
  terminalRgb: '23, 25, 26',
  fg: '#ebdbb2',
  fgMuted: '#a89984',
  border: 'rgba(235, 219, 178, 0.13)',
  borderStrong: 'rgba(235, 219, 178, 0.24)',
  hover: 'rgba(215, 153, 33, 0.12)',
  accent: '#d79921',
  accentHover: '#fabd2f',
  accentFg: '#1d2021',
};

const CATPPUCCIN_MOCHA: GtkPalette = {
  bgRgb: '30, 30, 46',
  surfaceRgb: '24, 24, 37',
  sidebarRgb: '36, 36, 54',
  chromeRgb: '17, 17, 27',
  terminalRgb: '17, 17, 27',
  fg: '#cdd6f4',
  fgMuted: '#9399b2',
  border: 'rgba(205, 214, 244, 0.12)',
  borderStrong: 'rgba(205, 214, 244, 0.22)',
  hover: 'rgba(137, 180, 250, 0.11)',
  accent: '#89b4fa',
  accentHover: '#b4befe',
  accentFg: '#11111b',
};

const DRACULA_DARK: GtkPalette = {
  bgRgb: '40, 42, 54',
  surfaceRgb: '33, 34, 44',
  sidebarRgb: '45, 47, 61',
  chromeRgb: '25, 26, 33',
  terminalRgb: '25, 26, 33',
  fg: '#f8f8f2',
  fgMuted: '#a9b1d6',
  border: 'rgba(248, 248, 242, 0.13)',
  borderStrong: 'rgba(248, 248, 242, 0.24)',
  hover: 'rgba(189, 147, 249, 0.13)',
  accent: '#bd93f9',
  accentHover: '#d1b3ff',
  accentFg: '#191a21',
};

const YARU_LIGHT: GtkPalette = {
  bgRgb: '247, 247, 247',
  surfaceRgb: '255, 255, 255',
  sidebarRgb: '239, 239, 239',
  chromeRgb: '235, 235, 235',
  terminalRgb: '48, 10, 36',
  fg: '#2c2c2c',
  fgMuted: '#5f5f5f',
  border: 'rgba(44, 44, 44, 0.14)',
  borderStrong: 'rgba(44, 44, 44, 0.24)',
  hover: 'rgba(233, 84, 32, 0.09)',
  accent: '#e95420',
  accentHover: '#c74316',
  accentFg: '#ffffff',
};

const YARU_DARK: GtkPalette = {
  bgRgb: '44, 44, 44',
  surfaceRgb: '34, 34, 34',
  sidebarRgb: '38, 38, 38',
  chromeRgb: '30, 30, 30',
  terminalRgb: '48, 10, 36',
  fg: '#f7f7f7',
  fgMuted: '#b3b3b3',
  border: 'rgba(255, 255, 255, 0.12)',
  borderStrong: 'rgba(255, 255, 255, 0.22)',
  hover: 'rgba(233, 84, 32, 0.14)',
  accent: '#e95420',
  accentHover: '#f17145',
  accentFg: '#ffffff',
};

export function resolveBaseGtkPalette(themeName: string, isDark: boolean): GtkPalette {
  const low = themeName.toLowerCase();
  if (low.includes('breeze')) return isDark ? BREEZE_DARK : BREEZE_LIGHT;
  if (low.includes('nord')) return NORDIC_DARK;
  if (low.includes('gruvbox')) return GRUVBOX_DARK;
  if (low.includes('catppuccin')) return CATPPUCCIN_MOCHA;
  if (low.includes('dracula')) return DRACULA_DARK;
  if (low.includes('yaru') || low.includes('mint')) return isDark ? YARU_DARK : YARU_LIGHT;
  return isDark ? ADWAITA_DARK : ADWAITA_LIGHT;
}

/**
 * Combines the matched GTK theme base palette with any `@define-color` rules
 * imported from `~/.config/gtk-4.0/gtk.css` or `gtk-3.0/gtk.css`.
 */
export function resolveEffectiveGtkPalette(settings: GtkSettings, isDark: boolean): GtkPalette {
  const base = { ...resolveBaseGtkPalette(settings.themeName, isDark) };
  const defs = settings.definedColors ?? {};

  const pick = (...names: string[]): ParsedRgb | null => {
    for (const n of names) {
      const val = defs[n];
      if (!val) continue;
      const parsed = parseCssColorToRgb(val);
      if (parsed) return parsed;
    }
    return null;
  };

  const bg = pick('window_bg_color', 'theme_bg_color');
  const surface = pick('view_bg_color', 'theme_base_color', 'card_bg_color');
  const sidebar = pick('sidebar_bg_color', 'secondary_sidebar_bg_color');
  const chrome = pick('headerbar_bg_color', 'window_bg_color', 'theme_bg_color');
  const fg = pick('window_fg_color', 'view_fg_color', 'theme_fg_color', 'theme_text_color');
  const fgMuted = pick('insensitive_fg_color', 'dim_label_color');
  const border = pick('borders', 'headerbar_border_color');
  const accent = pick('accent_bg_color', 'accent_color', 'theme_selected_bg_color');
  const accentFg = pick('accent_fg_color', 'theme_selected_fg_color');

  if (bg) base.bgRgb = rgbTuple(bg);
  if (surface) base.surfaceRgb = rgbTuple(surface);
  if (sidebar) base.sidebarRgb = rgbTuple(sidebar);
  else if (chrome) base.sidebarRgb = rgbTuple(chrome);
  if (chrome) base.chromeRgb = rgbTuple(chrome);
  if (fg) {
    base.fg = rgbHex(fg);
    if (!fgMuted) base.fgMuted = rgbaStr(fg, isDark ? 0.65 : 0.62);
    if (!border) {
      base.border = rgbaStr(fg, isDark ? 0.13 : 0.14);
      base.borderStrong = rgbaStr(fg, isDark ? 0.24 : 0.24);
    }
    base.hover = rgbaStr(fg, isDark ? 0.075 : 0.065);
  }
  if (fgMuted) base.fgMuted = rgbHex(fgMuted);
  if (border) {
    base.border = border.a < 1 ? rgbaStr(border, border.a) : rgbaStr(border, isDark ? 0.22 : 0.2);
    base.borderStrong = border.a < 1 ? rgbaStr(border, Math.min(1, border.a + 0.12)) : rgbaStr(border, isDark ? 0.34 : 0.3);
  }

  if (accent) {
    const hex = rgbHex(accent);
    base.accent = hex;
    base.accentHover = adjustHex(hex, isDark ? 20 : -20);
  } else if (settings.accentColor) {
    base.accent = settings.accentColor;
    base.accentHover = adjustHex(settings.accentColor, isDark ? 20 : -20);
  }
  if (accentFg) base.accentFg = rgbHex(accentFg);

  return base;
}

export function hexToRgba(hexOrColor: string, alpha: number): string {
  const c = parseCssColorToRgb(hexOrColor);
  if (!c) return `rgba(53, 132, 228, ${alpha})`;
  return rgbaStr(c, alpha);
}

export function parseGtkIni(raw: string, rawCss = ''): GtkSettings {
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

  const definedColors = parseGtkCss(rawCss);
  const basePalette = resolveBaseGtkPalette(themeName, preferDarkTheme ?? true);
  const accentColor =
    definedColors['accent_bg_color'] ||
    definedColors['accent_color'] ||
    definedColors['theme_selected_bg_color'] ||
    map['gtk-accent-color'] ||
    basePalette.accent;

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
    definedColors,
    rawIni: raw,
    rawCss,
  };
}

export function serializeGtkFontFamily(fontName: string): string {
  const clean = fontName.replace(/['"]/g, '').trim();
  if (!clean || clean.toLowerCase() === 'system-ui') {
    return 'ui-sans-serif, system-ui, -apple-system, "Cantarell", "Noto Sans", "Ubuntu", sans-serif';
  }
  return `"${clean}", ui-sans-serif, system-ui, -apple-system, "Cantarell", "Noto Sans", sans-serif`;
}
