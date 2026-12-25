import React from 'react';
import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Columns2,
  Eye,
  EyeOff,
  Filter,
  FolderOpen,
  FolderPlus,
  Grid,
  Info,
  List,
  Menu,
  Monitor,
  Moon,
  PanelLeft,
  RefreshCw,
  SlidersHorizontal,
  Sun,
  Terminal,
  Upload,
} from 'lucide-react';
import type { GtkSettings, ThemeMode, ViewMode } from '../types/fs';

interface ToolbarProps {
  canGoBack: boolean;
  canGoForward: boolean;
  canGoUp: boolean;
  onBack: () => void;
  onForward: () => void;
  onUp: () => void;
  onReload: () => void;
  showSidebar: boolean;
  onToggleSidebar: () => void;
  splitView: boolean;
  onToggleSplit: () => void;
  viewMode: ViewMode;
  onChangeViewMode: (mode: ViewMode) => void;
  showHidden: boolean;
  onToggleHidden: () => void;
  showFilter: boolean;
  onToggleFilter: () => void;
  showInfoPanel: boolean;
  onToggleInfoPanel: () => void;
  showTerminal: boolean;
  onToggleTerminal: () => void;
  onNewFolder: () => void;
  onUploadClick: () => void;
  onOpenLocalFolder: () => void;
  onOpenPreferences: () => void;
  opacity: number;
  onOpacityChange: (value: number) => void;
  themeMode: ThemeMode;
  resolvedDark: boolean;
  onCycleTheme: () => void;
  gtkSettings: GtkSettings;
  activeTitle: string;
}

const iconBtn =
  'inline-flex items-center justify-center h-7 w-7 rounded-md transition-colors duration-100 whitespace-nowrap shrink-0 cursor-pointer disabled:opacity-35 disabled:cursor-default';

