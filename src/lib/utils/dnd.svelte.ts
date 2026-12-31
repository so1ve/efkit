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

export type TouchDragActivation = "immediate" | "horizontal" | "hold";

export interface DraggableParams<TPayload> {
  payload: TPayload | (() => TPayload);
  ghost?: DragGhostSpec;
  disabled?: boolean;
  /**
   * Controls how touch/pen gestures start a drag on mobile devices:
   * - `"immediate"`: for dedicated drag grips (`touch-action: none`, starts on 5px move or 160ms hold).
   * - `"horizontal"`: for horizontal reorder strips on vertically scrolling pages (`touch-action: pan-y`, starts on horizontal swipe or 190ms hold).
   * - `"hold"` (default): for clickable items inside scrollable containers (starts after 190ms stationary press; movement cancels so scrolling stays smooth).
   */
  touchActivation?: TouchDragActivation;
  onDragStart?: () => void;
  onDragEnd?: () => void;
}

interface TouchDropZoneEntry {
  node: HTMLElement;
  accept: (payload: unknown) => boolean;
  computePosition?: (
    clientX: number,
    clientY: number,
    el: HTMLElement,
    payload: unknown,
  ) => unknown;
  onDrop: (payload: unknown, position: unknown) => void;
  onStateChange?: (state: { isOver: boolean; position: unknown }) => void;
  disabled: boolean;
  sticky: boolean;
}

const touchDropZones = new Map<HTMLElement, TouchDropZoneEntry>();

let activeTouchSession = false;
let suppressClickTimer: ReturnType<typeof setTimeout> | null = null;

function armClickSuppressor(): void {
  if (typeof window === "undefined") return;
  const suppress = (ev: MouseEvent) => {
    ev.preventDefault();
    ev.stopPropagation();
    ev.stopImmediatePropagation();
  };
  window.addEventListener("click", suppress, { capture: true, once: true });
  if (suppressClickTimer !== null) clearTimeout(suppressClickTimer);
  suppressClickTimer = setTimeout(() => {
    window.removeEventListener("click", suppress, { capture: true });
    suppressClickTimer = null;
  }, 350);
}

function isBlockedDragTarget(node: HTMLElement, target: HTMLElement | null): boolean {
  return Boolean(
    target &&
      target !== node &&
      node.contains(target) &&
      target.closest('input, textarea, select, [data-no-drag="true"]'),
  );
}

function resolveTouchDropTarget(
  clientX: number,
  clientY: number,
  payload: unknown,
  prev: TouchDropZoneEntry | null,
): TouchDropZoneEntry | null {
  if (typeof document.elementsFromPoint === "function") {
    const stack = document.elementsFromPoint(clientX, clientY);
    for (const el of stack) {
      const entry = touchDropZones.get(el as HTMLElement);
      if (entry && !entry.disabled && entry.accept(payload)) {
        return entry;
      }
    }
  }
  if (
    prev &&
    prev.sticky &&
    touchDropZones.get(prev.node) === prev &&
    !prev.disabled &&
    prev.accept(payload)
  ) {
    return prev;
  }
  return null;
}

function createTouchGhost(node: HTMLElement, spec?: DragGhostSpec): HTMLElement {
  const host = document.createElement("div");
  host.className = "ef-touch-ghost";
  if (spec) {
    renderDragPreview(host, spec);
  } else {
    const fallbackLabel = node.textContent?.replace(/\s+/g, " ").trim().slice(0, 24) || "拖动中";
    renderDragPreview(host, { kind: "pill", label: fallbackLabel, tone: "dark" });
  }
  document.body.appendChild(host);
  return host;
}

function positionTouchGhost(ghost: HTMLElement, x: number, y: number): void {
  ghost.style.transform = `translate3d(${Math.round(x)}px, ${Math.round(y)}px, 0) translate(-50%, -125%)`;
}

