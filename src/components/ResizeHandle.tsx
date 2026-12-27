import React, { useRef } from 'react';

interface ResizeHandleProps {
  orientation: 'vertical' | 'horizontal';
  onDragStart?: () => void;
  onDrag: (deltaPx: number) => void;
  onReset?: () => void;
  title?: string;
}

/**
 * Pointer-capture drag handle for smoothly resizing sidebar, split view,
 * info panel, and terminal drawer without losing drag focus over iframes or panes.
 */
export const ResizeHandle: React.FC<ResizeHandleProps> = ({
  orientation,
  onDragStart,
  onDrag,
  onReset,
  title = 'Drag to resize (double-click to reset)',
}) => {
  const startCoordRef = useRef<number | null>(null);

  const isVertical = orientation === 'vertical';

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    startCoordRef.current = isVertical ? e.clientX : e.clientY;
    onDragStart?.();
    e.currentTarget.setPointerCapture(e.pointerId);
    document.body.style.userSelect = 'none';
    document.body.style.cursor = isVertical ? 'col-resize' : 'row-resize';
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (startCoordRef.current === null) return;
    const current = isVertical ? e.clientX : e.clientY;
    onDrag(current - startCoordRef.current);
  };

  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (startCoordRef.current === null) return;
    startCoordRef.current = null;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    document.body.style.userSelect = '';
    document.body.style.cursor = '';
  };

  return (
    <div
      role="separator"
      aria-orientation={orientation}
      title={title}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      onDoubleClick={onReset}
      className={
        isVertical
          ? 'group relative w-[5px] -mx-[2px] z-20 shrink-0 cursor-col-resize select-none touch-none'
          : 'group relative h-[5px] -my-[2px] z-20 shrink-0 cursor-row-resize select-none touch-none'
      }
    >
      <div
        className={
          isVertical
            ? 'absolute inset-y-0 left-1/2 -translate-x-1/2 w-[1px] bg-[var(--win-border)] group-hover:w-[2px] group-hover:bg-[var(--win-accent)] group-active:w-[2px] group-active:bg-[var(--win-accent)] transition-colors duration-100'
            : 'absolute inset-x-0 top-1/2 -translate-y-1/2 h-[1px] bg-[var(--win-border)] group-hover:h-[2px] group-hover:bg-[var(--win-accent)] group-active:h-[2px] group-active:bg-[var(--win-accent)] transition-colors duration-100'
        }
      />
    </div>
  );
};
