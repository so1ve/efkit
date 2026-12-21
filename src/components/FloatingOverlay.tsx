import {
  createContext,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { X } from "lucide-react";

const BASE_OVERLAY_Z = 60;
const LAYER_Z_STEP = 4;
const VIEWPORT_MARGIN = 8;

interface OverlayLayer {
  id: string;
  parentId: string | null;
  getContent: () => HTMLElement | null;
  getAnchor: () => HTMLElement | null;
  onClose: () => void;
}

const LayerContext = createContext<{ id: string | null; depth: number }>({
  id: null,
  depth: 0,
});

const activeLayers: OverlayLayer[] = [];
let listenersBound = false;

function isDescendantOf(candidate: OverlayLayer, ancestorId: string): boolean {
  let pid = candidate.parentId;
  while (pid) {
    if (pid === ancestorId) return true;
    const parent = activeLayers.find((l) => l.id === pid);
    pid = parent?.parentId ?? null;
  }
  return false;
}

function isTargetInsideLayerSubtree(layer: OverlayLayer, target: Node): boolean {
  const content = layer.getContent();
  if (content && content.contains(target)) return true;
  const anchor = layer.getAnchor();
  if (anchor && anchor.contains(target)) return true;

  for (const other of activeLayers) {
    if (other.id === layer.id || !isDescendantOf(other, layer.id)) continue;
    const childContent = other.getContent();
    if (childContent && childContent.contains(target)) return true;
    const childAnchor = other.getAnchor();
    if (childAnchor && childAnchor.contains(target)) return true;
  }
  return false;
}

function handleDocumentPointerDown(e: PointerEvent) {
  const target = e.target as Node | null;
  if (!target || activeLayers.length === 0) return;

  // Snapshot from top to bottom so closing layers while iterating is safe.
  const snapshot = [...activeLayers].reverse();
  for (const layer of snapshot) {
    if (!isTargetInsideLayerSubtree(layer, target)) {
      layer.onClose();
    }
  }
}

function handleDocumentKeyDown(e: KeyboardEvent) {
  if (e.key !== "Escape" || activeLayers.length === 0) return;
  const top = activeLayers[activeLayers.length - 1];
  if (!top) return;
  e.preventDefault();
  top.onClose();
}

function syncGlobalListeners() {
  if (typeof document === "undefined") return;
  if (activeLayers.length > 0 && !listenersBound) {
    document.addEventListener("pointerdown", handleDocumentPointerDown, true);
    document.addEventListener("keydown", handleDocumentKeyDown, true);
    listenersBound = true;
  } else if (activeLayers.length === 0 && listenersBound) {
    document.removeEventListener("pointerdown", handleDocumentPointerDown, true);
    document.removeEventListener("keydown", handleDocumentKeyDown, true);
    listenersBound = false;
  }
}

function useOverlayLayer({
  open,
  contentRef,
  anchorRef,
  onClose,
}: {
  open: boolean;
  contentRef: RefObject<HTMLElement | null>;
  anchorRef?: RefObject<HTMLElement | null>;
  onClose: () => void;
}): { id: string; depth: number; zIndex: number } {
  const id = useId();
  const parent = useContext(LayerContext);
  const depth = parent.depth + 1;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    const layer: OverlayLayer = {
      id,
      parentId: parent.id,
      getContent: () => contentRef.current,
      getAnchor: () => anchorRef?.current ?? null,
      onClose: () => onCloseRef.current(),
    };
    activeLayers.push(layer);
    syncGlobalListeners();
    return () => {
      const idx = activeLayers.findIndex((l) => l.id === id);
      if (idx >= 0) activeLayers.splice(idx, 1);
      syncGlobalListeners();
    };
  }, [open, id, parent.id, contentRef, anchorRef]);

  return {
    id,
    depth,
    zIndex: BASE_OVERLAY_Z + depth * LAYER_Z_STEP,
  };
}

/**
 * SSR-safe responsive viewport query hook (`< 640px` by default).
 */
export function useIsMobileViewport(query = "(max-width: 639px)"): boolean {
  const [matches, setMatches] = useState<boolean>(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return false;
    }
    return window.matchMedia(query).matches;
  });

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return;
    }
    const mql = window.matchMedia(query);
    const update = () => setMatches(mql.matches);
    update();
    mql.addEventListener("change", update);
    return () => mql.removeEventListener("change", update);
  }, [query]);

  return matches;
}

