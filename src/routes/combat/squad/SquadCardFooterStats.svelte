<script lang="ts">
  import { TableProperties } from "@lucide/svelte";
  import type { OperatorPanelReport, SlotChargeReport } from "#lib/domains/combat/api.gen";
  import { formatChargeStatus } from "#lib/i18n/combat-reports";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { EMPTY_CELL } from "#lib/utils/format";

  let {
    slotIndex,
    operatorId,
    panel,
    chargeReport,
    isPanelPending = false,
    isChargePending = false,
    onOpenInspector,
    onInspectTheorycraft,
  }: {
    slotIndex: number;
    operatorId: OperatorId;
    panel: OperatorPanelReport | null;
    chargeReport?: SlotChargeReport;
    isPanelPending?: boolean;
    isChargePending?: boolean;
    onOpenInspector: () => void;
    onInspectTheorycraft: () => void;
  } = $props();

  const op = $derived(getCombatOperator(operatorId));
</script>

{#if isPanelPending || !panel || !op}
  <div
    data-combat-panel-box="true"
    data-testid="squad-panel-skeleton-{slotIndex}"
    class="scf-stats scf-stats--skel"
  >
    <div><span></span><span></span></div>
    <div><span></span><span></span></div>
  </div>
{:else}
  <div data-combat-panel-box="true" class="scf-stats tabular-nums">
    <button
      type="button"
      class="scf-stat-row"
      title="点击查看完整属性面板与装备加成详单"
      onclick={onOpenInspector}
    >
      <strong class="font-display-num">攻 {Math.round(panel.panelAtk).toLocaleString()}</strong>
      <span class="scf-stat-sub">
        <span class="ef-trunc">
          {ATTR_KEY_LABELS[op.mainAttr]} {panel.mainStatVal} / {ATTR_KEY_LABELS[op.subAttr]} {panel.subStatVal}
          {panel.artsIntensity > 0
            ? ` / 技艺 ${panel.artsIntensity}`
            : ` / 暴 ${(panel.critRate * 100).toFixed(0)}%`}
        </span>
        <TableProperties size={11} />
      </span>
    </button>

    <div class="scf-charge-row">
      <span class="ef-trunc scf-charge-l">
        充能 <strong>{(panel.ultChargeEff * 100).toFixed(1)}%</strong>
      </span>
      <button
        type="button"
        class="scf-charge-r"
        title={chargeReport ? formatChargeStatus(chargeReport) : "查看充能阈值与配装"}
        onclick={onInspectTheorycraft}
      >
        {#if isChargePending}
          <span class="scf-mini-skel"></span>
        {:else if !chargeReport}
          <span class="is-muted">{EMPTY_CELL}</span>
        {:else if chargeReport.status === "no_target"}
          <span class="is-muted">{formatChargeStatus(chargeReport)}</span>
        {:else if chargeReport.status === "hot_start_full"}
          <span class="is-ok">{formatChargeStatus(chargeReport)}</span>
        {:else if chargeReport.status === "unreachable"}
          <span class="is-danger">{formatChargeStatus(chargeReport)}</span>
        {:else if chargeReport.status === "deficit"}
          <span class="is-danger">
            需 {(chargeReport.requiredEff * 100).toFixed(1)}% (不足)
          </span>
        {:else if chargeReport.status === "tight"}
          <span class="is-warn">需 {(chargeReport.requiredEff * 100).toFixed(1)}% (卡线)</span>
        {:else}
          <span class="is-ok">
            需 {(chargeReport.requiredEff * 100).toFixed(1)}% (达标)
          </span>
        {/if}
      </button>
    </div>
  </div>
{/if}

<style>
  .scf-stats {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 2px;
    padding-top: 0.35rem;
    border-top: 1px solid var(--border-subtle);
    font-size: 0.6875rem;
  }
  .scf-stats--skel div {
    display: flex;
    justify-content: space-between;
    height: 1rem;
    align-items: center;
  }
  .scf-stats--skel span {
    width: 42%;
    height: 0.75rem;
    border-radius: 3px;
    background: color-mix(in srgb, var(--border) 70%, transparent);
  }
  .scf-stat-row {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.375rem;
    border: 0;
    border-radius: 3px;
    background: transparent;
    padding: 0 2px;
    text-align: left;
    color: var(--ink);
  }
  .scf-stat-row:hover { background: var(--surface-subtle); }
  .scf-stat-row strong { font-size: 0.75rem; flex-shrink: 0; }
  .scf-stat-sub {
    display: inline-flex;
    min-width: 0;
    align-items: center;
    gap: 0.25rem;
    color: var(--ink-secondary);
  }
  .scf-charge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem;
    padding: 0 2px;
  }
  .scf-charge-l { color: var(--ink-secondary); }
  .scf-charge-l strong { color: var(--ink); }
  .scf-charge-r {
    border: 0;
    border-radius: 3px;
    background: transparent;
    padding: 0 3px;
    font-size: 0.6875rem;
    flex-shrink: 0;
  }
  .scf-charge-r:hover { background: var(--surface-subtle); }
  .scf-mini-skel {
    display: inline-block;
    width: 4.5rem;
    height: 0.75rem;
    border-radius: 3px;
    background: color-mix(in srgb, var(--border) 70%, transparent);
  }
  .is-muted { color: var(--ink-muted); }
  .is-danger { font-weight: 700; color: var(--danger); }
  .is-warn { font-weight: 600; color: var(--warn); }
  .is-ok { font-weight: 600; color: var(--ok); }
</style>
