import { useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  GripVertical,
  RotateCcw,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  allowedRolesForOperator,
  ATTR_LABELS,
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  isFixedUtilityOperator,
  pickEquipSetForSuit,
  PURE_UTILITY_SUIT_OPERATORS,
  recommendGearForRole,
  ROLE_LABELS,
  weaponRefineFromRanks,
  type CombatElement,
  type CombatRole,
  type CombatT4Equip,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
  type StartMode,
} from "../lib/combat";
import {
  clearEfkitDrag,
  startEfkitDrag,
  type CombatEquipPieceDragPayload,
  type CombatMainControlDragPayload,
  type CombatOperatorDragPayload,
  type CombatSquadSlotDragPayload,
  type CombatSuitDragPayload,
  type CombatWeaponDragPayload,
} from "../lib/dnd";
import type { OperatorProfileEntry } from "../lib/profile";
import { useActiveDrag, useDraggable, useDropZone } from "./dnd";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  LevelInput,
  rarityColorVar,
  SearchInput,
  SegmentedControl,
  SelectMenu,
  SkillLevelSelect,
  SlashDivider,
  StageLevelControl,
  usePopoverDismiss,
  WeaponPicker,
} from "./OperatorControls";

const ELEMENT_FILTER_OPTIONS: readonly {
  value: "ALL" | CombatElement;
  label: string;
}[] = [
  { value: "ALL", label: "全部" },
  { value: "Physical", label: "物理" },
  { value: "Fire", label: "灼热" },
  { value: "Pulse", label: "电磁" },
  { value: "Cryst", label: "寒冷" },
  { value: "Natural", label: "自然" },
];

const ROLE_OPTIONS: readonly {
  value: CombatRole;
  label: string;
  triggerLabel: string;
}[] = [
  { value: "main_dps", label: ROLE_LABELS.main_dps, triggerLabel: "主C" },
  { value: "sub_dps", label: ROLE_LABELS.sub_dps, triggerLabel: "副C" },
  { value: "support", label: ROLE_LABELS.support, triggerLabel: "辅助" },
  { value: "battery", label: ROLE_LABELS.battery, triggerLabel: "充能" },
];

const POTENTIAL_OPTIONS: readonly {
  value: 0 | 1 | 2 | 3 | 4 | 5;
  label: string;
  triggerLabel: string;
}[] = [
  { value: 0, label: "0潜 (P0)", triggerLabel: "0潜" },
  { value: 1, label: "1潜 (P1)", triggerLabel: "1潜" },
  { value: 2, label: "2潜 (P2)", triggerLabel: "2潜" },
  { value: 3, label: "3潜 (P3)", triggerLabel: "3潜" },
  { value: 4, label: "4潜 (P4)", triggerLabel: "4潜" },
  { value: 5, label: "5潜 满潜 (P5)", triggerLabel: "5潜" },
];

const WEAPON_RANK_PRESETS: readonly {
  value: string;
  label: string;
  triggerLabel: string;
  ranks: [number, number, number];
}[] = [
  {
    value: "9-9-4",
    label: "精1 无瑕基质 (9/9/4)",
    triggerLabel: "精1",
    ranks: [9, 9, 4],
  },
  { value: "9-9-5", label: "精2 (9/9/5)", triggerLabel: "精2", ranks: [9, 9, 5] },
  { value: "9-9-6", label: "精3 (9/9/6)", triggerLabel: "精3", ranks: [9, 9, 6] },
  { value: "9-9-7", label: "精4 (9/9/7)", triggerLabel: "精4", ranks: [9, 9, 7] },
  { value: "9-9-8", label: "精5 (9/9/8)", triggerLabel: "精5", ranks: [9, 9, 8] },
  {
    value: "9-9-9",
    label: "精6 满精 (9/9/9)",
    triggerLabel: "精6",
    ranks: [9, 9, 9],
  },
  {
    value: "6-6-2",
    label: "过渡基质 (6/6/2)",
    triggerLabel: "过渡",
    ranks: [6, 6, 2],
  },
  {
    value: "4-4-1",
    label: "无基质白板 (4/4/1)",
    triggerLabel: "白板",
    ranks: [4, 4, 1],
  },
];

const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
  { value: 0, label: "+0" },
  { value: 1, label: "+1" },
  { value: 2, label: "+2" },
  { value: 3, label: "精锻+3" },
];

function formatEquipMods(
  eq: CombatT4Equip,
  forge: number,
  mainLabel: string,
  subLabel: string
): string {
  const fIdx = Math.max(0, Math.min(3, forge));
  const parts: string[] = [];
  for (const m of eq.mods) {
    const val = m.values[fIdx] ?? m.values[0] ?? 0;
    if (!val) continue;
    const pct = `${(val * 100).toFixed(1).replace(/\.0$/, "")}%`;
    switch (m.attr) {
      case "Str":
        parts.push(`力量+${Math.round(val)}`);
        break;
      case "Agi":
        parts.push(`敏捷+${Math.round(val)}`);
        break;
      case "Wisd":
        parts.push(`智识+${Math.round(val)}`);
        break;
      case "Will":
        parts.push(`意志+${Math.round(val)}`);
        break;
      case "Main":
        parts.push(
          val < 2 ? `${mainLabel}+${pct}` : `${mainLabel}+${Math.round(val)}`
        );
        break;
      case "Sub":
        parts.push(
          val < 2 ? `${subLabel}+${pct}` : `${subLabel}+${Math.round(val)}`
        );
        break;
      case "Atk":
        parts.push(val < 2 ? `攻击+${pct}` : `攻击+${Math.round(val)}`);
        break;
      case "MaxHp":
        parts.push(val < 5 ? `生命+${pct}` : `生命+${Math.round(val)}`);
        break;
      case "CriticalRate":
        parts.push(`暴击+${pct}`);
        break;
      case "UltimateSpGainScalar":
        parts.push(`充能+${pct}`);
        break;
      case "PhysicalAndSpellInflictionEnhance":
        parts.push(`技艺+${Math.round(val)}`);
        break;
      case "NormalAttackDamageIncrease":
        parts.push(`普攻+${pct}`);
        break;
      case "NormalSkillDamageIncrease":
        parts.push(`战技+${pct}`);
        break;
      case "ComboSkillDamageIncrease":
        parts.push(`连携+${pct}`);
        break;
      case "UltimateSkillDamageIncrease":
        parts.push(`终结+${pct}`);
        break;
      case "AllSkillDamageIncrease":
        parts.push(`全技+${pct}`);
        break;
      case "SpellDamageIncrease":
        parts.push(`法术+${pct}`);
        break;
      case "PhysicalDamageIncrease":
        parts.push(`物理+${pct}`);
        break;
      case "FireAndNaturalDamageIncrease":
        parts.push(`灼热/自然+${pct}`);
        break;
      case "CrystAndPulseDamageIncrease":
        parts.push(`寒冷/电磁+${pct}`);
        break;
      case "DamageToBrokenUnitIncrease":
        parts.push(`破防伤+${pct}`);
        break;
    }
  }
  return parts.join(" ");
}

