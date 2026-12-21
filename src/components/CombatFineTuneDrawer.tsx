import { useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ChevronDown, Lock, RotateCcw, Sparkles, TableProperties, X } from "lucide-react";
import {
  ATTR_LABELS,
  COMBAT_CATALOG,
  createOperatorLoadout,
  getCombatOperator,
  PROGRESSION_SOURCE_LABELS,
  syncLoadoutFromRoster,
  type GearScope,
  type OperatorMasteryPriorityReport,
  type OperatorPanelReport,
  type ProgressionSource,
  type SkillMasteryEntryReport,
  type SlotLoadoutState,
} from "../lib/combat";
import type {
  CombatEquipPieceDragPayload,
  CombatSuitDragPayload,
} from "../lib/dnd";
import {
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  formatSkillLevel,
  maxSkillForElite,
  minBreakForLevel,
} from "../lib/planner-data";
import type { OperatorProfileEntry } from "../lib/profile";
import { CombatEquipLoadoutGrid } from "./CombatEquipControls";
import { WeaponPotentialControl } from "./CombatWeaponControls";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  LevelInput,
  ResponsivePopover,
  SelectMenu,
  useIsMobileViewport,
  usePopoverDismiss,
} from "./OperatorControls";

const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
  { value: 0, label: "+0" },
  { value: 1, label: "+1" },
  { value: 2, label: "+2" },
  { value: 3, label: "+3" },
];

const ELITE_STAGE_OPTIONS: readonly {
  value: number;
  label: string;
  triggerLabel: string;
}[] = [
  { value: 0, label: "精零 (Lv.1-20)", triggerLabel: "精零" },
  { value: 1, label: "精一 (Lv.20-40)", triggerLabel: "精一" },
  { value: 2, label: "精二 (Lv.40-60)", triggerLabel: "精二" },
  { value: 3, label: "精三 (Lv.60-80)", triggerLabel: "精三" },
  { value: 4, label: "精四 (Lv.80-90)", triggerLabel: "精四" },
];

const SKILL_SLOT_SPECS = [
  {
    idx: 0,
    key: "attack",
    slotLabel: "普攻",
    ringCls: "border-[#64748b] bg-[#1e242c]",
  },
  {
    idx: 1,
    key: "battle",
    slotLabel: "战技",
    ringCls: "border-[#4d7bb0] bg-[#1c232d]",
  },
  {
    idx: 2,
    key: "combo",
    slotLabel: "连携",
    ringCls: "border-[#34d399] bg-[#182428]",
  },
  {
    idx: 3,
    key: "ultimate",
    slotLabel: "终结",
    ringCls: "border-[#f2ca27] bg-[#1e2129]",
  },
] as const;

function popoverAlignClasses(slotIndex: number): string {
  switch (slotIndex) {
    case 0:
      return "md:left-0";
    case 1:
      return "md:right-0 xl:left-0 xl:right-auto";
    case 2:
      return "md:left-0 xl:left-auto xl:right-0";
    default:
      return "md:right-0";
  }
}

