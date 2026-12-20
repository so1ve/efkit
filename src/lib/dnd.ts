import type { DragEvent as ReactDragEvent } from "react";
import type { InstructionActionKind, TimelineActionKind } from "./combat";

/**
 * Unified, discriminated drag-and-drop payload across all efkit tools:
 * - Combat rotation track (move/insert action orbs)
 * - Combat squad slots (01..04 positioning), operators, & main-control token
 * - Combat weapons, 3-piece suits / 4-piece loadouts, and individual T4 pieces
 * - Dijiang room & shift operator assignments
 * - Upgrade planner goal priority queue & batch picker
 * - Essence recommender weapon list & picker
 */
export type CombatStepDragPayload =
  | {
      channel: "combat-step";
      mode: "move";
      fromIndex: number;
      visualKind?: TimelineActionKind;
    }
  | {
      channel: "combat-step";
      mode: "new";
      operatorName: string;
      kind: TimelineActionKind;
      action?: InstructionActionKind;
      formId?: string;
      waitSeconds?: number;
    };

export interface CombatSquadSlotDragPayload {
  channel: "combat-squad-slot";
  fromSlotIndex: number;
  operatorName: string;
}

export interface CombatOperatorDragPayload {
  channel: "combat-operator";
  operatorName: string;
  fromSlotIndex?: number;
}

export interface CombatMainControlDragPayload {
  channel: "combat-main-control";
  fromOperatorName: string;
}

export interface CombatWeaponDragPayload {
  channel: "combat-weapon";
  weaponId: string;
  weaponName: string;
  weaponType: number;
  weaponRanks?: [number, number, number];
  fromSlotIndex?: number;
}

export interface CombatSuitDragPayload {
  channel: "combat-suit";
  suitId: string;
  suitName: string;
  equipIds?: [string, string, string, string];
  fromSlotIndex?: number;
}

export interface CombatEquipPieceDragPayload {
  channel: "combat-equip-piece";
  equipId: string;
  equipName: string;
  part: 0 | 1 | 2;
  fromSlotIndex?: number;
  fromEquipSlot?: 0 | 1 | 2 | 3;
}

export interface DijiangOperatorDragPayload {
  channel: "dijiang-operator";
  operatorName: string;
  fromRoomKey?: string;
  fromShift?: "A" | "B";
}

export type PlannerGoalDragPayload =
  | {
      channel: "planner-goal";
      mode: "reorder";
      goalId: string;
      fromIndex: number;
      operatorName: string;
    }
  | {
      channel: "planner-goal";
      mode: "add-operator";
      operatorName: string;
    };

export type EssenceWeaponDragPayload =
  | {
      channel: "essence-weapon";
      mode: "reorder";
      weaponId: string;
      fromIndex: number;
      weaponName: string;
    }
  | {
      channel: "essence-weapon";
      mode: "add";
      weaponId: string;
      weaponName: string;
    };

export type EfkitDragPayload =
  | CombatStepDragPayload
  | CombatSquadSlotDragPayload
  | CombatOperatorDragPayload
  | CombatMainControlDragPayload
  | CombatWeaponDragPayload
  | CombatSuitDragPayload
  | CombatEquipPieceDragPayload
  | DijiangOperatorDragPayload
  | PlannerGoalDragPayload
  | EssenceWeaponDragPayload;

export type DragGhostSpec =
  | {
      kind: "orb";
      actionKind: TimelineActionKind;
    }
  | {
      kind: "pill";
      label: string;
      badge?: string;
      iconUrl?: string;
      tone?: "default" | "accent" | "dark";
    };

export const EFKIT_DND_MIME = "application/x-efkit-dnd";

let activeDragPayload: EfkitDragPayload | null = null;
let activeGhostEl: HTMLElement | null = null;
const dragListeners = new Set<() => void>();
let globalEndListenerInstalled = false;

function notifyDragListeners(): void {
  for (const fn of dragListeners) {
    fn();
  }
}