function CombatOperatorPicker({
  currentName,
  squadNames,
  onSelect,
}: {
  currentName: string;
  squadNames: readonly string[];
  onSelect: (nextName: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [elemFilter, setElemFilter] = useState<"ALL" | CombatElement>("ALL");
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const allOperators = useMemo(
    () =>
      Object.values(COMBAT_CATALOG.operators).sort(
        (a, b) => b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN")
      ),
    []
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allOperators.filter((op) => {
      if (elemFilter !== "ALL" && op.element !== elemFilter) return false;
      if (q && !op.name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [allOperators, query, elemFilter]);

  const currentOp = COMBAT_CATALOG.operators[currentName];

  return (
    <div ref={wrapRef} className="relative min-w-0 flex-1">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={`切换干员 ${currentName}`}
        className="flex h-11 w-full items-center justify-between gap-1.5 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-left transition-colors hover:border-[var(--border-strong)]"
      >
        <span className="flex min-w-0 items-center gap-2">
          <OperatorAvatar name={currentName} size="sm" />
          <span className="min-w-0">
            <span className="flex items-center gap-1 whitespace-nowrap">
              <span className="truncate text-sm font-bold text-[var(--ink)]">
                {currentName}
              </span>
              {currentOp && (
                <span
                  className="shrink-0 text-[11px] font-semibold tabular-nums"
                  style={{ color: rarityColorVar(currentOp.rarity) }}
                >
                  {currentOp.rarity}★
                </span>
              )}
            </span>
            {currentOp && (
              <span className="flex items-center truncate whitespace-nowrap text-[10px] text-[var(--ink-muted)]">
                <span
                  className="font-semibold"
                  style={{ color: ELEMENT_COLORS[currentOp.element] }}
                >
                  {ELEMENT_LABELS[currentOp.element]}
                </span>
                <SlashDivider />
                <span>
                  {ATTR_LABELS[currentOp.mainAttr]}/
                  {ATTR_LABELS[currentOp.subAttr]}
                </span>
              </span>
            )}
          </span>
        </span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
      </button>

      {open && (
        <div className="absolute left-0 z-40 mt-1 w-80 max-w-[calc(100vw-2rem)] rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2.5 shadow-xl">
          <SearchInput
            value={query}
            onChange={setQuery}
            allowClear
            placeholder="搜索干员..."
            className="mb-2"
          />
          <div className="mb-2 flex flex-wrap gap-1">
            {ELEMENT_FILTER_OPTIONS.map((opt) => {
              const active = elemFilter === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => setElemFilter(opt.value)}
                  className={`rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                    active
                      ? "bg-[var(--ink)] text-[var(--surface)]"
                      : "bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
          <div className="max-h-64 space-y-0.5 overflow-y-auto pr-0.5">
            {filtered.map((op) => {
              const isCurrent = op.name === currentName;
              const inSquadOther =
                !isCurrent && squadNames.includes(op.name);
              return (
                <button
                  key={op.id}
                  type="button"
                  draggable
                  onDragStart={(e) =>
                    startEfkitDrag(e, {
                      channel: "combat-operator",
                      operatorName: op.name,
                    })
                  }
                  onDragEnd={clearEfkitDrag}
                  onClick={() => {
                    onSelect(op.name);
                    setOpen(false);
                    setQuery("");
                  }}
                  className={`flex w-full cursor-grab items-center gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors active:cursor-grabbing ${
                    isCurrent
                      ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                      : inSquadOther
                        ? "text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)]"
                        : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  }`}
                >
                  <OperatorAvatar name={op.name} size="sm" />
                  <span className="min-w-0 flex-1 truncate font-medium">
                    {op.name}
                  </span>
                  <span
                    className="shrink-0 text-[11px] font-semibold"
                    style={{ color: ELEMENT_COLORS[op.element] }}
                  >
                    {ELEMENT_LABELS[op.element]}
                  </span>
                  <span
                    className="w-6 shrink-0 text-right text-[11px] font-semibold tabular-nums"
                    style={{ color: rarityColorVar(op.rarity) }}
                  >
                    {op.rarity}★
                  </span>
                  {inSquadOther && (
                    <span className="shrink-0 rounded-xs bg-[var(--surface-subtle)] px-1 py-0.5 text-[10px] text-[var(--ink-muted)]">
                      互换
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

type SquadCardDropPayload =
  | CombatSquadSlotDragPayload
  | CombatMainControlDragPayload
  | CombatOperatorDragPayload
  | CombatWeaponDragPayload
  | CombatSuitDragPayload
  | CombatEquipPieceDragPayload;

export function CombatSquadCard({
  slotIndex,
  loadout,
  panel,
  startMode,
  requiredChargeEff,
  tolerantChargeEff,
  squadNames,
  isMainControl,
  isFineTuning,
  onChangeSlot,
  onSetMainControl,
  onMoveSlot,
  onSwapSquadSlot,
  onDropOperator,
  onDropWeapon,
  onDropSuit,
  onDropEquipPiece,
  onToggleFineTune,
  onInspectTheorycraft,
}: {
  slotIndex: number;
  loadout: OperatorCombatLoadout;
  panel: OperatorPanelStats | undefined;
  startMode: StartMode;
  requiredChargeEff?: number;
  tolerantChargeEff?: number;
  squadNames: readonly string[];
  isMainControl: boolean;
  isFineTuning: boolean;
  onChangeSlot: (next: OperatorCombatLoadout) => void;
  onSelectOperator?: (nextOperatorName: string) => void;
  onSetMainControl: () => void;
  onMoveSlot: (delta: -1 | 1) => void;
  onSwapSquadSlot: (fromSlotIndex: number) => void;
  onDropOperator: (operatorName: string) => void;
  onDropWeapon: (payload: CombatWeaponDragPayload) => void;
  onDropSuit: (payload: CombatSuitDragPayload) => void;
  onDropEquipPiece: (payload: CombatEquipPieceDragPayload) => void;
  onToggleFineTune: () => void;
  onInspectTheorycraft?: () => void;
}) {
  const op = COMBAT_CATALOG.operators[loadout.operatorName];
  const currentWeapon = COMBAT_CATALOG.weapons[loadout.weaponId];
  const currentSuitId = panel?.activeSuit?.id ?? "__custom__";
  const currentSuitLabel = panel?.activeSuit
    ? `${panel.activeSuit.name} 3件`
    : `${loadout.operatorName}散件`;
  const activeDrag = useActiveDrag();

  const { isDragging: isSlotDragging, dragProps: slotDragProps } = useDraggable({
    payload: {
      channel: "combat-squad-slot",
      fromSlotIndex: slotIndex,
      operatorName: loadout.operatorName,
    },
  });

  const { dragProps: mainControlDragProps } = useDraggable({
    disabled: !isMainControl,
    stopPropagation: true,
    payload: {
      channel: "combat-main-control",
      fromOperatorName: loadout.operatorName,
    },
  });

  const { dragProps: weaponDragProps } = useDraggable({
    disabled: !currentWeapon || !op,
    stopPropagation: true,
    payload: {
      channel: "combat-weapon",
      weaponId: loadout.weaponId,
      weaponName: currentWeapon?.name.replace(/\u00b7/g, " ") ?? loadout.weaponId,
      weaponType: op?.weaponType ?? 1,
      weaponRanks: [...loadout.weaponRanks],
      fromSlotIndex: slotIndex,
    },
    ghost: {
      kind: "pill",
      badge: "武器",
      label: currentWeapon?.name.replace(/\u00b7/g, " ") ?? loadout.weaponId,
      iconUrl: currentWeapon?.icon,
    },
  });

  const { dragProps: suitDragProps } = useDraggable({
    stopPropagation: true,
    payload: {
      channel: "combat-suit",
      suitId: currentSuitId,
      suitName: currentSuitLabel,
      equipIds: [...loadout.equipIds],
      fromSlotIndex: slotIndex,
    },
  });

  const { isOver, canAccept, dropProps } = useDropZone<SquadCardDropPayload>({
    accept: (p): p is SquadCardDropPayload => {
      switch (p.channel) {
        case "combat-squad-slot":
          return p.fromSlotIndex !== slotIndex;
        case "combat-main-control":
          return !isMainControl;
        case "combat-operator":
          return p.operatorName !== loadout.operatorName;
        case "combat-weapon":
          return (
            Boolean(op && op.weaponType === p.weaponType) &&
            p.fromSlotIndex !== slotIndex
          );
        case "combat-suit":
          return p.fromSlotIndex !== slotIndex;
        case "combat-equip-piece":
          return p.fromSlotIndex !== slotIndex;
        default:
          return false;
      }
    },
    onDrop: (p) => {
      switch (p.channel) {
        case "combat-squad-slot":
          onSwapSquadSlot(p.fromSlotIndex);
          break;
        case "combat-main-control":
          onSetMainControl();
          break;
        case "combat-operator":
          onDropOperator(p.operatorName);
          break;
        case "combat-weapon":
          onDropWeapon(p);
          break;
        case "combat-suit":
          onDropSuit(p);
          break;
        case "combat-equip-piece":
          onDropEquipPiece(p);
          break;
      }
    },
  });

  const dropHintLabel = useMemo(() => {
    if (!canAccept || !activeDrag) return null;
    switch (activeDrag.channel) {
      case "combat-squad-slot":
        return `与 0${activeDrag.fromSlotIndex + 1} 互换站位`;
      case "combat-main-control":
        return "松开设为主控";
      case "combat-operator":
        return squadNames.includes(activeDrag.operatorName)
          ? "互换干员站位"
          : `换入 ${activeDrag.operatorName}`;
      case "combat-weapon":
        return activeDrag.fromSlotIndex != null ? "互换武器" : "换装此武器";
      case "combat-suit":
        return activeDrag.fromSlotIndex != null ? "互换全套金装" : "套用此配装";
      case "combat-equip-piece":
        return "装入对应部位";
      default:
        return null;
    }
  }, [canAccept, activeDrag, squadNames]);

  const roleOptions = useMemo(() => {
    const allowed = allowedRolesForOperator(loadout.operatorName);
    return ROLE_OPTIONS.filter((opt) => allowed.includes(opt.value));
  }, [loadout.operatorName]);

  const suitOptions = useMemo(() => {
    const pureUtility =
      (loadout.role === "support" || loadout.role === "battery") &&
      PURE_UTILITY_SUIT_OPERATORS.has(loadout.operatorName);
    const selfishDpsSuits = new Set([
      "suit_fire_natr01",
      "suit_pulse_cryst01",
      "suit_crush_fracture",
      "suit_poise01",
      "suit_phy01",
    ]);
    const utilityPriority: Record<string, number> = {
      suit_usp02: 1,
      suit_atb01: 2,
      suit_usp01: 3,
      suit_combo_cd01: 4,
    };
    const suits = Object.values(COMBAT_CATALOG.suits)
      .filter(
        (s) =>
          !pureUtility ||
          !selfishDpsSuits.has(s.id) ||
          s.id === currentSuitId
      )
      .sort((a, b) => {
        if (!pureUtility) return 0;
        return (utilityPriority[a.id] ?? 99) - (utilityPriority[b.id] ?? 99);
      })
      .map((s) => ({
        value: s.id,
        label: `${s.name} 3件套`,
        triggerLabel: `${s.name} 3件`,
      }));
    return [
      {
        value: "__custom__",
        label: "散件混搭 (无3件套)",
        triggerLabel: "散件混搭",
      },
      ...suits,
    ];
  }, [loadout.operatorName, loadout.role, currentSuitId]);

  const rankPresetVal = useMemo(() => {
    const key = loadout.weaponRanks.join("-");
    return WEAPON_RANK_PRESETS.some((p) => p.value === key) ? key : "custom";
  }, [loadout.weaponRanks]);

  const rankOptions = useMemo(() => {
    const base = WEAPON_RANK_PRESETS.map((p) => ({
      value: p.value,
      label: p.label,
      triggerLabel: p.triggerLabel,
    }));
    if (rankPresetVal === "custom") {
      const rLv = weaponRefineFromRanks(loadout.weaponRanks);
      base.push({
        value: "custom",
        label: `自定义 (${loadout.weaponRanks.join("/")})`,
        triggerLabel: `精${rLv}*`,
      });
    }
    return base;
  }, [rankPresetVal, loadout.weaponRanks]);

  const handleSuitQuickPick = (suitId: string) => {
    if (suitId === "__custom__" || !op) return;
    if (
      loadout.operatorName === "诀" &&
      (loadout.role === "support" || loadout.role === "battery") &&
      suitId === "suit_usp02"
    ) {
      const rec = recommendGearForRole("诀", "support");
      onChangeSlot({ ...loadout, equipIds: rec.equipIds });
      return;
    }
    const preferMod =
      loadout.role === "support" || loadout.role === "battery"
        ? "charge"
        : op.element === "Physical"
          ? "phys_dmg"
          : "skill_dmg";
    const preferAttr =
      loadout.operatorName === "诀" && loadout.role === "support"
        ? "will"
        : op.mainAttr;
    const nextEquips = pickEquipSetForSuit(suitId, preferAttr, preferMod);
    onChangeSlot({ ...loadout, equipIds: nextEquips });
  };

  const isOffMetaJet =
    loadout.operatorName === "小刻" &&
    loadout.weaponId === "wpn_lance_0011" &&
    panel?.activeSuit?.id === "suit_fire_natr01";

  const hasJsspsiInSquad = squadNames.includes("祀");
  const hasSlot01Linkage = Boolean(slotIndex === 0 && hasJsspsiInSquad && op);

  return (
    <div
      data-testid={`combat-squad-card-${slotIndex}`}
      {...dropProps}
      className={`relative flex flex-col gap-1.5 rounded-md border bg-[var(--surface)] p-2.5 transition-all ${
        isSlotDragging ? "opacity-55" : ""
      } ${
        isOver
          ? "border-[var(--accent)] ring-2 ring-[var(--accent-bright)]"
          : canAccept
            ? "border-dashed border-[var(--accent)]"
            : isMainControl
              ? "border-[var(--accent)]"
              : "border-[var(--border)]"
      }`}
    >
      {isOver && dropHintLabel && (
        <span className="pointer-events-none absolute -top-2.5 right-2 z-20 rounded bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)] shadow-xs">
          {dropHintLabel}
        </span>
      )}

      {/* Row 1: Draggable Slot Handle + Reorder Chevrons + 01 Linkage + Draggable Main Control Token */}
      <div className="flex h-5 items-center justify-between gap-1.5">
        <div className="flex min-w-0 items-center gap-1">
          <span
            {...slotDragProps}
            title="按住拖动可与其他号位互换干员站位"
            className={`inline-flex h-5 shrink-0 cursor-grab select-none items-center gap-0.5 rounded px-1.5 font-display-num text-[11px] font-bold active:cursor-grabbing ${
              slotIndex === 0
                ? "bg-[var(--ink)] text-[var(--surface)]"
                : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <GripVertical className="h-3 w-3 opacity-70" />
            <span>0{slotIndex + 1}</span>
          </span>
          <div className="inline-flex shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
            <button
              type="button"
              disabled={slotIndex === 0}
              title="左移站位"
              aria-label={`将 ${loadout.operatorName} 左移站位`}
              onClick={() => onMoveSlot(-1)}
              className="inline-flex h-5 w-5 items-center justify-center text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronLeft className="h-3 w-3" />
            </button>
            <button
              type="button"
              disabled={slotIndex === 3}
              title="右移站位"
              aria-label={`将 ${loadout.operatorName} 右移站位`}
              onClick={() => onMoveSlot(1)}
              className="inline-flex h-5 w-5 items-center justify-center border-l border-[var(--border)] text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronRight className="h-3 w-3" />
            </button>
          </div>
          {hasSlot01Linkage && op && (
            <span
              title={`祀战技对此位挂${op.element === "Fire" ? "灼热" : "寒冷"}附着，终结技减 20s 连携冷却`}
              className="inline-flex h-5 min-w-0 items-center truncate rounded border border-[var(--cat-op)]/35 bg-[var(--cat-op)]/10 px-1.5 text-[10px] font-semibold text-[var(--ink)]"
            >
              祀挂{op.element === "Fire" ? "火" : "冰"}
            </span>
          )}
        </div>

        <button
          type="button"
          {...mainControlDragProps}
          onClick={onSetMainControl}
          title={
            isMainControl
              ? "按住可将「实战主控」拖给其他干员"
              : "点击或拖入「实战主控」切换场上主控"
          }
          className={`inline-flex h-5 shrink-0 select-none items-center gap-0.5 rounded px-1.5 text-[11px] font-bold transition-colors ${
            isMainControl
              ? "cursor-grab bg-[var(--accent-bright)] text-[var(--accent-ink)] active:cursor-grabbing"
              : "border border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          {isMainControl && <GripVertical className="h-3 w-3 opacity-75" />}
          <span>{isMainControl ? "实战主控" : "设为主控"}</span>
        </button>
      </div>

      {/* Row 2: Operator Picker + Direct Role Selector */}
      <div className="flex items-center gap-1.5">
        <CombatOperatorPicker
          currentName={loadout.operatorName}
          squadNames={squadNames}
          onSelect={onDropOperator}
        />
        <SelectMenu
          value={loadout.role}
          options={roleOptions}
          ariaLabel={`${loadout.operatorName} 队伍定位`}
          surface="subtle"
          align="right"
          className="!h-11 shrink-0"
          onChange={(nextRole) => {
            const rec = recommendGearForRole(loadout.operatorName, nextRole);
            onChangeSlot({
              ...loadout,
              role: nextRole,
              weaponId: rec.weaponId || loadout.weaponId,
              equipIds: rec.equipIds,
              battleRule: rec.battleRule,
              ultRule: rec.ultRule,
            });
          }}
        />
      </div>

      {/* Row 3: Draggable Weapon Handle + Direct Weapon Picker + Potential + Refine */}
      <div className="flex h-7 items-center gap-1">
        <span
          {...weaponDragProps}
          title="拖动可与同武器类型队友互换武器"
          className="inline-flex h-7 w-5 shrink-0 cursor-grab items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] active:cursor-grabbing"
        >
          <GripVertical className="h-3 w-3" />
        </span>
        <WeaponPicker
          operatorName={loadout.operatorName}
          weaponId={loadout.weaponId}
          fullWidth
          surface="subtle"
          onChange={(wid) => onChangeSlot({ ...loadout, weaponId: wid })}
        />
        <SelectMenu
          value={loadout.potential ?? 0}
          options={POTENTIAL_OPTIONS}
          ariaLabel={`${loadout.operatorName} 潜能`}
          surface="subtle"
          align="right"
          highlighted={(loadout.potential ?? 0) > 0}
          className="shrink-0"
          onChange={(potential) => onChangeSlot({ ...loadout, potential })}
        />
        <SelectMenu
          value={rankPresetVal}
          options={rankOptions}
          ariaLabel={`${loadout.operatorName} 武器精炼`}
          surface="subtle"
          align="right"
          highlighted={rankPresetVal === "9-9-9"}
          className="shrink-0"
          onChange={(val) => {
            const found = WEAPON_RANK_PRESETS.find((p) => p.value === val);
            if (found) {
              onChangeSlot({ ...loadout, weaponRanks: [...found.ranks] });
            }
          }}
        />
      </div>

      {/* Row 4: Draggable 4-Piece Gear Handle + Direct 3-Piece Suit Selector + Per-Piece / Level Drawer Button */}
      <div className="flex h-7 items-center gap-1">
        <span
          {...suitDragProps}
          title="拖动可与其他队友互换整套金装搭配"
          className="inline-flex h-7 w-5 shrink-0 cursor-grab items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] active:cursor-grabbing"
        >
          <GripVertical className="h-3 w-3" />
        </span>
        <SelectMenu
          value={currentSuitId}
          options={suitOptions}
          ariaLabel={`${loadout.operatorName} 装备3件套`}
          surface="subtle"
          highlighted={currentSuitId !== "__custom__"}
          className="min-w-0 flex-1"
          onChange={handleSuitQuickPick}
        />
        <button
          type="button"
          onClick={onToggleFineTune}
          aria-expanded={isFineTuning}
          title="调整 4 件金装散件、干员/技能等级与额外面板加成"
          className={`inline-flex h-7 shrink-0 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
            isFineTuning
              ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <SlidersHorizontal className="h-3 w-3" />
          <span>{isFineTuning ? "收起" : "散件/练度"}</span>
        </button>
      </div>

      {/* Row 5: Live Stats & Charge Threshold Bar */}
      {panel && op && (
        <div
          data-combat-panel-box="true"
          className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 px-2 py-1.5 text-[11px] tabular-nums"
        >
          <div className="flex items-center justify-between gap-1.5 whitespace-nowrap">
            <span className="font-display-num text-xs font-bold text-[var(--ink)]">
              攻 {Math.round(panel.panelAtk).toLocaleString()}
            </span>
            <span className="truncate text-[var(--ink-secondary)]">
              {ATTR_LABELS[op.mainAttr]} {panel.mainStatVal} /{" "}
              {ATTR_LABELS[op.subAttr]} {panel.subStatVal}
              {panel.artsIntensity > 0
                ? ` / 技艺 ${panel.artsIntensity}`
                : ` / 暴击 ${(panel.critRate * 100).toFixed(0)}%`}
            </span>
          </div>

          <div className="mt-0.5 flex items-center justify-between gap-1.5 whitespace-nowrap">
            <span className="min-w-0 truncate text-[var(--ink-secondary)]">
              充能{" "}
              <strong className="font-semibold text-[var(--ink)]">
                {(panel.ultChargeEff * 100).toFixed(1)}%
              </strong>
              {loadout.operatorName === "诀" && panel.activeStance && (
                <span className="ml-1 rounded bg-[var(--surface)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                  {panel.activeStance}
                </span>
              )}
              {isOffMetaJet && (
                <span className="ml-1 rounded bg-[var(--surface)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                  J.E.T.副C
                </span>
              )}
            </span>

            <button
              type="button"
              onClick={onInspectTheorycraft}
              title="查看该干员充能阈值拆解与武器/套装/潜能拉表"
              className="shrink-0 cursor-pointer rounded px-1 hover:bg-[var(--surface)]"
            >
              {requiredChargeEff != null ? (
                panel.ultChargeEff + 1e-6 < requiredChargeEff ? (
                  <span className="font-semibold text-[var(--warn)]">
                    差 {((requiredChargeEff - panel.ultChargeEff) * 100).toFixed(1)}%
                  </span>
                ) : tolerantChargeEff != null &&
                  tolerantChargeEff > requiredChargeEff + 1e-4 &&
                  panel.ultChargeEff + 1e-6 < tolerantChargeEff ? (
                  <span
                    title={`已达极限阈值 ${(requiredChargeEff * 100).toFixed(1)}%，距当前防乱轴容错目标 ${(tolerantChargeEff * 100).toFixed(1)}% 差 ${((tolerantChargeEff - panel.ultChargeEff) * 100).toFixed(1)}%`}
                    className="font-semibold text-[var(--warn)]"
                  >
                    卡线 (容错差{" "}
                    {((tolerantChargeEff - panel.ultChargeEff) * 100).toFixed(1)}
                    %)
                  </span>
                ) : tolerantChargeEff != null &&
                  tolerantChargeEff > requiredChargeEff + 1e-4 ? (
                  <span className="font-semibold text-[var(--ok)]">
                    容错 {(tolerantChargeEff * 100).toFixed(1)}% 达标
                  </span>
                ) : (
                  <span className="font-semibold text-[var(--ok)]">
                    阈值 {(requiredChargeEff * 100).toFixed(1)}% 达标
                  </span>
                )
              ) : startMode === "hot" ? (
                <span className="text-[var(--ink-muted)]">
                  满能 ({panel.effectiveUltCost}能)
                </span>
              ) : (
                <span className="text-[var(--ink-muted)]">充能无缺口</span>
              )}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

type FineTuneTabDropPayload =
  | CombatSquadSlotDragPayload
  | CombatWeaponDragPayload
  | CombatSuitDragPayload
  | CombatEquipPieceDragPayload;

function FineTuneOperatorTab({
  slot,
  slotIdx,
  active,
  onSelect,
  onSwapSquadSlots,
  onDropWeaponOnSlot,
  onDropSuitOnSlot,
  onDropEquipPieceOnSlot,
}: {
  slot: OperatorCombatLoadout;
  slotIdx: number;
  active: boolean;
  onSelect: () => void;
  onSwapSquadSlots: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot: (idx: number, payload: CombatSuitDragPayload) => void;
  onDropEquipPieceOnSlot: (
    idx: number,
    payload: CombatEquipPieceDragPayload
  ) => void;
}) {
  const op = COMBAT_CATALOG.operators[slot.operatorName];
  const { dragProps } = useDraggable({
    payload: {
      channel: "combat-squad-slot",
      fromSlotIndex: slotIdx,
      operatorName: slot.operatorName,
    },
  });
  const { isOver, canAccept, dropProps } = useDropZone<FineTuneTabDropPayload>({
    accept: (p): p is FineTuneTabDropPayload => {
      if (p.channel === "combat-squad-slot") return p.fromSlotIndex !== slotIdx;
      if (p.channel === "combat-weapon") {
        return (
          Boolean(op && op.weaponType === p.weaponType) &&
          p.fromSlotIndex !== slotIdx
        );
      }
      if (p.channel === "combat-suit") return p.fromSlotIndex !== slotIdx;
      if (p.channel === "combat-equip-piece") return p.fromSlotIndex !== slotIdx;
      return false;
    },
    onDrop: (p) => {
      if (p.channel === "combat-squad-slot") {
        onSwapSquadSlots(p.fromSlotIndex, slotIdx);
      } else if (p.channel === "combat-weapon") {
        onDropWeaponOnSlot(slotIdx, p);
      } else if (p.channel === "combat-suit") {
        onDropSuitOnSlot(slotIdx, p);
      } else if (p.channel === "combat-equip-piece") {
        onDropEquipPieceOnSlot(slotIdx, p);
      }
    },
  });

  return (
    <button
      type="button"
      {...dragProps}
      {...dropProps}
      onClick={onSelect}
      title="点击切换干员；拖动可调换站位，或把散件/套装拖到此标签给该队友穿上"
      className={`inline-flex h-7 cursor-grab select-none items-center gap-1.5 rounded border px-2 text-xs transition-all active:cursor-grabbing ${
        isOver
          ? "border-[var(--accent)] bg-[var(--accent-bg)] ring-2 ring-[var(--accent-bright)] font-bold text-[var(--ink)]"
          : canAccept
            ? "border-dashed border-[var(--accent)] bg-[var(--surface-subtle)] font-semibold text-[var(--ink)]"
            : active
              ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
      }`}
    >
      <GripVertical className="h-3 w-3 opacity-60" />
      <span className="font-display-num text-[11px] text-[var(--ink-muted)]">
        0{slotIdx + 1}
      </span>
      <OperatorAvatar name={slot.operatorName} size="xs" />
      <span>{slot.operatorName}</span>
    </button>
  );
}

function EquippedPieceSlot({
  operatorSlotIndex,
  operatorName,
  equipSlotIndex,
  part,
  label,
  currentEquipId,
  suitName,
  options,
  onSelectEquip,
  onDropPiece,
}: {
  operatorSlotIndex: number;
  operatorName: string;
  equipSlotIndex: 0 | 1 | 2 | 3;
  part: 0 | 1 | 2;
  label: string;
  currentEquipId: string;
  suitName: string | null;
  options: readonly { value: string; label: string; triggerLabel?: string }[];
  onSelectEquip: (nextId: string) => void;
  onDropPiece: (payload: CombatEquipPieceDragPayload) => void;
}) {
  const eq = EQUIP_BY_ID.get(currentEquipId);
  const { dragProps } = useDraggable({
    disabled: !eq,
    payload: {
      channel: "combat-equip-piece",
      equipId: currentEquipId,
      equipName: eq?.name ?? currentEquipId,
      part,
      fromSlotIndex: operatorSlotIndex,
      fromEquipSlot: equipSlotIndex,
    },
  });

  const { isOver, canAccept, dropProps } =
    useDropZone<CombatEquipPieceDragPayload>({
      accept: (p): p is CombatEquipPieceDragPayload =>
        p.channel === "combat-equip-piece" &&
        p.part === part &&
        !(
          p.fromSlotIndex === operatorSlotIndex &&
          p.fromEquipSlot === equipSlotIndex
        ),
      onDrop: (p) => onDropPiece(p),
    });

  return (
    <div
      data-testid={`fine-tune-equip-slot-${equipSlotIndex}`}
      {...dropProps}
      className={`space-y-0.5 rounded border p-1 transition-all ${
        isOver
          ? "border-[var(--accent)] bg-[var(--accent-bg)]/55 ring-1 ring-[var(--accent-bright)]"
          : canAccept
            ? "border-dashed border-[var(--accent)] bg-[var(--surface)]/70"
            : "border-transparent"
      }`}
    >
      <span
        {...dragProps}
        title="按住拖动可互换配件 1/2，或拖给其他队友标签页穿上"
        className="flex cursor-grab select-none items-center justify-between text-[10px] text-[var(--ink-muted)] active:cursor-grabbing"
      >
        <span className="inline-flex items-center gap-0.5 font-medium text-[var(--ink-secondary)]">
          <GripVertical className="h-3 w-3 opacity-70" />
          <span>{label}</span>
        </span>
        {suitName && (
          <span className="font-semibold text-[var(--ink-secondary)]">
            {suitName}
          </span>
        )}
      </span>
      <SelectMenu
        value={currentEquipId}
        options={options}
        ariaLabel={`${operatorName} ${label}`}
        surface="raised"
        className="w-full"
        onChange={onSelectEquip}
      />
    </div>
  );
}

const PIECE_TRAY_PARTS: readonly { value: 0 | 1 | 2; label: string }[] = [
  { value: 0, label: "护甲" },
  { value: 1, label: "护手" },
  { value: 2, label: "配件" },
];

export function CombatFineTuneDrawer({
  squad,
  activeSlotIndex,
  panel,
  roster,
  onSelectSlot,
  onSwapSquadSlots,
  onDropWeaponOnSlot,
  onDropSuitOnSlot,
  onDropEquipPieceOnSlot,
  onChangeSlot,
  onClose,
}: {
  squad: readonly OperatorCombatLoadout[];
  activeSlotIndex: number;
  panel?: OperatorPanelStats;
  roster: Record<string, OperatorProfileEntry>;
  onSelectSlot: (idx: number) => void;
  onSwapSquadSlots: (fromIdx: number, toIdx: number) => void;
  onDropWeaponOnSlot: (idx: number, payload: CombatWeaponDragPayload) => void;
  onDropSuitOnSlot: (idx: number, payload: CombatSuitDragPayload) => void;
  onDropEquipPieceOnSlot: (
    idx: number,
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => void;
  onChangeSlot: (idx: number, next: OperatorCombatLoadout) => void;
  onClose: () => void;
}) {
  const [showPieceTray, setShowPieceTray] = useState(false);
  const [trayPart, setTrayPart] = useState<0 | 1 | 2>(2);
  const loadout = squad[activeSlotIndex];
  const op = loadout ? COMBAT_CATALOG.operators[loadout.operatorName] : undefined;
  const rosterEntry = loadout ? roster[loadout.operatorName] : undefined;
  const mainLabel = op ? ATTR_LABELS[op.mainAttr] : "主能力";
  const subLabel = op ? ATTR_LABELS[op.subAttr] : "副能力";
  const forge = loadout?.equipForge ?? 3;

  const allSuits = useMemo(() => Object.values(COMBAT_CATALOG.suits), []);

  const trayPieces = useMemo(
    () =>
      EQUIPS_BY_PART[trayPart].map((eq) => ({
        eq,
        mods: formatEquipMods(eq, forge, mainLabel, subLabel),
        suitName:
          eq.suitId && COMBAT_CATALOG.suits[eq.suitId]
            ? COMBAT_CATALOG.suits[eq.suitId].name
            : null,
      })),
    [trayPart, forge, mainLabel, subLabel]
  );

  const bodyEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[0].map((e) => {
        const mods = formatEquipMods(e, forge, mainLabel, subLabel);
        return {
          value: e.id,
          label: mods ? `${e.name} (${mods})` : e.name,
          triggerLabel: mods ? `${e.name}  ${mods}` : e.name,
        };
      }),
    [forge, mainLabel, subLabel]
  );
  const handEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[1].map((e) => {
        const mods = formatEquipMods(e, forge, mainLabel, subLabel);
        return {
          value: e.id,
          label: mods ? `${e.name} (${mods})` : e.name,
          triggerLabel: mods ? `${e.name}  ${mods}` : e.name,
        };
      }),
    [forge, mainLabel, subLabel]
  );
  const edcEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[2].map((e) => {
        const mods = formatEquipMods(e, forge, mainLabel, subLabel);
        return {
          value: e.id,
          label: mods ? `${e.name} (${mods})` : e.name,
          triggerLabel: mods ? `${e.name}  ${mods}` : e.name,
        };
      }),
    [forge, mainLabel, subLabel]
  );

  if (!loadout) return null;

  const hasExtraOverrides =
    loadout.extraAtkPct !== 0 ||
    loadout.extraElemDmg !== 0 ||
    loadout.extraCritRate !== 0 ||
    loadout.extraCritDmg !== 0 ||
    loadout.extraUltCharge !== 0 ||
    loadout.extraArtsIntensity !== 0;

  return (
    <section
      aria-label={`${loadout.operatorName} 散件与练度`}
      className="rounded-md border border-[var(--accent)]/65 bg-[var(--surface)] p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {squad.map((slot, idx) => (
            <FineTuneOperatorTab
              key={`ft-tab-${idx}`}
              slot={slot}
              slotIdx={idx}
              active={idx === activeSlotIndex}
              onSelect={() => onSelectSlot(idx)}
              onSwapSquadSlots={onSwapSquadSlots}
              onDropWeaponOnSlot={onDropWeaponOnSlot}
              onDropSuitOnSlot={onDropSuitOnSlot}
              onDropEquipPieceOnSlot={(tIdx, p) =>
                onDropEquipPieceOnSlot(tIdx, p)
              }
            />
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {rosterEntry?.owned && (
            <button
              type="button"
              onClick={() => {
                const rosterWpn = COMBAT_CATALOG.weapons[rosterEntry.weaponId];
                const rec = recommendGearForRole(
                  loadout.operatorName,
                  loadout.role
                );
                const opMeta = COMBAT_CATALOG.operators[loadout.operatorName];
                const keepUtilityWpn =
                  isFixedUtilityOperator(loadout.operatorName) &&
                  rec.weaponId !==
                    (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId);
                onChangeSlot(activeSlotIndex, {
                  ...loadout,
                  elite: rosterEntry.elite,
                  level: rosterEntry.level,
                  skillLevels: [...rosterEntry.skills],
                  weaponId:
                    !keepUtilityWpn && rosterWpn && rosterWpn.rarity >= 4
                      ? rosterEntry.weaponId
                      : loadout.weaponId,
                  weaponLevel: rosterEntry.weaponLevel,
                });
              }}
              className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              同步该干员名册
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              const rec = recommendGearForRole(
                loadout.operatorName,
                loadout.role
              );
              onChangeSlot(activeSlotIndex, {
                ...loadout,
                elite: 4,
                level: 90,
                skillLevels: [12, 12, 12, 12],
                weaponId: rec.weaponId || loadout.weaponId,
                weaponLevel: 90,
                equipIds: rec.equipIds,
                equipForge: 3,
                battleRule: rec.battleRule,
                ultRule: rec.ultRule,
              });
            }}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            <RotateCcw className="h-3 w-3" />
            <span>重置满练与推荐散件</span>
          </button>
          <button
            type="button"
            onClick={onClose}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            <X className="h-3.5 w-3.5" />
            <span>收起</span>
          </button>
        </div>
      </div>

      <div className="mt-2.5 grid grid-cols-1 gap-3 lg:grid-cols-12">
        {/* Col 1: 4 T4 Gold Pieces with Full Stat Readouts */}
        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5 lg:col-span-6">
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5 text-xs">
              <span className="font-bold text-[var(--ink)]">金装散件搭配</span>
              {panel?.activeSuit ? (
                <span className="rounded bg-[var(--accent-bg)] px-1.5 py-0.5 text-[11px] font-semibold text-[var(--ink)]">
                  已生效：{panel.activeSuit.name} 3件套
                </span>
              ) : (
                <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 text-[11px] text-[var(--ink-muted)]">
                  未激活 3 件套
                </span>
              )}
              <button
                type="button"
                aria-expanded={showPieceTray}
                onClick={() => setShowPieceTray((v) => !v)}
                className={`inline-flex h-6 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
                  showPieceTray
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                <span>{showPieceTray ? "收起拖拽库" : "套装/散件拖拽库"}</span>
              </button>
            </div>
            <SegmentedControl
              value={loadout.equipForge}
              options={FORGE_OPTIONS}
              ariaLabel={`${loadout.operatorName} 装备精锻等级`}
              onChange={(equipForge) =>
                onChangeSlot(activeSlotIndex, { ...loadout, equipForge })
              }
            />
          </div>

          <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {(
              [
                [0, 0, "护甲", bodyEquipOptions],
                [1, 1, "护手", handEquipOptions],
                [2, 2, "配件 1", edcEquipOptions],
                [3, 2, "配件 2", edcEquipOptions],
              ] as const
            ).map(([idx, part, label, opts]) => {
              const curId = loadout.equipIds[idx];
              const eq = EQUIP_BY_ID.get(curId);
              const suitName =
                eq?.suitId && COMBAT_CATALOG.suits[eq.suitId]
                  ? COMBAT_CATALOG.suits[eq.suitId].name
                  : null;
              return (
                <EquippedPieceSlot
                  key={label}
                  operatorSlotIndex={activeSlotIndex}
                  operatorName={loadout.operatorName}
                  equipSlotIndex={idx}
                  part={part}
                  label={label}
                  currentEquipId={curId}
                  suitName={suitName}
                  options={opts}
                  onSelectEquip={(nextId) => {
                    const nextEquips: [string, string, string, string] = [
                      ...loadout.equipIds,
                    ];
                    nextEquips[idx] = nextId;
                    onChangeSlot(activeSlotIndex, {
                      ...loadout,
                      equipIds: nextEquips,
                    });
                  }}
                  onDropPiece={(payload) =>
                    onDropEquipPieceOnSlot(activeSlotIndex, payload, idx)
                  }
                />
              );
            })}
          </div>

          {showPieceTray && (
            <div className="mt-2 space-y-2 rounded border border-[var(--border)] bg-[var(--surface)] p-2">
              {/* Draggable 3-Piece Suit Shelf */}
              <div className="flex flex-wrap items-center gap-1">
                <span className="mr-1 text-[10px] font-bold text-[var(--ink-muted)]">
                  3件套拖入
                </span>
                {allSuits.map((suit) => {
                  const isActiveSuit = panel?.activeSuit?.id === suit.id;
                  return (
                    <button
                      key={suit.id}
                      type="button"
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(e, {
                          channel: "combat-suit",
                          suitId: suit.id,
                          suitName: `${suit.name} 3件套`,
                        })
                      }
                      onDragEnd={clearEfkitDrag}
                      onClick={() =>
                        onDropSuitOnSlot(activeSlotIndex, {
                          channel: "combat-suit",
                          suitId: suit.id,
                          suitName: `${suit.name} 3件套`,
                        })
                      }
                      className={`inline-flex h-6 cursor-grab select-none items-center gap-1 rounded border px-1.5 text-[11px] font-semibold transition-colors active:cursor-grabbing ${
                        isActiveSuit
                          ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                          : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                      }`}
                    >
                      <GripVertical className="h-2.5 w-2.5 opacity-60" />
                      <span>{suit.name}</span>
                    </button>
                  );
                })}
              </div>

              {/* Draggable T4 Single-Piece Shelf */}
              <div className="border-t border-[var(--border-subtle)] pt-1.5">
                <div className="mb-1.5 flex items-center justify-between gap-2">
                  <span className="text-[10px] font-bold text-[var(--ink-muted)]">
                    T4 散件拖入部位槽或点击换上
                  </span>
                  <SegmentedControl
                    value={trayPart}
                    options={PIECE_TRAY_PARTS}
                    ariaLabel="切换散件部位"
                    onChange={setTrayPart}
                  />
                </div>
                <div className="grid max-h-36 grid-cols-1 gap-1 overflow-y-auto pr-0.5 sm:grid-cols-2">
                  {trayPieces.map(({ eq, mods, suitName }) => {
                    const equippedInCurrent = loadout.equipIds.includes(eq.id);
                    return (
                      <button
                        key={eq.id}
                        type="button"
                        draggable
                        onDragStart={(e) =>
                          startEfkitDrag(e, {
                            channel: "combat-equip-piece",
                            equipId: eq.id,
                            equipName: eq.name,
                            part: trayPart,
                          })
                        }
                        onDragEnd={clearEfkitDrag}
                        onClick={() => {
                          const targetEquipSlot: 0 | 1 | 2 | 3 =
                            trayPart === 0
                              ? 0
                              : trayPart === 1
                                ? 1
                                : loadout.equipIds[2] === eq.id
                                  ? 3
                                  : 2;
                          onDropEquipPieceOnSlot(
                            activeSlotIndex,
                            {
                              channel: "combat-equip-piece",
                              equipId: eq.id,
                              equipName: eq.name,
                              part: trayPart,
                            },
                            targetEquipSlot
                          );
                        }}
                        className={`flex cursor-grab select-none items-center justify-between gap-1.5 rounded border px-2 py-1 text-left text-[11px] transition-colors active:cursor-grabbing ${
                          equippedInCurrent
                            ? "border-[var(--accent)] bg-[var(--accent-bg)]/60 font-semibold text-[var(--ink)]"
                            : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 text-[var(--ink)] hover:border-[var(--border-strong)]"
                        }`}
                      >
                        <span className="inline-flex min-w-0 items-center gap-1">
                          <GripVertical className="h-3 w-3 shrink-0 opacity-55" />
                          <span className="truncate font-semibold">
                            {eq.name}
                          </span>
                          {suitName && (
                            <span className="shrink-0 text-[10px] text-[var(--ink-muted)]">
                              [{suitName}]
                            </span>
                          )}
                        </span>
                        <span className="shrink-0 font-display-num text-[10px] tabular-nums text-[var(--ink-secondary)]">
                          {mods}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Col 2: Levels & Skill Masteries */}
        <div className="space-y-2.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5 lg:col-span-3">
          <div className="space-y-1">
            <div className="flex items-center justify-between text-[11px]">
              <span className="font-bold text-[var(--ink)]">干员与武器等级</span>
              <div className="inline-flex items-center gap-1">
                <span className="text-[10px] text-[var(--ink-muted)]">武器</span>
                <LevelInput
                  value={loadout.weaponLevel}
                  min={1}
                  max={90}
                  surface="raised"
                  ariaLabel={`${loadout.operatorName} 武器等级`}
                  onChange={(wlv) =>
                    onChangeSlot(activeSlotIndex, {
                      ...loadout,
                      weaponLevel: wlv,
                    })
                  }
                />
              </div>
            </div>
            <StageLevelControl
              stageLabels={ELITE_LABELS}
              stage={loadout.elite}
              level={loadout.level}
              showMilestones={false}
              ariaLabelPrefix={loadout.operatorName}
              onChange={(elite, level) =>
                onChangeSlot(activeSlotIndex, { ...loadout, elite, level })
              }
            />
          </div>

          <div className="space-y-1">
            <span className="block text-[11px] font-bold text-[var(--ink)]">
              技能等级
            </span>
            <div className="grid grid-cols-4 gap-1">
              {(["普攻", "战技", "连携", "终结"] as const).map((lbl, sIdx) => (
                <div key={lbl} className="space-y-0.5">
                  <span className="block text-[10px] text-[var(--ink-muted)]">
                    {lbl}
                  </span>
                  <SkillLevelSelect
                    value={loadout.skillLevels[sIdx]}
                    maxLevel={12}
                    highlightMastery
                    surface="raised"
                    className="w-full"
                    ariaLabel={`${loadout.operatorName} ${lbl}等级`}
                    onChange={(lv) => {
                      const next: [number, number, number, number] = [
                        ...loadout.skillLevels,
                      ];
                      next[sIdx] = lv;
                      onChangeSlot(activeSlotIndex, {
                        ...loadout,
                        skillLevels: next,
                      });
                    }}
                  />
                </div>
              ))}
            </div>
          </div>
        </div>

        {/* Col 3: Extra Buff Overrides */}
        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5 lg:col-span-3">
          <div className="mb-1.5 flex h-6 items-center justify-between gap-2">
            <span className="text-[11px] font-bold text-[var(--ink)]">
              料理 / 额外加成
            </span>
            {hasExtraOverrides && (
              <button
                type="button"
                onClick={() =>
                  onChangeSlot(activeSlotIndex, {
                    ...loadout,
                    extraAtkPct: 0,
                    extraElemDmg: 0,
                    extraCritRate: 0,
                    extraCritDmg: 0,
                    extraUltCharge: 0,
                    extraArtsIntensity: 0,
                  })
                }
                className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                清零
              </button>
            )}
          </div>

          <div className="grid grid-cols-2 gap-1.5">
            {(
              [
                ["extraAtkPct", "攻击%"],
                ["extraElemDmg", "增伤%"],
                ["extraCritRate", "暴击%"],
                ["extraCritDmg", "暴伤%"],
                ["extraUltCharge", "充能%"],
                ["extraArtsIntensity", "技艺值"],
              ] as const
            ).map(([field, label]) => (
              <label
                key={field}
                className="flex h-7 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px]"
              >
                <span className="text-[var(--ink-muted)]">{label}</span>
                <input
                  type="number"
                  step="0.1"
                  value={loadout[field]}
                  aria-label={`${loadout.operatorName} 额外${label}`}
                  onChange={(e) =>
                    onChangeSlot(activeSlotIndex, {
                      ...loadout,
                      [field]: Number(e.target.value) || 0,
                    })
                  }
                  className="w-11 bg-transparent text-right text-xs font-semibold tabular-nums text-[var(--ink)] focus:outline-none"
                />
              </label>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
