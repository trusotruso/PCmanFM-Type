import React, { useRef, useState } from 'react';
import {
  HardDrive,
  LayoutPanelLeft,
  Monitor,
  Moon,
  Plus,
  Puzzle,
  Sliders,
  Sun,
  Trash2,
  Upload,
  Wrench,
  X,
} from 'lucide-react';
import type {
  GtkPalette,
  GtkSettings,
  PcmanfmPrefs,
  ThemeMode,
  ViewMode,
  WallpaperMode,
} from '../types/fs';
import { DEFAULT_GTK_CSS, DEFAULT_GTK_INI } from '../utils/gtkConfig';

type PrefTab = 'general' | 'display' | 'layout' | 'volume' | 'advanced' | 'modules';

interface PreferencesModalProps {
  prefs: PcmanfmPrefs;
  onUpdatePrefs: (patch: Partial<PcmanfmPrefs>) => void;
  currentPath: string;
  themeMode: ThemeMode;
  onChangeThemeMode: (mode: ThemeMode) => void;
  wallpaperMode: WallpaperMode;
  onChangeWallpaperMode: (mode: WallpaperMode) => void;
  opacity: number;
  onOpacityChange: (val: number) => void;
  blurPx: number;
  onBlurChange: (val: number) => void;
  dirsFirst: boolean;
  onToggleDirsFirst: () => void;
  gtkSettings: GtkSettings;
  activePalette: GtkPalette;
  onApplyGtkConfig: (rawIni: string, rawCss: string) => void;
  onClose: () => void;
}

const PREF_TABS: { id: PrefTab; label: string; icon: React.ComponentType<{ size?: number }> }[] = [
  { id: 'general', label: 'General', icon: Sliders },
  { id: 'display', label: 'Display', icon: Monitor },
  { id: 'layout', label: 'Layout', icon: LayoutPanelLeft },
  { id: 'volume', label: 'Volume Management', icon: HardDrive },
  { id: 'advanced', label: 'Advanced', icon: Wrench },
  { id: 'modules', label: 'Modules', icon: Puzzle },
];

const GTK_PRESETS: { label: string; ini: string; css: string }[] = [
  { label: 'Adwaita (Auto)', ini: DEFAULT_GTK_INI, css: DEFAULT_GTK_CSS },
  {
    label: 'Breeze Dark',
    ini: `[Settings]
gtk-theme-name=Breeze-Dark
gtk-application-prefer-dark-theme=true
gtk-font-name=Noto Sans 13
gtk-icon-theme-name=breeze-dark
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_ICONS
`,
    css: `/* Breeze Dark @define-color palette */
@define-color window_bg_color #202326;
@define-color view_bg_color #141618;
@define-color sidebar_bg_color #272b2f;
@define-color headerbar_bg_color #31363b;
@define-color window_fg_color #fcfcfc;
@define-color accent_bg_color #3daee9;
@define-color accent_fg_color #ffffff;
`,
  },
  {
    label: 'Nord Compact',
    ini: `[Settings]
gtk-theme-name=Nordic-compact
gtk-application-prefer-dark-theme=true
gtk-font-name=system-ui 12
gtk-icon-theme-name=Papirus-Dark
gtk-compact-mode=true
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_ICONS
`,
    css: `/* Nord @define-color palette */
@define-color window_bg_color #2e3440;
@define-color view_bg_color #3b4252;
@define-color sidebar_bg_color #2b303b;
@define-color headerbar_bg_color #242933;
@define-color window_fg_color #eceff4;
@define-color accent_bg_color #88c0d0;
@define-color accent_fg_color #2e3440;
`,
  },
  {
    label: 'Gruvbox Dark',
    ini: `[Settings]
gtk-theme-name=Gruvbox-Dark
gtk-application-prefer-dark-theme=true
gtk-font-name=Noto Sans 13
gtk-icon-theme-name=Papirus-Dark
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_ICONS
`,
    css: `/* Gruvbox Dark @define-color palette */
@define-color window_bg_color #282828;
@define-color view_bg_color #1d2021;
@define-color sidebar_bg_color #32302f;
@define-color headerbar_bg_color #3c3836;
@define-color window_fg_color #ebdbb2;
@define-color accent_bg_color #d79921;
@define-color accent_fg_color #1d2021;
`,
  },
  {
    label: 'Catppuccin Mocha',
    ini: `[Settings]
gtk-theme-name=Catppuccin-Mocha
gtk-application-prefer-dark-theme=true
gtk-font-name=system-ui 13
gtk-icon-theme-name=Papirus-Dark
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_ICONS
`,
    css: `/* Catppuccin Mocha @define-color palette */
@define-color window_bg_color #1e1e2e;
@define-color view_bg_color #181825;
@define-color sidebar_bg_color #242436;
@define-color headerbar_bg_color #11111b;
@define-color window_fg_color #cdd6f4;
@define-color accent_bg_color #89b4fa;
@define-color accent_fg_color #11111b;
`,
  },
  {
    label: 'Adwaita Light',
    ini: `[Settings]
gtk-theme-name=Adwaita
gtk-application-prefer-dark-theme=false
gtk-font-name=Cantarell 13
gtk-icon-theme-name=Adwaita
gtk-enable-animations=true
gtk-toolbar-style=GTK_TOOLBAR_BOTH_HORIZ
`,
    css: `/* Adwaita Light @define-color palette */
@define-color window_bg_color #fafafb;
@define-color view_bg_color #ffffff;
@define-color sidebar_bg_color #ebebed;
@define-color headerbar_bg_color #ebebed;
@define-color window_fg_color #1e1e1e;
@define-color accent_bg_color #3584e4;
@define-color accent_fg_color #ffffff;
`,
  },
];