function attachTouchDraggable<TPayload>(
  node: HTMLElement,
  params: DraggableParams<TPayload>,
): () => void {
  const mode: TouchDragActivation = params.touchActivation ?? "hold";
  const prevTouchAction = node.style.touchAction;
  if (mode === "immediate") {
    node.style.touchAction = "none";
  } else if (mode === "horizontal") {
    node.style.touchAction = "pan-y";
  }

  let cleanupSession: (() => void) | null = null;

  const onPointerDown = (downEv: PointerEvent) => {
    if (
      params.disabled ||
      activeTouchSession ||
      !downEv.isPrimary ||
      downEv.pointerType === "mouse"
    ) {
      return;
    }
    if (isBlockedDragTarget(node, downEv.target as HTMLElement | null)) {
      return;
    }

    const pointerId = downEv.pointerId;
    const startX = downEv.clientX;
    const startY = downEv.clientY;
    let lastX = startX;
    let lastY = startY;
    let activated = false;
    let payload: TPayload | null = null;
    let ghostEl: HTMLElement | null = null;
    let hoveredZone: TouchDropZoneEntry | null = null;
    let hoveredPos: unknown = null;
    let scrollRaf: number | null = null;

    const clearHovered = () => {
      if (!hoveredZone) return;
      hoveredZone.node.classList.remove("ef-drop-active");
      hoveredZone.onStateChange?.({ isOver: false, position: null });
      hoveredZone = null;
      hoveredPos = null;
    };

    const updateHover = (x: number, y: number) => {
      if (!activated || payload === null) return;
      const next = resolveTouchDropTarget(x, y, payload, hoveredZone);
      if (next !== hoveredZone) {
        clearHovered();
        hoveredZone = next;
        if (hoveredZone) {
          hoveredZone.node.classList.add("ef-drop-active");
        }
      }
      if (hoveredZone) {
        const pos = hoveredZone.computePosition
          ? hoveredZone.computePosition(x, y, hoveredZone.node, payload)
          : "replace";
        hoveredPos = pos;
        hoveredZone.onStateChange?.({ isOver: true, position: pos });
      }
    };

    const stopAutoScroll = () => {
      if (scrollRaf !== null) {
        cancelAnimationFrame(scrollRaf);
        scrollRaf = null;
      }
    };

    const stepAutoScroll = () => {
      scrollRaf = null;
      if (!activated) return;
      const margin = 56;
      const vh = window.innerHeight;
      let deltaY = 0;
      if (lastY < margin) {
        deltaY = -Math.ceil(((margin - lastY) / margin) * 12);
      } else if (lastY > vh - margin) {
        deltaY = Math.ceil(((lastY - (vh - margin)) / margin) * 12);
      }
      if (deltaY !== 0) {
        window.scrollBy(0, deltaY);
        updateHover(lastX, lastY);
        scrollRaf = requestAnimationFrame(stepAutoScroll);
      }
    };

    const scheduleAutoScroll = () => {
      if (!activated || scrollRaf !== null) return;
      const margin = 56;
      if (lastY < margin || lastY > window.innerHeight - margin) {
        scrollRaf = requestAnimationFrame(stepAutoScroll);
      }
    };

    const activateDrag = () => {
      if (activated || params.disabled) return;
      activated = true;
      activeTouchSession = true;
      payload =
        typeof params.payload === "function"
          ? (params.payload as () => TPayload)()
          : params.payload;
      try {
        navigator.vibrate?.(12);
      } catch {
        // Ignore browsers blocking vibration without prior gesture
      }
      node.classList.add("ef-dragging");
      document.body.classList.add("ef-touch-dragging");
      params.onDragStart?.();
      ghostEl = createTouchGhost(node, params.ghost);
      positionTouchGhost(ghostEl, lastX, lastY);
      updateHover(lastX, lastY);
    };

    const holdDelayMs = mode === "immediate" ? 160 : 190;
    let holdTimer: ReturnType<typeof setTimeout> | null = setTimeout(() => {
      holdTimer = null;
      activateDrag();
    }, holdDelayMs);

    const clearHoldTimer = () => {
      if (holdTimer !== null) {
        clearTimeout(holdTimer);
        holdTimer = null;
      }
    };

    const finish = (commit: boolean) => {
      clearHoldTimer();
      stopAutoScroll();
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerCancel);
      window.removeEventListener("touchmove", onTouchMove);
      window.removeEventListener("contextmenu", onContextMenu, { capture: true });
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", onBlur);
      cleanupSession = null;

      if (!activated) return;

      armClickSuppressor();
      ghostEl?.remove();
      ghostEl = null;
      node.classList.remove("ef-dragging");
      document.body.classList.remove("ef-touch-dragging");
      activeTouchSession = false;

      const finalTarget = hoveredZone;
      const finalPayload = payload;
      const finalPos =
        finalTarget && finalPayload !== null
          ? finalTarget.computePosition
            ? finalTarget.computePosition(lastX, lastY, finalTarget.node, finalPayload)
            : (hoveredPos ?? "replace")
          : hoveredPos;
      clearHovered();

      if (
        commit &&
        finalTarget &&
        finalPayload !== null &&
        !finalTarget.disabled &&
        finalTarget.accept(finalPayload)
      ) {
        finalTarget.onDrop(finalPayload, finalPos);
      }
      params.onDragEnd?.();
    };

    const onPointerMove = (moveEv: PointerEvent) => {
      if (moveEv.pointerId !== pointerId) return;
      lastX = moveEv.clientX;
      lastY = moveEv.clientY;

      if (!activated) {
        const dx = Math.abs(lastX - startX);
        const dy = Math.abs(lastY - startY);
        const dist = Math.hypot(dx, dy);
        if (mode === "immediate") {
          if (dist >= 5) {
            clearHoldTimer();
            activateDrag();
          }
        } else if (mode === "horizontal") {
          if (dx >= 8 && dx >= dy * 1.2) {
            clearHoldTimer();
            activateDrag();
          } else if (dy >= 10 && dy > dx) {
            finish(false);
          }
        } else if (dist >= 10) {
          finish(false);
        }
        return;
      }

      if (ghostEl) positionTouchGhost(ghostEl, lastX, lastY);
      updateHover(lastX, lastY);
      scheduleAutoScroll();
    };

    const onTouchMove = (touchEv: TouchEvent) => {
      if ((activated || mode === "immediate") && touchEv.cancelable) {
        touchEv.preventDefault();
      }
    };

    const onPointerUp = (upEv: PointerEvent) => {
      if (upEv.pointerId !== pointerId) return;
      lastX = upEv.clientX;
      lastY = upEv.clientY;
      finish(true);
    };

    const onPointerCancel = (cancelEv: PointerEvent) => {
      if (cancelEv.pointerId !== pointerId) return;
      finish(false);
    };

    const onContextMenu = (ctxEv: Event) => {
      ctxEv.preventDefault();
    };

    const onKeyDown = (keyEv: KeyboardEvent) => {
      if (keyEv.key === "Escape") finish(false);
    };

    const onBlur = () => finish(false);

    cleanupSession = () => finish(false);
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
    window.addEventListener("touchmove", onTouchMove, { passive: false });
    window.addEventListener("contextmenu", onContextMenu, { capture: true });
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", onBlur);
  };

  node.addEventListener("pointerdown", onPointerDown);
  return () => {
    node.removeEventListener("pointerdown", onPointerDown);
    cleanupSession?.();
    node.style.touchAction = prevTouchAction;
  };
}

