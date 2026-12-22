import type { InstructionActionKind, TimelineActionKind } from "./combat";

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

export const EFKIT_DRAG_KEY = "__efkitDragPayload" as const;

export function wrapDragData(payload: EfkitDragPayload): Record<string, unknown> {
  return { [EFKIT_DRAG_KEY]: payload };
}

export function unwrapDragData(data: Record<string, unknown> | undefined): EfkitDragPayload | null {
  const val = data?.[EFKIT_DRAG_KEY];
  if (!val || typeof val !== "object" || !("channel" in val)) return null;
  return val as EfkitDragPayload;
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

export function renderDragPreview(container: HTMLElement, spec: DragGhostSpec): void {
  if (spec.kind === "orb") {
    const colors = resolveOrbGhostColors(spec.actionKind);
    const orb = document.createElement("div");
    orb.style.width = "36px";
    orb.style.height = "36px";
    orb.style.borderRadius = "9999px";
    orb.style.background = colors.bg;
    orb.style.border = `2.5px ${colors.dashed ? "dashed" : "solid"} ${colors.border}`;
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
    badge.style.background = spec.tone === "dark" ? "rgba(247,210,0,0.2)" : "rgba(0,0,0,0.08)";
    pill.appendChild(badge);
  }
  const txt = document.createElement("span");
  txt.textContent = spec.label;
  pill.appendChild(txt);
  container.appendChild(pill);
}

export function computeHorizontalEdge(el: HTMLElement, clientX: number): "before" | "after" {
  const rect = el.getBoundingClientRect();
  return clientX < rect.left + rect.width / 2 ? "before" : "after";
}

export function computeVerticalEdge(el: HTMLElement, clientY: number): "before" | "after" {
  const rect = el.getBoundingClientRect();
  return clientY < rect.top + rect.height / 2 ? "before" : "after";
}

export function reorderArrayByDrop<T>(
  list: readonly T[],
  fromIndex: number,
  anchorIndex: number,
  position: "before" | "after"
): { next: T[]; toIndex: number } | null {
  if (fromIndex < 0 || fromIndex >= list.length) return null;
  const rawInsert = position === "before" ? anchorIndex : anchorIndex + 1;
  const toIndex = rawInsert > fromIndex ? rawInsert - 1 : rawInsert;
  const clamped = Math.max(0, Math.min(list.length - 1, toIndex));
  if (clamped === fromIndex) return null;
  const next = [...list];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(clamped, 0, moved);
  return { next, toIndex: clamped };
}
