import {
  useCallback,
  useRef,
  useState,
  useSyncExternalStore,
  type DragEvent as ReactDragEvent,
} from "react";
import { GripVertical } from "lucide-react";
import {
  clearEfkitDrag,
  getActiveDragSnapshot,
  readEfkitDrag,
  startEfkitDrag,
  subscribeActiveDrag,
  type DragGhostSpec,
  type EfkitDragPayload,
} from "../lib/dnd";

/**
 * Subscribes to the global active drag payload across the app so potential
 * drop zones can highlight compatibility while a drag is underway.
 */
export function useActiveDrag(): EfkitDragPayload | null {
  return useSyncExternalStore(
    subscribeActiveDrag,
    getActiveDragSnapshot,
    () => null
  );
}

export interface UseDraggableOptions {
  payload: EfkitDragPayload | (() => EfkitDragPayload);
  ghost?: DragGhostSpec;
  disabled?: boolean;
  stopPropagation?: boolean;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

export function useDraggable({
  payload,
  ghost,
  disabled = false,
  stopPropagation = false,
  onDragStart,
  onDragEnd,
}: UseDraggableOptions) {
  const [isDragging, setIsDragging] = useState(false);
  const optsRef = useRef({
    payload,
    ghost,
    disabled,
    stopPropagation,
    onDragStart,
    onDragEnd,
  });
  optsRef.current = {
    payload,
    ghost,
    disabled,
    stopPropagation,
    onDragStart,
    onDragEnd,
  };

  const handleDragStart = useCallback((e: ReactDragEvent<HTMLElement>) => {
    const cur = optsRef.current;
    if (cur.disabled) {
      e.preventDefault();
      return;
    }
    const targetEl = e.target as HTMLElement | null;
    if (
      targetEl &&
      targetEl !== e.currentTarget &&
      targetEl.closest('input, textarea, select, [data-no-drag="true"]')
    ) {
      e.preventDefault();
      return;
    }
    if (cur.stopPropagation) {
      e.stopPropagation();
    }
    const resolved =
      typeof cur.payload === "function" ? cur.payload() : cur.payload;
    startEfkitDrag(e, resolved, cur.ghost);
    setIsDragging(true);
    cur.onDragStart?.();
  }, []);

  const handleDragEnd = useCallback((e: ReactDragEvent<HTMLElement>) => {
    if (optsRef.current.stopPropagation) {
      e.stopPropagation();
    }
    setIsDragging(false);
    clearEfkitDrag();
    optsRef.current.onDragEnd?.();
  }, []);

  return {
    isDragging,
    dragProps: disabled
      ? ({
          draggable: false,
        } as const)
      : ({
          draggable: true,
          onDragStart: handleDragStart,
          onDragEnd: handleDragEnd,
        } as const),
  };
}

export interface UseDropZoneOptions<
  TPayload extends EfkitDragPayload = EfkitDragPayload,
  TPos = "replace",
> {
  accept: (payload: EfkitDragPayload) => payload is TPayload;
  computePosition?: (e: ReactDragEvent<HTMLElement>, payload: TPayload) => TPos;
  onDrop: (payload: TPayload, position: TPos, e: ReactDragEvent<HTMLElement>) => void;
  disabled?: boolean;
  stopPropagation?: boolean;
}

export function useDropZone<
  TPayload extends EfkitDragPayload = EfkitDragPayload,
  TPos = "replace",
>({
  accept,
  computePosition,
  onDrop,
  disabled = false,
  stopPropagation = false,
}: UseDropZoneOptions<TPayload, TPos>) {
  const activeDrag = useActiveDrag();
  const [isOver, setIsOver] = useState(false);
  const [position, setPosition] = useState<TPos | null>(null);

  const optsRef = useRef({
    accept,
    computePosition,
    onDrop,
    disabled,
    stopPropagation,
  });
  optsRef.current = {
    accept,
    computePosition,
    onDrop,
    disabled,
    stopPropagation,
  };

  const canAccept =
    !disabled && activeDrag !== null && accept(activeDrag);

  const handleDragEnter = useCallback((e: ReactDragEvent<HTMLElement>) => {
    const cur = optsRef.current;
    if (cur.disabled) return;
    const payload = readEfkitDrag(e);
    if (!payload || !cur.accept(payload)) return;
    e.preventDefault();
    if (cur.stopPropagation) {
      e.stopPropagation();
    }
    setIsOver(true);
    if (cur.computePosition) {
      setPosition(cur.computePosition(e, payload));
    }
  }, []);

  const handleDragOver = useCallback((e: ReactDragEvent<HTMLElement>) => {
    const cur = optsRef.current;
    if (cur.disabled) return;
    const payload = readEfkitDrag(e);
    if (!payload || !cur.accept(payload)) {
      if (isOver) {
        setIsOver(false);
        setPosition(null);
      }
      return;
    }
    e.preventDefault();
    if (cur.stopPropagation) {
      e.stopPropagation();
    }
    if (!isOver) {
      setIsOver(true);
    }
    if (cur.computePosition) {
      const nextPos = cur.computePosition(e, payload);
      setPosition((prev) => (prev === nextPos ? prev : nextPos));
    }
  }, [isOver]);

  const handleDragLeave = useCallback((e: ReactDragEvent<HTMLElement>) => {
    const related = e.relatedTarget as Node | null;
    if (related && e.currentTarget.contains(related)) {
      return;
    }
    setIsOver(false);
    setPosition(null);
  }, []);

  const handleDrop = useCallback((e: ReactDragEvent<HTMLElement>) => {
    const cur = optsRef.current;
    setIsOver(false);
    setPosition(null);
    if (cur.disabled) return;
    const payload = readEfkitDrag(e);
    if (!payload || !cur.accept(payload)) return;
    e.preventDefault();
    if (cur.stopPropagation) {
      e.stopPropagation();
    }
    const resolvedPos = cur.computePosition
      ? cur.computePosition(e, payload)
      : ("replace" as TPos);
    clearEfkitDrag();
    cur.onDrop(payload, resolvedPos, e);
  }, []);

  const effectiveIsOver = isOver && canAccept;

  return {
    isOver: effectiveIsOver,
    canAccept,
    position: effectiveIsOver ? position : null,
    dropProps: {
      onDragEnter: handleDragEnter,
      onDragOver: handleDragOver,
      onDragLeave: handleDragLeave,
      onDrop: handleDrop,
    },
  };
}

export function DragGrip({
  className = "",
  title,
}: {
  className?: string;
  title?: string;
}) {
  return (
    <span
      aria-hidden="true"
      title={title}
      className={`inline-flex shrink-0 cursor-grab items-center justify-center text-[var(--ink-muted)] transition-colors hover:text-[var(--ink)] active:cursor-grabbing ${className}`}
    >
      <GripVertical className="h-3.5 w-3.5" />
    </span>
  );
}