function SkillIconLevelCard({
  operatorName,
  slotLabel,
  skillName,
  iconSrc,
  ringCls,
  value,
  masteryEntry,
  alignRight,
  onChange,
  onBatchAll,
}: {
  operatorName: string;
  slotLabel: string;
  skillName: string;
  iconSrc: string;
  ringCls: string;
  value: number;
  masteryEntry?: SkillMasteryEntryReport;
  alignRight: boolean;
  onChange: (nextLv: number) => void;
  onBatchAll: (targetLv: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const isMastery = value >= 10;
  const tier = masteryEntry?.priorityTier ?? 0;
  const tierBadgeCls =
    tier === 1
      ? "border border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
      : tier === 2
        ? "border border-[var(--auto-border)] bg-[var(--auto-bg)] font-semibold text-[var(--auto)]"
        : tier === 3
          ? "border border-[var(--border)] bg-[var(--surface)] font-medium text-[var(--ink-secondary)]"
          : "";
  const masteryHint = masteryEntry
    ? masteryEntry.casts > 0
      ? ` | ${masteryEntry.tierLabel} (+${masteryEntry.teamDpsGainPct.toFixed(1)}% 全队 / ${masteryEntry.highlightNote})`
      : ` | ${masteryEntry.highlightNote}`
    : "";

  return (
    <div ref={wrapRef} className="relative">
      <button
        type="button"
        aria-label={`${operatorName} ${slotLabel}等级`}
        aria-expanded={open}
        title={`${slotLabel}${skillName ? ` (${skillName})` : ""}: ${formatSkillLevel(value)}${masteryHint}`}
        onClick={() => setOpen((v) => !v)}
        className={`relative flex w-full cursor-pointer items-center justify-between gap-1 rounded-md border px-1.5 py-1.5 text-left transition-colors ${
          open
            ? "border-[var(--ink)] bg-[var(--surface-subtle)]/85 shadow-2xs"
            : "border-[var(--border)] bg-[var(--surface-subtle)]/45 hover:border-[var(--border-strong)]"
        }`}
      >
        {tier > 0 && masteryEntry && (
          <span
            className={`pointer-events-none absolute -top-2 right-1 rounded-xs px-1 py-0.2 text-[9px] leading-tight whitespace-nowrap shadow-2xs ${tierBadgeCls}`}
          >
            {masteryEntry.tierLabel}
          </span>
        )}

        <span className="flex min-w-0 items-center gap-1.5">
          <span
            className={`inline-flex h-6.5 w-6.5 shrink-0 items-center justify-center rounded-full border-2 ${ringCls}`}
          >
            {iconSrc ? (
              <img
                src={iconSrc}
                alt=""
                loading="lazy"
                draggable={false}
                className="h-3.5 w-3.5 select-none object-contain"
              />
            ) : null}
          </span>

          <span className="min-w-0">
            <span className="block text-[10px] leading-none font-medium whitespace-nowrap text-[var(--ink-muted)]">
              {slotLabel}
            </span>
            <span className="mt-0.5 flex items-center gap-1 text-xs leading-tight font-bold whitespace-nowrap tabular-nums text-[var(--ink)]">
              <span>{formatSkillLevel(value)}</span>
              {isMastery && (
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent)]"
                />
              )}
            </span>
          </span>
        </span>

        <ChevronDown className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
      </button>

      <ResponsivePopover
        open={open}
        title={`${operatorName} ${slotLabel} (${skillName || slotLabel})`}
        onClose={() => setOpen(false)}
        desktopClassName={`absolute ${
          alignRight ? "right-0" : "left-0"
        } z-50 mt-1 w-48 rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2 shadow-xl`}
      >
        <div className="mb-1.5 border-b border-[var(--border-subtle)] pb-1">
          <div className="flex items-center justify-between gap-1">
            <span className="truncate text-[11px] font-bold text-[var(--ink)]">
              {skillName || slotLabel}
            </span>
            <span className="shrink-0 text-[10px] text-[var(--ink-muted)]">
              {slotLabel}
            </span>
          </div>
          {masteryEntry && (
            <div className="mt-0.5 flex items-center justify-between gap-1 text-[10px] tabular-nums">
              <span className="font-semibold text-[var(--ink-secondary)]">
                {masteryEntry.tierLabel}
                {masteryEntry.casts > 0
                  ? ` (全队 +${masteryEntry.teamDpsGainPct.toFixed(1)}%)`
                  : ""}
              </span>
              <span className="truncate text-[var(--ink-muted)]">
                {masteryEntry.highlightNote}
              </span>
            </div>
          )}
        </div>

        <div className="grid grid-cols-3 gap-1.5 sm:gap-1">
          {[1, 2, 3, 4, 5, 6, 7, 8, 9].map((lv) => {
            const active = value === lv;
            return (
              <button
                key={lv}
                type="button"
                onClick={() => {
                  onChange(lv);
                  setOpen(false);
                }}
                className={`h-8 rounded border text-xs tabular-nums transition-colors sm:h-6 sm:text-[11px] ${
                  active
                    ? "border-[var(--ink)] bg-[var(--ink)] font-bold text-[var(--surface)]"
                    : "border-[var(--border-subtle)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                Lv.{lv}
              </button>
            );
          })}
        </div>

        <div className="mt-1.5 grid grid-cols-3 gap-1.5 sm:mt-1 sm:gap-1">
          {([10, 11, 12] as const).map((lv) => {
            const active = value === lv;
            return (
              <button
                key={lv}
                type="button"
                onClick={() => {
                  onChange(lv);
                  setOpen(false);
                }}
                className={`h-8 rounded border text-xs font-bold transition-colors sm:h-6 sm:text-[11px] ${
                  active
                    ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink)] hover:border-[var(--border-strong)]"
                }`}
              >
                {formatSkillLevel(lv)}
              </button>
            );
          })}
        </div>

        <div className="mt-2 flex items-center gap-1.5 border-t border-[var(--border-subtle)] pt-2 sm:mt-1.5 sm:gap-1 sm:pt-1.5">
          <button
            type="button"
            onClick={() => {
              onBatchAll(9);
              setOpen(false);
            }}
            className="h-8 flex-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-xs font-semibold text-[var(--ink-secondary)] hover:text-[var(--ink)] sm:h-6 sm:text-[10.5px]"
          >
            全设 Lv.9
          </button>
          <button
            type="button"
            onClick={() => {
              onBatchAll(12);
              setOpen(false);
            }}
            className="h-8 flex-1 rounded border border-[var(--border-strong)] bg-[var(--surface)] text-xs font-bold text-[var(--ink)] hover:border-[var(--ink)] sm:h-6 sm:text-[10.5px]"
          >
            全设专三
          </button>
        </div>
      </ResponsivePopover>
    </div>
  );
}

export function CombatFineTuneDrawer({
  slotIndex,
  loadout,
  gearScope = "keep_weapons",
  progressionSource = "benchmark_01",
  effectiveWeaponId,
  effectiveEquipIds,
  panel,
  masteryReport,
  rosterEntry,
  onDropSuit: _onDropSuit,
  onDropEquipPiece,
  onChangeSlot,
  onClose,
  onOpenStatsInspector,
}: {
  slotIndex: number;
  loadout: SlotLoadoutState;
  gearScope?: GearScope;
  progressionSource?: ProgressionSource;
  effectiveWeaponId?: string;
  effectiveEquipIds: [string, string, string, string];
  panel: OperatorPanelReport | null;
  masteryReport?: OperatorMasteryPriorityReport;
  rosterEntry?: OperatorProfileEntry;
  onDropSuit: (payload: CombatSuitDragPayload) => void;
  onDropEquipPiece: (
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => void;
  onChangeSlot: (next: SlotLoadoutState, markCustomProgression?: boolean) => void;
  onClose: () => void;
  onOpenStatsInspector?: (tab?: "attributes" | "equipment") => void;
}) {
  const hasExtraOverrides =
    loadout.extraAtkPct !== 0 ||
    loadout.extraElemDmg !== 0 ||
    loadout.extraCritRate !== 0 ||
    loadout.extraCritDmg !== 0 ||
    loadout.extraUltCharge !== 0 ||
    loadout.extraArtsIntensity !== 0;

  const [showExtras, setShowExtras] = useState(hasExtraOverrides);

  const op = getCombatOperator(loadout.operatorId || loadout.operatorName);
  const currentWeapon =
    COMBAT_CATALOG.weapons[effectiveWeaponId || loadout.weaponId];
  const mainLabel = op ? ATTR_LABELS[op.mainAttr] : "主能力";
  const subLabel = op ? ATTR_LABELS[op.subAttr] : "副能力";
  const forge = loadout.equipForge ?? 3;

  const isEquipAutoScope = gearScope !== "locked_only";
  const lockedEquipCount = loadout.equipLocked.filter(Boolean).length;
  const lockedSuitName = loadout.lockedSuitId
    ? (COMBAT_CATALOG.suits[loadout.lockedSuitId]?.name ?? loadout.lockedSuitId)
    : null;
  const hasAnyEquipOverride = lockedEquipCount > 0 || Boolean(loadout.lockedSuitId);

  const handleEliteChange = (nextElite: number) => {
    const prevMaxSk = maxSkillForElite(loadout.elite);
    const nextMaxSk = maxSkillForElite(nextElite);
    const wasAllAtStageCap = loadout.skillLevels.every((lv) => lv >= prevMaxSk);
    const nextSkills = loadout.skillLevels.map((lv) =>
      wasAllAtStageCap ? nextMaxSk : Math.min(nextMaxSk, lv)
    ) as [number, number, number, number];
    const nextLv = ELITE_MAX_LEVEL[nextElite] ?? 90;
    onChangeSlot(
      {
        ...loadout,
        elite: nextElite,
        level: nextLv,
        skillLevels: nextSkills,
      },
      true
    );
  };

  const handleOpLevelChange = (rawLv: number) => {
    const clamped = Math.max(1, Math.min(90, rawLv));
    const nextElite =
      clamped > (ELITE_MAX_LEVEL[loadout.elite] ?? 90) ||
      clamped < (ELITE_MIN_LEVEL[loadout.elite] ?? 1)
        ? minBreakForLevel(clamped)
        : loadout.elite;
    onChangeSlot({ ...loadout, elite: nextElite, level: clamped }, true);
  };

  const isMobileSheet = useIsMobileViewport("(max-width: 767px)");

  const drawerBody = (
    <>
      {/* ZONE 1: Equipment Loadout (Auto-Inferred vs User-Locked Overrides) */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-1.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <span className="text-xs font-bold text-[var(--ink)]">
              金装配装
            </span>
            {!isEquipAutoScope ? (
              <span className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] font-medium text-[var(--ink-secondary)]">
                固定输入
              </span>
            ) : !hasAnyEquipOverride ? (
              <span className="inline-flex items-center gap-0.5 rounded border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--auto)]">
                <Sparkles className="h-2.5 w-2.5" />
                <span>4件自动寻优</span>
              </span>
            ) : (
              <span className="inline-flex items-center gap-0.5 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--ink)]">
                <Lock className="h-2.5 w-2.5" />
                <span>
                  {lockedSuitName && lockedEquipCount === 0
                    ? `锁${lockedSuitName}3件 (第4件自动)`
                    : lockedSuitName
                      ? `锁${lockedSuitName} + ${lockedEquipCount}/4`
                      : `已手动锁定 ${lockedEquipCount}/4`}
                </span>
              </span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {onOpenStatsInspector && (
              <button
                type="button"
                onClick={() => onOpenStatsInspector("equipment")}
                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10.5px] font-semibold text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <TableProperties className="h-3 w-3" />
                <span>加成详单</span>
              </button>
            )}
            {isEquipAutoScope &&
              (hasAnyEquipOverride ? (
                <button
                  type="button"
                  onClick={() =>
                    onChangeSlot({
                      ...loadout,
                      equipIds: [...effectiveEquipIds],
                      lockedSuitId: null,
                      equipLocked: [false, false, false, false],
                    })
                  }
                  className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10.5px] font-semibold text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                >
                  <Sparkles className="h-2.5 w-2.5 text-[var(--auto)]" />
                  <span>全恢复自动</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() =>
                    onChangeSlot({
                      ...loadout,
                      equipIds: [...effectiveEquipIds],
                      equipLocked: [true, true, true, true],
                    })
                  }
                  className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10.5px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                >
                  <Lock className="h-2.5 w-2.5" />
                  <span>全部锁定</span>
                </button>
              ))}

            <button
              type="button"
              onClick={onClose}
              aria-label="收起细调"
              className="inline-flex h-6 w-6 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <CombatEquipLoadoutGrid
          operatorSlotIndex={slotIndex}
          operatorName={loadout.operatorName}
          effectiveEquipIds={effectiveEquipIds}
          equipLocked={loadout.equipLocked}
          isAutoScope={isEquipAutoScope}
          activeSuitId={panel?.activeSuitId}
          forge={forge}
          mainLabel={mainLabel}
          subLabel={subLabel}
          onSelectEquip={(idx, nextId) => {
            const nextEquips: [string, string, string, string] = [
              ...effectiveEquipIds,
            ];
            nextEquips[idx] = nextId;
            const nextLocks: [boolean, boolean, boolean, boolean] = [
              ...loadout.equipLocked,
            ];
            nextLocks[idx] = true;
            onChangeSlot({
              ...loadout,
              equipIds: nextEquips,
              equipLocked: nextLocks,
            });
          }}
          onToggleLock={(idx) => {
            const nextEquips: [string, string, string, string] = [
              ...effectiveEquipIds,
            ];
            const nextLocks: [boolean, boolean, boolean, boolean] = [
              ...loadout.equipLocked,
            ];
            nextLocks[idx] = !nextLocks[idx];
            onChangeSlot({
              ...loadout,
              equipIds: nextEquips,
              equipLocked: nextLocks,
            });
          }}
          onDropPiece={(payload, idx) => onDropEquipPiece(payload, idx)}
        />
      </div>

      {/* ZONE 2: Pure User Input Baseline (Never Auto-Inferred by Solver) */}
      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="flex items-center gap-1.5">
            <span className="text-xs font-bold text-[var(--ink)]">
              练度基线
            </span>
            <span
              title="以下等级、精锻、专精与额外加成均为纯用户输入前提（干员天赋与属性节点默认点满），求解器绝不自动修改"
              className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] font-medium text-[var(--ink-muted)]"
            >
              固定输入 ({PROGRESSION_SOURCE_LABELS[progressionSource]} / 满天赋)
            </span>
          </div>

          <div className="flex items-center gap-1">
            <div className="inline-flex items-center gap-1">
              <span className="text-[10.5px] font-medium text-[var(--ink-muted)]">
                精锻
              </span>
              <div
                role="group"
                aria-label={`${loadout.operatorName} 装备精锻等级`}
                className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
              >
                {FORGE_OPTIONS.map((opt) => {
                  const active = loadout.equipForge === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() =>
                        onChangeSlot(
                          { ...loadout, equipForge: opt.value },
                          true
                        )
                      }
                      className={`h-full rounded-xs px-1.5 text-[10.5px] tabular-nums transition-colors ${
                        active
                          ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs"
                          : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>

            {rosterEntry?.owned && (
              <button
                type="button"
                title="同步该干员名册练度"
                onClick={() =>
                  onChangeSlot(syncLoadoutFromRoster(loadout, rosterEntry), true)
                }
                className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10.5px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              >
                名册
              </button>
            )}
            <button
              type="button"
              title="恢复默认练度并解除散件锁定"
              onClick={() => {
                const reset = createOperatorLoadout(
                  loadout.operatorName,
                  undefined,
                  "auto"
                );
                onChangeSlot({
                  ...reset,
                  weaponLocked: false,
                  lockedSuitId: null,
                  equipLocked: [false, false, false, false],
                });
              }}
              className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[10.5px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              <RotateCcw className="h-2.5 w-2.5" />
              <span>重置</span>
            </button>
          </div>
        </div>

        {/* Aligned 2-Column Operator Level Card + Weapon Level Card */}
        <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
          <div className="flex h-9 items-center justify-between gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/45 px-2">
            <span className="inline-flex min-w-0 items-center gap-1.5">
              <OperatorAvatar name={loadout.operatorName} size="xs" />
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                干员
              </span>
            </span>

            <span className="inline-flex shrink-0 items-center gap-1">
              <SelectMenu
                value={loadout.elite}
                options={ELITE_STAGE_OPTIONS}
                ariaLabel={`${loadout.operatorName} 精英阶段`}
                compact
                surface="raised"
                onChange={handleEliteChange}
              />
              <LevelInput
                value={loadout.level}
                min={1}
                max={90}
                compact
                surface="raised"
                ariaLabel={`${loadout.operatorName}等级`}
                onChange={handleOpLevelChange}
              />
            </span>
          </div>

          <div className="flex h-9 items-center justify-between gap-1.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/45 px-2">
            <span className="inline-flex min-w-0 items-center gap-1.5">
              {currentWeapon?.icon ? (
                <img
                  src={currentWeapon.icon}
                  alt={currentWeapon.name}
                  loading="lazy"
                  draggable={false}
                  className="h-5 w-5 shrink-0 rounded-xs border border-[var(--border-subtle)] bg-[var(--surface)] object-contain p-0.5"
                />
              ) : null}
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                武器
              </span>
            </span>

            <span className="inline-flex shrink-0 items-center gap-1">
              <WeaponPotentialControl
                operatorName={loadout.operatorName}
                weaponId={effectiveWeaponId || loadout.weaponId}
                weaponRanks={loadout.weaponRanks}
                align="right"
                onChangeRanks={(nextRanks) =>
                  onChangeSlot({ ...loadout, weaponRanks: nextRanks }, true)
                }
              />
              <LevelInput
                value={loadout.weaponLevel}
                min={1}
                max={90}
                compact
                surface="raised"
                ariaLabel={`${loadout.operatorName} 武器等级`}
                onChange={(wlv) =>
                  onChangeSlot({ ...loadout, weaponLevel: wlv }, true)
                }
              />
            </span>
          </div>
        </div>

        {/* Skill Mastery Priority Bar + 4 Official Skill Icon Cards */}
        <div className="space-y-1">
          <div className="flex flex-wrap items-center justify-between gap-1 text-[11px]">
            <span className="font-semibold text-[var(--ink-secondary)]">
              技能专精
            </span>
            {masteryReport && (
              <span
                title={`本轴 Lv.9 -> 全专三总提升: 全队秒伤 +${masteryReport.fullM3TeamGainPct.toFixed(1)}%（= 表示同优先级，无严格先后）`}
                className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/70 px-1.5 py-0.5 text-[10.5px]"
              >
                <span className="text-[var(--ink-muted)]">优先级</span>
                <strong className="font-bold text-[var(--ink)]">
                  {masteryReport.expression}
                </strong>
              </span>
            )}
          </div>

          <div className="grid grid-cols-2 gap-1.5 pt-1 sm:grid-cols-4">
            {SKILL_SLOT_SPECS.map((spec) => {
              const skEntry = op?.skills[spec.key];
              return (
                <SkillIconLevelCard
                  key={spec.key}
                  operatorName={loadout.operatorName}
                  slotLabel={spec.slotLabel}
                  skillName={skEntry?.name ?? spec.slotLabel}
                  iconSrc={skEntry?.icon ?? ""}
                  ringCls={spec.ringCls}
                  value={loadout.skillLevels[spec.idx]}
                  masteryEntry={masteryReport?.skills[spec.idx]}
                  alignRight={spec.idx >= 2}
                  onChange={(lv) => {
                    const next: [number, number, number, number] = [
                      ...loadout.skillLevels,
                    ];
                    next[spec.idx] = lv;
                    onChangeSlot({ ...loadout, skillLevels: next }, true);
                  }}
                  onBatchAll={(targetLv) =>
                    onChangeSlot(
                      {
                        ...loadout,
                        skillLevels: [targetLv, targetLv, targetLv, targetLv],
                      },
                      true
                    )
                  }
                />
              );
            })}
          </div>
        </div>

        {/* Collapsible Extra Buff Overrides (Pure Input) */}
        <div className="pt-0.5">
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              aria-expanded={showExtras}
              onClick={() => setShowExtras((v) => !v)}
              className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              <ChevronDown
                className={`h-3 w-3 transition-transform ${
                  showExtras ? "rotate-180" : "-rotate-90"
                }`}
              />
              <span>料理与额外面板输入</span>
              {hasExtraOverrides && (
                <span className="rounded border border-[var(--border-strong)] bg-[var(--surface-subtle)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                  已填入
                </span>
              )}
            </button>
            {hasExtraOverrides && (
              <button
                type="button"
                onClick={() =>
                  onChangeSlot({
                    ...loadout,
                    extraAtkPct: 0,
                    extraElemDmg: 0,
                    extraCritRate: 0,
                    extraCritDmg: 0,
                    extraUltCharge: 0,
                    extraArtsIntensity: 0,
                  })
                }
                className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                清零
              </button>
            )}
          </div>

          {showExtras && (
            <div className="mt-1.5 grid grid-cols-2 gap-1.5 sm:grid-cols-3 sm:gap-1">
              {(
                [
                  ["extraAtkPct", "攻击%"],
                  ["extraElemDmg", "增伤%"],
                  ["extraCritRate", "暴击%"],
                  ["extraCritDmg", "暴伤%"],
                  ["extraUltCharge", "充能%"],
                  ["extraArtsIntensity", "技艺"],
                ] as const
              ).map(([field, label]) => (
                <label
                  key={field}
                  className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs sm:h-6.5 sm:px-1.5 sm:text-[11px]"
                >
                  <span className="text-[var(--ink-muted)]">{label}</span>
                  <input
                    type="number"
                    step="0.1"
                    value={loadout[field]}
                    aria-label={`${loadout.operatorName} 额外${label}`}
                    onChange={(e) =>
                      onChangeSlot({
                        ...loadout,
                        [field]: Number(e.target.value) || 0,
                      })
                    }
                    className="w-12 bg-transparent text-right text-xs font-semibold tabular-nums text-[var(--ink)] focus:outline-none sm:w-10"
                  />
                </label>
              ))}
            </div>
          )}
        </div>
      </div>
    </>
  );

  if (isMobileSheet && typeof document !== "undefined") {
    return createPortal(
      <div
        data-ef-sheet-content="true"
        className="fixed inset-0 z-50 flex items-end justify-center bg-black/50 backdrop-blur-[1.5px] md:hidden"
        onClick={onClose}
      >
        <section
          role="dialog"
          aria-modal="true"
          aria-label={`${loadout.operatorName} 配装与练度细调`}
          onClick={(e) => e.stopPropagation()}
          className="flex max-h-[86dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl"
        >
          <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5">
            <span
              aria-hidden="true"
              className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
            />
          </div>
          <header className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2">
            <div className="flex min-w-0 items-center gap-2">
              <span className="rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-[11px] font-bold text-[var(--surface)]">
                0{slotIndex + 1}
              </span>
              <OperatorAvatar name={loadout.operatorName} size="xs" />
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                {loadout.operatorName} 配装与练度细调
              </span>
            </div>
            <button
              type="button"
              onClick={onClose}
              aria-label="关闭细调抽屉"
              className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </header>
          <div className="flex-1 space-y-3 overflow-y-auto overscroll-contain p-3.5 pb-[max(0.9rem,env(safe-area-inset-bottom))]">
            {drawerBody}
          </div>
        </section>
      </div>,
      document.body
    );
  }

  return (
    <section
      aria-label={`${loadout.operatorName} 配装与练度细调`}
      className={`mt-1.5 space-y-2.5 border-t border-[var(--border-subtle)] pt-2 md:absolute md:top-[calc(100%+6px)] ${popoverAlignClasses(
        slotIndex
      )} md:z-40 md:mt-0 md:w-[440px] md:max-w-[calc(100vw-1.5rem)] md:rounded-md md:border md:border-[var(--border-strong)] md:bg-[var(--surface)] md:p-2.5 md:shadow-xl`}
    >
      {drawerBody}
    </section>
  );
}
