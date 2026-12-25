import React, { useRef, useState } from 'react';
import { Monitor, Moon, Sun, Upload, X } from 'lucide-react';
import type { GtkSettings, ThemeMode, WallpaperMode } from '../types/fs';
import { DEFAULT_GTK_INI } from '../utils/gtkConfig';

interface PreferencesModalProps {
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
  onApplyGtkIni: (rawIni: string) => void;
  onClose: () => void;
}

const GTK_PRESETS: { label: string; ini: string }[] = [
  { label: 'Adwaita (Auto)', ini: DEFAULT_GTK_INI },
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
  },
];

export const PreferencesModal: React.FC<PreferencesModalProps> = ({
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
  onApplyGtkIni,
  onClose,
}) => {
  const [iniDraft, setIniDraft] = useState(gtkSettings.rawIni);
  const fileRef = useRef<HTMLInputElement>(null);

  const handleImportIni = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const text = String(reader.result ?? '');
      setIniDraft(text);
      onApplyGtkIni(text);
    };
    reader.readAsText(file);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fm-popover w-full max-w-xl rounded-xl overflow-hidden flex flex-col max-h-[88vh]">
        <div className="flex items-center justify-between px-4 h-11 border-b border-[var(--win-border)] shrink-0">
          <h2 className="text-[14px] font-semibold">Preferences & System GTK Config</h2>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-md hover:bg-[var(--win-hover)] text-[var(--win-fg-muted)] cursor-pointer"
            aria-label="Close preferences"
          >
            <X size={15} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto fm-scroll p-4 space-y-5 text-[12.5px]">
          {/* Theme */}
          <section className="space-y-2">
            <div className="font-semibold text-[12px] text-[var(--win-fg-muted)]">
              Color Scheme
            </div>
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
          </section>

          {/* Opacity & Blur */}
          <section className="space-y-3 border-t border-[var(--win-border)] pt-4">
            <div className="font-semibold text-[12px] text-[var(--win-fg-muted)]">
              Compositor Translucency
            </div>
            <div className="space-y-2">
              <div className="flex items-center justify-between text-[12px]">
                <span>Background Opacity (text stays crisp at 100%)</span>
                <span className="font-mono-tabular font-semibold">{Math.round(opacity * 100)}%</span>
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
            <div className="space-y-2">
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
          </section>

          {/* Desktop Backdrop */}
          <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
            <div className="font-semibold text-[12px] text-[var(--win-fg-muted)]">
              Desktop Backdrop
            </div>
            <div className="grid grid-cols-4 gap-2">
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
                  className={`h-8 rounded-md border text-[12px] cursor-pointer transition-colors ${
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

          {/* Behavior */}
          <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
            <label className="flex items-center justify-between cursor-pointer">
              <span>Sort folders before files</span>
              <input
                type="checkbox"
                checked={dirsFirst}
                onChange={onToggleDirsFirst}
                className="accent-[var(--win-accent)] w-4 h-4 cursor-pointer"
              />
            </label>
          </section>

          {/* GTK settings.ini reader */}
          <section className="space-y-2 border-t border-[var(--win-border)] pt-4">
            <div className="flex items-center justify-between gap-2">
              <div>
                <div className="font-semibold text-[12px] text-[var(--win-fg-muted)]">
                  GTK Config Reader (~/.config/gtk-4.0/settings.ini)
                </div>
                <div className="text-[11px] text-[var(--win-fg-muted)]">
                  Active: {gtkSettings.themeName} · {gtkSettings.fontName} {gtkSettings.fontSizePx}px
                </div>
              </div>
              <button
                type="button"
                onClick={() => fileRef.current?.click()}
                className="inline-flex items-center gap-1.5 px-2.5 h-7 rounded-md bg-[var(--win-hover)] hover:bg-[var(--win-active)] text-[11.5px] cursor-pointer shrink-0"
              >
                <Upload size={12} />
                Import .ini
              </button>
              <input
                ref={fileRef}
                type="file"
                accept=".ini,.conf,.txt"
                onChange={handleImportIni}
                className="hidden"
              />
            </div>

            <div className="flex flex-wrap gap-1.5">
              {GTK_PRESETS.map((p) => (
                <button
                  key={p.label}
                  type="button"
                  onClick={() => {
                    setIniDraft(p.ini);
                    onApplyGtkIni(p.ini);
                  }}
                  className="px-2 py-1 rounded border border-[var(--win-border)] hover:bg-[var(--win-hover)] text-[11px] cursor-pointer"
                >
                  {p.label}
                </button>
              ))}
            </div>

            <textarea
              value={iniDraft}
              onChange={(e) => setIniDraft(e.target.value)}
              rows={7}
              spellCheck={false}
              className="w-full p-2.5 rounded-md bg-[rgb(var(--win-surface-rgb))] border border-[var(--win-border-strong)] focus:border-[var(--win-accent)] font-mono-tabular text-[11.5px] leading-relaxed outline-none resize-y"
              aria-label="GTK settings.ini editor"
            />
            <div className="flex justify-end">
              <button
                type="button"
                onClick={() => onApplyGtkIni(iniDraft)}
                className="px-3.5 h-7.5 rounded-md bg-[var(--win-accent)] hover:bg-[var(--win-accent-hover)] text-white text-[12px] font-medium cursor-pointer transition-colors"
              >
                Apply GTK Config
              </button>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
};
