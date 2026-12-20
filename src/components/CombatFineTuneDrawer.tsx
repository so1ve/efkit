import { useMemo, useState } from "react";
import {
  ChevronDown,
  GripVertical,
  Lock,
  LockOpen,
  RotateCcw,
  X,
} from "lucide-react";
import {
  ACTIVE_T4_SUITS,
  ATTR_LABELS,
  COMBAT_CATALOG,
  createOperatorLoadout,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  getCombatOperator,
  syncLoadoutFromRoster,
  type CombatT4Equip,
  type OperatorPanelReport,
  type SlotLoadoutState,
} from "../lib/combat";
import {
  clearEfkitDrag,
  startEfkitDrag,
  type CombatEquipPieceDragPayload,
  type CombatSuitDragPayload,
} from "../lib/dnd";
import type { OperatorProfileEntry } from "../lib/profile";
import { useDraggable, useDropZone } from "./dnd";
import {
  ELITE_LABELS,
  LevelInput,
  SelectMenu,
  SkillLevelSelect,
  StageLevelControl,
} from "./OperatorControls";

const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
  { value: 0, label: "+0" },
  { value: 1, label: "+1" },
  { value: 2, label: "+2" },
  { value: 3, label: "+3" },
];

const PIECE_TRAY_PARTS: readonly { value: 0 | 1 | 2; label: string }[] = [
  { value: 0, label: "护甲" },
  { value: 1, label: "护手" },
  { value: 2, label: "配件" },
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

function buildEquipOptionsForPart(
  part: 0 | 1 | 2,
  forge: number,
  mainLabel: string,
  subLabel: string
) {
  return EQUIPS_BY_PART[part].map((eq) => {
    const mods = formatEquipMods(eq, forge, mainLabel, subLabel);
    return {
      value: eq.id,
      label: mods ? `${eq.name} (${mods})` : eq.name,
      triggerLabel: mods ? `${eq.name}  ${mods}` : eq.name,
    };
  });
}

function EquippedPieceRow({
  operatorSlotIndex,
  operatorName,
  equipSlotIndex,
  part,
  label,
  currentEquipId,
  isLocked,
  options,
  onSelectEquip,
  onToggleLock,
  onDropPiece,
}: {
  operatorSlotIndex: number;
  operatorName: string;
  equipSlotIndex: 0 | 1 | 2 | 3;
  part: 0 | 1 | 2;
  label: string;
  currentEquipId: string;
  isLocked: boolean;
  options: readonly { value: string; label: string; triggerLabel?: string }[];
  onSelectEquip: (nextId: string) => void;
  onToggleLock: () => void;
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
      className={`flex items-center gap-1 rounded transition-colors ${
        isOver
          ? "bg-[var(--accent-bg)]/65 ring-1 ring-[var(--accent-bright)]"
          : canAccept
            ? "ring-1 ring-dashed ring-[var(--accent)]"
            : ""
      }`}
    >
      <span
        {...dragProps}
        title="拖动可与其他干员互换同部位散件"
        className="inline-flex h-7 w-[48px] shrink-0 cursor-grab select-none items-center gap-0.5 text-[11px] font-medium text-[var(--ink-secondary)] active:cursor-grabbing"
      >
        <GripVertical className="h-3 w-3 shrink-0 opacity-55" />
        <span>{label}</span>
      </span>

      <div className="flex h-7 min-w-0 flex-1 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]">
        <SelectMenu
          value={currentEquipId}
          options={options}
          ariaLabel={`${operatorName} ${label}`}
          compact
          borderless
          className="min-w-0 flex-1"
          onChange={onSelectEquip}
        />
        <button
          type="button"
          onClick={onToggleLock}
          aria-pressed={isLocked}
          title={
            isLocked
              ? `${label}已锁定（点击解锁交给自动配装）`
              : `锁定${label}`
          }
          className={`inline-flex h-full w-6 shrink-0 items-center justify-center rounded-r border-l border-[var(--border)] transition-colors ${
            isLocked
              ? "bg-[var(--accent-bg)] text-[var(--ink)]"
              : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
          }`}
        >
          {isLocked ? (
            <Lock className="h-3 w-3" />
          ) : (
            <LockOpen className="h-3 w-3" />
          )}
        </button>
      </div>
    </div>
  );
}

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

export function CombatFineTuneDrawer({
  slotIndex,
  loadout,
  effectiveEquipIds,
  panel,
  rosterEntry,
  onDropSuit,
  onDropEquipPiece,
  onChangeSlot,
  onClose,
}: {
  slotIndex: number;
  loadout: SlotLoadoutState;
  effectiveEquipIds: [string, string, string, string];
  panel: OperatorPanelReport | null;
  rosterEntry?: OperatorProfileEntry;
  onDropSuit: (payload: CombatSuitDragPayload) => void;
  onDropEquipPiece: (
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => void;
  onChangeSlot: (next: SlotLoadoutState, markCustomProgression?: boolean) => void;
  onClose: () => void;
}) {
  const hasExtraOverrides =
    loadout.extraAtkPct !== 0 ||
    loadout.extraElemDmg !== 0 ||
    loadout.extraCritRate !== 0 ||
    loadout.extraCritDmg !== 0 ||
    loadout.extraUltCharge !== 0 ||
    loadout.extraArtsIntensity !== 0;

  const [showPieceTray, setShowPieceTray] = useState(false);
  const [trayPart, setTrayPart] = useState<0 | 1 | 2>(2);
  const [showExtras, setShowExtras] = useState(hasExtraOverrides);

  const op = getCombatOperator(loadout.operatorId || loadout.operatorName);
  const mainLabel = op ? ATTR_LABELS[op.mainAttr] : "主能力";
  const subLabel = op ? ATTR_LABELS[op.subAttr] : "副能力";
  const forge = loadout.equipForge ?? 3;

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

  const equipOptionsByPart = useMemo(
    () => ({
      0: buildEquipOptionsForPart(0, forge, mainLabel, subLabel),
      1: buildEquipOptionsForPart(1, forge, mainLabel, subLabel),
      2: buildEquipOptionsForPart(2, forge, mainLabel, subLabel),
    }),
    [forge, mainLabel, subLabel]
  );

  return (
    <section
      aria-label={`${loadout.operatorName} 配装与练度细调`}
      className={`mt-1.5 space-y-2 border-t border-[var(--border-subtle)] pt-2 md:absolute md:top-[calc(100%+6px)] ${popoverAlignClasses(
        slotIndex
      )} md:z-40 md:mt-0 md:w-[392px] md:rounded-md md:border md:border-[var(--border-strong)] md:bg-[var(--surface)] md:p-2.5 md:shadow-xl`}
    >
      {/* Compact Single-Line Header: Forge +0..+3 | Tray + Roster Sync + Reset + Close */}
      <div className="flex items-center justify-between gap-1.5">
        <div className="inline-flex items-center gap-1">
          <span className="shrink-0 text-[11px] font-medium text-[var(--ink-muted)]">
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
                    onChangeSlot({ ...loadout, equipForge: opt.value }, true)
                  }
                  className={`h-full rounded-xs px-1.5 text-[11px] tabular-nums transition-colors ${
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

        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-expanded={showPieceTray}
            onClick={() => setShowPieceTray((v) => !v)}
            className={`inline-flex h-6 items-center rounded border px-1.5 text-[11px] font-medium transition-colors ${
              showPieceTray
                ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            拖拽库
          </button>
          {rosterEntry?.owned && (
            <button
              type="button"
              title="同步该干员名册练度"
              onClick={() =>
                onChangeSlot(syncLoadoutFromRoster(loadout, rosterEntry), true)
              }
              className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              名册
            </button>
          )}
          <button
            type="button"
            title="解锁全部散件并重置默认练度"
            onClick={() => {
              const reset = createOperatorLoadout(
                loadout.operatorName,
                undefined,
                loadout.roleIntent
              );
              onChangeSlot({
                ...reset,
                weaponLocked: false,
                equipLocked: [false, false, false, false],
              });
            }}
            className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
          >
            <RotateCcw className="h-2.5 w-2.5" />
            <span>重置</span>
          </button>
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

      {/* 4 Single-Line Equipment Slots */}
      <div className="space-y-1">
        {(
          [
            [0, 0, "护甲"],
            [1, 1, "护手"],
            [2, 2, "配件1"],
            [3, 2, "配件2"],
          ] as const
        ).map(([idx, part, label]) => (
          <EquippedPieceRow
            key={label}
            operatorSlotIndex={slotIndex}
            operatorName={loadout.operatorName}
            equipSlotIndex={idx}
            part={part}
            label={label}
            currentEquipId={effectiveEquipIds[idx]}
            isLocked={loadout.equipLocked[idx]}
            options={equipOptionsByPart[part]}
            onSelectEquip={(nextId) => {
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
            onToggleLock={() => {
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
            onDropPiece={(payload) => onDropEquipPiece(payload, idx)}
          />
        ))}
      </div>

      {showPieceTray && (
        <div className="space-y-1.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-2">
          <div className="flex flex-wrap items-center gap-1">
            {ACTIVE_T4_SUITS.map((suit) => {
              const isActiveSuit = panel?.activeSuitId === suit.id;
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
                    onDropSuit({
                      channel: "combat-suit",
                      suitId: suit.id,
                      suitName: `${suit.name} 3件套`,
                    })
                  }
                  className={`inline-flex h-6 cursor-grab select-none items-center gap-0.5 rounded border px-1.5 text-[11px] font-semibold transition-colors active:cursor-grabbing ${
                    isActiveSuit
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                  }`}
                >
                  <GripVertical className="h-2.5 w-2.5 opacity-60" />
                  <span>{suit.name}</span>
                </button>
              );
            })}
          </div>

          <div className="border-t border-[var(--border-subtle)] pt-1.5">
            <div className="mb-1 flex items-center justify-between gap-2">
              <span className="text-[10px] font-medium text-[var(--ink-muted)]">
                点击或拖入换装并锁定
              </span>
              <div
                role="group"
                aria-label="切换散件部位"
                className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5"
              >
                {PIECE_TRAY_PARTS.map((opt) => {
                  const active = trayPart === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() => setTrayPart(opt.value)}
                      className={`h-full rounded-xs px-1.5 text-[11px] transition-colors ${
                        active
                          ? "bg-[var(--surface-subtle)] font-semibold text-[var(--ink)]"
                          : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>
            <div className="max-h-32 space-y-1 overflow-y-auto pr-0.5">
              {trayPieces.map(({ eq, mods, suitName }) => {
                const equippedInCurrent = effectiveEquipIds.includes(eq.id);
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
                            : effectiveEquipIds[2] === eq.id
                              ? 3
                              : 2;
                      onDropEquipPiece(
                        {
                          channel: "combat-equip-piece",
                          equipId: eq.id,
                          equipName: eq.name,
                          part: trayPart,
                        },
                        targetEquipSlot
                      );
                    }}
                    className={`flex w-full cursor-grab select-none items-center justify-between gap-1.5 rounded border px-1.5 py-1 text-left text-[11px] transition-colors active:cursor-grabbing ${
                      equippedInCurrent
                        ? "border-[var(--accent)] bg-[var(--accent-bg)]/60 font-semibold text-[var(--ink)]"
                        : "border-[var(--border-subtle)] bg-[var(--surface)] text-[var(--ink)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <span className="inline-flex min-w-0 items-center gap-1">
                      <GripVertical className="h-3 w-3 shrink-0 opacity-55" />
                      <span className="truncate font-semibold">{eq.name}</span>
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

      {/* Compact Progression: 2 crisp inline rows */}
      <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="inline-flex items-center gap-1.5">
            <span className="w-7 shrink-0 text-[11px] text-[var(--ink-muted)]">
              等级
            </span>
            <StageLevelControl
              stageLabels={ELITE_LABELS}
              stage={loadout.elite}
              level={loadout.level}
              showMilestones={false}
              inline
              ariaLabelPrefix={loadout.operatorName}
              onChange={(elite, level) =>
                onChangeSlot({ ...loadout, elite, level }, true)
              }
            />
          </div>

          <div className="inline-flex items-center gap-1">
            <span className="text-[11px] text-[var(--ink-muted)]">武器</span>
            <LevelInput
              value={loadout.weaponLevel}
              min={1}
              max={90}
              compact
              surface="subtle"
              ariaLabel={`${loadout.operatorName} 武器等级`}
              onChange={(wlv) =>
                onChangeSlot({ ...loadout, weaponLevel: wlv }, true)
              }
            />
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <span className="w-7 shrink-0 text-[11px] text-[var(--ink-muted)]">
            技能
          </span>
          <div className="grid min-w-0 flex-1 grid-cols-4 gap-1">
            {(
              [
                ["普攻", "普"],
                ["战技", "战"],
                ["连携", "连"],
                ["终结", "终"],
              ] as const
            ).map(([fullLbl, shortLbl], sIdx) => (
              <SkillLevelSelect
                key={fullLbl}
                value={loadout.skillLevels[sIdx]}
                maxLevel={12}
                prefix={shortLbl}
                compact
                highlightMastery
                surface="subtle"
                className="w-full"
                ariaLabel={`${loadout.operatorName} ${fullLbl}等级`}
                onChange={(lv) => {
                  const next: [number, number, number, number] = [
                    ...loadout.skillLevels,
                  ];
                  next[sIdx] = lv;
                  onChangeSlot({ ...loadout, skillLevels: next }, true);
                }}
              />
            ))}
          </div>
        </div>
      </div>

      {/* Collapsible Extra Buff Overrides (collapsed when zero) */}
      <div className="border-t border-[var(--border-subtle)] pt-1.5">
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
            <span>料理与额外加成</span>
            {hasExtraOverrides && (
              <span className="rounded bg-[var(--accent-bg)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink)]">
                已启用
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
          <div className="mt-1.5 grid grid-cols-3 gap-1">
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
                className="flex h-6.5 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 text-[11px]"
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
                  className="w-10 bg-transparent text-right text-xs font-semibold tabular-nums text-[var(--ink)] focus:outline-none"
                />
              </label>
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