function ensureGlobalDragEndSafetyNet(): void {
  if (globalEndListenerInstalled || typeof window === "undefined") return;
  globalEndListenerInstalled = true;
  window.addEventListener("dragend", () => {
    if (activeDragPayload !== null || activeGhostEl !== null) {
      clearEfkitDrag();
    }
  });
  window.addEventListener("drop", () => {
    // Defer cleanup by one microtask so React onDrop handlers read activeDragPayload first
    setTimeout(() => {
      if (activeGhostEl !== null) {
        removeActiveGhost();
      }
    }, 0);
  });
}

export function subscribeActiveDrag(listener: () => void): () => void {
  ensureGlobalDragEndSafetyNet();
  dragListeners.add(listener);
  return () => {
    dragListeners.delete(listener);
  };
}

export function getActiveDragSnapshot(): EfkitDragPayload | null {
  return activeDragPayload;
}

function removeActiveGhost(): void {
  if (activeGhostEl && activeGhostEl.parentNode) {
    activeGhostEl.parentNode.removeChild(activeGhostEl);
  }
  activeGhostEl = null;
}

function resolveOrbGhostColors(kind: TimelineActionKind): {
  bg: string;
  border: string;
  dashed?: boolean;
} {
  if (kind === "ultimate_skill" || kind === "ultimate_p2") {
    return { bg: "#1d2129", border: "#f2ca27" };
  }
  if (kind === "combo_skill") {
    return { bg: "#192328", border: "#34d399" };
  }
  if (kind === "battle_skill") {
    return { bg: "#1d222b", border: "#4d7bb0" };
  }
  if (
    kind === "plunging_attack" ||
    kind === "liino_toggle" ||
    kind === "stance_cancel" ||
    kind === "field_pickup"
  ) {
    return { bg: "#271f1b", border: "#c7672c" };
  }
  if (kind === "wait_sp") {
    return { bg: "#7c776d", border: "#57534c", dashed: true };
  }
  return { bg: "#272a31", border: "#525660" };
}

function mountTemporaryGhost(e: ReactDragEvent, ghost: HTMLElement, ox: number, oy: number): void {
  document.body.appendChild(ghost);
  activeGhostEl = ghost;
  e.dataTransfer.setDragImage(ghost, ox, oy);
  requestAnimationFrame(() => {
    setTimeout(removeActiveGhost, 0);
  });
}

function attachOrbGhost(e: ReactDragEvent, kind: TimelineActionKind): void {
  if (typeof document === "undefined") return;
  removeActiveGhost();

  const colors = resolveOrbGhostColors(kind);
  const ghost = document.createElement("div");
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, {
    position: "fixed",
    top: "-200px",
    left: "-200px",
    width: "44px",
    height: "44px",
    borderRadius: "9999px",
    backgroundColor: colors.bg,
    border: `2px ${colors.dashed ? "dashed" : "solid"} ${colors.border}`,
    overflow: "hidden",
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    boxSizing: "border-box",
    pointerEvents: "none",
    zIndex: "-9999",
  });

  const sourceEl = e.currentTarget as HTMLElement | null;
  const iconImg = sourceEl?.querySelector("img");
  const iconSvg = sourceEl?.querySelector("svg:last-of-type, svg");
  if (iconImg) {
    const cloned = iconImg.cloneNode(true) as HTMLImageElement;
    const isPortraitFill =
      kind === "combo_skill" && iconImg.dataset.comboMainPortrait === "true";
    Object.assign(
      cloned.style,
      isPortraitFill
        ? {
            width: "40px",
            height: "40px",
            borderRadius: "9999px",
            objectFit: "cover",
          }
        : {
            width: "26px",
            height: "26px",
            objectFit: "contain",
          }
    );
    ghost.appendChild(cloned);
  } else if (iconSvg) {
    const cloned = iconSvg.cloneNode(true) as SVGElement;
    Object.assign(cloned.style, {
      width: "18px",
      height: "18px",
      color: "#ffffff",
    });
    ghost.appendChild(cloned);
  }

  mountTemporaryGhost(e, ghost, 22, 22);
}