export interface BottomSheetProps {
  open: boolean;
  title: string;
  onClose: () => void;
  /** Optional custom header replacing the default title row (close button still rendered unless omitted). */
  header?: ReactNode;
  role?: "dialog" | "listbox" | "menu";
  ariaLabel?: string;
  bodyClassName?: string;
  maxHeightClassName?: string;
  children: ReactNode;
}

/**
 * Unified mobile bottom drawer sheet rendered into `document.body` with nested layer stacking,
 * Escape dismissal, backdrop click-to-close, drag pill, and safe-area padding.
 */
export function BottomSheet({
  open,
  title,
  onClose,
  header,
  role = "dialog",
  ariaLabel,
  bodyClassName = "p-3",
  maxHeightClassName = "max-h-[82dvh]",
  children,
}: BottomSheetProps) {
  const backdropRef = useRef<HTMLDivElement>(null);
  const layer = useOverlayLayer({
    open,
    contentRef: backdropRef,
    onClose,
  });

  if (!open || typeof document === "undefined") return null;

  return createPortal(
    <LayerContext.Provider value={{ id: layer.id, depth: layer.depth }}>
      <div
        ref={backdropRef}
        data-ef-sheet-content="true"
        style={{ zIndex: layer.zIndex }}
        className="fixed inset-0 flex items-end justify-center bg-black/50 backdrop-blur-[1.5px]"
        onClick={onClose}
      >
        <div
          role={role}
          aria-modal="true"
          aria-label={ariaLabel ?? title}
          onClick={(e) => e.stopPropagation()}
          className={`flex ${maxHeightClassName} w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl`}
        >
          <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5">
            <span
              aria-hidden="true"
              className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
            />
          </div>
          {header ? (
            <header className="border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2">
              {header}
            </header>
          ) : (
            <header className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2">
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                {title}
              </span>
              <button
                type="button"
                onClick={onClose}
                aria-label="关闭弹窗"
                className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </header>
          )}
          <div
            className={`flex-1 overflow-y-auto overscroll-contain pb-[max(0.85rem,env(safe-area-inset-bottom))] ${bodyClassName}`}
          >
            {children}
          </div>
        </div>
      </div>
    </LayerContext.Provider>,
    document.body
  );
}

export interface ResponsivePopoverProps {
  open: boolean;
  title: string;
  onClose: () => void;
  /** Trigger or wrapper element used to anchor desktop fixed positioning and prevent outside-click double toggles. */
  anchorRef: RefObject<HTMLElement | null>;
  /** Preferred horizontal alignment relative to anchor on desktop. */
  align?: "start" | "center" | "end";
  /** Preferred vertical side relative to anchor on desktop. */
  side?: "bottom" | "top";
  /** Pixel gap between anchor edge and floating panel. */
  sideOffset?: number;
  /** Ensures floating panel is at least as wide as its anchor trigger. */
  matchAnchorWidth?: boolean;
  /** Maximum desktop height in pixels (further clamped to available viewport space). */
  maxDesktopHeight?: number;
  /** Media query switching between desktop popover and mobile bottom drawer. */
  mobileQuery?: string;
  /** Keep floating popover even on narrow screens (e.g. inline help tooltips). */
  disableMobileSheet?: boolean;
  /** Optional custom header for the mobile bottom drawer. */
  mobileHeader?: ReactNode;
  /** Whether the desktop panel itself scrolls (`true`, default) or uses a flex-column shell with an internal scroll region (`false`). */
  scrollable?: boolean;
  /** Additional classes for desktop floating surface (width, padding, overflow, etc.). */
  panelClassName?: string;
  /** Additional classes for mobile drawer body container. */
  mobileBodyClassName?: string;
  /** Mobile drawer max-height utility class. */
  mobileMaxHeightClassName?: string;
  role?: "dialog" | "listbox" | "menu";
  ariaLabel?: string;
  children: ReactNode;
}

/**
 * Single source of truth for floating dropdowns, popovers, and responsive mobile bottom drawers.
 *
 * - Desktop: portals to `document.body` with `position: fixed`, anchored cleanly outside the trigger
 *   via `getBoundingClientRect()`, auto-flipping vertically and clamping horizontally inside the viewport.
 * - Mobile: renders as a thumb-friendly `BottomSheet` drawer.
 * - Handles nested layers cleanly (Escape closes topmost layer; clicks inside child popovers never
 *   dismiss parent drawers).
 */
