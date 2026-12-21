import { useEffect, useMemo, useState } from "react";
import {
  ATTR_LABELS,
  COMBAT_CATALOG,
  decomposeWeaponRanks,
  formatWeaponPotentialLabel,
  getCombatOperator,
  RESOLVED_ROLE_LABELS,
  resolveSuitIcon,
  weaponRanksFromRefine,
  type ChargeGearTierRowReport,
  type OperatorMasteryPriorityReport,
  type OperatorPanelReport,
  type PotentialLadderRowReport,
  type SkillMasteryEntryReport,
  type SlotChargeReport,
  type SlotLoadoutState,
  type SuitTableRowReport,
  type TierSolutionReport,
  type WeaponTableRowReport,
} from "../lib/combat";
import { clearEfkitDrag, startEfkitDrag } from "../lib/dnd";
import { formatSkillLevel } from "../lib/planner-data";
import { CombatChargeCalculator } from "./CombatChargeCalculator";
import { EquipMiniStrip } from "./CombatEquipControls";
import { WeaponPotentialInlineControl } from "./CombatWeaponControls";
import { DragGrip } from "./dnd";
import { OperatorAvatar } from "./OperatorAvatar";
import { formatWan, rarityColorVar } from "./OperatorControls";

export type MetricBasis = "personal" | "team";

type ChangeSlotFn = (
  slotIdx: number,
  nextSlot: SlotLoadoutState,
  label: string
) => void;

export function RelativePctBar({
  pct,
  maxBar,
  barClassName,
}: {
  pct: number;
  maxBar: number;
  barClassName: string;
}) {
  const width = Math.max(4, Math.min(100, (pct / maxBar) * 100));
  return (
    <div className="flex items-center gap-2">
      <div className="h-2.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
        <div
          className={`h-full rounded-full ${barClassName}`}
          style={{ width: `${width}%` }}
        />
      </div>
      <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
        {pct.toFixed(1)}%
      </span>
    </div>
  );
}

