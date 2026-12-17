import type { TimelineActionKind } from "../lib/combat";

export type CombatDragPayload =
  | {
      type: "move";
      fromIndex: number;
    }
  | {
      type: "new";
      operatorName: string;
      kind: TimelineActionKind;
      waitSeconds?: number;
    };

export const COMBAT_DND_MIME = "application/x-efkit-combat-step";

let activeDragPayload: CombatDragPayload | null = null;
let activeGhostEl: HTMLElement | null = null;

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
    return { bg: "#23201b", border: "#f5c42b" };
  }
  if (kind === "combo_skill") {
    return { bg: "#1e7151", border: "#15533b" };
  }
  if (kind === "battle_skill") {
    return { bg: "#29598a", border: "#1d436b" };
  }
  if (
    kind === "plunging_attack" ||
    kind === "liino_toggle" ||
    kind === "stance_cancel" ||
    kind === "field_pickup"
  ) {
    return { bg: "#9b4b1d", border: "#743613" };
  }
  if (kind === "wait_sp") {
    return { bg: "#7c776d", border: "#57534c", dashed: true };
  }
  return { bg: "#55524c", border: "#3d3b36" };
}

function attachCircularOrbGhost(
  e: React.DragEvent,
  kind: TimelineActionKind
): void {
  if (typeof document === "undefined") return;
  removeActiveGhost();

  const colors = resolveOrbGhostColors(kind);
  const ghost = document.createElement("div");
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, {
    position: "fixed",
    top: "0px",
    left: "0px",
    width: "44px",
    height: "44px",
    borderRadius: "9999px",
    backgroundColor: colors.bg,
    border: `2px ${colors.dashed ? "dashed" : "solid"} ${colors.border}`,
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
    Object.assign(cloned.style, {
      width: "26px",
      height: "26px",
      objectFit: "contain",
    });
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

  document.body.appendChild(ghost);
  activeGhostEl = ghost;
  e.dataTransfer.setDragImage(ghost, 22, 22);
  requestAnimationFrame(() => {
    setTimeout(removeActiveGhost, 0);
  });
}

export function setActiveCombatDrag(
  e: React.DragEvent,
  payload: CombatDragPayload,
  visualKind?: TimelineActionKind
): void {
  activeDragPayload = payload;
  const kind: TimelineActionKind =
    visualKind ?? (payload.type === "new" ? payload.kind : "battle_skill");
  try {
    e.dataTransfer.effectAllowed = payload.type === "move" ? "move" : "copy";
    e.dataTransfer.setData(COMBAT_DND_MIME, JSON.stringify(payload));
    e.dataTransfer.setData("text/plain", JSON.stringify(payload));
    attachCircularOrbGhost(e, kind);
  } catch {
    // Ignore sandboxed dataTransfer errors; activeDragPayload handles in-page drag
  }
}

export function clearActiveCombatDrag(): void {
  activeDragPayload = null;
  removeActiveGhost();
}

export function readActiveCombatDrag(
  e?: React.DragEvent
): CombatDragPayload | null {
  if (activeDragPayload) return activeDragPayload;
  if (!e) return null;
  try {
    const raw =
      e.dataTransfer.getData(COMBAT_DND_MIME) ||
      e.dataTransfer.getData("text/plain");
    if (!raw) return null;
    const parsed = JSON.parse(raw) as CombatDragPayload;
    if (parsed && (parsed.type === "move" || parsed.type === "new")) {
      return parsed;
    }
  } catch {
    return null;
  }
  return null;
}
