import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  CONSUMABLE_EDITOR_LABELS,
  CONSUMABLE_LABELS,
} from "#lib/i18n/combat-consumables";
import {
  DERIVED_POLICY_MODE_LABELS,
  formatDerivedPolicyMeta,
  RESOLVED_ROLE_LABELS,
} from "#lib/i18n/combat-core";
import type {
  DerivedPolicyMeta,
  GearScope,
  ResolvedRole,
  TierSolutionReport,
} from "./api.gen";
import {
  getCombatCatalog,
  getEquipById,
  getPrebattlePotionById,
  getTacticalItemById,
  isCombatCatalogLoaded,
} from "./catalog";
import type {
  CombatPlannerState,
  ResolvedSlotLoadout,
  SlotUserInput,
} from "./types";

export const EQUIP_SLOT_LABELS = ["护甲", "护手", "配件1", "配件2"] as const;

export type EquipLockKind = "none" | "suit" | "pieces" | "full";

export interface SlotLockState {
  readonly isWeaponAutoScope: boolean;
  readonly isEquipAutoScope: boolean;
  readonly weaponLocked: boolean;
  readonly suitLocked: boolean;
  readonly lockedEquipSlots: readonly (0 | 1 | 2 | 3)[];
  readonly equipLockKind: EquipLockKind;
  readonly roleLocked: boolean;
  readonly tacticalLocked: boolean;
  readonly potionLocked: boolean;
  readonly hasAnyLock: boolean;
}

export type CombatLockItemKind =
  | "main_control"
  | "combo_priority"
  | "role"
  | "weapon"
  | "suit"
  | "equip_full"
  | "equip_piece"
  | "tactical"
  | "potion"
  | "auto_consumables"
  | "policy"
  | "custom_program";

export interface CombatLockItem {
  readonly id: string;
  readonly kind: CombatLockItemKind;
  readonly tone: "locked" | "auto" | "custom";
  readonly tag: string;
  readonly operatorId?: OperatorId;
  readonly slotIndex?: number;
  readonly equipSlot?: 0 | 1 | 2 | 3;
  readonly policyKey?: string;
  readonly value: string;
  readonly title: string;
  readonly clearLabel: string;
  readonly actionTarget?: "fine_tune" | "none";
}

/**
 * Single source of truth for what is locked on a squad slot under the active `gearScope`.
 * Card borders/lock buttons, mobile indicators, fine-tune drawer, and the Lock Bar all
 * derive from this exact state so card visuals and lock summary never diverge.
 */
export function inspectSlotLocks(
  slot: SlotUserInput,
  gearScope: GearScope,
): SlotLockState {
  const isWeaponAutoScope = gearScope === "weapons_and_equips";
  const isEquipAutoScope = gearScope !== "locked_only";
  const weaponLocked = isWeaponAutoScope && slot.weaponOverride !== null;
  const lockedEquipSlots: (0 | 1 | 2 | 3)[] = [];
  if (isEquipAutoScope) {
    for (const idx of [0, 1, 2, 3] as const) {
      if (slot.equipOverrides[idx] !== null) {
        lockedEquipSlots.push(idx);
      }
    }
  }
  const suitLocked =
    isEquipAutoScope &&
    slot.suitOverride !== null &&
    lockedEquipSlots.length === 0;
  const equipLockKind: EquipLockKind =
    lockedEquipSlots.length === 4
      ? "full"
      : lockedEquipSlots.length > 0
        ? "pieces"
        : suitLocked
          ? "suit"
          : "none";
  const roleLocked = slot.roleIntent !== "auto";
  const tacticalLocked = !slot.tacticalItemAuto && slot.tacticalItemId !== null;
  const potionLocked =
    !slot.prebattlePotionAuto && slot.prebattlePotionId !== null;

  return {
    isWeaponAutoScope,
    isEquipAutoScope,
    weaponLocked,
    suitLocked,
    lockedEquipSlots,
    equipLockKind,
    roleLocked,
    tacticalLocked,
    potionLocked,
    hasAnyLock:
      weaponLocked ||
      equipLockKind !== "none" ||
      roleLocked ||
      tacticalLocked ||
      potionLocked,
  };
}