export function ResponsivePopover({
  open,
  title,
  onClose,
  anchorRef,
  align = "start",
  side = "bottom",
  sideOffset = 4,
  matchAnchorWidth = false,
  maxDesktopHeight,
  mobileQuery = "(max-width: 639px)",
  disableMobileSheet = false,
  mobileHeader,
  scrollable = true,
  panelClassName = "p-1",
  mobileBodyClassName = "p-3",
  mobileMaxHeightClassName = "max-h-[82dvh]",
  role,
  ariaLabel,
  children,
}: ResponsivePopoverProps) {
  const isMobile = useIsMobileViewport(mobileQuery);
  const useSheet = !disableMobileSheet && isMobile;
  const panelRef = useRef<HTMLDivElement>(null);

  const layer = useOverlayLayer({
    open: open && !useSheet,
    contentRef: panelRef,
    anchorRef,
    onClose,
  });

  useLayoutEffect(() => {
    if (!open || useSheet) return;

    const positionPanel = () => {
      const anchor = anchorRef.current;
      const panel = panelRef.current;
      if (!anchor || !panel) return;

      const anchorRect = anchor.getBoundingClientRect();
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const maxW = Math.max(120, vw - VIEWPORT_MARGIN * 2);

      panel.style.maxWidth = `${maxW}px`;
      if (matchAnchorWidth) {
        panel.style.minWidth = `${Math.min(Math.round(anchorRect.width), maxW)}px`;
      } else {
        panel.style.minWidth = "";
      }

      // Measure natural dimensions after width constraints are applied.
      const panelRect = panel.getBoundingClientRect();
      const panelW = Math.min(panelRect.width, maxW);

      const availBelow = Math.max(
        0,
        vh - anchorRect.bottom - sideOffset - VIEWPORT_MARGIN
      );
      const availAbove = Math.max(
        0,
        anchorRect.top - sideOffset - VIEWPORT_MARGIN
      );

      const naturalH = Math.max(panelRect.height, panel.scrollHeight);
      const capH = maxDesktopHeight
        ? Math.min(maxDesktopHeight, vh - VIEWPORT_MARGIN * 2)
        : vh - VIEWPORT_MARGIN * 2;
      const desiredH = Math.min(naturalH, capH);

      let placedSide: "bottom" | "top" = side;
      if (side === "bottom") {
        if (availBelow < desiredH && availAbove > availBelow) {
          placedSide = "top";
        }
      } else if (availAbove < desiredH && availBelow > availAbove) {
        placedSide = "bottom";
      }

      const availVertical = placedSide === "bottom" ? availBelow : availAbove;
      const clampedMaxH = Math.max(
        100,
        Math.floor(Math.min(capH, availVertical))
      );

      let left: number;
      if (align === "end") {
        left = anchorRect.right - panelW;
      } else if (align === "center") {
        left = anchorRect.left + (anchorRect.width - panelW) / 2;
      } else {
        left = anchorRect.left;
      }
      left = Math.round(
        Math.max(VIEWPORT_MARGIN, Math.min(left, vw - panelW - VIEWPORT_MARGIN))
      );

      panel.style.left = `${left}px`;
      panel.style.maxHeight = `${clampedMaxH}px`;
      panel.dataset.side = placedSide;

      if (placedSide === "bottom") {
        panel.style.top = `${Math.round(anchorRect.bottom + sideOffset)}px`;
        panel.style.bottom = "auto";
      } else {
        panel.style.top = "auto";
        panel.style.bottom = `${Math.round(vh - anchorRect.top + sideOffset)}px`;
      }

      panel.style.visibility = "visible";
    };

    positionPanel();

    const onScroll = (e: Event) => {
      const target = e.target as Node | null;
      if (target && panelRef.current?.contains(target)) return;
      positionPanel();
    };
    const onResize = () => positionPanel();

    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(positionPanel);
      if (anchorRef.current) ro.observe(anchorRef.current);
      if (panelRef.current) ro.observe(panelRef.current);
    }

    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
      ro?.disconnect();
    };
  }, [
    open,
    useSheet,
    anchorRef,
    align,
    side,
    sideOffset,
    matchAnchorWidth,
    maxDesktopHeight,
  ]);

  if (!open) return null;

  if (useSheet) {
    return (
      <BottomSheet
        open={open}
        title={title}
        header={mobileHeader}
        onClose={onClose}
        role={role ?? "dialog"}
        ariaLabel={ariaLabel ?? title}
        bodyClassName={mobileBodyClassName}
        maxHeightClassName={mobileMaxHeightClassName}
      >
        {children}
      </BottomSheet>
    );
  }

  if (typeof document === "undefined") return null;

  return createPortal(
    <LayerContext.Provider value={{ id: layer.id, depth: layer.depth }}>
      <div
        ref={panelRef}
        role={role}
        aria-label={ariaLabel ?? title}
        data-ef-popover="true"
        onClick={(e) => e.stopPropagation()}
        style={{
          position: "fixed",
          top: 0,
          left: 0,
          visibility: "hidden",
          zIndex: layer.zIndex,
        }}
        className={`${
          scrollable
            ? "overflow-y-auto overscroll-contain"
            : "flex flex-col overflow-hidden"
        } rounded-md border border-[var(--border-strong)] bg-[var(--surface)] shadow-xl ${panelClassName}`}
      >
        {children}
      </div>
    </LayerContext.Provider>,
    document.body
  );
}

