import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  GripVertical,
  Lock,
  LockOpen,
  SlidersHorizontal,
} from "lucide-react";
import {
  ACTIVE_T4_SUITS,
  ATTR_LABELS,
  COMBAT_CATALOG,
  getCombatOperator,
  OPERATOR_ID,
  resolveOperatorId,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  pickRecommendedEquipSetForSuit,
  RESOLVED_ROLE_LABELS,
  ROLE_INTENT_LABELS,
  weaponRefineFromRanks,
  type CombatElement,
  type OperatorPanelReport,
  type RoleIntent,
  type SlotChargeReport,
  type SlotLoadoutState,
  type SlotRoleReport,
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
import { CombatFineTuneDrawer } from "./CombatFineTuneDrawer";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  rarityColorVar,
  SearchInput,
  SelectMenu,
  usePopoverDismiss,
  WeaponPicker,
} from "./OperatorControls";

export { CombatFineTuneDrawer };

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

const ROLE_INTENT_OPTIONS: readonly {
  value: RoleIntent;
  label: string;
  triggerLabel: string;
}[] = [
  { value: "auto", label: ROLE_INTENT_LABELS.auto, triggerLabel: "自动" },
  {
    value: "primary_core",
    label: ROLE_INTENT_LABELS.primary_core,
    triggerLabel: "主核",
  },
  {
    value: "sub_core",
    label: ROLE_INTENT_LABELS.sub_core,
    triggerLabel: "副核",
  },
  {
    value: "pure_support",
    label: ROLE_INTENT_LABELS.pure_support,
    triggerLabel: "纯辅",
  },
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

  const currentOp = getCombatOperator(currentName);

  return (
    <div ref={wrapRef} className="relative min-w-0 flex-1">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={`切换干员 ${currentName}`}
        className="flex h-8 w-full items-center justify-between gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-left transition-colors hover:border-[var(--border-strong)]"
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <OperatorAvatar name={currentName} size="sm" />
          <span className="flex min-w-0 items-baseline gap-1 whitespace-nowrap">
            <span className="truncate text-xs font-bold text-[var(--ink)]">
              {currentName}
            </span>
            {currentOp && (
              <>
                <span
                  className="shrink-0 text-[11px] font-semibold tabular-nums"
                  style={{ color: rarityColorVar(currentOp.rarity) }}
                >
                  {currentOp.rarity}★
                </span>
                <span
                  className="shrink-0 text-[10px] font-semibold"
                  style={{ color: ELEMENT_COLORS[currentOp.element] }}
                >
                  {ELEMENT_LABELS[currentOp.element]}
                </span>
              </>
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
              const inSquadOther = !isCurrent && squadNames.includes(op.name);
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
  effectiveWeaponId,
  effectiveEquipIds,
  panel,
  roleReport,
  chargeReport,
  squadNames,
  rosterEntry,
  isMainControl,
  isMainPinned,
  isFineTuning,
  isWeaponPending = false,
  isEquipPending = false,
  isPanelPending = false,
  isChargePending = false,
  onChangeSlot,
  onTogglePinMainControl,
  onMoveSlot,
  onSwapSquadSlot,
  onDropOperator,
  onDropWeapon,
  onDropSuit,
  onDropEquipPiece,
  onToggleFineTune,
  onCloseFineTune,
  onInspectTheorycraft,
}: {
  slotIndex: number;
  loadout: SlotLoadoutState;
  effectiveWeaponId: string;
  effectiveEquipIds: [string, string, string, string];
  panel: OperatorPanelReport | null;
  roleReport?: SlotRoleReport;
  chargeReport?: SlotChargeReport;
  squadNames: readonly string[];
  rosterEntry?: OperatorProfileEntry;
  isMainControl: boolean;
  isMainPinned: boolean;
  isFineTuning: boolean;
  isWeaponPending?: boolean;
  isEquipPending?: boolean;
  isPanelPending?: boolean;
  isChargePending?: boolean;
  onChangeSlot: (next: SlotLoadoutState, markCustomProgression?: boolean) => void;
  onTogglePinMainControl: () => void;
  onMoveSlot: (delta: -1 | 1) => void;
  onSwapSquadSlot: (fromSlotIndex: number) => void;
  onDropOperator: (operatorName: string) => void;
  onDropWeapon: (payload: CombatWeaponDragPayload) => void;
  onDropSuit: (payload: CombatSuitDragPayload) => void;
  onDropEquipPiece: (
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => void;
  onToggleFineTune: () => void;
  onCloseFineTune: () => void;
  onInspectTheorycraft?: () => void;
}) {
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isFineTuning) return;
    const onPointerDown = (e: MouseEvent) => {
      if (!window.matchMedia("(min-width: 768px)").matches) return;
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (cardRef.current?.contains(target)) return;
      if (target.closest("[data-fine-tune-toggle]")) return;
      onCloseFineTune();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onCloseFineTune();
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [isFineTuning, onCloseFineTune]);
  const op = getCombatOperator(loadout.operatorId || loadout.operatorName);
  const currentWeapon = COMBAT_CATALOG.weapons[effectiveWeaponId];
  const currentSuitId = panel?.activeSuitId ?? "__custom__";
  const currentSuitLabel = panel?.activeSuitName
    ? `${panel.activeSuitName} 3件`
    : `${loadout.operatorName}散件`;
  const activeDrag = useActiveDrag();

  const allEquipsLocked = loadout.equipLocked.every(Boolean);
  const anyEquipLocked = loadout.equipLocked.some(Boolean);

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
      weaponId: effectiveWeaponId,
      weaponName: currentWeapon?.name ?? effectiveWeaponId,
      weaponType: op?.weaponType ?? 1,
      weaponRanks: [...loadout.weaponRanks],
      fromSlotIndex: slotIndex,
    },
    ghost: {
      kind: "pill",
      badge: "武器",
      label: currentWeapon?.name ?? effectiveWeaponId,
      iconUrl: currentWeapon?.icon,
    },
  });

  const { dragProps: suitDragProps } = useDraggable({
    stopPropagation: true,
    payload: {
      channel: "combat-suit",
      suitId: currentSuitId,
      suitName: currentSuitLabel,
      equipIds: [...effectiveEquipIds],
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
          onTogglePinMainControl();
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
        return "松开锁为主控";
      case "combat-operator":
        return squadNames.includes(activeDrag.operatorName)
          ? "互换干员站位"
          : `换入 ${activeDrag.operatorName}`;
      case "combat-weapon":
        return activeDrag.fromSlotIndex != null ? "互换武器" : "换装并锁定武器";
      case "combat-suit":
        return activeDrag.fromSlotIndex != null ? "互换全套金装" : "套用并锁定套装";
      case "combat-equip-piece":
        return "装入对应部位并锁定";
      default:
        return null;
    }
  }, [canAccept, activeDrag, squadNames]);

  const suitOptions = useMemo(() => {
    const suits = ACTIVE_T4_SUITS.map((s) => ({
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
  }, []);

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
    onChangeSlot({
      ...loadout,
      equipIds: pickRecommendedEquipSetForSuit(loadout, suitId),
      equipLocked: [true, true, true, true],
    });
  };

  const hasSiInSquad = squadNames.some((nm) => resolveOperatorId(nm) === OPERATOR_ID.si);
  const hasSlot01Linkage = Boolean(slotIndex === 0 && hasSiInSquad && op);

  return (
    <div
      ref={cardRef}
      data-testid={`combat-squad-card-${slotIndex}`}
      {...dropProps}
      className={`relative flex flex-col gap-1.5 rounded-md border bg-[var(--surface)] p-2 transition-all ${
        isFineTuning ? "z-30" : ""
      } ${
        isSlotDragging ? "opacity-55" : ""
      } ${
        isOver
          ? "border-[var(--accent)] ring-2 ring-[var(--accent-bright)]"
          : canAccept
            ? "border-dashed border-[var(--accent)]"
            : isMainControl || isFineTuning
              ? "border-[var(--accent)]"
              : "border-[var(--border)]"
      }`}
    >
      {isOver && dropHintLabel && (
        <span className="pointer-events-none absolute -top-2.5 right-2 z-20 rounded bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)] shadow-xs">
          {dropHintLabel}
        </span>
      )}

      {/* Row 1: Formation Slot 01..04 + Reorder + 01 Linkage + Resolved Role + Main Controller Pin */}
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
              className="inline-flex h-5 shrink-0 items-center rounded border border-[var(--cat-op)]/35 bg-[var(--cat-op)]/10 px-1 text-[10px] font-semibold text-[var(--ink)]"
            >
              祀挂{op.element === "Fire" ? "火" : "冰"}
            </span>
          )}
          {roleReport && (
            <span
              title={`求解器实际执行定位：${RESOLVED_ROLE_LABELS[roleReport.resolved]}`}
              className="inline-flex h-5 min-w-0 items-center truncate rounded bg-[var(--surface-subtle)] px-1 text-[10px] font-medium text-[var(--ink-secondary)]"
            >
              {roleReport.badge ?? RESOLVED_ROLE_LABELS[roleReport.resolved]}
            </span>
          )}
        </div>

        <button
          type="button"
          {...mainControlDragProps}
          onClick={onTogglePinMainControl}
          title={
            isMainControl && isMainPinned
              ? "已锁定驻场主控（点击恢复自动寻优，或拖动移交）"
              : isMainControl
                ? "当前自动主控（点击点锁固定）"
                : "点击锁定该干员为驻场主控"
          }
          className={`inline-flex h-5 shrink-0 select-none items-center gap-0.5 rounded px-1.5 text-[11px] font-bold transition-colors ${
            isMainControl
              ? "cursor-grab bg-[var(--accent-bright)] text-[var(--accent-ink)] active:cursor-grabbing"
              : "border border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          {isMainControl && isMainPinned && <Lock className="h-2.5 w-2.5" />}
          <span>
            {isMainControl
              ? isMainPinned
                ? "锁定主控"
                : "自动主控"
              : "设为主控"}
          </span>
        </button>
      </div>

      {/* Row 2: Operator Picker + Potential + Clean 4-Role Intent Selector */}
      <div className="flex items-center gap-1">
        <CombatOperatorPicker
          currentName={loadout.operatorName}
          squadNames={squadNames}
          onSelect={onDropOperator}
        />
        <SelectMenu
          value={loadout.potential}
          options={POTENTIAL_OPTIONS}
          ariaLabel={`${loadout.operatorName} 潜能`}
          size="md"
          surface="subtle"
          compact
          align="right"
          highlighted={loadout.potential > 0}
          className="shrink-0"
          onChange={(potential) =>
            onChangeSlot({ ...loadout, potential }, true)
          }
        />
        <SelectMenu
          value={loadout.roleIntent}
          options={ROLE_INTENT_OPTIONS}
          ariaLabel={`${loadout.operatorName} 战术定位`}
          size="md"
          surface="subtle"
          compact
          align="right"
          highlighted={loadout.roleIntent !== "auto"}
          className="shrink-0"
          onChange={(roleIntent) => onChangeSlot({ ...loadout, roleIntent })}
        />
      </div>

      {/* Row 3: Unified Weapon Control Group + Refine */}
      <div className="flex h-7 items-center gap-1">
        <div className="flex h-7 min-w-0 flex-1 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]">
          <span
            {...weaponDragProps}
            title="拖动可与同武器类型队友互换武器"
            className="inline-flex h-full w-4 shrink-0 cursor-grab items-center justify-center pl-0.5 text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing"
          >
            <GripVertical className="h-3 w-3" />
          </span>
          {isWeaponPending ? (
            <div
              data-testid={`squad-weapon-skeleton-${slotIndex}`}
              aria-label="正在匹配最优武器"
              className="flex h-full min-w-0 flex-1 items-center px-1.5"
            >
              <span className="h-3.5 w-24 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
            </div>
          ) : (
            <WeaponPicker
              operatorName={loadout.operatorName}
              weaponId={effectiveWeaponId}
              fullWidth
              compactTrigger
              borderless
              onChange={(wid) =>
                onChangeSlot({
                  ...loadout,
                  weaponId: wid,
                  weaponLocked: true,
                })
              }
            />
          )}
          <button
            type="button"
            onClick={() =>
              onChangeSlot({
                ...loadout,
                weaponId: effectiveWeaponId,
                weaponLocked: !loadout.weaponLocked,
              })
            }
            aria-pressed={loadout.weaponLocked}
            title={
              loadout.weaponLocked
                ? "武器已锁定，自动配武不会替换（点击解锁）"
                : "点击锁定当前武器"
            }
            className={`inline-flex h-full w-6 shrink-0 items-center justify-center rounded-r border-l border-[var(--border)] transition-colors ${
              loadout.weaponLocked
                ? "bg-[var(--accent-bg)] text-[var(--ink)]"
                : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
            }`}
          >
            {loadout.weaponLocked ? (
              <Lock className="h-3 w-3" />
            ) : (
              <LockOpen className="h-3 w-3" />
            )}
          </button>
        </div>

        <SelectMenu
          value={rankPresetVal}
          options={rankOptions}
          ariaLabel={`${loadout.operatorName} 武器精炼`}
          surface="subtle"
          compact
          align="right"
          highlighted={rankPresetVal === "9-9-9"}
          className="shrink-0"
          onChange={(val) => {
            const found = WEAPON_RANK_PRESETS.find((p) => p.value === val);
            if (found) {
              onChangeSlot(
                { ...loadout, weaponRanks: [...found.ranks] },
                true
              );
            }
          }}
        />
      </div>

      {/* Row 4: Unified Active 3-Piece Suit Control Group + Co-Located Fine-Tune Trigger */}
      <div className="flex h-7 items-center gap-1">
        <div
          className={`flex h-7 min-w-0 flex-1 items-center rounded border transition-colors hover:border-[var(--border-strong)] ${
            !isEquipPending && currentSuitId !== "__custom__"
              ? "border-[var(--accent)] bg-[var(--accent-bg)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)]"
          }`}
        >
          <span
            {...suitDragProps}
            title="拖动可与其他队友互换整套金装搭配"
            className="inline-flex h-full w-4 shrink-0 cursor-grab items-center justify-center pl-0.5 text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing"
          >
            <GripVertical className="h-3 w-3" />
          </span>
          {isEquipPending ? (
            <div
              data-testid={`squad-suit-skeleton-${slotIndex}`}
              aria-label="正在匹配最优套装与散件"
              className="flex h-full min-w-0 flex-1 items-center px-1.5"
            >
              <span className="h-3.5 w-28 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
            </div>
          ) : (
            <SelectMenu
              value={currentSuitId}
              options={suitOptions}
              ariaLabel={`${loadout.operatorName} 装备3件套`}
              compact
              borderless
              className="min-w-0 flex-1"
              onChange={handleSuitQuickPick}
            />
          )}
          <button
            type="button"
            onClick={() =>
              onChangeSlot({
                ...loadout,
                equipIds: [...effectiveEquipIds],
                equipLocked: allEquipsLocked
                  ? [false, false, false, false]
                  : [true, true, true, true],
              })
            }
            aria-pressed={allEquipsLocked}
            title={
              allEquipsLocked
                ? "4 件装备已全部锁定（点击全部解锁交给自动配装）"
                : anyEquipLocked
                  ? "部分装备已锁定（点击全部锁定）"
                  : "点击锁定当前 4 件装备"
            }
            className={`inline-flex h-full w-6 shrink-0 items-center justify-center rounded-r border-l border-[var(--border)] transition-colors ${
              anyEquipLocked
                ? "bg-[var(--accent-bg)] text-[var(--ink)]"
                : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
            }`}
          >
            {anyEquipLocked ? (
              <Lock className="h-3 w-3" />
            ) : (
              <LockOpen className="h-3 w-3" />
            )}
          </button>
        </div>

        <button
          type="button"
          data-fine-tune-toggle="true"
          onClick={onToggleFineTune}
          aria-expanded={isFineTuning}
          title="就地展开 4 件金装散件锁定、干员/技能等级与额外面板加成"
          className={`inline-flex h-7 shrink-0 items-center gap-1 rounded border px-1.5 text-[11px] font-semibold transition-colors ${
            isFineTuning
              ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <SlidersHorizontal className="h-3 w-3" />
          <span>细调</span>
        </button>
      </div>

      {/* Row 5: Rust-Computed Panel Stats & Exact Charge Margin (or zero-shift Skeleton while auto-gear is solving) */}
      {isPanelPending ? (
        <div
          data-combat-panel-box="true"
          data-testid={`squad-panel-skeleton-${slotIndex}`}
          aria-busy="true"
          aria-label="正在求解面板与充能阈值"
          className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 px-2 py-1.5 text-[11px]"
        >
          <div className="flex h-4 items-center justify-between gap-2">
            <span className="h-3.5 w-16 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
            <span className="h-3 w-28 rounded bg-[var(--border)]/65 animate-pulse motion-reduce:animate-none" />
          </div>
          <div className="mt-0.5 flex h-[16.5px] items-center justify-between gap-2">
            <span className="h-3 w-20 rounded bg-[var(--border)]/65 animate-pulse motion-reduce:animate-none" />
            <span className="h-3 w-24 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none" />
          </div>
        </div>
      ) : (
        panel &&
        op && (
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
                {panel.activeStance && (
                  <span className="ml-1 rounded bg-[var(--surface)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                    {panel.activeStance}
                  </span>
                )}
              </span>

              <button
                type="button"
                onClick={onInspectTheorycraft}
                title="查看该干员充能阈值拆解与武器/套装/潜能拉表"
                className="inline-flex shrink-0 cursor-pointer items-center rounded px-1 hover:bg-[var(--surface)]"
              >
                {isChargePending || !chargeReport ? (
                  <span
                    aria-label="正在计算充能阈值"
                    className="inline-block h-3 w-20 rounded bg-[var(--border)]/75 animate-pulse motion-reduce:animate-none"
                  />
                ) : chargeReport.status === "no_target" ? (
                  <span className="text-[var(--ink-muted)]">
                    {chargeReport.label}
                  </span>
                ) : chargeReport.status === "deficit" ? (
                  <span className="font-bold text-[var(--danger)]">
                    需 {(chargeReport.requiredEff * 100).toFixed(1)}% (缺{" "}
                    {Math.abs(chargeReport.marginPctPoints).toFixed(1)}%)
                  </span>
                ) : chargeReport.status === "tight" ? (
                  <span className="font-semibold text-[var(--warn)]">
                    需 {(chargeReport.requiredEff * 100).toFixed(1)}% (卡线)
                  </span>
                ) : (
                  <span className="font-semibold text-[var(--ok)]">
                    需 {(chargeReport.requiredEff * 100).toFixed(1)}% (+
                    {Math.max(0, chargeReport.marginPctPoints).toFixed(1)}%)
                  </span>
                )}
              </button>
            </div>
          </div>
        )
      )}

      {isFineTuning && (
        <CombatFineTuneDrawer
          slotIndex={slotIndex}
          loadout={loadout}
          effectiveEquipIds={effectiveEquipIds}
          panel={panel}
          rosterEntry={rosterEntry}
          onDropSuit={onDropSuit}
          onDropEquipPiece={onDropEquipPiece}
          onChangeSlot={onChangeSlot}
          onClose={onCloseFineTune}
        />
      )}
    </div>
  );
}
