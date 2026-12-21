import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  GripVertical,
  Lock,
  SlidersHorizontal,
  Sparkles,
  TableProperties,
} from "lucide-react";
import {
  ATTR_LABELS,
  COMBAT_CATALOG,
  getCombatOperator,
  OPERATOR_ID,
  resolveOperatorId,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  pickRecommendedEquipSetForSuit,
  resolveEquipIcon,
  resolveSuitIcon,
  RESOLVED_ROLE_LABELS,
  ROLE_INTENT_LABELS,
  type CombatElement,
  type GearScope,
  type OperatorMasteryPriorityReport,
  type OperatorPanelReport,
  type ProgressionSource,
  type ResolvedRole,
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
import { SuitLoadoutPicker } from "./CombatEquipControls";
import { CombatFineTuneDrawer } from "./CombatFineTuneDrawer";
import { WeaponPotentialControl } from "./CombatWeaponControls";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  rarityColorVar,
  ResponsivePopover,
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

const SHORT_ROLE_LABELS: Record<ResolvedRole, string> = {
  primary_core: "主C",
  sub_core: "副C",
  pure_support: "辅助",
};

function CombatRoleIntentSelector({
  operatorName,
  roleIntent,
  roleReport,
  onChange,
}: {
  operatorName: string;
  roleIntent: RoleIntent;
  roleReport?: SlotRoleReport;
  onChange: (next: RoleIntent) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const isAuto = roleIntent === "auto";
  const resolved = roleReport?.resolved ?? "sub_core";
  const shortText = isAuto
    ? SHORT_ROLE_LABELS[resolved]
    : SHORT_ROLE_LABELS[roleIntent];

  return (
    <div ref={wrapRef} className="relative inline-flex h-9 shrink-0 sm:h-8">
      <button
        type="button"
        aria-label={`${operatorName} 战术定位`}
        aria-expanded={open}
        title={
          isAuto
            ? `求解器自动推断定位：${RESOLVED_ROLE_LABELS[resolved]}（点击可手动指定覆盖）`
            : `已手动指定定位：${ROLE_INTENT_LABELS[roleIntent]}（点击可恢复自动推断）`
        }
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full items-center gap-1 rounded px-2 text-xs font-semibold whitespace-nowrap transition-colors sm:px-1.5 ${
          isAuto
            ? "border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] text-[var(--ink)] hover:border-[var(--auto)]"
            : "border border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
        }`}
      >
        {isAuto ? (
          <Sparkles className="h-3 w-3 shrink-0 text-[var(--auto)]" />
        ) : (
          <Lock className="h-2.5 w-2.5 shrink-0 text-[var(--ink)]" />
        )}
        <span>{shortText}</span>
        <ChevronDown className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
      </button>

      <ResponsivePopover
        open={open}
        title={`${operatorName} 战术定位`}
        onClose={() => setOpen(false)}
        desktopClassName="absolute right-0 z-40 mt-1 w-48 rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-1 shadow-xl"
      >
        <button
          type="button"
          onClick={() => {
            onChange("auto");
            setOpen(false);
          }}
          className={`flex min-h-10 w-full items-center justify-between gap-2 rounded px-2.5 py-2 text-left text-xs transition-colors sm:min-h-0 sm:px-2 sm:py-1.5 ${
            isAuto
              ? "bg-[var(--auto-bg)] font-bold text-[var(--ink)]"
              : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
          }`}
        >
          <span className="inline-flex items-center gap-1.5">
            <Sparkles className="h-3.5 w-3.5 text-[var(--auto)]" />
            <span>自动推断定位</span>
          </span>
          <span className="text-[10.5px] text-[var(--ink-muted)]">
            {SHORT_ROLE_LABELS[resolved]}
          </span>
        </button>

        <div className="my-1 border-t border-[var(--border-subtle)]" />

        {(
          [
            ["primary_core", ROLE_INTENT_LABELS.primary_core],
            ["sub_core", ROLE_INTENT_LABELS.sub_core],
            ["pure_support", ROLE_INTENT_LABELS.pure_support],
          ] as const
        ).map(([val, fullLabel]) => {
          const active = roleIntent === val;
          return (
            <button
              key={val}
              type="button"
              onClick={() => {
                onChange(val);
                setOpen(false);
              }}
              className={`flex min-h-10 w-full items-center justify-between gap-2 rounded px-2.5 py-2 text-left text-xs transition-colors sm:min-h-0 sm:px-2 sm:py-1.5 ${
                active
                  ? "bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                  : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
              }`}
            >
              <span>指定为{fullLabel}</span>
              {active && <Lock className="h-3 w-3 text-[var(--ink)]" />}
            </button>
          );
        })}
      </ResponsivePopover>
    </div>
  );
}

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
        className="flex h-9 w-full items-center justify-between gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-left transition-colors hover:border-[var(--border-strong)] sm:h-8 sm:px-1.5"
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

      <ResponsivePopover
        open={open}
        title={`切换干员（当前：${currentName}）`}
        onClose={() => setOpen(false)}
        desktopClassName="absolute left-0 z-40 mt-1 w-80 max-w-[calc(100vw-2rem)] rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2.5 shadow-xl"
      >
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
                className={`rounded px-2.5 py-1 text-xs font-medium transition-colors sm:px-2 sm:py-0.5 sm:text-[11px] ${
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
        <div className="space-y-1 sm:max-h-64 sm:space-y-0.5 sm:overflow-y-auto sm:pr-0.5">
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
                className={`flex min-h-10 w-full cursor-grab items-center gap-2.5 rounded px-2.5 py-1.5 text-left text-xs transition-colors active:cursor-grabbing sm:min-h-0 sm:gap-2 sm:px-2 ${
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
                  <span className="shrink-0 rounded-xs bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-muted)]">
                    互换
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </ResponsivePopover>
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
  gearScope = "keep_weapons",
  progressionSource = "benchmark_01",
  effectiveWeaponId,
  effectiveEquipIds,
  panel,
  roleReport,
  chargeReport,
  masteryReport,
  slot0CdReduceSec = 20,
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
  onOpenStatsInspector,
  onCollapseMobile,
}: {
  slotIndex: number;
  loadout: SlotLoadoutState;
  gearScope?: GearScope;
  progressionSource?: ProgressionSource;
  effectiveWeaponId: string;
  effectiveEquipIds: [string, string, string, string];
  panel: OperatorPanelReport | null;
  roleReport?: SlotRoleReport;
  chargeReport?: SlotChargeReport;
  masteryReport?: OperatorMasteryPriorityReport;
  slot0CdReduceSec?: number;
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
  onOpenStatsInspector?: (tab?: "attributes" | "equipment") => void;
  onCollapseMobile?: () => void;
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

  const lockedEquipCount = loadout.equipLocked.filter(Boolean).length;
  const allEquipsLocked = lockedEquipCount === 4;
  const anyEquipLocked = lockedEquipCount > 0;
  const hasSuitLock = Boolean(loadout.lockedSuitId);
  const hasAnyEquipOverride = hasSuitLock || anyEquipLocked;
  const isWeaponAutoScope = gearScope === "weapons_and_equips";
  const isEquipAutoScope = gearScope !== "locked_only";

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
    ghost: {
      kind: "pill",
      badge: "装备",
      label: currentSuitLabel,
      iconUrl:
        currentSuitId !== "__custom__"
          ? resolveSuitIcon(currentSuitId)
          : resolveEquipIcon(effectiveEquipIds[0], 0),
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

  const handleSuitQuickPick = (suitId: string) => {
    if (suitId === "__custom__" || !op) return;
    onChangeSlot({
      ...loadout,
      lockedSuitId: suitId,
      equipIds: pickRecommendedEquipSetForSuit(loadout, suitId),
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
      <div className="flex h-7 items-center justify-between gap-1.5 sm:h-5">
        <div className="flex min-w-0 items-center gap-1">
          <span
            {...slotDragProps}
            title="按住拖动可与其他号位互换干员站位"
            className={`inline-flex h-6 shrink-0 cursor-grab select-none items-center gap-0.5 rounded px-1.5 font-display-num text-[11px] font-bold active:cursor-grabbing sm:h-5 ${
              slotIndex === 0
                ? "bg-[var(--ink)] text-[var(--surface)]"
                : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <GripVertical className="hidden h-3 w-3 opacity-70 sm:inline" />
            <span>0{slotIndex + 1}</span>
          </span>
          <div className="inline-flex shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
            <button
              type="button"
              disabled={slotIndex === 0}
              title="左移站位"
              aria-label={`将 ${loadout.operatorName} 左移站位`}
              onClick={() => onMoveSlot(-1)}
              className="inline-flex h-6 w-7 items-center justify-center text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30 sm:h-5 sm:w-5"
            >
              <ChevronLeft className="h-3.5 w-3.5 sm:h-3 sm:w-3" />
            </button>
            <button
              type="button"
              disabled={slotIndex === 3}
              title="右移站位"
              aria-label={`将 ${loadout.operatorName} 右移站位`}
              onClick={() => onMoveSlot(1)}
              className="inline-flex h-6 w-7 items-center justify-center border-l border-[var(--border)] text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30 sm:h-5 sm:w-5"
            >
              <ChevronRight className="h-3.5 w-3.5 sm:h-3 sm:w-3" />
            </button>
          </div>
          {hasSlot01Linkage && op && (
            <span
              title={`祀战技对此位挂${op.element === "Fire" ? "灼热" : "寒冷"}附着${
                slot0CdReduceSec > 0
                  ? `，终结技减 ${slot0CdReduceSec.toFixed(0)}s 连携冷却`
                  : ""
              }`}
              className="inline-flex h-6 shrink-0 items-center rounded border border-[var(--cat-op)]/35 bg-[var(--cat-op)]/10 px-1.5 text-[10.5px] font-semibold text-[var(--ink)] sm:h-5 sm:px-1 sm:text-[10px]"
            >
              祀挂{op.element === "Fire" ? "火" : "冰"}
            </span>
          )}
          {roleReport?.badge && (
            <span
              title={`自动识别专属流派或架势：${roleReport.badge}`}
              className="inline-flex h-6 min-w-0 items-center truncate rounded border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] px-1.5 text-[10.5px] font-semibold text-[var(--ink)] sm:h-5 sm:px-1 sm:text-[10px]"
            >
              {roleReport.badge}
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          {onOpenStatsInspector && op && (
            <button
              type="button"
              onClick={() => onOpenStatsInspector("attributes")}
              title="查看该干员完整属性值与装备属性加成详单"
              aria-label={`查看 ${loadout.operatorName} 属性与装备加成详情`}
              className="inline-flex h-6 shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:h-5 sm:gap-0.5 sm:px-1.5"
            >
              <TableProperties className="h-3 w-3 sm:h-2.5 sm:w-2.5" />
              <span>属性</span>
            </button>
          )}

          <button
            type="button"
            {...mainControlDragProps}
            onClick={onTogglePinMainControl}
            title={
              isMainControl && isMainPinned
                ? "已手动锁定驻场主控（点击恢复自动寻优，或拖动移交）"
                : isMainControl
                  ? "求解器自动推荐驻场主控（点击可手动锁定）"
                  : "点击手动锁定该干员为驻场主控"
            }
            className={`inline-flex h-6 shrink-0 select-none items-center gap-0.5 rounded px-2 text-[11px] font-bold transition-colors sm:h-5 sm:px-1.5 ${
              isMainControl && isMainPinned
                ? "cursor-grab border border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)] active:cursor-grabbing"
                : isMainControl
                  ? "cursor-grab border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] text-[var(--ink)] active:cursor-grabbing"
                  : "border border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            }`}
          >
            {isMainControl && isMainPinned ? (
              <Lock className="h-2.5 w-2.5" />
            ) : isMainControl ? (
              <Sparkles className="h-2.5 w-2.5 text-[var(--auto)]" />
            ) : null}
            <span>
              {isMainControl
                ? isMainPinned
                  ? "锁主控"
                  : "自动主控"
                : "设为主控"}
            </span>
          </button>

          {onCollapseMobile && (
            <button
              type="button"
              onClick={onCollapseMobile}
              aria-label="收起干员配装卡片"
              className="inline-flex h-6 shrink-0 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] sm:hidden"
            >
              <ChevronUp className="h-3 w-3" />
              <span>收起</span>
            </button>
          )}
        </div>
      </div>

      {/* Row 2: Operator Picker (Pure Input) + Potential (Pure Input) + Unified Auto/Manual Role */}
      <div className="flex items-center gap-1.5 sm:gap-1">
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
          className="h-9 shrink-0 sm:h-8"
          onChange={(potential) =>
            onChangeSlot({ ...loadout, potential }, true)
          }
        />
        <CombatRoleIntentSelector
          operatorName={loadout.operatorName}
          roleIntent={loadout.roleIntent}
          roleReport={roleReport}
          onChange={(roleIntent) => onChangeSlot({ ...loadout, roleIntent })}
        />
      </div>

      {/* Row 3: Weapon Control Group (Fixed Input vs Auto-Inferred vs Manual Lock) + Pure Input Refine */}
      <div className="flex h-8.5 items-center gap-1.5 sm:h-7 sm:gap-1">
        <div
          className={`flex h-full min-w-0 flex-1 items-center rounded border transition-colors ${
            !isWeaponAutoScope
              ? "border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]"
              : loadout.weaponLocked
                ? "border-[var(--accent)] bg-[var(--accent-bg)]"
                : "border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] hover:border-[var(--auto)]"
          }`}
        >
          <span
            {...weaponDragProps}
            title="拖动可与同武器类型队友互换武器"
            className="hidden h-full w-4 shrink-0 cursor-grab items-center justify-center pl-0.5 text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing sm:inline-flex"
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
                  weaponLocked: isWeaponAutoScope ? true : loadout.weaponLocked,
                })
              }
            />
          )}
          {isWeaponAutoScope ? (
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
                  ? "武器已手动锁定（点击恢复为自动寻优）"
                  : "武器由求解器自动寻优中（点击固定当前武器）"
              }
              className={`inline-flex h-full shrink-0 items-center gap-0.5 rounded-r border-l px-1.5 text-[10px] font-bold transition-colors ${
                loadout.weaponLocked
                  ? "border-[var(--accent)]/60 text-[var(--ink)]"
                  : "border-[var(--auto-border)] text-[var(--auto)] hover:text-[var(--ink)]"
              }`}
            >
              {loadout.weaponLocked ? (
                <>
                  <Lock className="h-2.5 w-2.5" />
                  <span>已锁</span>
                </>
              ) : (
                <>
                  <Sparkles className="h-2.5 w-2.5" />
                  <span>自动</span>
                </>
              )}
            </button>
          ) : (
            <span
              title="当前为「仅配金装 / 装备全固定」模式，武器作为纯输入固定保留（切换顶部寻优为「武+装全自动」可自动推演武器）"
              className="inline-flex h-full shrink-0 select-none items-center border-l border-[var(--border)] px-1.5 text-[10px] font-medium text-[var(--ink-muted)]"
            >
              固定
            </span>
          )}
        </div>

        <WeaponPotentialControl
          operatorName={loadout.operatorName}
          weaponId={effectiveWeaponId}
          weaponRanks={loadout.weaponRanks}
          align="right"
          onChangeRanks={(nextRanks) =>
            onChangeSlot({ ...loadout, weaponRanks: nextRanks }, true)
          }
        />
      </div>

      {/* Row 4: 4-Piece Gold Equipment & Suit (Fixed Input vs Auto-Inferred vs Suit/Piece Lock) + Fine-Tune */}
      <div className="flex h-8.5 items-center gap-1.5 sm:h-7 sm:gap-1">
        <div
          className={`flex h-full min-w-0 flex-1 items-center rounded border transition-colors ${
            !isEquipAutoScope
              ? "border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]"
              : hasAnyEquipOverride
                ? "border-[var(--accent)] bg-[var(--accent-bg)]"
                : "border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] hover:border-[var(--auto)]"
          }`}
        >
          <span
            {...suitDragProps}
            title="拖动可与其他队友互换整套金装搭配"
            className="hidden h-full w-4 shrink-0 cursor-grab items-center justify-center pl-0.5 text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing sm:inline-flex"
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
            <SuitLoadoutPicker
              operatorName={loadout.operatorName}
              currentSuitId={currentSuitId}
              lockedSuitId={loadout.lockedSuitId}
              equipIds={effectiveEquipIds}
              equipLocked={loadout.equipLocked}
              isAutoScope={isEquipAutoScope}
              forge={loadout.equipForge ?? 3}
              mainLabel={op ? ATTR_LABELS[op.mainAttr] : "主能力"}
              subLabel={op ? ATTR_LABELS[op.subAttr] : "副能力"}
              onSelectSuit={handleSuitQuickPick}
              onUnlockSuit={() =>
                onChangeSlot({
                  ...loadout,
                  equipIds: [...effectiveEquipIds],
                  lockedSuitId: null,
                  equipLocked: [false, false, false, false],
                })
              }
            />
          )}
          {isEquipAutoScope ? (
            <button
              type="button"
              onClick={() =>
                onChangeSlot(
                  hasAnyEquipOverride
                    ? {
                        ...loadout,
                        equipIds: [...effectiveEquipIds],
                        lockedSuitId: null,
                        equipLocked: [false, false, false, false],
                      }
                    : currentSuitId !== "__custom__"
                      ? {
                          ...loadout,
                          equipIds: [...effectiveEquipIds],
                          lockedSuitId: currentSuitId,
                        }
                      : {
                          ...loadout,
                          equipIds: [...effectiveEquipIds],
                          equipLocked: [true, true, true, true],
                        }
                )
              }
              aria-pressed={hasAnyEquipOverride}
              title={
                allEquipsLocked
                  ? "4 件金装已全部手动锁定（点击恢复自动寻优）"
                  : anyEquipLocked
                    ? `已手动锁定 ${lockedEquipCount}/4 件散件${hasSuitLock ? "及 3 件套" : ""}（点击全部恢复自动寻优，或点细调逐件调整）`
                    : hasSuitLock
                      ? "已锁定 3 件套激活效果，3+1 部位分配与第 4 件散件仍由求解器自动寻优（点击恢复全自动）"
                      : "套装与 4 件散件由求解器自动寻优中（点击固定当前 3 件套，或点细调锁定散件）"
              }
              className={`inline-flex h-full shrink-0 items-center gap-0.5 rounded-r border-l px-1.5 text-[10px] font-bold tabular-nums transition-colors ${
                hasAnyEquipOverride
                  ? "border-[var(--accent)]/60 text-[var(--ink)]"
                  : "border-[var(--auto-border)] text-[var(--auto)] hover:text-[var(--ink)]"
              }`}
            >
              {hasAnyEquipOverride ? (
                <>
                  <Lock className="h-2.5 w-2.5" />
                  <span>
                    {allEquipsLocked
                      ? "锁4件"
                      : anyEquipLocked
                        ? `${lockedEquipCount}/4`
                        : "锁套装"}
                  </span>
                </>
              ) : (
                <>
                  <Sparkles className="h-2.5 w-2.5" />
                  <span>自动</span>
                </>
              )}
            </button>
          ) : (
            <span
              title="当前为「装备全固定」模式，4 件金装作为纯输入保持不变"
              className="inline-flex h-full shrink-0 select-none items-center border-l border-[var(--border)] px-1.5 text-[10px] font-medium text-[var(--ink-muted)]"
            >
              固定
            </span>
          )}
        </div>

        <button
          type="button"
          data-fine-tune-toggle="true"
          onClick={onToggleFineTune}
          aria-expanded={isFineTuning}
          title="就地展开 4 件金装散件锁定、干员/技能等级与额外面板加成"
          className={`inline-flex h-full shrink-0 items-center gap-1 rounded border px-2 text-xs font-semibold transition-colors sm:px-1.5 sm:text-[11px] ${
            isFineTuning
              ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <SlidersHorizontal className="h-3.5 w-3.5 sm:h-3 sm:w-3" />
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
            <button
              type="button"
              onClick={() => onOpenStatsInspector?.("attributes")}
              title="点击展开干员完整属性值与装备加成详单"
              className="flex w-full cursor-pointer items-center justify-between gap-1.5 rounded px-0.5 text-left whitespace-nowrap transition-colors hover:bg-[var(--surface)]"
            >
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
            </button>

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
          gearScope={gearScope}
          progressionSource={progressionSource}
          effectiveWeaponId={effectiveWeaponId}
          effectiveEquipIds={effectiveEquipIds}
          panel={panel}
          masteryReport={masteryReport}
          rosterEntry={rosterEntry}
          onDropSuit={onDropSuit}
          onDropEquipPiece={onDropEquipPiece}
          onChangeSlot={onChangeSlot}
          onClose={onCloseFineTune}
          onOpenStatsInspector={onOpenStatsInspector}
        />
      )}
    </div>
  );
}