export const Toolbar: React.FC<ToolbarProps> = ({
  canGoBack,
  canGoForward,
  canGoUp,
  onBack,
  onForward,
  onUp,
  onReload,
  showSidebar,
  onToggleSidebar,
  splitView,
  onToggleSplit,
  viewMode,
  onChangeViewMode,
  showHidden,
  onToggleHidden,
  showFilter,
  onToggleFilter,
  showInfoPanel,
  onToggleInfoPanel,
  showTerminal,
  onToggleTerminal,
  onNewFolder,
  onUploadClick,
  onOpenLocalFolder,
  onOpenPreferences,
  opacity,
  onOpacityChange,
  themeMode,
  resolvedDark,
  onCycleTheme,
  gtkSettings,
  activeTitle,
}) => {
  const showLabels = gtkSettings.toolbarStyle === 'both-horiz';
  const opacityPercent = Math.round(opacity * 100);

  return (
    <div className="fm-chrome border-b border-[var(--win-border)] select-none shrink-0">
      {/* Slim native-style title bar */}
      <div className="flex items-center justify-between gap-4 px-3 h-8 border-b border-[var(--win-border)]">
        <div className="flex items-center gap-2 min-w-0">
          <span className="font-semibold text-[13px] tracking-tight whitespace-nowrap shrink-0">
            PCManFM
          </span>
          <span className="text-[12px] text-[var(--win-fg-muted)] truncate">
            {activeTitle}
          </span>
        </div>

        <div className="flex items-center gap-3 shrink-0">
          {/* Background-only opacity slider */}
          <label
            className="flex items-center gap-2 text-[12px] text-[var(--win-fg-muted)] whitespace-nowrap shrink-0"
            title="Window background opacity (keeps text & icons at 100%). Double-click label to reset."
          >
            <span
              className="cursor-pointer hover:text-[var(--win-fg)] transition-colors"
              onDoubleClick={() => onOpacityChange(1)}
            >
              Opacity
            </span>
            <input
              type="range"
              min={0.25}
              max={1}
              step={0.01}
              value={opacity}
              onChange={(e) => onOpacityChange(parseFloat(e.target.value))}
              className="fm-slider w-20 sm:w-24"
              aria-label="Window background opacity"
            />
            <span className="font-mono-tabular text-[11px] w-8 text-right text-[var(--win-fg)]">
              {opacityPercent}%
            </span>
          </label>

          <button
            type="button"
            onClick={onCycleTheme}
            className={`${iconBtn} text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title={`Theme: ${themeMode === 'system' ? `System (${resolvedDark ? 'dark' : 'light'})` : themeMode}`}
            aria-label="Cycle theme mode"
          >
            {themeMode === 'system' ? (
              <Monitor size={14} />
            ) : resolvedDark ? (
              <Moon size={14} />
            ) : (
              <Sun size={14} />
            )}
          </button>

          <button
            type="button"
            onClick={onOpenPreferences}
            className={`${iconBtn} text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title="Preferences & GTK Config"
            aria-label="Preferences and GTK Config"
          >
            <SlidersHorizontal size={14} />
          </button>
        </div>
      </div>

      {/* Main navigation & Dolphin feature toolbar */}
      <div className="flex items-center justify-between gap-2 px-2 h-10 overflow-x-auto fm-scroll">
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={onToggleSidebar}
            className={`${iconBtn} ${
              showSidebar
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Sidebar (F9)"
            aria-label="Toggle Sidebar"
          >
            <PanelLeft size={15} />
          </button>

          <div className="w-px h-4 bg-[var(--win-border)] mx-1 shrink-0" />

          <button
            type="button"
            disabled={!canGoBack}
            onClick={onBack}
            className={`${iconBtn} text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title="Back (Alt+Left)"
            aria-label="Back"
          >
            <ArrowLeft size={15} />
          </button>
          <button
            type="button"
            disabled={!canGoForward}
            onClick={onForward}
            className={`${iconBtn} text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title="Forward (Alt+Right)"
            aria-label="Forward"
          >
            <ArrowRight size={15} />
          </button>
          <button
            type="button"
            disabled={!canGoUp}
            onClick={onUp}
            className={`${iconBtn} text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title="Up (Alt+Up / Backspace)"
            aria-label="Up"
          >
            <ArrowUp size={15} />
          </button>
          <button
            type="button"
            onClick={onReload}
            className={`${iconBtn} text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]`}
            title="Reload (F5)"
            aria-label="Reload"
          >
            <RefreshCw size={14} />
          </button>

          <div className="w-px h-4 bg-[var(--win-border)] mx-1 shrink-0" />

          {/* View mode segmented switcher */}
          <div className="flex items-center p-0.5 rounded-md bg-[var(--win-hover)] shrink-0">
            <button
              type="button"
              onClick={() => onChangeViewMode('icons')}
              className={`h-6 w-6 inline-flex items-center justify-center rounded transition-colors cursor-pointer ${
                viewMode === 'icons'
                  ? 'bg-[var(--win-accent)] text-white'
                  : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)]'
              }`}
              title="Icons View (Ctrl+1)"
              aria-label="Icons View"
            >
              <Grid size={13} />
            </button>
            <button
              type="button"
              onClick={() => onChangeViewMode('compact')}
              className={`h-6 w-6 inline-flex items-center justify-center rounded transition-colors cursor-pointer ${
                viewMode === 'compact'
                  ? 'bg-[var(--win-accent)] text-white'
                  : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)]'
              }`}
              title="Compact View (Ctrl+2)"
              aria-label="Compact View"
            >
              <Menu size={13} />
            </button>
            <button
              type="button"
              onClick={() => onChangeViewMode('details')}
              className={`h-6 w-6 inline-flex items-center justify-center rounded transition-colors cursor-pointer ${
                viewMode === 'details'
                  ? 'bg-[var(--win-accent)] text-white'
                  : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)]'
              }`}
              title="Details View with inline tree (Ctrl+3)"
              aria-label="Details View"
            >
              <List size={13} />
            </button>
          </div>
        </div>

        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={onNewFolder}
            className="inline-flex items-center gap-1.5 h-7 px-2 rounded-md text-[12px] text-[var(--win-fg)] hover:bg-[var(--win-hover)] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            title="New Folder (F10)"
          >
            <FolderPlus size={14} />
            {showLabels && <span>New</span>}
          </button>

          <button
            type="button"
            onClick={onUploadClick}
            className="inline-flex items-center gap-1.5 h-7 px-2 rounded-md text-[12px] text-[var(--win-fg)] hover:bg-[var(--win-hover)] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            title="Upload files from your computer into the current folder"
          >
            <Upload size={14} />
            <span className="hidden md:inline">Upload</span>
          </button>

          <button
            type="button"
            onClick={onOpenLocalFolder}
            className="inline-flex items-center gap-1.5 h-7 px-2 rounded-md text-[12px] text-[var(--win-fg)] hover:bg-[var(--win-hover)] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            title="Connect a real local folder via browser File System Access API"
          >
            <FolderOpen size={14} />
            <span className="hidden lg:inline">Mount Folder</span>
          </button>

          <div className="w-px h-4 bg-[var(--win-border)] mx-1 shrink-0" />

          <button
            type="button"
            onClick={onToggleHidden}
            className={`${iconBtn} ${
              showHidden
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Hidden Files (Ctrl+H)"
            aria-label="Toggle Hidden Files"
          >
            {showHidden ? <Eye size={15} /> : <EyeOff size={15} />}
          </button>

          <button
            type="button"
            onClick={onToggleFilter}
            className={`${iconBtn} ${
              showFilter
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Filter Bar (Ctrl+I or /)"
            aria-label="Toggle Filter Bar"
          >
            <Filter size={14} />
          </button>

          <button
            type="button"
            onClick={onToggleSplit}
            className={`${iconBtn} ${
              splitView
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Split View (F3)"
            aria-label="Toggle Split View"
          >
            <Columns2 size={15} />
          </button>

          <button
            type="button"
            onClick={onToggleTerminal}
            className={`${iconBtn} ${
              showTerminal
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Embedded Terminal (F4)"
            aria-label="Toggle Embedded Terminal"
          >
            <Terminal size={14} />
          </button>

          <button
            type="button"
            onClick={onToggleInfoPanel}
            className={`${iconBtn} ${
              showInfoPanel
                ? 'bg-[var(--win-active)] text-[var(--win-accent)]'
                : 'text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)]'
            }`}
            title="Toggle Information & Preview Panel (F11)"
            aria-label="Toggle Information Panel"
          >
            <Info size={15} />
          </button>
        </div>
      </div>
    </div>
  );
};