const CheckRow: React.FC<{
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}> = ({ label, hint, checked, onChange }) => (
  <label className="flex items-start justify-between gap-3 cursor-pointer py-0.5">
    <div className="min-w-0">
      <div className="text-[12.5px] leading-snug">{label}</div>
      {hint && <div className="text-[11px] text-[var(--win-fg-muted)]">{hint}</div>}
    </div>
    <input
      type="checkbox"
      checked={checked}
      onChange={(e) => onChange(e.target.checked)}
      className="accent-[var(--win-accent)] w-4 h-4 mt-0.5 shrink-0 cursor-pointer"
    />
  </label>
);

const SectionTitle: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <div className="font-semibold text-[11.5px] text-[var(--win-fg-muted)] tracking-wide uppercase">
    {children}
  </div>
);

export const PreferencesModal: React.FC<PreferencesModalProps> = ({
  prefs,
  onUpdatePrefs,
  currentPath,
  themeMode,
  onChangeThemeMode,
  wallpaperMode,
  onChangeWallpaperMode,
  opacity,
  onOpacityChange,
  blurPx,
  onBlurChange,
  dirsFirst,
  onToggleDirsFirst,
  gtkSettings,
  activePalette,
  onApplyGtkConfig,
  onClose,
}) => {
  const [activeTab, setActiveTab] = useState<PrefTab>('general');
  const [iniDraft, setIniDraft] = useState(gtkSettings.rawIni);
  const [cssDraft, setCssDraft] = useState(gtkSettings.rawCss || DEFAULT_GTK_CSS);
  const [blacklistInput, setBlacklistInput] = useState('');
  const [whitelistInput, setWhitelistInput] = useState('');
  const iniFileRef = useRef<HTMLInputElement>(null);
  const cssFileRef = useRef<HTMLInputElement>(null);

  const handleImportIni = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const text = String(reader.result ?? '');
      setIniDraft(text);
      onApplyGtkConfig(text, cssDraft);
    };
    reader.readAsText(file);
  };

  const handleImportCss = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const text = String(reader.result ?? '');
      setCssDraft(text);
      onApplyGtkConfig(iniDraft, text);
    };
    reader.readAsText(file);
  };

  const swatches: { label: string; color: string }[] = [
    { label: 'Window', color: `rgb(${activePalette.bgRgb})` },
    { label: 'View', color: `rgb(${activePalette.surfaceRgb})` },
    { label: 'Sidebar', color: `rgb(${activePalette.sidebarRgb})` },
    { label: 'Chrome', color: `rgb(${activePalette.chromeRgb})` },
    { label: 'Accent', color: activePalette.accent },
    { label: 'Text', color: activePalette.fg },
  ];

  const overrideCount = Object.keys(gtkSettings.definedColors).length;
  const inputCls =
    'h-8 px-2.5 rounded-md bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-border-strong)] focus:border-[var(--win-accent)] text-[12px] outline-none';

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fm-popover w-full max-w-3xl rounded-xl overflow-hidden flex flex-col h-[620px] max-h-[90vh]">
        {/* Header */}
        <div className="flex items-center justify-between px-4 h-11 border-b border-[var(--win-border)] shrink-0">
          <h2 className="text-[14px] font-semibold">Preferences</h2>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
            aria-label="Close preferences"
          >
            <X size={15} />
          </button>
        </div>

        {/* Two-column PCManFM Preferences body */}
        <div className="flex-1 flex min-h-0 overflow-hidden">
          <nav className="w-44 shrink-0 border-r border-[var(--win-border)] p-2 space-y-0.5 bg-[rgb(var(--win-sidebar-rgb))]/45 overflow-y-auto fm-scroll">
            {PREF_TABS.map((t) => {
              const Icon = t.icon;
              const active = activeTab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setActiveTab(t.id)}
                  className={`w-full flex items-center gap-2 px-2.5 h-8 rounded-md text-[12px] transition-colors cursor-pointer text-left ${
                    active
                      ? 'bg-[var(--win-active)] text-[var(--win-accent)] font-semibold'
                      : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
                  }`}
                >
                  <Icon size={14} />
                  <span className="truncate">{t.label}</span>
                </button>
              );
            })}
          </nav>

          <div className="flex-1 overflow-y-auto fm-scroll p-5 space-y-5 text-[12.5px]">
            {/* 1. GENERAL (upstream pref.glade General tab + Type-Ahead Jump) */}
            {activeTab === 'general' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Behavior</SectionTitle>
                  <CheckRow
                    label="Open files with a single left-click"
                    checked={prefs.singleClick}
                    onChange={(v) => onUpdatePrefs({ singleClick: v })}
                  />
                  <CheckRow
                    label='Move deleted files to "Trash" instead of erasing from disk'
                    checked={prefs.useTrash}
                    onChange={(v) => onUpdatePrefs({ useTrash: v })}
                  />
                  <CheckRow
                    label="Confirm before deleting or trashing files"
                    checked={prefs.confirmDelete}
                    onChange={(v) => onUpdatePrefs({ confirmDelete: v })}
                  />
                  <CheckRow
                    label="Focus previous folder after coming to its parent"
                    checked={prefs.focusPrevious}
                    onChange={(v) => onUpdatePrefs({ focusPrevious: v })}
                  />
                  <CheckRow
                    label="Sort folders before files"
                    checked={dirsFirst}
                    onChange={() => onToggleDirsFirst()}
                  />

                  <div className="grid grid-cols-2 gap-3 pt-1.5">
                    <label className="space-y-1">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">Bookmarks</span>
                      <select
                        value={prefs.bmOpenMethod}
                        onChange={(e) =>
                          onUpdatePrefs({
                            bmOpenMethod: e.target.value as PcmanfmPrefs['bmOpenMethod'],
                          })
                        }
                        className={`${inputCls} w-full cursor-pointer`}
                      >
                        <option value="current-tab">Open in current tab</option>
                        <option value="new-tab">Open in new tab</option>
                        <option value="new-window">Open in new window</option>
                      </select>
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">
                        Default drop action
                      </span>
                      <select
                        value={prefs.defaultDropAction}
                        onChange={(e) =>
                          onUpdatePrefs({
                            defaultDropAction: e.target.value as PcmanfmPrefs['defaultDropAction'],
                          })
                        }
                        className={`${inputCls} w-full cursor-pointer`}
                      >
                        <option value="ask">Ask every time</option>
                        <option value="move">Move</option>
                        <option value="copy">Copy</option>
                      </select>
                    </label>
                  </div>
                </section>

                <section className="space-y-2.5 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Default View</SectionTitle>
                  <label className="flex items-center justify-between gap-4">
                    <span>View Mode</span>
                    <select
                      value={prefs.defaultViewMode}
                      onChange={(e) =>
                        onUpdatePrefs({ defaultViewMode: e.target.value as ViewMode })
                      }
                      className={`${inputCls} w-44 cursor-pointer`}
                    >
                      <option value="icons">Icons View</option>
                      <option value="compact">Compact View</option>
                      <option value="details">Detailed List View</option>
                    </select>
                  </label>
                </section>

                <section className="space-y-2.5 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Type-Ahead Jump</SectionTitle>
                  <CheckRow
                    label="Jump to matching filenames when typing (Windows-style)"
                    hint="Never opens search; press Ctrl+I or / to filter"
                    checked={prefs.typeAheadEnabled}
                    onChange={(v) => onUpdatePrefs({ typeAheadEnabled: v })}
                  />
                  <label className="flex items-center justify-between gap-4">
                    <span>Prefix reset timeout</span>
                    <div className="flex items-center gap-2">
                      <input
                        type="number"
                        min={300}
                        max={2500}
                        step={100}
                        value={prefs.typeAheadTimeoutMs}
                        onChange={(e) =>
                          onUpdatePrefs({
                            typeAheadTimeoutMs: Math.max(
                              300,
                              Math.min(2500, parseInt(e.target.value, 10) || 800)
                            ),
                          })
                        }
                        className={`${inputCls} w-24 text-right font-mono-tabular`}
                      />
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">ms</span>
                    </div>
                  </label>
                </section>
              </>
            )}

            {/* 2. DISPLAY (upstream pref.glade Display tab + Translucency + Color Scheme) */}
            {activeTab === 'display' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Color Scheme & GTK Palette</SectionTitle>
                  <div className="grid grid-cols-3 gap-2">
                    {([
                      { id: 'system', label: 'System Config', icon: Monitor },
                      { id: 'light', label: 'Light', icon: Sun },
                      { id: 'dark', label: 'Dark', icon: Moon },
                    ] as const).map((opt) => {
                      const Icon = opt.icon;
                      const active = themeMode === opt.id;
                      return (
                        <button
                          key={opt.id}
                          type="button"
                          onClick={() => onChangeThemeMode(opt.id)}
                          className={`flex items-center justify-center gap-1.5 h-8.5 rounded-md border text-[12px] transition-colors cursor-pointer ${
                            active
                              ? 'bg-[var(--win-active)] border-[var(--win-accent)] text-[var(--win-fg)] font-semibold'
                              : 'border-[var(--win-border)] hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)]'
                          }`}
                        >
                          <Icon size={13} />
                          <span>{opt.label}</span>
                        </button>
                      );
                    })}
                  </div>
                  <div className="flex items-center justify-between pt-1">
                    <span className="text-[11.5px] text-[var(--win-fg-muted)]">
                      Active GTK theme: <strong className="text-[var(--win-fg)]">{gtkSettings.themeName}</strong>
                    </span>
                    <button
                      type="button"
                      onClick={() => setActiveTab('advanced')}
                      className="text-[11.5px] text-[var(--win-accent)] hover:underline cursor-pointer"
                    >
                      Edit GTK config & gtk.css
                    </button>
                  </div>
                  <div className="grid grid-cols-6 gap-2">
                    {swatches.map((sw) => (
                      <div key={sw.label} className="space-y-1">
                        <div
                          className="h-6 rounded-md border border-[var(--win-border-strong)]"
                          style={{ backgroundColor: sw.color }}
                          title={`${sw.label}: ${sw.color}`}
                        />
                        <div className="text-[10.5px] text-[var(--win-fg-muted)] text-center truncate">
                          {sw.label}
                        </div>
                      </div>
                    ))}
                  </div>
                </section>

                <section className="space-y-3 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Window Translucency & Backdrop</SectionTitle>
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-[12px]">
                      <span>Background Opacity (keeps text & icons at 100%)</span>
                      <span className="font-mono-tabular font-semibold">
                        {Math.round(opacity * 100)}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0.25}
                      max={1}
                      step={0.01}
                      value={opacity}
                      onChange={(e) => onOpacityChange(parseFloat(e.target.value))}
                      className="fm-slider w-full"
                    />
                  </div>
                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-[12px]">
                      <span>Backdrop Blur</span>
                      <span className="font-mono-tabular font-semibold">{blurPx}px</span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={28}
                      step={1}
                      value={blurPx}
                      onChange={(e) => onBlurChange(parseInt(e.target.value, 10))}
                      className="fm-slider w-full"
                    />
                  </div>
                  <div className="grid grid-cols-4 gap-2 pt-0.5">
                    {([
                      { id: 'system', label: 'Match Theme' },
                      { id: 'dark', label: 'Dark Topo' },
                      { id: 'light', label: 'Light Mist' },
                      { id: 'solid', label: 'Solid' },
                    ] as const).map((wp) => (
                      <button
                        key={wp.id}
                        type="button"
                        onClick={() => onChangeWallpaperMode(wp.id)}
                        className={`h-8 rounded-md border text-[11.5px] cursor-pointer transition-colors ${
                          wallpaperMode === wp.id
                            ? 'bg-[var(--win-active)] border-[var(--win-accent)] font-semibold'
                            : 'border-[var(--win-border)] hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)]'
                        }`}
                      >
                        {wp.label}
                      </button>
                    ))}
                  </div>
                </section>

                <section className="space-y-2.5 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Icons & Thumbnails</SectionTitle>
                  <div className="grid grid-cols-3 gap-3">
                    <label className="space-y-1">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">Big icons</span>
                      <select
                        value={prefs.iconSizeBig}
                        onChange={(e) => onUpdatePrefs({ iconSizeBig: parseInt(e.target.value, 10) })}
                        className={`${inputCls} w-full cursor-pointer font-mono-tabular`}
                      >
                        {[32, 40, 48, 64, 80, 96].map((sz) => (
                          <option key={sz} value={sz}>{sz} px</option>
                        ))}
                      </select>
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">Small icons</span>
                      <select
                        value={prefs.iconSizeSmall}
                        onChange={(e) => onUpdatePrefs({ iconSizeSmall: parseInt(e.target.value, 10) })}
                        className={`${inputCls} w-full cursor-pointer font-mono-tabular`}
                      >
                        {[16, 18, 20, 24, 32].map((sz) => (
                          <option key={sz} value={sz}>{sz} px</option>
                        ))}
                      </select>
                    </label>
                    <label className="space-y-1">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">Side pane</span>
                      <select
                        value={prefs.iconSizeSidePane}
                        onChange={(e) =>
                          onUpdatePrefs({ iconSizeSidePane: parseInt(e.target.value, 10) })
                        }
                        className={`${inputCls} w-full cursor-pointer font-mono-tabular`}
                      >
                        {[12, 14, 16, 18, 24].map((sz) => (
                          <option key={sz} value={sz}>{sz} px</option>
                        ))}
                      </select>
                    </label>
                  </div>
                  <CheckRow
                    label="Show thumbnails of files"
                    checked={prefs.showThumbnails}
                    onChange={(v) => onUpdatePrefs({ showThumbnails: v })}
                  />
                </section>

                <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>User Interface</SectionTitle>
                  <CheckRow
                    label="Use SI decimal prefixes (KB/MB) instead of IEC binary (KiB/MiB)"
                    checked={prefs.siUnits}
                    onChange={(v) => onUpdatePrefs({ siUnits: v })}
                  />
                  <CheckRow
                    label="Show date as YYYY-MM-DD instead of date + time"
                    checked={prefs.isoDateFormat}
                    onChange={(v) => onUpdatePrefs({ isoDateFormat: v })}
                  />
                  <CheckRow
                    label="Treat backup files (*~) as hidden"
                    checked={prefs.hideBackupFiles}
                    onChange={(v) => onUpdatePrefs({ hideBackupFiles: v })}
                  />
                  <CheckRow
                    label="Show icons of hidden files shadowed"
                    checked={prefs.shadowHidden}
                    onChange={(v) => onUpdatePrefs({ shadowHidden: v })}
                  />
                </section>
              </>
            )}

            {/* 3. LAYOUT (upstream pref.glade Layout tab) */}
            {activeTab === 'layout' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Tabs</SectionTitle>
                  <CheckRow
                    label="Hide 'Close tab' buttons"
                    checked={prefs.hideTabClose}
                    onChange={(v) => onUpdatePrefs({ hideTabClose: v })}
                  />
                  <CheckRow
                    label="Always show the tab bar"
                    checked={prefs.alwaysShowTabs}
                    onChange={(v) => onUpdatePrefs({ alwaysShowTabs: v })}
                  />
                  <label className="flex items-center justify-between gap-4 pt-1">
                    <span>Maximum width of tab label</span>
                    <div className="flex items-center gap-2">
                      <input
                        type="number"
                        min={12}
                        max={64}
                        value={prefs.maxTabChars}
                        onChange={(e) =>
                          onUpdatePrefs({
                            maxTabChars: Math.max(12, Math.min(64, parseInt(e.target.value, 10) || 32)),
                          })
                        }
                        className={`${inputCls} w-20 text-right font-mono-tabular`}
                      />
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">characters</span>
                    </div>
                  </label>
                </section>

                <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Directories Tree</SectionTitle>
                  <CheckRow
                    label="Hide expander on empty or locked folder"
                    checked={prefs.hideEmptyExpanders}
                    onChange={(v) => onUpdatePrefs({ hideEmptyExpanders: v })}
                  />
                </section>

                <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Show in Places</SectionTitle>
                  <CheckRow
                    label="Home Folder"
                    checked={prefs.placesShowHome}
                    onChange={(v) => onUpdatePrefs({ placesShowHome: v })}
                  />
                  <CheckRow
                    label="Desktop"
                    checked={prefs.placesShowDesktop}
                    onChange={(v) => onUpdatePrefs({ placesShowDesktop: v })}
                  />
                  <CheckRow
                    label="Trash Can"
                    checked={prefs.placesShowTrash}
                    onChange={(v) => onUpdatePrefs({ placesShowTrash: v })}
                  />
                  <CheckRow
                    label="Filesystem Root"
                    checked={prefs.placesShowRoot}
                    onChange={(v) => onUpdatePrefs({ placesShowRoot: v })}
                  />
                  <CheckRow
                    label="Projects"
                    checked={prefs.placesShowProjects}
                    onChange={(v) => onUpdatePrefs({ placesShowProjects: v })}
                  />
                  <CheckRow
                    label="KDE Connect Devices"
                    checked={prefs.placesShowKdeConnect}
                    onChange={(v) => onUpdatePrefs({ placesShowKdeConnect: v })}
                  />
                </section>
              </>
            )}

            {/* 4. VOLUME MANAGEMENT (upstream pref.glade Volume Management tab + KDE Connect) */}
            {activeTab === 'volume' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Auto-mount</SectionTitle>
                  <CheckRow
                    label="Mount mountable volumes automatically on program startup"
                    checked={prefs.mountOnStartup}
                    onChange={(v) => onUpdatePrefs({ mountOnStartup: v })}
                  />
                  <CheckRow
                    label="Mount removable media automatically when they are inserted"
                    checked={prefs.mountRemovable}
                    onChange={(v) => onUpdatePrefs({ mountRemovable: v })}
                  />
                  <CheckRow
                    label="Show available options for removable media when inserted"
                    checked={prefs.autorun}
                    onChange={(v) => onUpdatePrefs({ autorun: v })}
                  />
                  <CheckRow
                    label="Open mounted removable media in new tab instead of new window"
                    checked={prefs.mediaInNewTab}
                    onChange={(v) => onUpdatePrefs({ mediaInNewTab: v })}
                  />
                </section>

                <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>When removable medium unmounted</SectionTitle>
                  <label className="flex items-center gap-2.5 cursor-pointer py-0.5">
                    <input
                      type="radio"
                      name="unmount-action"
                      checked={prefs.closeOnUnmount}
                      onChange={() => onUpdatePrefs({ closeOnUnmount: true })}
                      className="accent-[var(--win-accent)] cursor-pointer"
                    />
                    <span>Close tab containing removable medium</span>
                  </label>
                  <label className="flex items-center gap-2.5 cursor-pointer py-0.5">
                    <input
                      type="radio"
                      name="unmount-action"
                      checked={!prefs.closeOnUnmount}
                      onChange={() => onUpdatePrefs({ closeOnUnmount: false })}
                      className="accent-[var(--win-accent)] cursor-pointer"
                    />
                    <span>Change folder in the tab to Home Folder</span>
                  </label>
                </section>

                <section className="space-y-2.5 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>KDE Connect</SectionTitle>
                  <CheckRow
                    label="Auto-mount paired KDE Connect devices via SFTP on startup"
                    checked={prefs.kdeAutoMount}
                    onChange={(v) => onUpdatePrefs({ kdeAutoMount: v })}
                  />
                  <CheckRow
                    label="Show notification on incoming file transfers"
                    checked={prefs.kdeNotifyTransfers}
                    onChange={(v) => onUpdatePrefs({ kdeNotifyTransfers: v })}
                  />
                </section>
              </>
            )}

            {/* 5. ADVANCED (upstream pref.glade Advanced tab + GTK settings.ini & gtk.css) */}
            {activeTab === 'advanced' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Programs</SectionTitle>
                  <div className="grid grid-cols-[150px_1fr] items-center gap-2.5">
                    <span className="text-[12px] text-[var(--win-fg-muted)]">Terminal emulator:</span>
                    <input
                      type="text"
                      value={prefs.terminalCmd}
                      onChange={(e) => onUpdatePrefs({ terminalCmd: e.target.value })}
                      className={`${inputCls} font-mono-tabular`}
                    />
                    <span className="text-[12px] text-[var(--win-fg-muted)]">Switch user command:</span>
                    <input
                      type="text"
                      value={prefs.suCmd}
                      onChange={(e) => onUpdatePrefs({ suCmd: e.target.value })}
                      className={`${inputCls} font-mono-tabular`}
                    />
                    <span className="text-[12px] text-[var(--win-fg-muted)]">Format command:</span>
                    <input
                      type="text"
                      value={prefs.formatCmd}
                      onChange={(e) => onUpdatePrefs({ formatCmd: e.target.value })}
                      placeholder="e.g. gparted"
                      className={`${inputCls} font-mono-tabular`}
                    />
                    <span className="text-[12px] text-[var(--win-fg-muted)]">Archiver integration:</span>
                    <input
                      type="text"
                      value={prefs.archiverCmd}
                      onChange={(e) => onUpdatePrefs({ archiverCmd: e.target.value })}
                      className={`${inputCls} font-mono-tabular`}
                    />
                  </div>
                </section>

                <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Home Folder Button & Templates</SectionTitle>
                  <div className="flex items-center gap-2">
                    <input
                      type="text"
                      value={prefs.customHomePath}
                      onChange={(e) => onUpdatePrefs({ customHomePath: e.target.value })}
                      placeholder="/home/user (default)"
                      className={`${inputCls} flex-1 font-mono-tabular`}
                    />
                    <button
                      type="button"
                      onClick={() => onUpdatePrefs({ customHomePath: currentPath })}
                      className="px-2.5 h-8 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[11.5px] cursor-pointer whitespace-nowrap"
                    >
                      Use current
                    </button>
                  </div>
                  <CheckRow
                    label="Show only user defined templates in menu"
                    checked={prefs.userTemplatesOnly}
                    onChange={(v) => onUpdatePrefs({ userTemplatesOnly: v })}
                  />
                  <CheckRow
                    label="Defer test for content type on folder loading"
                    checked={prefs.deferContentType}
                    onChange={(v) => onUpdatePrefs({ deferContentType: v })}
                  />
                </section>

                <section className="space-y-3 border-t border-[var(--win-border)] pt-4">
                  <div className="flex items-center justify-between">
                    <SectionTitle>System GTK Config & Colors</SectionTitle>
                    <span className="text-[11px] font-mono-tabular text-[var(--win-fg-muted)]">
                      {overrideCount > 0 ? `${overrideCount} gtk.css token(s)` : 'Preset palette'}
                    </span>
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {GTK_PRESETS.map((p) => (
                      <button
                        key={p.label}
                        type="button"
                        onClick={() => {
                          setIniDraft(p.ini);
                          setCssDraft(p.css);
                          onApplyGtkConfig(p.ini, p.css);
                        }}
                        className="px-2 py-1 rounded border border-[var(--win-border)] hover:bg-[var(--win-hover)] text-[11px] cursor-pointer"
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">
                        ~/.config/gtk-4.0/settings.ini
                      </span>
                      <button
                        type="button"
                        onClick={() => iniFileRef.current?.click()}
                        className="inline-flex items-center gap-1.5 px-2 h-6.5 rounded bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[11px] cursor-pointer"
                      >
                        <Upload size={11} />
                        Import .ini
                      </button>
                      <input
                        ref={iniFileRef}
                        type="file"
                        accept=".ini,.conf,.txt"
                        onChange={handleImportIni}
                        className="hidden"
                      />
                    </div>
                    <textarea
                      value={iniDraft}
                      onChange={(e) => setIniDraft(e.target.value)}
                      rows={4}
                      spellCheck={false}
                      className="w-full p-2 rounded-md bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-border-strong)] focus:border-[var(--win-accent)] font-mono-tabular text-[11px] leading-relaxed outline-none resize-y"
                      aria-label="GTK settings.ini editor"
                    />
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11.5px] text-[var(--win-fg-muted)]">
                        ~/.config/gtk-4.0/gtk.css (@define-color)
                      </span>
                      <button
                        type="button"
                        onClick={() => cssFileRef.current?.click()}
                        className="inline-flex items-center gap-1.5 px-2 h-6.5 rounded bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[11px] cursor-pointer"
                      >
                        <Upload size={11} />
                        Import .css
                      </button>
                      <input
                        ref={cssFileRef}
                        type="file"
                        accept=".css,.txt"
                        onChange={handleImportCss}
                        className="hidden"
                      />
                    </div>
                    <textarea
                      value={cssDraft}
                      onChange={(e) => setCssDraft(e.target.value)}
                      rows={5}
                      spellCheck={false}
                      className="w-full p-2 rounded-md bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-border-strong)] focus:border-[var(--win-accent)] font-mono-tabular text-[11px] leading-relaxed outline-none resize-y"
                      aria-label="GTK gtk.css color definitions editor"
                    />
                  </div>

                  <div className="flex justify-end">
                    <button
                      type="button"
                      onClick={() => onApplyGtkConfig(iniDraft, cssDraft)}
                      className="px-3.5 h-7.5 rounded-md bg-[var(--win-accent)] hover:bg-[var(--win-accent-hover)] text-[var(--win-accent-fg)] text-[12px] font-medium cursor-pointer transition-colors"
                    >
                      Apply GTK Config & Colors
                    </button>
                  </div>
                </section>
              </>
            )}

            {/* 6. MODULES (upstream pref.glade Modules tab) */}
            {activeTab === 'modules' && (
              <>
                <section className="space-y-2.5">
                  <SectionTitle>Do not load modules matching</SectionTitle>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={blacklistInput}
                      onChange={(e) => setBlacklistInput(e.target.value)}
                      placeholder="e.g. vfs-menu-*"
                      className={`${inputCls} flex-1 font-mono-tabular`}
                    />
                    <button
                      type="button"
                      onClick={() => {
                        const val = blacklistInput.trim();
                        if (!val || prefs.modulesBlacklist.includes(val)) return;
                        onUpdatePrefs({ modulesBlacklist: [...prefs.modulesBlacklist, val] });
                        setBlacklistInput('');
                      }}
                      className="inline-flex items-center gap-1 px-2.5 h-8 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer"
                    >
                      <Plus size={13} />
                      Add
                    </button>
                  </div>
                  <div className="rounded-md border border-[var(--win-border)] divide-y divide-[var(--win-border)] min-h-[72px]">
                    {prefs.modulesBlacklist.length === 0 ? (
                      <div className="p-3 text-[11.5px] text-[var(--win-fg-muted)]">
                        No excluded module patterns.
                      </div>
                    ) : (
                      prefs.modulesBlacklist.map((item) => (
                        <div key={item} className="flex items-center justify-between px-3 py-1.5 font-mono-tabular text-[12px]">
                          <span>{item}</span>
                          <button
                            type="button"
                            onClick={() =>
                              onUpdatePrefs({
                                modulesBlacklist: prefs.modulesBlacklist.filter((x) => x !== item),
                              })
                            }
                            className="p-1 text-[var(--win-fg-muted)] hover:text-red-500 cursor-pointer"
                            aria-label={`Remove ${item}`}
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                </section>

                <section className="space-y-2.5 border-t border-[var(--win-border)] pt-4">
                  <SectionTitle>Load these modules anyway</SectionTitle>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={whitelistInput}
                      onChange={(e) => setWhitelistInput(e.target.value)}
                      placeholder="e.g. kdeconnect"
                      className={`${inputCls} flex-1 font-mono-tabular`}
                    />
                    <button
                      type="button"
                      onClick={() => {
                        const val = whitelistInput.trim();
                        if (!val || prefs.modulesWhitelist.includes(val)) return;
                        onUpdatePrefs({ modulesWhitelist: [...prefs.modulesWhitelist, val] });
                        setWhitelistInput('');
                      }}
                      className="inline-flex items-center gap-1 px-2.5 h-8 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] cursor-pointer"
                    >
                      <Plus size={13} />
                      Add
                    </button>
                  </div>
                  <div className="rounded-md border border-[var(--win-border)] divide-y divide-[var(--win-border)] min-h-[72px]">
                    {prefs.modulesWhitelist.length === 0 ? (
                      <div className="p-3 text-[11.5px] text-[var(--win-fg-muted)]">
                        No forced module overrides.
                      </div>
                    ) : (
                      prefs.modulesWhitelist.map((item) => (
                        <div key={item} className="flex items-center justify-between px-3 py-1.5 font-mono-tabular text-[12px]">
                          <span>{item}</span>
                          <button
                            type="button"
                            onClick={() =>
                              onUpdatePrefs({
                                modulesWhitelist: prefs.modulesWhitelist.filter((x) => x !== item),
                              })
                            }
                            className="p-1 text-[var(--win-fg-muted)] hover:text-red-500 cursor-pointer"
                            aria-label={`Remove ${item}`}
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      ))
                    )}
                  </div>
                </section>
              </>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end px-4 h-11 border-t border-[var(--win-border)] shrink-0">
          <button
            type="button"
            onClick={onClose}
            className="px-4 h-7.5 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[12px] font-medium cursor-pointer"
          >
            Close
          </button>
        </div>
      </div>
    </div>
  );
};
