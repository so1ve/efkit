<script lang="ts">
  import DragGrip from "#lib/components/ui/DragGrip.svelte";
  import type {
    ChargeGearTierRowReport,
    OperatorPanelReport,
    SlotChargeReport,
  } from "#lib/domains/combat/api.gen";
  import { ATTR_LABELS, getCombatOperator } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { formatChargePiecesLabel, formatEquipNames, formatSuitDisplayName } from "#lib/i18n/combat-reports";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import CombatChargeCalculator from "./CombatChargeCalculator.svelte";
  import EquipThumbStrip from "./EquipThumbStrip.svelte";

  let {
    rows,
    requiredChargeEff,
    activeSlotIdx,
    focusSlot,
    focusPanel,
    chargeReport,
  }: {
    rows: readonly ChargeGearTierRowReport[];
    requiredChargeEff: number;
    activeSlotIdx: number;
    focusSlot: ResolvedSlotLoadout;
    focusPanel: OperatorPanelReport | null;
    chargeReport?: SlotChargeReport;
  } = $props();

  const store = useCombatUi().store;
  const focusOp = $derived(getCombatOperator(focusSlot.operatorId));
  const mainLabel = $derived(focusOp ? ATTR_LABELS[focusOp.mainAttr] : "主能力");
  const subLabel = $derived(focusOp ? ATTR_LABELS[focusOp.subAttr] : "副能力");
  const forge = $derived(focusSlot.equipForge ?? 3);

  function rowDisplay(row: ChargeGearTierRowReport) {
    const suitName = formatSuitDisplayName(row.suitId);
    const tierLabel = formatChargePiecesLabel(row.chargePieces);
    return { suitName, tierLabel, title: `${suitName} (${tierLabel})`, equipNames: formatEquipNames(row.equipIds) };
  }

  function applyRow(row: ChargeGearTierRowReport) {
    store.applyTableEquips(activeSlotIdx, row.equipIds, rowDisplay(row).title);
  }
</script>

