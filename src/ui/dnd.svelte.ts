import {
  draggable,
  dropTargetForElements,
  monitorForElements,
} from "@atlaskit/pragmatic-drag-and-drop/element/adapter";
import { setCustomNativeDragPreview } from "@atlaskit/pragmatic-drag-and-drop/element/set-custom-native-drag-preview";
import type { Attachment } from "svelte/attachments";
import {
  renderDragPreview,
  unwrapDragData,
  wrapDragData,
  type DragGhostSpec,
  type EfkitDragPayload,
} from "#lib/dnd";

class DragStateStore {
  active = $state<EfkitDragPayload | null>(null);
  private installed = false;

  ensureMonitor() {
    if (this.installed || typeof window === "undefined") return;
    this.installed = true;
    monitorForElements({
      onDragStart: ({ source }) => {
        this.active = unwrapDragData(source.data);
      },
      onDrop: () => {
        this.active = null;
      },
    });
  }
}

export const dragState = new DragStateStore();

export interface DraggableParams {
  payload: EfkitDragPayload | (() => EfkitDragPayload);
  ghost?: DragGhostSpec;
  disabled?: boolean;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

export function efDraggable(params: DraggableParams): Attachment<HTMLElement> {
  return (node) => {
    dragState.ensureMonitor();
    if (params.disabled) return;
    const cleanup = draggable({
      element: node,
      canDrag: ({ input }) => {
        if (params.disabled) return false;
        const target = document.elementFromPoint(input.clientX, input.clientY) as HTMLElement | null;
        if (
          target &&
          target !== node &&
          node.contains(target) &&
          target.closest("input, textarea, select, [data-no-drag=\"true\"]")
        ) {
          return false;
        }
        return true;
      },
      getInitialData: () => {
        const resolved = typeof params.payload === "function" ? params.payload() : params.payload;
        return wrapDragData(resolved);
      },
      onGenerateDragPreview: params.ghost
        ? ({ nativeSetDragImage }) => {
            const spec = params.ghost!;
            setCustomNativeDragPreview({
              nativeSetDragImage,
              render: ({ container }) => {
                renderDragPreview(container, spec);
              },
            });
          }
        : undefined,
      onDragStart: () => {
        node.classList.add("ef-dragging");
        params.onDragStart?.();
      },
      onDrop: () => {
        node.classList.remove("ef-dragging");
        dragState.active = null;
        params.onDragEnd?.();
      },
    });
    return () => {
      node.classList.remove("ef-dragging");
      cleanup();
    };
  };
}

export interface DropZoneParams<TPayload extends EfkitDragPayload = EfkitDragPayload, TPos = "replace"> {
  accept: (payload: EfkitDragPayload) => payload is TPayload;
  computePosition?: (clientX: number, clientY: number, el: HTMLElement, payload: TPayload) => TPos;
  onDrop: (payload: TPayload, position: TPos) => void;
  onStateChange?: (state: { isOver: boolean; position: TPos | null }) => void;
  disabled?: boolean;
  sticky?: boolean;
}

export function efDropZone<TPayload extends EfkitDragPayload = EfkitDragPayload, TPos = "replace">(
  params: DropZoneParams<TPayload, TPos>
): Attachment<HTMLElement> {
  return (node) => {
    dragState.ensureMonitor();
    if (params.disabled) return;
    const cleanup = dropTargetForElements({
      element: node,
      getIsSticky: () => Boolean(params.sticky),
      canDrop: ({ source }) => {
        if (params.disabled) return false;
        const p = unwrapDragData(source.data);
        return p !== null && params.accept(p);
      },
      onDragEnter: ({ source, location }) => {
        const p = unwrapDragData(source.data);
        if (!p || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(location.current.input.clientX, location.current.input.clientY, node, p)
          : ("replace" as TPos);
        node.classList.add("ef-drop-active");
        params.onStateChange?.({ isOver: true, position: pos });
      },
      onDrag: ({ source, location }) => {
        const p = unwrapDragData(source.data);
        if (!p || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(location.current.input.clientX, location.current.input.clientY, node, p)
          : ("replace" as TPos);
        params.onStateChange?.({ isOver: true, position: pos });
      },
      onDragLeave: () => {
        node.classList.remove("ef-drop-active");
        params.onStateChange?.({ isOver: false, position: null });
      },
      onDrop: ({ source, location }) => {
        node.classList.remove("ef-drop-active");
        params.onStateChange?.({ isOver: false, position: null });
        const p = unwrapDragData(source.data);
        if (!p || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(location.current.input.clientX, location.current.input.clientY, node, p)
          : ("replace" as TPos);
        params.onDrop(p, pos);
      },
    });
    return () => {
      node.classList.remove("ef-drop-active");
      cleanup();
    };
  };
}