function attachPillGhost(
  e: ReactDragEvent,
  spec: Extract<DragGhostSpec, { kind: "pill" }>
): void {
  if (typeof document === "undefined") return;
  removeActiveGhost();

  const isAccent = spec.tone === "accent";
  const isDark = spec.tone === "dark";
  const ghost = document.createElement("div");
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, {
    position: "fixed",
    top: "-200px",
    left: "-200px",
    height: "28px",
    maxWidth: "220px",
    padding: "0 10px",
    borderRadius: "6px",
    backgroundColor: isAccent ? "#f5d018" : isDark ? "#1c1e22" : "#ffffff",
    color: isAccent ? "#18181b" : isDark ? "#f8fafc" : "#18181b",
    border: isAccent
      ? "1.5px solid #18181b"
      : isDark
        ? "1.5px solid #f5d018"
        : "1.5px solid #27272a",
    boxShadow: "0 4px 12px rgba(0,0,0,0.18)",
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    fontSize: "12px",
    fontWeight: "700",
    whiteSpace: "nowrap",
    overflow: "hidden",
    boxSizing: "border-box",
    pointerEvents: "none",
    zIndex: "-9999",
  });

  if (spec.badge) {
    const badgeEl = document.createElement("span");
    badgeEl.textContent = spec.badge;
    Object.assign(badgeEl.style, {
      padding: "1px 4px",
      borderRadius: "3px",
      fontSize: "10px",
      fontWeight: "800",
      backgroundColor: isAccent ? "#18181b" : "#f5d018",
      color: isAccent ? "#ffffff" : "#18181b",
    });
    ghost.appendChild(badgeEl);
  }

  const sourceEl = e.currentTarget as HTMLElement | null;
  const fallbackImg = !spec.iconUrl ? sourceEl?.querySelector("img") : null;
  if (spec.iconUrl || fallbackImg) {
    const img = fallbackImg
      ? (fallbackImg.cloneNode(true) as HTMLImageElement)
      : document.createElement("img");
    if (spec.iconUrl) {
      img.src = spec.iconUrl;
    }
    Object.assign(img.style, {
      width: "18px",
      height: "18px",
      borderRadius: "3px",
      objectFit: "cover",
      flexShrink: "0",
    });
    ghost.appendChild(img);
  }

  const textEl = document.createElement("span");
  textEl.textContent = spec.label;
  Object.assign(textEl.style, {
    overflow: "hidden",
    textOverflow: "ellipsis",
  });
  ghost.appendChild(textEl);

  mountTemporaryGhost(e, ghost, 18, 14);
}

function inferDefaultGhost(payload: EfkitDragPayload): DragGhostSpec {
  switch (payload.channel) {
    case "combat-step":
      return {
        kind: "orb",
        actionKind:
          payload.mode === "new"
            ? payload.kind
            : (payload.visualKind ?? "battle_skill"),
      };
    case "combat-squad-slot":
      return {
        kind: "pill",
        badge: `0${payload.fromSlotIndex + 1}`,
        label: payload.operatorName,
        tone: "dark",
      };
    case "combat-operator":
      return {
        kind: "pill",
        label: payload.operatorName,
        tone: "default",
      };
    case "combat-main-control":
      return {
        kind: "pill",
        label: "实战主控",
        tone: "accent",
      };
    case "combat-weapon":
      return {
        kind: "pill",
        badge: "武器",
        label: payload.weaponName,
        tone: "default",
      };
    case "combat-suit":
      return {
        kind: "pill",
        badge: "配装",
        label: payload.suitName,
        tone: "default",
      };
    case "combat-equip-piece":
      return {
        kind: "pill",
        badge: payload.part === 0 ? "护甲" : payload.part === 1 ? "护手" : "配件",
        label: payload.equipName,
        tone: "default",
      };
    case "dijiang-operator":
      return {
        kind: "pill",
        badge: payload.fromShift ? `${payload.fromShift}班` : undefined,
        label: payload.operatorName,
        tone: "default",
      };
    case "planner-goal":
      return {
        kind: "pill",
        badge: payload.mode === "reorder" ? `#${payload.fromIndex + 1}` : "+目标",
        label: payload.operatorName,
        tone: "default",
      };
    case "essence-weapon":
      return {
        kind: "pill",
        badge: payload.mode === "reorder" ? `#${payload.fromIndex + 1}` : "+基质",
        label: payload.weaponName,
        tone: "default",
      };
  }
}