export interface ResponsiveModalProps {
  open: boolean;
  title: string;
  onClose: () => void;
  /** Optional custom header (used on both desktop modal and mobile bottom sheet). */
  header?: ReactNode;
  ariaLabel?: string;
  maxWidthClassName?: string;
  bodyClassName?: string;
  mobileQuery?: string;
  children: ReactNode;
}

/**
 * Centered dialog modal on desktop (`>= 640px`) and `BottomSheet` drawer on mobile (`< 640px`),
 * portaled into `document.body` and participating in the nested overlay Escape/backdrop stack.
 */
export function ResponsiveModal({
  open,
  title,
  onClose,
  header,
  ariaLabel,
  maxWidthClassName = "max-w-xl",
  bodyClassName = "p-4",
  mobileQuery = "(max-width: 639px)",
  children,
}: ResponsiveModalProps) {
  const isMobile = useIsMobileViewport(mobileQuery);
  const backdropRef = useRef<HTMLDivElement>(null);

  const layer = useOverlayLayer({
    open: open && !isMobile,
    contentRef: backdropRef,
    onClose,
  });

  if (!open) return null;

  if (isMobile) {
    return (
      <BottomSheet
        open={open}
        title={title}
        header={header}
        ariaLabel={ariaLabel ?? title}
        onClose={onClose}
        bodyClassName={bodyClassName}
        maxHeightClassName="max-h-[86dvh]"
      >
        {children}
      </BottomSheet>
    );
  }

  if (typeof document === "undefined") return null;

  return createPortal(
    <LayerContext.Provider value={{ id: layer.id, depth: layer.depth }}>
      <div
        ref={backdropRef}
        data-ef-modal="true"
        style={{ zIndex: layer.zIndex }}
        className="fixed inset-0 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[1.5px]"
        onClick={onClose}
      >
        <div
          role="dialog"
          aria-modal="true"
          aria-label={ariaLabel ?? title}
          onClick={(e) => e.stopPropagation()}
          className={`flex max-h-[86vh] w-full ${maxWidthClassName} flex-col overflow-hidden rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl`}
        >
          {header ? (
            <header className="border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-4 py-2.5">
              {header}
            </header>
          ) : (
            <header className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-4 py-2.5">
              <span className="truncate text-sm font-bold text-[var(--ink)]">
                {title}
              </span>
              <button
                type="button"
                onClick={onClose}
                aria-label="关闭弹窗"
                className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </header>
          )}
          <div className={`flex-1 overflow-y-auto overscroll-contain ${bodyClassName}`}>
            {children}
          </div>
        </div>
      </div>
    </LayerContext.Provider>,
    document.body
  );
}

/**
 * Shared option row button for dropdown menus and popovers.
 * Enforces generous touch targets on mobile (`min-h-10`) and crisp density on desktop (`sm:min-h-0`).
 */
export function PopoverMenuItem({
  selected = false,
  tone = "accent",
  role,
  disabled = false,
  className = "",
  onClick,
  children,
}: {
  selected?: boolean;
  tone?: "accent" | "auto" | "neutral";
  role?: "option" | "menuitem";
  disabled?: boolean;
  className?: string;
  onClick?: () => void;
  children: ReactNode;
}) {
  const activeCls =
    tone === "auto"
      ? "bg-[var(--auto-bg)] font-bold text-[var(--ink)]"
      : tone === "neutral"
        ? "bg-[var(--surface-subtle)] font-semibold text-[var(--ink)]"
        : "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]";

  return (
    <button
      type="button"
      role={role}
      aria-selected={role === "option" ? selected : undefined}
      disabled={disabled}
      onClick={onClick}
      className={`flex min-h-10 w-full items-center justify-between gap-2 rounded px-2.5 py-2 text-left text-xs transition-colors disabled:opacity-40 sm:min-h-0 sm:px-2 sm:py-1.5 ${
        selected
          ? activeCls
          : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
      } ${className}`}
    >
      {children}
    </button>
  );
}