export function ChargeTiersSheet({
  rows,
  requiredChargeEff,
  activeSlotIdx,
  focusSlot,
  focusPanel,
  chargeReport,
  onChangeSlot,
}: {
  rows: readonly ChargeGearTierRowReport[];
  requiredChargeEff: number;
  activeSlotIdx: number;
  focusSlot: SlotLoadoutState;
  focusPanel: OperatorPanelReport | null;
  chargeReport?: SlotChargeReport;
  onChangeSlot: ChangeSlotFn;
}) {
  const focusOp = getCombatOperator(
    focusSlot.operatorId || focusSlot.operatorName
  );
  const mainLabel = focusOp ? ATTR_LABELS[focusOp.mainAttr] : "主能力";
  const subLabel = focusOp ? ATTR_LABELS[focusOp.subAttr] : "副能力";
  const forge = focusSlot.equipForge ?? 3;

  return (
    <div className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-12">
      <div className="lg:col-span-8">
        <div className="space-y-2 md:hidden">
          {rows.map((row, rIdx) => (
            <div
              key={`m-tier-${row.tierLabel}-${rIdx}`}
              className={`rounded border p-2.5 text-xs tabular-nums ${
                row.isCurrent
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/40"
                  : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35"
              }`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-bold text-[var(--ink)]">
                      {row.suitName} ({row.tierLabel})
                    </span>
                    {row.isCurrent && (
                      <span className="rounded bg-[var(--accent-bright)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                        当前
                      </span>
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <EquipMiniStrip
                      equipIds={row.equipIds}
                      forge={forge}
                      mainLabel={mainLabel}
                      subLabel={subLabel}
                      size="sm"
                    />
                  </div>
                  <div className="mt-0.5 truncate text-[11px] text-[var(--ink-muted)]">
                    {row.equipNames.join(" / ")}
                  </div>
                </div>
                {row.isCurrent ? (
                  <span className="shrink-0 text-[11px] font-semibold text-[var(--ink-muted)]">
                    使用中
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={() =>
                      onChangeSlot(
                        activeSlotIdx,
                        {
                          ...focusSlot,
                          equipIds: [...row.equipIds],
                          equipLocked: [true, true, true, true],
                        },
                        `切换「${focusSlot.operatorName}」至 ${row.suitName} (${row.tierLabel})`
                      )
                    }
                    className="inline-flex h-7 shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11px] font-semibold text-[var(--ink)]"
                  >
                    换上
                  </button>
                )}
              </div>

              <div className="mt-2 grid grid-cols-3 gap-1.5 rounded bg-[var(--surface)]/80 px-2 py-1.5 text-[11px]">
                <div>
                  <div className="text-[10px] text-[var(--ink-muted)]">充能</div>
                  <div className="font-display-num font-bold text-[var(--ink)]">
                    {(row.ultChargeEff * 100).toFixed(1)}%{" "}
                    {row.meetsRequirement ? (
                      <span className="text-[10px] text-[var(--ok)]">达标</span>
                    ) : (
                      <span className="text-[10px] text-[var(--warn)]">
                        缺
                        {(
                          Math.max(0, requiredChargeEff - row.ultChargeEff) * 100
                        ).toFixed(1)}
                        %
                      </span>
                    )}
                  </div>
                </div>
                <div>
                  <div className="text-[10px] text-[var(--ink-muted)]">个人总伤</div>
                  <div className="font-semibold text-[var(--ink)]">
                    {formatWan(row.personalDamage)}
                  </div>
                </div>
                <div className="text-right">
                  <div className="text-[10px] text-[var(--ink-muted)]">全队秒伤</div>
                  <div className="font-bold text-[var(--ink)]">
                    {formatWan(row.teamElapsedDps)}/s ({row.relTeamPct.toFixed(1)}%)
                  </div>
                </div>
              </div>
            </div>
          ))}
        </div>

        <div className="hidden overflow-x-auto md:block">
        <table className="w-full min-w-[560px] border-collapse text-xs tabular-nums">
          <thead>
            <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
              <th className="px-2.5 py-2">套装与充能挡位方案</th>
              <th className="px-2 py-2 text-right">充能效率</th>
              <th className="px-2 py-2 text-right">阈值</th>
              <th className="px-2 py-2 text-right">面板攻</th>
              <th className="px-2 py-2 text-right">个人总伤</th>
              <th className="px-2 py-2 text-right">全队现实秒伤</th>
              <th className="px-2 py-2 text-right">操作</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[var(--border-subtle)]">
            {rows.map((row, rIdx) => (
              <tr
                key={`${row.tierLabel}-${rIdx}`}
                draggable
                onDragStart={(e) =>
                  startEfkitDrag(e, {
                    channel: "combat-suit",
                    suitId: `tier-${rIdx}`,
                    suitName: `${row.suitName} (${row.tierLabel})`,
                    equipIds: [...row.equipIds],
                  })
                }
                onDragEnd={clearEfkitDrag}
                className={
                  row.isCurrent
                    ? "bg-[var(--accent-bg)]/45"
                    : "hover:bg-[var(--surface-subtle)]/50"
                }
              >
                <td className="px-2.5 py-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <DragGrip title="拖动此配装方案到干员卡片即可换上并锁定" />
                    <span className="font-bold text-[var(--ink)]">
                      {row.suitName} ({row.tierLabel})
                    </span>
                    {row.isCurrent && (
                      <span className="rounded bg-[var(--accent-bright)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                        当前
                      </span>
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <EquipMiniStrip
                      equipIds={row.equipIds}
                      forge={forge}
                      mainLabel={mainLabel}
                      subLabel={subLabel}
                      size="sm"
                    />
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      {row.equipNames.join(" / ")}
                    </span>
                  </div>
                </td>
                <td className="px-2 py-2 text-right font-display-num text-sm font-bold text-[var(--ink)]">
                  {(row.ultChargeEff * 100).toFixed(1)}%
                </td>
                <td className="px-2 py-2 text-right">
                  {row.meetsRequirement ? (
                    <span className="font-semibold text-[var(--ok)]">达标</span>
                  ) : (
                    <span className="font-semibold text-[var(--warn)]">
                      缺{" "}
                      {(
                        Math.max(0, requiredChargeEff - row.ultChargeEff) * 100
                      ).toFixed(1)}
                      %
                    </span>
                  )}
                </td>
                <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                  {Math.round(row.panelAtk).toLocaleString()}
                </td>
                <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                  {formatWan(row.personalDamage)}
                </td>
                <td className="px-2 py-2 text-right">
                  <span className="font-bold text-[var(--ink)]">
                    {formatWan(row.teamElapsedDps)}/s
                  </span>
                  <span className="ml-1.5 text-[11px] font-semibold text-[var(--ink-secondary)]">
                    ({row.relTeamPct.toFixed(1)}%)
                  </span>
                </td>
                <td className="px-2 py-2 text-right">
                  {row.isCurrent ? (
                    <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                      使用中
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() =>
                        onChangeSlot(
                          activeSlotIdx,
                          {
                            ...focusSlot,
                            equipIds: [...row.equipIds],
                            equipLocked: [true, true, true, true],
                          },
                          `切换「${focusSlot.operatorName}」至 ${row.suitName} (${row.tierLabel})`
                        )
                      }
                      className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                    >
                      换上
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        </div>
      </div>

      <CombatChargeCalculator
        focusSlot={focusSlot}
        focusPanel={focusPanel}
        chargeReport={chargeReport}
      />
    </div>
  );
}

type WeaponPotentialMode = "0" | "1" | "2" | "3" | "4" | "5" | "smart_6p0_5p5";

const GLOBAL_WPN_POT_OPTIONS: readonly {
  value: WeaponPotentialMode;
  label: string;
  title?: string;
}[] = [
  { value: "0", label: "0潜" },
  { value: "1", label: "1潜" },
  { value: "2", label: "2潜" },
  { value: "3", label: "3潜" },
  { value: "4", label: "4潜" },
  { value: "5", label: "满潜" },
  {
    value: "smart_6p0_5p5",
    label: "6★0潜 / 5★满潜",
    title: "常用对比口径：所有 6★ 武器按 0潜、所有 5★ 及以下武器按 5潜满潜横向对比",
  },
];

export function WeaponSpreadsheetSheet({
  rows,
  metricBasis,
  activeSlotIdx,
  focusSlot,
  onChangeSlot,
}: {
  rows: readonly WeaponTableRowReport[];
  metricBasis: MetricBasis;
  activeSlotIdx: number;
  focusSlot: SlotLoadoutState;
  onChangeSlot: ChangeSlotFn;
}) {
  const curEquippedPot = decomposeWeaponRanks(focusSlot.weaponRanks).potential;
  const [globalPotMode, setGlobalPotMode] = useState<WeaponPotentialMode>(
    String(curEquippedPot) as WeaponPotentialMode
  );
  const [perWeaponPot, setPerWeaponPot] = useState<Record<string, number>>({});

  useEffect(() => {
    setGlobalPotMode(String(curEquippedPot) as WeaponPotentialMode);
    setPerWeaponPot({});
  }, [activeSlotIdx, focusSlot.operatorName, curEquippedPot]);

  const resolvePotForWeapon = (w: WeaponTableRowReport): number => {
    if (perWeaponPot[w.weaponId] !== undefined) {
      return perWeaponPot[w.weaponId]!;
    }
    if (globalPotMode === "smart_6p0_5p5") {
      return w.rarity >= 6 ? 0 : 5;
    }
    return Number(globalPotMode) || 0;
  };

  const resolvedRows = useMemo(() => {
    const mapped = rows.map((w) => {
      const pot = Math.max(0, Math.min(5, resolvePotForWeapon(w)));
      const activeTier = w.tiers[pot] ?? w.tiers[0];
      const maxTier = w.tiers[5] ?? activeTier;
      const minTier = w.tiers[0] ?? activeTier;
      return {
        row: w,
        pot,
        isRowOverridden: perWeaponPot[w.weaponId] !== undefined,
        activeTier,
        maxTier,
        minTier,
      };
    });
    return mapped.sort((a, b) => {
      const va =
        metricBasis === "personal"
          ? (a.activeTier?.personalDamage ?? 0)
          : (a.activeTier?.teamElapsedDps ?? 0);
      const vb =
        metricBasis === "personal"
          ? (b.activeTier?.personalDamage ?? 0)
          : (b.activeTier?.teamElapsedDps ?? 0);
      return vb - va;
    });
  }, [rows, globalPotMode, perWeaponPot, metricBasis]);

  const maxBar = Math.max(
    115,
    ...resolvedRows.map(({ activeTier, maxTier }) => {
      const curPct =
        metricBasis === "personal"
          ? (activeTier?.relPersonalPct ?? 100)
          : (activeTier?.relTeamPct ?? 100);
      const ceilPct =
        metricBasis === "personal"
          ? (maxTier?.relPersonalPct ?? curPct)
          : (maxTier?.relTeamPct ?? curPct);
      return Math.max(curPct, ceilPct);
    })
  );

  const focusOpWeaponType =
    getCombatOperator(focusSlot.operatorId || focusSlot.operatorName)
      ?.weaponType ?? 1;
  const curWeaponMeta = COMBAT_CATALOG.weapons[focusSlot.weaponId];
  const hasRowOverrides = Object.keys(perWeaponPot).length > 0;

  return (
    <div className="mt-3 space-y-2.5">
      {/* Unified Weapon Potential Comparison Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 px-2.5 py-1.5 text-xs">
        <div className="flex min-w-0 max-w-full flex-wrap items-center gap-1.5">
          <span className="shrink-0 font-semibold text-[var(--ink-secondary)]">
            对比潜能
          </span>
          <div
            role="group"
            aria-label="武器拉表统一对比潜能"
            className="no-scrollbar flex max-w-full flex-nowrap items-center gap-0.5 overflow-x-auto rounded border border-[var(--border)] bg-[var(--surface)] p-0.5"
          >
            {GLOBAL_WPN_POT_OPTIONS.map((opt) => {
              const active = globalPotMode === opt.value && !hasRowOverrides;
              return (
                <button
                  key={opt.value}
                  type="button"
                  title={opt.title}
                  onClick={() => {
                    setGlobalPotMode(opt.value);
                    setPerWeaponPot({});
                  }}
                  className={`h-6 rounded-xs px-2 text-[11px] whitespace-nowrap transition-colors ${
                    active
                      ? "bg-[var(--ink)] font-bold text-[var(--surface)]"
                      : "font-medium text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
          {hasRowOverrides && (
            <button
              type="button"
              onClick={() => setPerWeaponPot({})}
              className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            >
              恢复统一潜能
            </button>
          )}
        </div>

        <span className="text-[11px] text-[var(--ink-muted)]">
          100% 基准:{" "}
          <strong className="font-semibold text-[var(--ink-secondary)]">
            {curWeaponMeta
              ? curWeaponMeta.name.replace(/\u00b7/g, " ")
              : "当前武器"}{" "}
            ({formatWeaponPotentialLabel(curEquippedPot)})
          </strong>
        </span>
      </div>

      {/* Mobile weapon comparison cards */}
      <div className="space-y-2 md:hidden">
        {resolvedRows.map(
          ({
            row: w,
            pot,
            isRowOverridden,
            activeTier,
            maxTier,
          }) => {
            if (!activeTier) return null;
            const pct =
              metricBasis === "personal"
                ? activeTier.relPersonalPct
                : activeTier.relTeamPct;
            const maxPct =
              metricBasis === "personal"
                ? (maxTier?.relPersonalPct ?? pct)
                : (maxTier?.relTeamPct ?? pct);
            const solidWidth = Math.max(4, Math.min(100, (pct / maxBar) * 100));
            const ceilingWidth = Math.max(
              solidWidth,
              Math.min(100, (maxPct / maxBar) * 100)
            );
            const isExactEquipped =
              w.isCurrentWeapon && pot === curEquippedPot;
            const wMeta = COMBAT_CATALOG.weapons[w.weaponId];

            return (
              <div
                key={`m-wpn-${w.weaponId}`}
                className={`rounded border p-2.5 text-xs tabular-nums ${
                  w.isCurrentWeapon
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/40"
                    : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35"
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2">
                    {wMeta?.icon && (
                      <img
                        src={wMeta.icon}
                        alt={w.weaponName}
                        draggable={false}
                        className="h-8 w-8 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain"
                      />
                    )}
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1">
                        <span className="font-bold text-[var(--ink)]">
                          {w.weaponName}
                        </span>
                        <span
                          className="text-[11px] font-semibold"
                          style={{ color: rarityColorVar(w.rarity) }}
                        >
                          {w.rarity}★
                        </span>
                        {w.isSignature ? (
                          <span className="rounded-xs bg-[var(--accent-bright)] px-1 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                            首推
                          </span>
                        ) : w.isRecommended ? (
                          <span className="rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] px-1 py-0.2 text-[10px] text-[var(--ink-secondary)]">
                            推荐
                          </span>
                        ) : null}
                        {w.isCurrentWeapon && (
                          <span className="rounded-xs bg-[var(--ink)] px-1 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                            当前
                          </span>
                        )}
                      </div>
                      {w.skillSummary && (
                        <div className="mt-0.5 line-clamp-1 text-[10.5px] text-[var(--ink-muted)]">
                          {w.skillSummary}
                        </div>
                      )}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <WeaponPotentialInlineControl
                      weaponName={w.weaponName}
                      value={pot}
                      isOverridden={isRowOverridden}
                      onChange={(nextPot) =>
                        setPerWeaponPot((prev) => ({
                          ...prev,
                          [w.weaponId]: nextPot,
                        }))
                      }
                    />
                    {isExactEquipped ? (
                      <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                        使用中
                      </span>
                    ) : (
                      <button
                        type="button"
                        onClick={() =>
                          onChangeSlot(
                            activeSlotIdx,
                            {
                              ...focusSlot,
                              weaponId: w.weaponId,
                              weaponRanks: [...activeTier.weaponRanks],
                              weaponLocked: true,
                            },
                            `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (${formatWeaponPotentialLabel(pot)})`
                          )
                        }
                        className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)]"
                      >
                        换上
                      </button>
                    )}
                  </div>
                </div>

                <div className="mt-2 flex items-center gap-2">
                  <div className="relative h-2 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                    {ceilingWidth > solidWidth + 0.5 && (
                      <div
                        className="absolute inset-y-0 left-0 rounded-full bg-[var(--cat-op)]/25"
                        style={{ width: `${ceilingWidth}%` }}
                      />
                    )}
                    <div
                      className={`relative h-full rounded-full ${
                        w.isCurrentWeapon
                          ? "bg-[var(--accent-bright)]"
                          : "bg-[var(--cat-op)]"
                      }`}
                      style={{ width: `${solidWidth}%` }}
                    />
                  </div>
                  <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                    {pct.toFixed(1)}%
                  </span>
                </div>

                <div className="mt-1.5 flex items-center justify-between text-[11px] text-[var(--ink-secondary)]">
                  <span>
                    攻 {Math.round(activeTier.panelAtk).toLocaleString()} / 充{" "}
                    <span
                      className={
                        activeTier.meetsCharge
                          ? ""
                          : "font-semibold text-[var(--warn)]"
                      }
                    >
                      {(activeTier.ultChargeEff * 100).toFixed(1)}%
                    </span>
                  </span>
                  <span>
                    个人{" "}
                    <strong className="text-[var(--ink)]">
                      {formatWan(activeTier.personalDamage)}
                    </strong>{" "}
                    / 全队{" "}
                    <strong className="text-[var(--ink)]">
                      {formatWan(activeTier.teamElapsedDps)}/s
                    </strong>
                  </span>
                </div>
              </div>
            );
          }
        )}
      </div>

      <div className="hidden overflow-x-auto md:block">
        <table className="w-full min-w-[720px] border-collapse text-xs tabular-nums">
          <thead>
            <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
              <th className="px-2.5 py-2">武器与词条特性</th>
              <th className="px-2 py-2 text-center">对比潜能</th>
              <th className="px-2 py-2 text-right">面板攻 / 充能</th>
              <th className="px-2 py-2 text-right">个人总伤</th>
              <th className="px-2 py-2 text-right">全队现实秒伤</th>
              <th className="w-48 px-2.5 py-2">相对基准 (浅条为满潜上限)</th>
              <th className="w-12 px-2 py-2 text-right">操作</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[var(--border-subtle)]">
            {resolvedRows.map(
              ({
                row: w,
                pot,
                isRowOverridden,
                activeTier,
                maxTier,
                minTier,
              }) => {
                if (!activeTier) return null;
                const pct =
                  metricBasis === "personal"
                    ? activeTier.relPersonalPct
                    : activeTier.relTeamPct;
                const maxPct =
                  metricBasis === "personal"
                    ? (maxTier?.relPersonalPct ?? pct)
                    : (maxTier?.relTeamPct ?? pct);
                const minPct =
                  metricBasis === "personal"
                    ? (minTier?.relPersonalPct ?? pct)
                    : (minTier?.relTeamPct ?? pct);
                const solidWidth = Math.max(
                  4,
                  Math.min(100, (pct / maxBar) * 100)
                );
                const ceilingWidth = Math.max(
                  solidWidth,
                  Math.min(100, (maxPct / maxBar) * 100)
                );
                const isExactEquipped =
                  w.isCurrentWeapon && pot === curEquippedPot;
                const wMeta = COMBAT_CATALOG.weapons[w.weaponId];

                return (
                  <tr
                    key={w.weaponId}
                    draggable
                    onDragStart={(e) =>
                      startEfkitDrag(
                        e,
                        {
                          channel: "combat-weapon",
                          weaponId: w.weaponId,
                          weaponName: w.weaponName,
                          weaponType: focusOpWeaponType,
                          weaponRanks: [...activeTier.weaponRanks],
                        },
                        {
                          kind: "pill",
                          badge: "武器",
                          label: `${w.weaponName} ${formatWeaponPotentialLabel(pot)}`,
                          iconUrl: wMeta?.icon,
                        }
                      )
                    }
                    onDragEnd={clearEfkitDrag}
                    className={
                      w.isCurrentWeapon
                        ? "bg-[var(--accent-bg)]/40"
                        : "hover:bg-[var(--surface-subtle)]/50"
                    }
                  >
                    <td className="px-2.5 py-2">
                      <div className="flex items-center gap-2">
                        <DragGrip title="拖动武器到上方干员卡片即可换上" />
                        {wMeta?.icon && (
                          <img
                            src={wMeta.icon}
                            alt={w.weaponName}
                            draggable={false}
                            className="h-7 w-7 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain"
                          />
                        )}
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-1">
                            <span className="font-bold text-[var(--ink)]">
                              {w.weaponName}
                            </span>
                            <span
                              className="text-[11px] font-semibold"
                              style={{ color: rarityColorVar(w.rarity) }}
                            >
                              {w.rarity}★
                            </span>
                            {w.isSignature ? (
                              <span className="rounded-xs bg-[var(--accent-bright)] px-1 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                                首推
                              </span>
                            ) : w.isRecommended ? (
                              <span className="rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] px-1 py-0.2 text-[10px] text-[var(--ink-secondary)]">
                                推荐
                              </span>
                            ) : null}
                            {w.isCurrentWeapon && (
                              <span className="rounded-xs bg-[var(--ink)] px-1 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                                当前武器
                              </span>
                            )}
                          </div>
                          {w.skillSummary && (
                            <div className="mt-0.5 text-[10.5px] text-[var(--ink-muted)]">
                              {w.skillSummary}
                            </div>
                          )}
                        </div>
                      </div>
                    </td>

                    <td className="px-2 py-2 text-center whitespace-nowrap">
                      <WeaponPotentialInlineControl
                        weaponName={w.weaponName}
                        value={pot}
                        isOverridden={isRowOverridden}
                        onChange={(nextPot) =>
                          setPerWeaponPot((prev) => ({
                            ...prev,
                            [w.weaponId]: nextPot,
                          }))
                        }
                      />
                    </td>

                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      <div>{Math.round(activeTier.panelAtk).toLocaleString()}</div>
                      <div
                        className={`text-[10px] ${
                          activeTier.meetsCharge
                            ? "text-[var(--ink-muted)]"
                            : "font-semibold text-[var(--warn)]"
                        }`}
                      >
                        {(activeTier.ultChargeEff * 100).toFixed(1)}%
                        {!activeTier.meetsCharge ? " 缺充能" : ""}
                      </div>
                    </td>

                    <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                      {formatWan(activeTier.personalDamage)}
                    </td>

                    <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                      {formatWan(activeTier.teamElapsedDps)}/s
                    </td>

                    <td
                      className="px-2.5 py-2"
                      title={`0潜 ${minPct.toFixed(1)}% -> 满潜 ${maxPct.toFixed(1)}%`}
                    >
                      <div className="flex items-center gap-2">
                        <div className="relative h-2.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                          {ceilingWidth > solidWidth + 0.5 && (
                            <div
                              className="absolute inset-y-0 left-0 rounded-full bg-[var(--cat-op)]/25"
                              style={{ width: `${ceilingWidth}%` }}
                            />
                          )}
                          <div
                            className={`relative h-full rounded-full ${
                              w.isCurrentWeapon
                                ? "bg-[var(--accent-bright)]"
                                : "bg-[var(--cat-op)]"
                            }`}
                            style={{ width: `${solidWidth}%` }}
                          />
                        </div>
                        <span className="w-12 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                          {pct.toFixed(1)}%
                        </span>
                      </div>
                    </td>

                    <td className="px-2 py-2 text-right whitespace-nowrap">
                      {isExactEquipped ? (
                        <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                          使用中
                        </span>
                      ) : (
                        <button
                          type="button"
                          title={`将该武器 (${formatWeaponPotentialLabel(pot)}) 应用到上方干员卡片`}
                          onClick={() =>
                            onChangeSlot(
                              activeSlotIdx,
                              {
                                ...focusSlot,
                                weaponId: w.weaponId,
                                weaponRanks: [...activeTier.weaponRanks],
                                weaponLocked: true,
                              },
                              `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (${formatWeaponPotentialLabel(pot)})`
                            )
                          }
                          className="text-[11px] font-medium text-[var(--ink-secondary)] underline-offset-2 hover:text-[var(--ink)] hover:underline"
                        >
                          应用
                        </button>
                      )}
                    </td>
                  </tr>
                );
              }
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}

export function SuitSpreadsheetSheet({
  rows,
  metricBasis,
  activeSlotIdx,
  focusSlot,
  onChangeSlot,
}: {
  rows: readonly SuitTableRowReport[];
  metricBasis: MetricBasis;
  activeSlotIdx: number;
  focusSlot: SlotLoadoutState;
  onChangeSlot: ChangeSlotFn;
}) {
  const maxBar = Math.max(
    110,
    ...rows.map((x) =>
      metricBasis === "personal" ? x.relPersonalPct : x.relTeamPct
    )
  );

  return (
    <div className="mt-3">
      <div className="space-y-2 md:hidden">
        {rows.map((s, idx) => {
          const pct =
            metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct;
          return (
            <div
              key={`m-suit-${s.suitId}-${idx}`}
              className={`rounded border p-2.5 text-xs tabular-nums ${
                s.isCurrent
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/40"
                  : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35"
              }`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <img
                      src={resolveSuitIcon(s.suitId)}
                      alt={s.suitName}
                      loading="lazy"
                      draggable={false}
                      className="h-6 w-6 shrink-0 rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] object-contain p-0.5"
                    />
                    <span className="font-bold text-[var(--ink)]">
                      {s.suitName}
                    </span>
                    {s.isCurrent && (
                      <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                        当前
                      </span>
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <EquipMiniStrip
                      equipIds={s.equipIds}
                      activeSuitId={s.suitId}
                      forge={focusSlot.equipForge ?? 3}
                      size="xs"
                    />
                    <span className="truncate text-[11px] text-[var(--ink-muted)]">
                      {s.equipSummary}
                    </span>
                  </div>
                </div>
                {s.isCurrent ? (
                  <span className="shrink-0 text-[11px] font-semibold text-[var(--ink-muted)]">
                    使用中
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={() =>
                      onChangeSlot(
                        activeSlotIdx,
                        {
                          ...focusSlot,
                          equipIds: [...s.equipIds],
                          equipLocked: [true, true, true, true],
                        },
                        `切换「${focusSlot.operatorName}」装备为 ${s.suitName}`
                      )
                    }
                    className="inline-flex h-7 shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11px] font-semibold text-[var(--ink)]"
                  >
                    换上
                  </button>
                )}
              </div>

              <div className="mt-2">
                <RelativePctBar
                  pct={pct}
                  maxBar={maxBar}
                  barClassName={
                    s.isCurrent
                      ? "bg-[var(--accent-bright)]"
                      : s.meetsCharge
                        ? "bg-[var(--ok)]"
                        : "bg-[var(--warn)]"
                  }
                />
              </div>

              <div className="mt-1.5 flex items-center justify-between text-[11px] text-[var(--ink-secondary)]">
                <span>
                  攻 {Math.round(s.panelAtk).toLocaleString()} / 充{" "}
                  {(s.ultChargeEff * 100).toFixed(1)}%{" "}
                  {s.meetsCharge ? (
                    <span className="font-semibold text-[var(--ok)]">达标</span>
                  ) : (
                    <span className="font-semibold text-[var(--warn)]">
                      缺充能
                    </span>
                  )}
                </span>
                <span>
                  个人{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(s.personalDamage)}
                  </strong>{" "}
                  / 全队{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(s.teamElapsedDps)}/s
                  </strong>
                </span>
              </div>
            </div>
          );
        })}
      </div>

      <div className="hidden overflow-x-auto md:block">
      <table className="w-full min-w-[720px] border-collapse text-xs tabular-nums">
        <thead>
          <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
            <th className="px-2.5 py-2">套装与散件搭配 (当前配装 = 100%)</th>
            <th className="px-2 py-2 text-right">面板攻</th>
            <th className="px-2 py-2 text-right">充能 / 阈值</th>
            <th className="px-2 py-2 text-right">个人总伤</th>
            <th className="px-2 py-2 text-right">全队现实秒伤</th>
            <th className="w-44 px-2.5 py-2">相对百分比</th>
            <th className="px-2.5 py-2 text-right">操作</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-[var(--border-subtle)]">
          {rows.map((s, idx) => {
            const pct =
              metricBasis === "personal" ? s.relPersonalPct : s.relTeamPct;

            return (
              <tr
                key={`${s.suitId}-${idx}`}
                draggable
                onDragStart={(e) =>
                  startEfkitDrag(e, {
                    channel: "combat-suit",
                    suitId: s.suitId,
                    suitName: s.suitName,
                    equipIds: [...s.equipIds],
                  })
                }
                onDragEnd={clearEfkitDrag}
                className={
                  s.isCurrent
                    ? "bg-[var(--accent-bg)]/45"
                    : "hover:bg-[var(--surface-subtle)]/50"
                }
              >
                <td className="px-2.5 py-2">
                  <div className="flex items-center gap-1.5">
                    <DragGrip title="拖动此套装搭配到干员卡片即可换上并锁定" />
                    <img
                      src={resolveSuitIcon(s.suitId)}
                      alt={s.suitName}
                      loading="lazy"
                      draggable={false}
                      className="h-6 w-6 shrink-0 rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] object-contain p-0.5"
                    />
                    <span className="font-bold text-[var(--ink)]">
                      {s.suitName}
                    </span>
                    {s.isCurrent && (
                      <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                        当前
                      </span>
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <EquipMiniStrip
                      equipIds={s.equipIds}
                      activeSuitId={s.suitId}
                      forge={focusSlot.equipForge ?? 3}
                      size="xs"
                    />
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      {s.equipSummary}
                    </span>
                  </div>
                </td>

                <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                  {Math.round(s.panelAtk).toLocaleString()}
                </td>

                <td className="px-2 py-2 text-right">
                  <span className="font-semibold text-[var(--ink)]">
                    {(s.ultChargeEff * 100).toFixed(1)}%
                  </span>
                  {s.meetsCharge ? (
                    <span className="ml-1 text-[11px] font-semibold text-[var(--ok)]">
                      达标
                    </span>
                  ) : (
                    <span className="ml-1 text-[11px] font-semibold text-[var(--warn)]">
                      缺充能
                    </span>
                  )}
                </td>

                <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                  {formatWan(s.personalDamage)}
                </td>

                <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                  {formatWan(s.teamElapsedDps)}/s
                </td>

                <td className="px-2.5 py-2">
                  <RelativePctBar
                    pct={pct}
                    maxBar={maxBar}
                    barClassName={
                      s.isCurrent
                        ? "bg-[var(--accent-bright)]"
                        : s.meetsCharge
                          ? "bg-[var(--ok)]"
                          : "bg-[var(--warn)]"
                    }
                  />
                </td>

                <td className="px-2.5 py-2 text-right">
                  {s.isCurrent ? (
                    <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                      使用中
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() =>
                        onChangeSlot(
                          activeSlotIdx,
                          {
                            ...focusSlot,
                            equipIds: [...s.equipIds],
                            equipLocked: [true, true, true, true],
                          },
                          `切换「${focusSlot.operatorName}」装备为 ${s.suitName}`
                        )
                      }
                      className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                    >
                      换上
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      </div>
    </div>
  );
}

export function PotentialLadderSheet({
  rows,
  metricBasis,
  activeSlotIdx,
  focusSlot,
  onChangeSlot,
}: {
  rows: readonly PotentialLadderRowReport[];
  metricBasis: MetricBasis;
  activeSlotIdx: number;
  focusSlot: SlotLoadoutState;
  onChangeSlot: ChangeSlotFn;
}) {
  const maxBar = Math.max(
    130,
    ...rows.map((x) =>
      metricBasis === "personal"
        ? x.relFromP0r1PersonalPct
        : x.relFromP0r1TeamPct
    )
  );

  return (
    <div className="mt-3">
      <div className="space-y-2 md:hidden">
        {rows.map((p) => {
          const relPct =
            metricBasis === "personal"
              ? p.relFromP0r1PersonalPct
              : p.relFromP0r1TeamPct;
          return (
            <div
              key={`m-pot-${p.label}`}
              className={`rounded border p-2.5 text-xs tabular-nums ${
                p.isCurrent
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/40"
                  : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <span className="inline-flex min-w-10 items-center justify-center rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-xs font-bold text-[var(--surface)]">
                    {p.label}
                  </span>
                  {p.isCurrent && (
                    <span className="rounded bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)]">
                      当前
                    </span>
                  )}
                  {Math.abs(p.stepGainPct) > 0.02 && (
                    <span
                      className={`text-[11px] font-semibold ${
                        p.stepGainPct > 0
                          ? "text-[var(--ok)]"
                          : "text-[var(--ink-muted)]"
                      }`}
                    >
                      单步 {p.stepGainPct >= 0 ? "+" : ""}
                      {p.stepGainPct.toFixed(1)}%
                    </span>
                  )}
                </div>

                {p.isCurrent ? (
                  <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                    使用中
                  </span>
                ) : (
                  <button
                    type="button"
                    onClick={() =>
                      onChangeSlot(
                        activeSlotIdx,
                        {
                          ...focusSlot,
                          potential: Math.max(
                            0,
                            Math.min(5, p.potential)
                          ) as SlotLoadoutState["potential"],
                          weaponRanks: weaponRanksFromRefine(p.refine),
                        },
                        `应用「${focusSlot.operatorName}」${p.label} 配置`
                      )
                    }
                    className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11px] font-semibold text-[var(--ink)]"
                  >
                    应用
                  </button>
                )}
              </div>

              {p.note && (
                <div className="mt-1 text-[11px] text-[var(--ink-secondary)]">
                  {p.note}
                </div>
              )}

              <div className="mt-2">
                <RelativePctBar
                  pct={relPct}
                  maxBar={maxBar}
                  barClassName={
                    p.isCurrent
                      ? "bg-[var(--accent-bright)]"
                      : "bg-[var(--cat-op)]"
                  }
                />
              </div>

              <div className="mt-1.5 flex items-center justify-between text-[11px] text-[var(--ink-secondary)]">
                <span>
                  {Math.round(p.effectiveUltCost)}能 /{" "}
                  {Math.round(p.panelAtk).toLocaleString()}攻
                </span>
                <strong className="text-[var(--ink)]">
                  {metricBasis === "personal"
                    ? formatWan(p.personalDamage)
                    : `${formatWan(p.teamElapsedDps)}/s`}
                </strong>
              </div>
            </div>
          );
        })}
      </div>

      <div className="hidden overflow-x-auto md:block">
      <table className="w-full min-w-[740px] border-collapse text-xs tabular-nums">
        <thead>
          <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
            <th className="px-2.5 py-2">配置阶梯</th>
            <th className="px-2 py-2">干员与武器潜能说明</th>
            <th className="px-2 py-2 text-right">大招能量 / 面板攻</th>
            <th className="px-2 py-2 text-right">
              {metricBasis === "personal" ? "个人总伤" : "全队现实秒伤"}
            </th>
            <th className="w-44 px-2.5 py-2">相对 0+1 基准</th>
            <th className="px-2 py-2 text-right">单步提升</th>
            <th className="px-2.5 py-2 text-right">操作</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-[var(--border-subtle)]">
          {rows.map((p) => {
            const relPct =
              metricBasis === "personal"
                ? p.relFromP0r1PersonalPct
                : p.relFromP0r1TeamPct;

            return (
              <tr
                key={p.label}
                className={
                  p.isCurrent
                    ? "bg-[var(--accent-bg)]/45"
                    : "hover:bg-[var(--surface-subtle)]/50"
                }
              >
                <td className="px-2.5 py-2 whitespace-nowrap">
                  <span className="inline-flex min-w-10 items-center justify-center rounded bg-[var(--ink)] px-1.5 py-0.5 font-display-num text-xs font-bold text-[var(--surface)]">
                    {p.label}
                  </span>
                  {p.isCurrent && (
                    <span className="ml-1.5 rounded bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)]">
                      当前
                    </span>
                  )}
                </td>

                <td className="max-w-xs px-2 py-2 text-[11px] text-[var(--ink-secondary)]">
                  {p.note}
                </td>

                <td className="px-2 py-2 text-right whitespace-nowrap text-[var(--ink-secondary)]">
                  <span>{Math.round(p.effectiveUltCost)}能</span>
                  <span className="mx-1 text-[var(--border-strong)]">/</span>
                  <span className="font-semibold text-[var(--ink)]">
                    {Math.round(p.panelAtk).toLocaleString()}攻
                  </span>
                </td>

                <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                  {metricBasis === "personal"
                    ? formatWan(p.personalDamage)
                    : `${formatWan(p.teamElapsedDps)}/s`}
                </td>

                <td className="px-2.5 py-2">
                  <RelativePctBar
                    pct={relPct}
                    maxBar={maxBar}
                    barClassName={
                      p.isCurrent ? "bg-[var(--accent-bright)]" : "bg-[var(--cat-op)]"
                    }
                  />
                </td>

                <td className="px-2 py-2 text-right font-semibold">
                  {Math.abs(p.stepGainPct) > 0.02 ? (
                    <span
                      className={
                        p.stepGainPct > 0
                          ? "text-[var(--ok)]"
                          : "text-[var(--ink-muted)]"
                      }
                    >
                      {p.stepGainPct >= 0 ? "+" : ""}
                      {p.stepGainPct.toFixed(1)}%
                    </span>
                  ) : (
                    <span className="text-[var(--ink-muted)]">—</span>
                  )}
                </td>

                <td className="px-2.5 py-2 text-right">
                  {p.isCurrent ? (
                    <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
                      使用中
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() =>
                        onChangeSlot(
                          activeSlotIdx,
                          {
                            ...focusSlot,
                            potential: Math.max(
                              0,
                              Math.min(5, p.potential)
                            ) as SlotLoadoutState["potential"],
                            weaponRanks: weaponRanksFromRefine(p.refine),
                          },
                          `应用「${focusSlot.operatorName}」${p.label} 配置`
                        )
                      }
                      className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                    >
                      应用
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      </div>
    </div>
  );
}

const MASTERY_SLOT_RING: Record<SkillMasteryEntryReport["slotKey"], string> = {
  attack: "border-[#64748b] bg-[#1e242c]",
  battle: "border-[#4d7bb0] bg-[#1c232d]",
  combo: "border-[#34d399] bg-[#182428]",
  ultimate: "border-[#f2ca27] bg-[#1e2129]",
};

function MasterySkillPill({
  operatorIdOrName,
  entry,
  emphasized = false,
}: {
  operatorIdOrName: string;
  entry: SkillMasteryEntryReport;
  emphasized?: boolean;
}) {
  const op = getCombatOperator(operatorIdOrName);
  const iconSrc = op?.skills[entry.slotKey]?.icon ?? "";
  return (
    <span
      title={`${entry.slotLabel} (${entry.skillName}): 全队 +${entry.teamDpsGainPct.toFixed(1)}% / ${entry.highlightNote}`}
      className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-xs ${
        emphasized
          ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
          : "border-[var(--border)] bg-[var(--surface)] font-semibold text-[var(--ink)]"
      }`}
    >
      <span
        className={`inline-flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-full border ${MASTERY_SLOT_RING[entry.slotKey]}`}
      >
        {iconSrc ? (
          <img
            src={iconSrc}
            alt=""
            loading="lazy"
            draggable={false}
            className="h-2.5 w-2.5 select-none object-contain"
          />
        ) : null}
      </span>
      <span>{entry.slotLabel}</span>
    </span>
  );
}

function OperatorMasteryChain({
  report,
}: {
  report: OperatorMasteryPriorityReport;
}) {
  const tiers: SkillMasteryEntryReport[][] = [];
  for (const t of [1, 2, 3]) {
    const group = report.skills.filter((s) => s.priorityTier === t);
    if (group.length > 0) {
      tiers.push(group);
    }
  }

  if (tiers.length === 0) {
    return (
      <span className="text-xs text-[var(--ink-muted)]">
        {report.expression}
      </span>
    );
  }

  return (
    <div className="flex flex-wrap items-center gap-1">
      {tiers.map((group, gIdx) => (
        <span key={gIdx} className="inline-flex flex-wrap items-center gap-1">
          {gIdx > 0 && (
            <span
              aria-label="高于"
              className="px-0.5 font-display-num text-xs font-bold text-[var(--ink-muted)]"
            >
              &gt;
            </span>
          )}
          {group.map((entry, eIdx) => (
            <span key={entry.slotKey} className="inline-flex items-center gap-1">
              {eIdx > 0 && (
                <span
                  aria-label="同优先级"
                  title="同优先级，无严格先后顺序"
                  className="px-0.5 font-display-num text-xs font-bold text-[var(--ink-secondary)]"
                >
                  =
                </span>
              )}
              <MasterySkillPill
                operatorIdOrName={report.operatorId || report.operatorName}
                entry={entry}
                emphasized={gIdx === 0}
              />
            </span>
          ))}
        </span>
      ))}
    </div>
  );
}

export function MasteryPrioritySheet({
  effectiveSquad,
  solution,
  activeSlotIdx,
  onSelectFocusSlot,
  onChangeSlot,
}: {
  effectiveSquad: readonly SlotLoadoutState[];
  solution: TierSolutionReport;
  activeSlotIdx: number;
  onSelectFocusSlot: (slotIdx: number) => void;
  onChangeSlot: ChangeSlotFn;
}) {
  const masteryList = solution.masteryBySlot ?? [];
  const focusSlot = effectiveSquad[activeSlotIdx] ?? effectiveSquad[0];
  const focusReport =
    masteryList.find((m) => m.slot === activeSlotIdx) ?? masteryList[0];
  const focusOp = getCombatOperator(
    focusSlot?.operatorId || focusSlot?.operatorName
  );

  const sortedFocusSkills = focusReport
    ? [...focusReport.skills].sort((a, b) => {
        const ta = a.priorityTier === 0 ? 99 : a.priorityTier;
        const tb = b.priorityTier === 0 ? 99 : b.priorityTier;
        if (ta !== tb) return ta - tb;
        return b.teamDpsGainPct - a.teamDpsGainPct;
      })
    : [];

  const maxSkillGain = Math.max(
    4,
    ...sortedFocusSkills.map((s) => s.teamDpsGainPct)
  );

  return (
    <div className="mt-3 space-y-3">
      {/* Part A: Squad-Wide Non-Strict Mastery Priority Overview */}
      <div className="space-y-2 md:hidden">
        {effectiveSquad.map((slot, idx) => {
          if (!slot.operatorName) return null;
          const rep = masteryList.find((m) => m.slot === idx);
          const rl = solution.resolvedRoles.find((r) => r.slot === idx);
          if (!rep) return null;
          const skipped = rep.skills.filter((s) => s.priorityTier === 0);
          const isSelected = idx === activeSlotIdx;
          return (
            <button
              key={`m-mst-${idx}-${slot.operatorName}`}
              type="button"
              onClick={() => onSelectFocusSlot(idx)}
              className={`w-full rounded border p-2.5 text-left text-xs tabular-nums transition-colors ${
                isSelected
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/45"
                  : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <OperatorAvatar name={slot.operatorName} size="xs" />
                  <span className="font-bold text-[var(--ink)]">
                    {slot.operatorName}
                  </span>
                  <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] text-[var(--ink-muted)]">
                    {rl?.badge ??
                      RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                  </span>
                </div>
                <span className="font-display-num text-xs font-bold text-[var(--ok)]">
                  +{rep.fullM3TeamGainPct.toFixed(1)}%
                </span>
              </div>
              <div className="mt-1.5">
                <OperatorMasteryChain report={rep} />
              </div>
              {skipped.length > 0 && (
                <div className="mt-1 text-[11px] text-[var(--ink-muted)]">
                  可缓: {skipped.map((s) => s.slotLabel).join(" / ")}
                </div>
              )}
            </button>
          );
        })}
      </div>

      <div className="hidden overflow-x-auto rounded border border-[var(--border-subtle)] md:block">
        <table className="w-full min-w-[660px] border-collapse text-xs tabular-nums">
          <thead>
            <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
              <th className="px-2.5 py-2">干员 / 定位</th>
              <th className="px-2.5 py-2">本轴专精优先级 (= 同级并列，无严格先后)</th>
              <th className="px-2 py-2">可缓 / 未施放</th>
              <th className="px-2.5 py-2 text-right">全专三总收益</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[var(--border-subtle)]">
            {effectiveSquad.map((slot, idx) => {
              if (!slot.operatorName) return null;
              const rep = masteryList.find((m) => m.slot === idx);
              const rl = solution.resolvedRoles.find((r) => r.slot === idx);
              if (!rep) return null;
              const skipped = rep.skills.filter((s) => s.priorityTier === 0);
              const isSelected = idx === activeSlotIdx;

              return (
                <tr
                  key={`mst-row-${idx}-${slot.operatorName}`}
                  onClick={() => onSelectFocusSlot(idx)}
                  className={`cursor-pointer transition-colors ${
                    isSelected
                      ? "bg-[var(--accent-bg)]/45"
                      : "hover:bg-[var(--surface-subtle)]/55"
                  }`}
                >
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <div className="flex items-center gap-2">
                      <OperatorAvatar name={slot.operatorName} size="xs" />
                      <span className="font-bold text-[var(--ink)]">
                        {slot.operatorName}
                      </span>
                      <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10px] text-[var(--ink-muted)]">
                        {rl?.badge ??
                          RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                      </span>
                    </div>
                  </td>

                  <td className="px-2.5 py-2">
                    <OperatorMasteryChain report={rep} />
                  </td>

                  <td className="px-2 py-2 text-[11px] text-[var(--ink-muted)]">
                    {skipped.length > 0
                      ? skipped.map((s) => s.slotLabel).join(" / ")
                      : "四技能均有效"}
                  </td>

                  <td className="px-2.5 py-2 text-right font-display-num text-sm font-bold text-[var(--ok)]">
                    +{rep.fullM3TeamGainPct.toFixed(1)}%
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {/* Part B: Focused Operator 4-Skill Lv.9 -> M3 Attribution Breakdown */}
      {focusReport && focusSlot && (
        <>
          <div className="space-y-2 md:hidden">
            {sortedFocusSkills.map((sk) => {
              const iconSrc = focusOp?.skills[sk.slotKey]?.icon ?? "";
              const curLv = focusSlot.skillLevels[sk.skillIndex] ?? 12;
              const barWidth =
                sk.teamDpsGainPct > 0.02
                  ? Math.max(
                      5,
                      Math.min(100, (sk.teamDpsGainPct / maxSkillGain) * 100)
                    )
                  : 0;
              const usageText =
                sk.casts === 0
                  ? "未施放"
                  : sk.slotKey === "attack"
                    ? `${sk.casts} 套`
                    : `${sk.casts} 次`;
              return (
                <div
                  key={`m-sk-${sk.slotKey}`}
                  className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/30 p-2.5 text-xs tabular-nums"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span
                        className={`inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full border-2 ${MASTERY_SLOT_RING[sk.slotKey]}`}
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
                      <div>
                        <span className="font-bold text-[var(--ink)]">
                          {sk.skillName}
                        </span>
                        <span className="ml-1.5 text-[11px] text-[var(--ink-muted)]">
                          {sk.slotLabel} / {usageText}
                        </span>
                      </div>
                    </div>

                    {curLv >= 12 ? (
                      <span className="text-[11px] font-semibold text-[var(--ink)]">
                        专三
                      </span>
                    ) : (
                      <button
                        type="button"
                        onClick={() => {
                          const next: [number, number, number, number] = [
                            ...focusSlot.skillLevels,
                          ];
                          next[sk.skillIndex] = 12;
                          onChangeSlot(
                            activeSlotIdx,
                            { ...focusSlot, skillLevels: next },
                            `将「${focusSlot.operatorName}」${sk.slotLabel}升至专三`
                          );
                        }}
                        className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)]"
                      >
                        <span>{formatSkillLevel(curLv)} -&gt; 专三</span>
                      </button>
                    )}
                  </div>

                  {sk.highlightNote && (
                    <div className="mt-1 text-[11px] text-[var(--ink-secondary)]">
                      {sk.tierLabel}: {sk.highlightNote}
                    </div>
                  )}

                  <div className="mt-1.5 flex items-center gap-2">
                    <div className="h-2 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                      {barWidth > 0 && (
                        <div
                          className={`h-full rounded-full ${
                            sk.priorityTier === 1
                              ? "bg-[var(--accent-bright)]"
                              : "bg-[var(--cat-op)]"
                          }`}
                          style={{ width: `${barWidth}%` }}
                        />
                      )}
                    </div>
                    <span className="font-display-num text-xs font-bold text-[var(--ink)]">
                      全队{" "}
                      {sk.teamDpsGainPct > 0.02
                        ? `+${sk.teamDpsGainPct.toFixed(1)}%`
                        : "0.0%"}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>

          <div className="hidden overflow-x-auto md:block">
          <table className="w-full min-w-[680px] border-collapse text-xs tabular-nums">
            <thead>
              <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
                <th className="px-2.5 py-2">
                  {focusSlot.operatorName} 四技能专三拆解 (对比 Lv.9)
                </th>
                <th className="px-2 py-2">优先级档位</th>
                <th className="px-2 py-2 text-right">本轴用量</th>
                <th className="px-2 py-2">专三关键变化</th>
                <th className="px-2 py-2 text-right">个人伤害提升</th>
                <th className="w-40 px-2.5 py-2">全队秒伤提升</th>
                <th className="px-2.5 py-2 text-right">当前等级</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {sortedFocusSkills.map((sk) => {
                const iconSrc = focusOp?.skills[sk.slotKey]?.icon ?? "";
                const curLv = focusSlot.skillLevels[sk.skillIndex] ?? 12;
                const barWidth =
                  sk.teamDpsGainPct > 0.02
                    ? Math.max(
                        5,
                        Math.min(100, (sk.teamDpsGainPct / maxSkillGain) * 100)
                      )
                    : 0;
                const tierCls =
                  sk.priorityTier === 1
                    ? "border border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                    : sk.priorityTier === 2
                      ? "border border-[var(--auto-border)] bg-[var(--auto-bg)] font-semibold text-[var(--auto)]"
                      : sk.priorityTier === 3
                        ? "border border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)]"
                        : "border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 text-[var(--ink-muted)]";
                const usageText =
                  sk.casts === 0
                    ? "未施放"
                    : sk.slotKey === "attack"
                      ? `${sk.casts} 套`
                      : `${sk.casts} 次`;

                return (
                  <tr
                    key={sk.slotKey}
                    className="hover:bg-[var(--surface-subtle)]/45"
                  >
                    <td className="px-2.5 py-2">
                      <div className="flex items-center gap-2">
                        <span
                          className={`inline-flex h-6.5 w-6.5 shrink-0 items-center justify-center rounded-full border-2 ${MASTERY_SLOT_RING[sk.slotKey]}`}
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
                        <div>
                          <span className="font-bold text-[var(--ink)]">
                            {sk.skillName}
                          </span>
                          <span className="ml-1.5 text-[11px] text-[var(--ink-muted)]">
                            {sk.slotLabel}
                          </span>
                        </div>
                      </div>
                    </td>

                    <td className="px-2 py-2 whitespace-nowrap">
                      <span
                        className={`inline-flex items-center rounded px-1.5 py-0.5 text-[11px] ${tierCls}`}
                      >
                        {sk.tierLabel}
                      </span>
                    </td>

                    <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                      {usageText}
                    </td>

                    <td className="px-2 py-2 text-[11px] text-[var(--ink-secondary)]">
                      {sk.highlightNote}
                    </td>

                    <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                      {sk.personalGainPct > 0.04
                        ? `+${sk.personalGainPct.toFixed(1)}%`
                        : "—"}
                    </td>

                    <td className="px-2.5 py-2">
                      <div className="flex items-center gap-2">
                        <div className="h-2 flex-1 overflow-hidden rounded-full bg-[var(--surface-subtle)]">
                          {barWidth > 0 && (
                            <div
                              className={`h-full rounded-full ${
                                sk.priorityTier === 1
                                  ? "bg-[var(--accent-bright)]"
                                  : "bg-[var(--cat-op)]"
                              }`}
                              style={{ width: `${barWidth}%` }}
                            />
                          )}
                        </div>
                        <span className="w-11 text-right font-display-num text-xs font-bold text-[var(--ink)]">
                          {sk.teamDpsGainPct > 0.02
                            ? `+${sk.teamDpsGainPct.toFixed(1)}%`
                            : "0.0%"}
                        </span>
                      </div>
                    </td>

                    <td className="px-2.5 py-2 text-right whitespace-nowrap">
                      {curLv >= 12 ? (
                        <span className="font-semibold text-[var(--ink)]">
                          专三
                        </span>
                      ) : (
                        <button
                          type="button"
                          onClick={() => {
                            const next: [number, number, number, number] = [
                              ...focusSlot.skillLevels,
                            ];
                            next[sk.skillIndex] = 12;
                            onChangeSlot(
                              activeSlotIdx,
                              { ...focusSlot, skillLevels: next },
                              `将「${focusSlot.operatorName}」${sk.slotLabel}升至专三`
                            );
                          }}
                          className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                        >
                          <span>{formatSkillLevel(curLv)}</span>
                          <span className="text-[var(--ink-muted)]">-&gt;</span>
                          <span>专三</span>
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          </div>
        </>
      )}
    </div>
  );
}