export function startEfkitDrag(
  e: ReactDragEvent,
  payload: EfkitDragPayload,
  ghost?: DragGhostSpec
): void {
  ensureGlobalDragEndSafetyNet();
  activeDragPayload = payload;
  notifyDragListeners();

  const resolvedGhost = ghost ?? inferDefaultGhost(payload);
  try {
    const isMove =
      (payload.channel === "combat-step" && payload.mode === "move") ||
      payload.channel === "combat-squad-slot" ||
      payload.channel === "combat-main-control" ||
      (payload.channel === "planner-goal" && payload.mode === "reorder") ||
      (payload.channel === "essence-weapon" && payload.mode === "reorder");
    e.dataTransfer.effectAllowed = isMove ? "copyMove" : "copy";
    const serialized = JSON.stringify(payload);
    e.dataTransfer.setData(EFKIT_DND_MIME, serialized);
    e.dataTransfer.setData("text/plain", serialized);

    if (resolvedGhost.kind === "orb") {
      attachOrbGhost(e, resolvedGhost.actionKind);
    } else {
      attachPillGhost(e, resolvedGhost);
    }
  } catch {
    // Sandboxed dataTransfer fallback: module-level activeDragPayload still drives in-page DnD
  }
}

export function clearEfkitDrag(): void {
  const changed = activeDragPayload !== null;
  activeDragPayload = null;
  removeActiveGhost();
  if (changed) {
    notifyDragListeners();
  }
}

export function readEfkitDrag(e?: ReactDragEvent): EfkitDragPayload | null {
  if (activeDragPayload) return activeDragPayload;
  if (!e) return null;
  try {
    const raw =
      e.dataTransfer.getData(EFKIT_DND_MIME) ||
      e.dataTransfer.getData("text/plain");
    if (!raw) return null;
    const parsed = JSON.parse(raw) as EfkitDragPayload;
    if (parsed && typeof parsed === "object" && "channel" in parsed) {
      return parsed;
    }
  } catch {
    return null;
  }
  return null;
}

export function computeLinearDropPosition(
  e: ReactDragEvent,
  axis: "x" | "y"
): "before" | "after" {
  const rect = e.currentTarget.getBoundingClientRect();
  if (axis === "x") {
    return e.clientX < rect.left + rect.width / 2 ? "before" : "after";
  }
  return e.clientY < rect.top + rect.height / 2 ? "before" : "after";
}

/**
 * Reorders an array item from `fromIndex` relative to `anchorIndex` (`before` | `after`).
 */
export function reorderArrayByDrop<T>(
  items: readonly T[],
  fromIndex: number,
  anchorIndex: number,
  position: "before" | "after"
): { next: T[]; toIndex: number } | null {
  if (
    fromIndex < 0 ||
    fromIndex >= items.length ||
    anchorIndex < 0 ||
    anchorIndex >= items.length
  ) {
    return null;
  }
  const next = [...items];
  const [moved] = next.splice(fromIndex, 1);
  let adjAnchor = anchorIndex;
  if (fromIndex < anchorIndex) {
    adjAnchor -= 1;
  }
  const toIndex =
    position === "before"
      ? Math.max(0, adjAnchor)
      : Math.min(next.length, adjAnchor + 1);
  if (toIndex === fromIndex) return null;
  next.splice(toIndex, 0, moved);
  return { next, toIndex };
}