export function inferActiveSuitFromEquipIds(
  equipIds: readonly (string | null | undefined)[],
): { id: string; name: string; count: number } | null {
  if (!isCombatCatalogLoaded()) return null;
  const counts = new Map<string, number>();
  for (const eid of equipIds) {
    if (!eid) continue;
    const eq = getEquipById(eid);
    if (!eq?.suitId) continue;
    counts.set(eq.suitId, (counts.get(eq.suitId) ?? 0) + 1);
  }
  const suits = getCombatCatalog().suits;
  let best: { id: string; name: string; count: number } | null = null;
  for (const [sid, count] of counts) {
    const suit = suits[sid];
    if (!suit || count < suit.equipCount) continue;
    if (!best || count > best.count) {
      best = { id: sid, name: suit.name, count };
    }
  }
  return best;
}

export function hasLockableAutoGear(
  state: CombatPlannerState,
  resolvedSquad: readonly ResolvedSlotLoadout[],
): boolean {
  if (state.customProgram !== null) return false;
  if (
    resolvedSquad.some(
      (slot) =>
        (slot.userInput.tacticalItemAuto && Boolean(slot.tacticalItemId)) ||
        (slot.userInput.prebattlePotionAuto && Boolean(slot.prebattlePotionId)),
    )
  ) {
    return true;
  }
  if (state.gearScope === "locked_only") return false;
  return state.squad.some((slot) => {
    const locks = inspectSlotLocks(slot, state.gearScope);
    if (locks.isWeaponAutoScope && !locks.weaponLocked) return true;
    return locks.isEquipAutoScope && locks.lockedEquipSlots.length < 4;
  });
}

