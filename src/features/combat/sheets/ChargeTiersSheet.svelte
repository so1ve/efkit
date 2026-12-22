<script lang="ts">
  import {
    ATTR_LABELS,
    getCombatOperator,
    type ChargeGearTierRowReport,
    type OperatorPanelReport,
    type SlotChargeReport,
    type SlotLoadoutState,
  } from "#lib/combat";
  import { DragGrip, efDraggable, formatWan } from "#ui/index";
  import CombatChargeCalculator from "../CombatChargeCalculator.svelte";
  import EquipMiniStrip from "../EquipMiniStrip.svelte";
  import type { ChangeSlotFn } from "./types";

  let {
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
  } = $props();

  const focusOp = $derived(getCombatOperator(focusSlot.operatorId || focusSlot.operatorName));
  const mainLabel = $derived(focusOp ? ATTR_LABELS[focusOp.mainAttr] : "主能力");
  const subLabel = $derived(focusOp ? ATTR_LABELS[focusOp.subAttr] : "副能力");
  const forge = $derived(focusSlot.equipForge ?? 3);

  function applyTierRow(row: ChargeGearTierRowReport) {
    onChangeSlot(
      activeSlotIdx,
      {
        ...focusSlot,
        equipIds: [...row.equipIds],
        equipLocked: [true, true, true, true],
      },
      `切换「${focusSlot.operatorName}」至 ${row.suitName} (${row.tierLabel})`
    );
  }
</script>

