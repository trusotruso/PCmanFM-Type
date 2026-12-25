import React from 'react';
import { CheckCircle2, Send, X } from 'lucide-react';
import type { ToastMessage, TransferItem } from '../types/fs';

interface TransferToastsProps {
  transfers: TransferItem[];
  toasts: ToastMessage[];
  onDismissToast: (id: string) => void;
  onDismissTransfer: (id: string) => void;
}

export const TransferToasts: React.FC<TransferToastsProps> = ({
  transfers,
  toasts,
  onDismissToast,
  onDismissTransfer,
}) => {
  if (transfers.length === 0 && toasts.length === 0) return null;

  return (
    <div className="fixed bottom-9 right-4 z-40 flex flex-col gap-2 w-72 pointer-events-none">
      {transfers.map((tr) => (
        <div
          key={tr.id}
          className="pointer-events-auto fm-popover rounded-lg px-3 py-2.5 text-[12px] space-y-1.5"
        >
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 min-w-0">
              {tr.status === 'done' ? (
                <CheckCircle2 size={13} className="text-emerald-600 dark:text-emerald-400 shrink-0" />
              ) : (
                <Send size={13} className="text-[var(--win-accent)] shrink-0" />
              )}
              <span className="font-medium truncate">{tr.fileName}</span>
            </div>
            <button
              type="button"
              onClick={() => onDismissTransfer(tr.id)}
              className="text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] cursor-pointer"
              aria-label="Dismiss transfer"
            >
              <X size={12} />
            </button>
          </div>
          <div className="flex items-center justify-between text-[11px] text-[var(--win-fg-muted)]">
            <span className="truncate">
              {tr.status === 'done' ? `Sent to ${tr.deviceName}` : `Sending to ${tr.deviceName}…`}
            </span>
            <span className="font-mono-tabular">{Math.round(tr.progress)}%</span>
          </div>
          <div className="h-1 rounded-full bg-[var(--win-hover)] overflow-hidden">
            <div
              className="h-full bg-[var(--win-accent)] transition-all duration-150"
              style={{ width: `${tr.progress}%` }}
            />
          </div>
        </div>
      ))}

      {toasts.map((t) => (
        <div
          key={t.id}
          className={`pointer-events-auto fm-popover rounded-lg px-3 py-2 text-[12px] flex items-center justify-between gap-2 ${
            t.tone === 'error'
              ? 'border-red-500/50 text-red-700 dark:text-red-300'
              : t.tone === 'warning'
              ? 'border-amber-500/50'
              : ''
          }`}
        >
          <span className="truncate">{t.message}</span>
          <button
            type="button"
            onClick={() => onDismissToast(t.id)}
            className="text-[var(--win-fg-muted)] hover:text-[var(--win-fg)] cursor-pointer shrink-0"
            aria-label="Dismiss notification"
          >
            <X size={12} />
          </button>
        </div>
      ))}
    </div>
  );
};