<div class="cgs-grid">
  <div class="cgs-main">
    <div class="ef-resp-cards tabular-nums">
      {#each rows as row, rIdx (`m-tier-${row.chargePieces}-${rIdx}`)}
        {const meta = $derived(rowDisplay(row))}
        <div class={["ef-subcard", row.isCurrent && "is-cur"]}>
          <div class="cgs-mtop">
            <div class="cgs-mleft">
              <div class="cgs-mtitle">
                <strong>{meta.title}</strong>
                {#if row.isCurrent}<span class="ef-badge ef-badge--solid-accent">当前</span>{/if}
              </div>
              <div class="cgs-mstrip">
                <EquipThumbStrip equipIds={row.equipIds} {forge} {mainLabel} {subLabel} size="sm" />
              </div>
              <div class="ef-trunc cgs-mnames">{meta.equipNames.join(" / ")}</div>
            </div>
            {#if row.isCurrent}
              <span class="cgs-using">使用中</span>
            {:else}
              <button type="button" class="ef-btn ef-btn--xs" onclick={() => applyRow(row)}>换上</button>
            {/if}
          </div>

          <div class="cgs-mstats">
            <div>
              <div class="cgs-mlbl">充能</div>
              <div class="cgs-mval font-display-num">
                {(row.ultChargeEff * 100).toFixed(1)}%
                {#if row.meetsRequirement}
                  <span class="cgs-ok">达标</span>
                {:else}
                  <span class="cgs-warn">缺{(Math.max(0, requiredChargeEff - row.ultChargeEff) * 100).toFixed(1)}%</span>
                {/if}
              </div>
            </div>
            <div>
              <div class="cgs-mlbl">个人总伤</div>
              <div class="cgs-mval">{formatWan(row.personalDamage)}</div>
            </div>
            <div class="r">
              <div class="cgs-mlbl">全队秒伤</div>
              <div class="cgs-mval">{formatWan(row.teamElapsedDps)}/s ({row.relTeamPct.toFixed(1)}%)</div>
            </div>
          </div>
        </div>
      {/each}
    </div>

    <div class="ef-resp-table">
      <table class="ef-table cgs-table tabular-nums">
        <thead>
          <tr>
            <th>套装与充能挡位方案</th>
            <th class="r">充能效率</th>
            <th class="r">阈值</th>
            <th class="r">面板攻</th>
            <th class="r">个人总伤</th>
            <th class="r">全队实机秒伤</th>
            <th class="r">操作</th>
          </tr>
        </thead>
        <tbody>
          {#each rows as row, rIdx (`${row.chargePieces}-${rIdx}`)}
            {const meta = $derived(rowDisplay(row))}
            <tr
              class={row.isCurrent ? "is-cur" : ""}
              {@attach efDraggable({
                payload: {
                  channel: "combat-suit",
                  suitId: row.suitId ?? `tier-${rIdx}`,
                  suitName: meta.title,
                  equipIds: [...row.equipIds],
                },
                ghost: { kind: "pill", badge: "配装", label: meta.title },
              })}
            >
              <td>
                <div class="cgs-row-head">
                  <DragGrip title="拖动此配装方案到干员标签即可换上并锁定" />
                  <strong>{meta.title}</strong>
                  {#if row.isCurrent}<span class="ef-badge ef-badge--solid-accent">当前</span>{/if}
                </div>
                <div class="cgs-row-sub">
                  <EquipThumbStrip equipIds={row.equipIds} {forge} {mainLabel} {subLabel} size="sm" />
                  <span class="cgs-names">{meta.equipNames.join(" / ")}</span>
                </div>
              </td>
              <td class="r font-display-num cgs-strong">{(row.ultChargeEff * 100).toFixed(1)}%</td>
              <td class="r">
                {#if row.meetsRequirement}
                  <span class="cgs-ok">达标</span>
                {:else}
                  <span class="cgs-warn">缺 {(Math.max(0, requiredChargeEff - row.ultChargeEff) * 100).toFixed(1)}%</span>
                {/if}
              </td>
              <td class="r cgs-sec">{Math.round(row.panelAtk).toLocaleString()}</td>
              <td class="r cgs-semi">{formatWan(row.personalDamage)}</td>
              <td class="r">
                <strong>{formatWan(row.teamElapsedDps)}/s</strong>
                <span class="cgs-rel">({row.relTeamPct.toFixed(1)}%)</span>
              </td>
              <td class="r">
                {#if row.isCurrent}
                  <span class="cgs-using">使用中</span>
                {:else}
                  <button type="button" class="ef-btn ef-btn--xs" onclick={() => applyRow(row)}>换上</button>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </div>

  <CombatChargeCalculator {focusSlot} {focusPanel} {chargeReport} />
</div>

<style>
  .cgs-grid { margin-top: 0.75rem; display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1024px) {
    .cgs-grid { grid-template-columns: repeat(12, minmax(0, 1fr)); }
    .cgs-main { grid-column: span 8 / span 8; }
  }
  .cgs-main { min-width: 0; }

  .cgs-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .cgs-mleft { min-width: 0; }
  .cgs-mtitle { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cgs-mstrip { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .cgs-mnames { margin-top: 0.125rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .cgs-using { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cgs-mstats { margin-top: 0.5rem; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.375rem; border-radius: 4px; background: color-mix(in srgb, var(--surface) 80%, transparent); padding: 0.375rem 0.5rem; font-size: 0.6875rem; }
  .cgs-mlbl { font-size: 0.625rem; color: var(--ink-muted); }
  .cgs-mval { font-weight: 700; color: var(--ink); }
  .cgs-ok { font-weight: 600; color: var(--ok); }
  .cgs-warn { font-weight: 600; color: var(--warn); }
  .cgs-table { min-width: 560px; }
  .r { text-align: right; }
  .cgs-row-head, .cgs-row-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cgs-row-sub { margin-top: 0.25rem; }
  .cgs-names { font-size: 0.6875rem; color: var(--ink-muted); }
  .cgs-strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cgs-sec { color: var(--ink-secondary); }
  .cgs-semi { font-weight: 600; color: var(--ink); }
  .cgs-rel { margin-left: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
</style>