<div class="cts-grid">
  <div class="cts-main">
    <!-- Mobile cards -->
    <div class="cts-mobile tabular-nums">
      {#each rows as row, rIdx (`m-tier-${row.tierLabel}-${rIdx}`)}
        <div class={["cts-mcard", row.isCurrent && "is-cur"]}>
          <div class="cts-mtop">
            <div class="cts-mleft">
              <div class="cts-mtitle">
                <strong>{row.suitName} ({row.tierLabel})</strong>
                {#if row.isCurrent}
                  <span class="cts-cur-badge">当前</span>
                {/if}
              </div>
              <div class="cts-mstrip">
                <EquipMiniStrip equipIds={row.equipIds} {forge} {mainLabel} {subLabel} size="sm" />
              </div>
              <div class="cts-mnames">{row.equipNames.join(" / ")}</div>
            </div>
            {#if row.isCurrent}
              <span class="cts-using">使用中</span>
            {:else}
              <button type="button" class="cts-swap-btn" onclick={() => applyTierRow(row)}>换上</button>
            {/if}
          </div>

          <div class="cts-mstats">
            <div>
              <div class="cts-mlbl">充能</div>
              <div class="cts-mval font-display-num">
                {(row.ultChargeEff * 100).toFixed(1)}%
                {#if row.meetsRequirement}
                  <span class="cts-ok">达标</span>
                {:else}
                  <span class="cts-warn">
                    缺{(Math.max(0, requiredChargeEff - row.ultChargeEff) * 100).toFixed(1)}%
                  </span>
                {/if}
              </div>
            </div>
            <div>
              <div class="cts-mlbl">个人总伤</div>
              <div class="cts-mval">{formatWan(row.personalDamage)}</div>
            </div>
            <div class="cts-mright">
              <div class="cts-mlbl">全队秒伤</div>
              <div class="cts-mval">
                {formatWan(row.teamElapsedDps)}/s ({row.relTeamPct.toFixed(1)}%)
              </div>
            </div>
          </div>
        </div>
      {/each}
    </div>

    <!-- Desktop table -->
    <div class="cts-desktop">
      <table class="cts-table tabular-nums">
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
          {#each rows as row, rIdx (`${row.tierLabel}-${rIdx}`)}
            <tr
              class={row.isCurrent ? "is-cur" : ""}
              {@attach efDraggable({
                payload: {
                  channel: "combat-suit",
                  suitId: `tier-${rIdx}`,
                  suitName: `${row.suitName} (${row.tierLabel})`,
                  equipIds: [...row.equipIds],
                },
                ghost: {
                  kind: "pill",
                  badge: "配装",
                  label: `${row.suitName} (${row.tierLabel})`,
                },
              })}
            >
              <td>
                <div class="cts-row-head">
                  <DragGrip title="拖动此配装方案到干员卡片即可换上并锁定" />
                  <strong>{row.suitName} ({row.tierLabel})</strong>
                  {#if row.isCurrent}
                    <span class="cts-cur-badge">当前</span>
                  {/if}
                </div>
                <div class="cts-row-sub">
                  <EquipMiniStrip equipIds={row.equipIds} {forge} {mainLabel} {subLabel} size="sm" />
                  <span class="cts-names">{row.equipNames.join(" / ")}</span>
                </div>
              </td>
              <td class="r font-display-num cts-strong">{(row.ultChargeEff * 100).toFixed(1)}%</td>
              <td class="r">
                {#if row.meetsRequirement}
                  <span class="cts-ok">达标</span>
                {:else}
                  <span class="cts-warn">
                    缺 {(Math.max(0, requiredChargeEff - row.ultChargeEff) * 100).toFixed(1)}%
                  </span>
                {/if}
              </td>
              <td class="r cts-sec">{Math.round(row.panelAtk).toLocaleString()}</td>
              <td class="r cts-semi">{formatWan(row.personalDamage)}</td>
              <td class="r">
                <strong>{formatWan(row.teamElapsedDps)}/s</strong>
                <span class="cts-rel">({row.relTeamPct.toFixed(1)}%)</span>
              </td>
              <td class="r">
                {#if row.isCurrent}
                  <span class="cts-using">使用中</span>
                {:else}
                  <button type="button" class="cts-desk-btn" onclick={() => applyTierRow(row)}>换上</button>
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
  .cts-grid {
    margin-top: 0.75rem;
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.75rem;
  }
  @media (min-width: 1024px) {
    .cts-grid { grid-template-columns: repeat(12, minmax(0, 1fr)); }
    .cts-main { grid-column: span 8 / span 8; }
  }
  .cts-main { min-width: 0; }
  .cts-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .cts-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .cts-mobile { display: none; }
    .cts-desktop { display: block; }
  }
  .cts-mcard {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
    padding: 0.625rem;
  }
  .cts-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 40%, transparent); }
  .cts-mtop { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; }
  .cts-mleft { min-width: 0; }
  .cts-mtitle { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cts-mstrip { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .cts-mnames {
    margin-top: 0.125rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.6875rem;
    color: var(--ink-muted);
  }
  .cts-cur-badge {
    border-radius: 3px;
    background: var(--accent-bright);
    padding: 0.0625rem 0.375rem;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--accent-ink);
  }
  .cts-using { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .cts-swap-btn {
    display: inline-flex;
    height: 1.75rem;
    flex-shrink: 0;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.625rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .cts-mstats {
    margin-top: 0.5rem;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.375rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    padding: 0.375rem 0.5rem;
    font-size: 0.6875rem;
  }
  .cts-mlbl { font-size: 0.625rem; color: var(--ink-muted); }
  .cts-mval { font-weight: 700; color: var(--ink); }
  .cts-mright { text-align: right; }
  .cts-ok { font-weight: 600; color: var(--ok); }
  .cts-warn { font-weight: 600; color: var(--warn); }
  .cts-table { width: 100%; min-width: 560px; border-collapse: collapse; font-size: 0.75rem; }
  .cts-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .cts-table th, .cts-table td { padding: 0.5rem; }
  .cts-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .cts-table tbody tr:last-child { border-bottom: 0; }
  .cts-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .cts-table tbody tr.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .r { text-align: right; }
  .cts-row-head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; color: var(--ink); }
  .cts-row-sub { margin-top: 0.25rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .cts-names { font-size: 0.6875rem; color: var(--ink-muted); }
  .cts-strong { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .cts-sec { color: var(--ink-secondary); }
  .cts-semi { font-weight: 600; color: var(--ink); }
  .cts-rel { margin-left: 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .cts-desk-btn {
    display: inline-flex;
    height: 1.5rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .cts-desk-btn:hover { border-color: var(--accent); background: var(--accent-bg); }
</style>
