import React from 'react';
import { Folder, Plus, Smartphone, Trash2, X } from 'lucide-react';
import type { TabState } from '../types/fs';
import { basename, isKdePath, isTrashPath } from '../utils/fsHelpers';

interface TabBarProps {
  tabs: TabState[];
  activeTabId: string;
  onSelectTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  onNewTab: () => void;
  alwaysShowTabs?: boolean;
  hideTabClose?: boolean;
  maxTabChars?: number;
}

export const TabBar: React.FC<TabBarProps> = ({
  tabs,
  activeTabId,
  onSelectTab,
  onCloseTab,
  onNewTab,
  alwaysShowTabs = true,
  hideTabClose = false,
  maxTabChars = 32,
}) => {
  if (!alwaysShowTabs && tabs.length <= 1) return null;

  const truncateLabel = (text: string) =>
    text.length > maxTabChars && maxTabChars > 3
      ? `${text.slice(0, maxTabChars - 1)}…`
      : text;

  return (
    <div className="fm-chrome flex items-center gap-0.5 px-2 h-8 border-b border-[var(--win-border)] overflow-x-auto fm-scroll shrink-0 select-none">
      {tabs.map((tab) => {
        const active = tab.id === activeTabId;
        const activePane = tab.activePaneId === 'left' ? tab.left : tab.right;
        const label = activePane.path === '/' ? '/' : basename(activePane.path);
        const displayLabel = truncateLabel(
          tab.splitView ? `${label} | ${basename(tab.right.path)}` : label
        );
        const kde = isKdePath(activePane.path);
        const trash = isTrashPath(activePane.path);

        return (
          <div
            key={tab.id}
            onClick={() => onSelectTab(tab.id)}
            onMouseDown={(e) => {
              if (e.button === 1 && tabs.length > 1) {
                e.preventDefault();
                onCloseTab(tab.id);
              }
            }}
            className={`group flex items-center gap-1.5 h-6.5 px-2.5 rounded-t-md text-[12px] max-w-[240px] min-w-[92px] cursor-pointer transition-colors shrink-0 border-b-2 ${
              active
                ? 'bg-[var(--win-active)] text-[var(--win-fg)] border-[var(--win-accent)] font-semibold'
                : 'text-[var(--win-fg-muted)] border-transparent hover:bg-[var(--win-hover)] hover:text-[var(--win-fg)]'
            }`}
            title={activePane.path}
          >
            {trash ? (
              <Trash2 size={12} className="shrink-0 opacity-80" />
            ) : kde ? (
              <Smartphone size={12} className="shrink-0 text-[var(--win-accent)]" />
            ) : (
              <Folder size={12} className="shrink-0 opacity-75" />
            )}
            <span className="truncate flex-1">{displayLabel}</span>
            {!hideTabClose && tabs.length > 1 && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseTab(tab.id);
                }}
                className="p-0.5 rounded opacity-60 hover:opacity-100 hover:bg-[var(--win-hover)] transition-opacity cursor-pointer"
                aria-label={`Close tab ${label}`}
              >
                <X size={11} />
              </button>
            )}
          </div>
        );
      })}
      <button
        type="button"
        onClick={onNewTab}
        className="inline-flex items-center justify-center h-6 w-6 rounded-md text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] hover:bg-[var(--win-hover)] transition-colors shrink-0 cursor-pointer ml-0.5"
        title="New Tab (Ctrl+T)"
        aria-label="New Tab"
      >
        <Plus size={13} />
      </button>
    </div>
  );
};