export function buildCombatLockItems(params: {
  state: CombatPlannerState;
  resolvedSquad: readonly ResolvedSlotLoadout[];
  activeSolution: TierSolutionReport | null;
  derivedPolicyMetas: readonly DerivedPolicyMeta[];
}): CombatLockItem[] {
  const { state, resolvedSquad, activeSolution, derivedPolicyMetas } = params;
  const catalogLoaded = isCombatCatalogLoaded();
  const catalog = catalogLoaded ? getCombatCatalog() : null;
  const items: CombatLockItem[] = [];

  if (state.pinnedMainControl) {
    const opName = OPERATOR_META[state.pinnedMainControl].name;
    items.push({
      id: "main-control",
      kind: "main_control",
      tone: "locked",
      tag: "主控",
      operatorId: state.pinnedMainControl,
      value: "",
      title: `已锁定驻场主控：${opName}`,
      clearLabel: `解锁驻场主控 ${opName}`,
      actionTarget: "none",
    });
  }

  if (state.pinnedComboPriority && state.pinnedComboPriority.length >= 2) {
    const seqText = state.pinnedComboPriority
      .map((id) => OPERATOR_META[id]?.name ?? id)
      .join(" > ");
    items.push({
      id: "combo-priority",
      kind: "combo_priority",
      tone: "locked",
      tag: "连携顺序",
      value: seqText,
      title: `已固定游戏内连携优先级：${seqText}`,
      clearLabel: "恢复自动连携顺序",
      actionTarget: "none",
    });
  }

  for (let idx = 0; idx < state.squad.length; idx += 1) {
    const slot = state.squad[idx];
    const opId = slot.operatorId;
    const opName = OPERATOR_META[opId].name;
    const locks = inspectSlotLocks(slot, state.gearScope);

    if (locks.roleLocked) {
      const roleLabel = RESOLVED_ROLE_LABELS[slot.roleIntent as ResolvedRole];
      items.push({
        id: `role-${idx}-${opId}`,
        kind: "role",
        tone: "locked",
        tag: "定位",
        operatorId: opId,
        slotIndex: idx,
        value: roleLabel,
        title: `${opName}：已锁定定位为${roleLabel}`,
        clearLabel: `解锁 ${opName} 定位锁定`,
        actionTarget: "none",
      });
    }

    if (locks.weaponLocked && slot.weaponOverride) {
      const weaponName =
        catalog?.weapons[slot.weaponOverride]?.name ?? slot.weaponOverride;
      items.push({
        id: `weapon-${idx}-${opId}`,
        kind: "weapon",
        tone: "locked",
        tag: "武器",
        operatorId: opId,
        slotIndex: idx,
        value: weaponName,
        title: `${opName}：已锁定武器「${weaponName}」`,
        clearLabel: `解锁 ${opName} 武器 ${weaponName}`,
        actionTarget: "fine_tune",
      });
    }

    if (locks.equipLockKind === "suit" && slot.suitOverride) {
      const isScatter = slot.suitOverride === "__scatter__";
      const suitName = isScatter
        ? "散件混搭"
        : (catalog?.suits[slot.suitOverride]?.name ?? slot.suitOverride);
      const displayValue = isScatter ? "散件混搭" : `${suitName} 3件`;
      items.push({
        id: `suit-${idx}-${opId}`,
        kind: "suit",
        tone: "locked",
        tag: "套装",
        operatorId: opId,
        slotIndex: idx,
        value: displayValue,
        title: isScatter
          ? `${opName}：已锁定散件混搭`
          : `${opName}：已锁定「${suitName} 3件套」（散件由求解器自动最优搭配）`,
        clearLabel: `解锁 ${opName} 套装锁定`,
        actionTarget: "fine_tune",
      });
    } else if (locks.equipLockKind === "full") {
      const activeSuit = inferActiveSuitFromEquipIds(slot.equipOverrides);
      const pieceNames = slot.equipOverrides
        .map((eid, i) => {
          const name = eid && catalogLoaded ? (getEquipById(eid)?.name ?? eid) : "";
          return `${EQUIP_SLOT_LABELS[i]}：${name}`;
        })
        .join("\n");
      const summary = activeSuit ? `${activeSuit.name} 3件` : "散件 4件";
      items.push({
        id: `equip-full-${idx}-${opId}`,
        kind: "equip_full",
        tone: "locked",
        tag: "金装",
        operatorId: opId,
        slotIndex: idx,
        value: summary,
        title: `${opName} 已锁定全部 4 件金装（点击进入细调逐件管理）\n${pieceNames}`,
        clearLabel: `解锁 ${opName} 全部 4 件金装`,
        actionTarget: "fine_tune",
      });
    } else if (locks.equipLockKind === "pieces") {
      for (const equipSlot of locks.lockedEquipSlots) {
        const eid = slot.equipOverrides[equipSlot];
        if (!eid) continue;
        const eqName = catalogLoaded ? (getEquipById(eid)?.name ?? eid) : eid;
        const partLabel = EQUIP_SLOT_LABELS[equipSlot];
        items.push({
          id: `equip-piece-${idx}-${equipSlot}`,
          kind: "equip_piece",
          tone: "locked",
          tag: partLabel,
          operatorId: opId,
          slotIndex: idx,
          equipSlot,
          value: eqName,
          title: `${opName}：已锁定${partLabel}「${eqName}」（其余部位自动推荐）`,
          clearLabel: `解锁 ${opName} ${partLabel} ${eqName}`,
          actionTarget: "fine_tune",
        });
      }
    }
  }

  // Consumables: auto summary + per-operator manual locks (collapsing identical full-squad potion)
  let autoCount = 0;
  let eligibleTotal = 0;
  const autoLines: string[] = [];
  const manualPotions: { slotIndex: number; operatorId: OperatorId; id: string; name: string }[] = [];

  for (let idx = 0; idx < state.squad.length; idx += 1) {
    const slot = state.squad[idx];
    const resolved = resolvedSquad[idx];
    const opId = slot.operatorId;
    const opName = OPERATOR_META[opId].name;
    const charge = activeSolution?.chargeBySlot.find(
      (c) => c.slot === idx && c.operatorId === opId,
    );
    eligibleTotal += charge && !charge.acceptsSpConvert ? 1 : 2;

    const autoParts: string[] = [];
    if (slot.tacticalItemAuto) {
      autoCount += 1;
      const item = resolved?.tacticalItemId ? getTacticalItemById(resolved.tacticalItemId) : null;
      autoParts.push(item?.name ?? CONSUMABLE_EDITOR_LABELS.tactical.autoEmpty);
    } else if (slot.tacticalItemId) {
      const item = getTacticalItemById(slot.tacticalItemId);
      const name = item?.name ?? slot.tacticalItemId;
      items.push({
        id: `tactical-${idx}-${opId}`,
        kind: "tactical",
        tone: "locked",
        tag: "战术",
        operatorId: opId,
        slotIndex: idx,
        value: name,
        title: `${opName}：已指定战术物品「${name}」`,
        clearLabel: `清除 ${opName} 战术物品 ${name}`,
        actionTarget: "fine_tune",
      });
    }

    if (slot.prebattlePotionAuto) {
      autoCount += 1;
      const item = resolved?.prebattlePotionId
        ? getPrebattlePotionById(resolved.prebattlePotionId)
        : null;
      autoParts.push(item?.name ?? CONSUMABLE_EDITOR_LABELS.potion.autoEmpty);
    } else if (slot.prebattlePotionId) {
      const item = getPrebattlePotionById(slot.prebattlePotionId);
      manualPotions.push({
        slotIndex: idx,
        operatorId: opId,
        id: slot.prebattlePotionId,
        name: item?.name ?? slot.prebattlePotionId,
      });
    }

    if (autoParts.length > 0) {
      autoLines.push(`${opName}：${autoParts.join(" / ")}`);
    }
  }

  if (
    manualPotions.length === state.squad.length &&
    manualPotions.every((p) => p.id === manualPotions[0].id)
  ) {
    const shared = manualPotions[0];
    items.push({
      id: `potion-squad-${shared.id}`,
      kind: "potion",
      tone: "locked",
      tag: "料理",
      value: `全队 ${shared.name}`,
      title: `全队已指定战前料理 / 秘剂「${shared.name}」`,
      clearLabel: `清除全队战前料理 ${shared.name}`,
      actionTarget: "none",
    });
  } else {
    for (const p of manualPotions) {
      const opName = OPERATOR_META[p.operatorId].name;
      items.push({
        id: `potion-${p.slotIndex}-${p.operatorId}`,
        kind: "potion",
        tone: "locked",
        tag: "料理",
        operatorId: p.operatorId,
        slotIndex: p.slotIndex,
        value: p.name,
        title: `${opName}：已指定战前料理 / 秘剂「${p.name}」`,
        clearLabel: `清除 ${opName} 战前料理 ${p.name}`,
        actionTarget: "fine_tune",
      });
    }
  }

  if (autoCount > 0) {
    items.push({
      id: "auto-consumables",
      kind: "auto_consumables",
      tone: "auto",
      tag: CONSUMABLE_LABELS.auto,
      value:
        autoCount >= eligibleTotal
          ? CONSUMABLE_LABELS.allSquadBadge
          : `${autoCount}/${eligibleTotal}`,
      title: autoLines.join("\n") || CONSUMABLE_LABELS.autoHelp,
      clearLabel: CONSUMABLE_LABELS.disableAuto,
      actionTarget: "none",
    });
  }

  for (const [key, mode] of Object.entries(state.derivedPolicies)) {
    if (!mode || mode === "auto") continue;
    const meta = derivedPolicyMetas.find((m) => m.key === key);
    const modeLabel = DERIVED_POLICY_MODE_LABELS[mode];
    const opId = meta ? resolveOperatorId(meta.operatorId) ?? undefined : undefined;
    const formatted = meta
      ? formatDerivedPolicyMeta(meta)
      : { title: key, detail: "" };
    const opName = opId ? OPERATOR_META[opId].name : "";
    const shortTitle =
      opName && formatted.title.startsWith(`${opName} `)
        ? formatted.title.slice(opName.length + 1)
        : formatted.title;
    items.push({
      id: `policy-${key}`,
      kind: "policy",
      tone: "locked",
      tag: "策略",
      operatorId: opId,
      policyKey: key,
      value: `${shortTitle} / ${modeLabel}`,
      title: `${formatted.title}：${modeLabel}`,
      clearLabel: `恢复 ${formatted.title} 为自动权衡`,
      actionTarget: "none",
    });
  }

  if (state.customProgram !== null) {
    items.push({
      id: "custom-program",
      kind: "custom_program",
      tone: "custom",
      tag: "自定义轴",
      value: "",
      title: "当前使用手动编排时间轴，点击恢复自动排轴",
      clearLabel: "恢复自动排轴",
      actionTarget: "none",
    });
  }

  return items;
}
