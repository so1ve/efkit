import {
  COMBAT_CATALOG,
  getCombatOperator,
  weaponRanksFromRefine,
  type ChargeGearTierRowReport,
  type OperatorPanelReport,
  type PotentialLadderRowReport,
  type SlotChargeReport,
  type SlotLoadoutState,
  type SuitTableRowReport,
  type WeaponTableRowReport,
} from "../lib/combat";
import { clearEfkitDrag, startEfkitDrag } from "../lib/dnd";
import { CombatChargeCalculator } from "./CombatChargeCalculator";
import { DragGrip } from "./dnd";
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
  return (
    <div className="mt-3 grid grid-cols-1 gap-3 lg:grid-cols-12">
      <div className="overflow-x-auto lg:col-span-8">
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
                  <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                    {row.equipNames.join(" / ")}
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

      <CombatChargeCalculator
        focusSlot={focusSlot}
        focusPanel={focusPanel}
        chargeReport={chargeReport}
      />
    </div>
  );
}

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
  const maxBar = Math.max(
    115,
    ...rows.map((x) =>
      metricBasis === "personal" ? x.relPersonalPct : x.relTeamPct
    )
  );
  const focusOpWeaponType =
    getCombatOperator(focusSlot.operatorId || focusSlot.operatorName)?.weaponType ?? 1;

  return (
    <div className="mt-3 overflow-x-auto">
      <table className="w-full min-w-[720px] border-collapse text-xs tabular-nums">
        <thead>
          <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
            <th className="px-2.5 py-2">武器与精炼档位 (当前武器 = 100%)</th>
            <th className="px-2 py-2 text-right">面板攻 / 充能</th>
            <th className="px-2 py-2 text-right">个人总伤</th>
            <th className="px-2 py-2 text-right">全队现实秒伤</th>
            <th className="w-44 px-2.5 py-2">相对百分比</th>
            <th className="px-2.5 py-2 text-right">换装测试</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-[var(--border-subtle)]">
          {rows.map((w, idx) => {
            const pct =
              metricBasis === "personal" ? w.relPersonalPct : w.relTeamPct;
            const wMeta = COMBAT_CATALOG.weapons[w.weaponId];
            return (
              <tr
                key={`${w.weaponId}-${w.refineLabel}-${idx}`}
                draggable
                onDragStart={(e) =>
                  startEfkitDrag(
                    e,
                    {
                      channel: "combat-weapon",
                      weaponId: w.weaponId,
                      weaponName: w.weaponName,
                      weaponType: focusOpWeaponType,
                      weaponRanks: [...w.weaponRanks],
                    },
                    {
                      kind: "pill",
                      badge: "武器",
                      label: `${w.weaponName} ${w.refineLabel}`,
                      iconUrl: wMeta?.icon,
                    }
                  )
                }
                onDragEnd={clearEfkitDrag}
                className={
                  w.isCurrent
                    ? "bg-[var(--accent-bg)]/45"
                    : "hover:bg-[var(--surface-subtle)]/50"
                }
              >
                <td className="px-2.5 py-2">
                  <div className="flex items-center gap-1.5">
                    <DragGrip title="拖动武器到干员卡片即可换上并锁定" />
                    {wMeta?.icon && (
                      <img
                        src={wMeta.icon}
                        alt={w.weaponName}
                        draggable={false}
                        className="h-6 w-6 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain"
                      />
                    )}
                    <div className="flex flex-wrap items-center gap-1">
                      <span className="font-bold text-[var(--ink)]">
                        {w.weaponName}
                      </span>
                      <span className="rounded bg-[var(--surface-subtle)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink-secondary)]">
                        {w.refineLabel}
                      </span>
                      <span
                        className="text-[11px] font-semibold"
                        style={{ color: rarityColorVar(w.rarity) }}
                      >
                        {w.rarity}★
                      </span>
                      {w.isCurrent && (
                        <span className="rounded bg-[var(--ink)] px-1 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                          当前
                        </span>
                      )}
                    </div>
                  </div>
                </td>

                <td className="px-2 py-2 text-right text-[var(--ink-secondary)]">
                  <div>{Math.round(w.panelAtk).toLocaleString()}</div>
                  <div
                    className={`text-[10px] ${
                      w.meetsCharge
                        ? "text-[var(--ink-muted)]"
                        : "font-semibold text-[var(--warn)]"
                    }`}
                  >
                    {(w.ultChargeEff * 100).toFixed(1)}%
                    {!w.meetsCharge ? " 缺充能" : ""}
                  </div>
                </td>

                <td className="px-2 py-2 text-right font-semibold text-[var(--ink)]">
                  {formatWan(w.personalDamage)}
                </td>

                <td className="px-2 py-2 text-right font-bold text-[var(--ink)]">
                  {formatWan(w.teamElapsedDps)}/s
                </td>

                <td className="px-2.5 py-2">
                  <RelativePctBar
                    pct={pct}
                    maxBar={maxBar}
                    barClassName={
                      w.isCurrent ? "bg-[var(--accent-bright)]" : "bg-[var(--cat-op)]"
                    }
                  />
                </td>

                <td className="px-2.5 py-2 text-right">
                  {w.isCurrent ? (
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
                            weaponId: w.weaponId,
                            weaponRanks: [...w.weaponRanks],
                            weaponLocked: true,
                          },
                          `切换「${focusSlot.operatorName}」武器为 ${w.weaponName} (${w.refineLabel})`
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
    <div className="mt-3 overflow-x-auto">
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
                    <span className="font-bold text-[var(--ink)]">
                      {s.suitName}
                    </span>
                    {s.isCurrent && (
                      <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                        当前
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                    {s.equipSummary}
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
    <div className="mt-3 overflow-x-auto">
      <table className="w-full min-w-[740px] border-collapse text-xs tabular-nums">
        <thead>
          <tr className="border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 text-left text-[11px] font-semibold text-[var(--ink-muted)]">
            <th className="px-2.5 py-2">配置阶梯</th>
            <th className="px-2 py-2">潜能与精炼说明</th>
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
  );
}
