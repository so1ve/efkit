import {
  draggable,
  dropTargetForElements,
} from "@atlaskit/pragmatic-drag-and-drop/element/adapter";
import { setCustomNativeDragPreview } from "@atlaskit/pragmatic-drag-and-drop/element/set-custom-native-drag-preview";
import type { Attachment } from "svelte/attachments";
import { clamp } from "./math";

export type DragGhostSpec =
  | {
      kind: "circle";
      bg: string;
      border: string;
      dashed?: boolean;
    }
  | {
      kind: "pill";
      label: string;
      badge?: string;
      iconUrl?: string;
      tone?: "default" | "accent" | "dark";
    }
  | {
      kind: "custom";
      render: (container: HTMLElement) => void;
    };

const DRAG_PAYLOAD_KEY = "__efkitDragPayload" as const;

export function wrapDragData<T>(payload: T): Record<string, unknown> {
  return { [DRAG_PAYLOAD_KEY]: payload };
}

export function unwrapDragData<T = unknown>(
  data: Record<string, unknown> | undefined,
): T | null {
  if (!data || !(DRAG_PAYLOAD_KEY in data)) return null;
  const val = data[DRAG_PAYLOAD_KEY];
  return val === undefined || val === null ? null : (val as T);
}

export function isDragPayloadChannel<T extends { channel: string }>(
  payload: unknown,
  channel: T["channel"],
): payload is T {
  return (
    typeof payload === "object" &&
    payload !== null &&
    "channel" in payload &&
    (payload as { channel?: unknown }).channel === channel
  );
}

export function renderDragPreview(container: HTMLElement, spec: DragGhostSpec): void {
  if (spec.kind === "custom") {
    spec.render(container);
    return;
  }

  if (spec.kind === "circle") {
    const orb = document.createElement("div");
    orb.style.width = "36px";
    orb.style.height = "36px";
    orb.style.borderRadius = "9999px";
    orb.style.background = spec.bg;
    orb.style.border = `2.5px ${spec.dashed ? "dashed" : "solid"} ${spec.border}`;
    orb.style.boxShadow = "0 8px 20px rgba(0,0,0,0.34)";
    container.appendChild(orb);
    return;
  }

  const pill = document.createElement("div");
  pill.style.display = "inline-flex";
  pill.style.alignItems = "center";
  pill.style.gap = "6px";
  pill.style.padding = "5px 10px";
  pill.style.borderRadius = "6px";
  pill.style.fontSize = "12px";
  pill.style.fontWeight = "600";
  pill.style.whiteSpace = "nowrap";
  pill.style.boxShadow = "0 10px 24px rgba(0,0,0,0.28)";
  if (spec.tone === "accent") {
    pill.style.background = "#f7d200";
    pill.style.color = "#141413";
    pill.style.border = "1px solid rgba(20,20,19,0.2)";
  } else if (spec.tone === "dark") {
    pill.style.background = "#1d1f24";
    pill.style.color = "#f6f6f2";
    pill.style.border = "1px solid rgba(255,255,255,0.2)";
  } else {
    pill.style.background = "#ffffff";
    pill.style.color = "#1d1c19";
    pill.style.border = "1px solid #c5c4bb";
  }

  if (spec.iconUrl) {
    const img = document.createElement("img");
    img.src = spec.iconUrl;
    img.style.width = "18px";
    img.style.height = "18px";
    img.style.objectFit = "contain";
    img.style.borderRadius = "3px";
    pill.appendChild(img);
  }
  if (spec.badge) {
    const badge = document.createElement("span");
    badge.textContent = spec.badge;
    badge.style.fontSize = "10px";
    badge.style.padding = "1px 4px";
    badge.style.borderRadius = "3px";
    badge.style.background =
      spec.tone === "dark" ? "rgba(247,210,0,0.2)" : "rgba(0,0,0,0.08)";
    pill.appendChild(badge);
  }
  const txt = document.createElement("span");
  txt.textContent = spec.label;
  pill.appendChild(txt);
  container.appendChild(pill);
}

export function computeHorizontalEdge(
  el: HTMLElement,
  clientX: number,
): "before" | "after" {
  const rect = el.getBoundingClientRect();
  return clientX < rect.left + rect.width / 2 ? "before" : "after";
}

export function computeVerticalEdge(
  el: HTMLElement,
  clientY: number,
): "before" | "after" {
  const rect = el.getBoundingClientRect();
  return clientY < rect.top + rect.height / 2 ? "before" : "after";
}

export function reorderArrayByDrop<T>(
  list: readonly T[],
  fromIndex: number,
  anchorIndex: number,
  position: "before" | "after",
): { next: T[]; toIndex: number } | null {
  if (fromIndex < 0 || fromIndex >= list.length) return null;
  const rawInsert = position === "before" ? anchorIndex : anchorIndex + 1;
  const toIndex = rawInsert > fromIndex ? rawInsert - 1 : rawInsert;
  const clamped = clamp(toIndex, 0, list.length - 1);
  if (clamped === fromIndex) return null;
  const next = [...list];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(clamped, 0, moved);
  return { next, toIndex: clamped };
}

export interface DraggableParams<TPayload> {
  payload: TPayload | (() => TPayload);
  ghost?: DragGhostSpec;
  disabled?: boolean;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

export function efDraggable<TPayload>(
  params: DraggableParams<TPayload>,
): Attachment<HTMLElement> {
  return (node) => {
    if (params.disabled) return;
    const cleanup = draggable({
      element: node,
      canDrag: ({ input }) => {
        if (params.disabled) return false;
        const target = document.elementFromPoint(
          input.clientX,
          input.clientY,
        ) as HTMLElement | null;
        if (
          target &&
          target !== node &&
          node.contains(target) &&
          target.closest('input, textarea, select, [data-no-drag="true"]')
        ) {
          return false;
        }
        return true;
      },
      getInitialData: () => {
        const resolved =
          typeof params.payload === "function"
            ? (params.payload as () => TPayload)()
            : params.payload;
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
        params.onDragEnd?.();
      },
    });
    return () => {
      node.classList.remove("ef-dragging");
      cleanup();
    };
  };
}

export interface DropZoneParams<TPayload, TPos = "replace"> {
  accept: (payload: unknown) => payload is TPayload;
  computePosition?: (
    clientX: number,
    clientY: number,
    el: HTMLElement,
    payload: TPayload,
  ) => TPos;
  onDrop: (payload: TPayload, position: TPos) => void;
  onStateChange?: (state: { isOver: boolean; position: TPos | null }) => void;
  disabled?: boolean;
  sticky?: boolean;
}

export function efDropZone<TPayload, TPos = "replace">(
  params: DropZoneParams<TPayload, TPos>,
): Attachment<HTMLElement> {
  return (node) => {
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
        if (p === null || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(
              location.current.input.clientX,
              location.current.input.clientY,
              node,
              p,
            )
          : ("replace" as TPos);
        node.classList.add("ef-drop-active");
        params.onStateChange?.({ isOver: true, position: pos });
      },
      onDrag: ({ source, location }) => {
        const p = unwrapDragData(source.data);
        if (p === null || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(
              location.current.input.clientX,
              location.current.input.clientY,
              node,
              p,
            )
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
        if (p === null || !params.accept(p)) return;
        const pos = params.computePosition
          ? params.computePosition(
              location.current.input.clientX,
              location.current.input.clientY,
              node,
              p,
            )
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