export function efDraggable<TPayload>(
  params: DraggableParams<TPayload>,
): Attachment<HTMLElement> {
  return (node) => {
    if (params.disabled) return;
    const cleanupMouse = draggable({
      element: node,
      canDrag: ({ input }) => {
        if (params.disabled) return false;
        const target = document.elementFromPoint(
          input.clientX,
          input.clientY,
        ) as HTMLElement | null;
        return !isBlockedDragTarget(node, target);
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
    const cleanupTouch = attachTouchDraggable(node, params);
    return () => {
      node.classList.remove("ef-dragging");
      cleanupTouch();
      cleanupMouse();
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
    const touchEntry: TouchDropZoneEntry = {
      node,
      accept: params.accept,
      computePosition: params.computePosition
        ? (x, y, el, p) => params.computePosition!(x, y, el, p as TPayload)
        : undefined,
      onDrop: (p, pos) => params.onDrop(p as TPayload, pos as TPos),
      onStateChange: params.onStateChange
        ? (s) => params.onStateChange!({ isOver: s.isOver, position: s.position as TPos | null })
        : undefined,
      disabled: Boolean(params.disabled),
      sticky: Boolean(params.sticky),
    };
    touchDropZones.set(node, touchEntry);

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
      touchDropZones.delete(node);
      node.classList.remove("ef-drop-active");
      cleanup();
    };
  };
}
