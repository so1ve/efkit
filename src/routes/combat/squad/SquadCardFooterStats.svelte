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
    <div><span class="ef-skel"></span><span class="ef-skel"></span></div>
    <div><span class="ef-skel"></span><span class="ef-skel"></span></div>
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
          <span class="ef-skel scf-mini-skel"></span>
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
    gap: 0.2rem;
    margin-top: 0.1rem;
    padding-top: 0.45rem;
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
  }
  .scf-stat-row {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.375rem;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    padding: 0.1rem 0.2rem;
    margin-inline: -0.2rem;
    text-align: left;
    color: var(--ink);
    transition: background-color var(--motion-fast) ease;
  }
  .scf-stat-row:hover { background: var(--surface-subtle); }
  .scf-stat-row strong { font-size: 0.8125rem; font-weight: 700; flex-shrink: 0; }
  .scf-stat-sub {
    display: inline-flex;
    min-width: 0;
    align-items: center;
    gap: 0.25rem;
    color: var(--ink-muted);
  }
  .scf-stat-row:hover .scf-stat-sub { color: var(--ink-secondary); }
  .scf-charge-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.35rem;
  }
  .scf-charge-l { color: var(--ink-muted); }
  .scf-charge-l strong { color: var(--ink); font-weight: 600; }
  .scf-charge-r {
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    padding: 0.05rem 0.25rem;
    margin-right: -0.25rem;
    font-size: 0.6875rem;
    flex-shrink: 0;
    transition: background-color var(--motion-fast) ease;
  }
  .scf-charge-r:hover { background: var(--surface-subtle); }
  .scf-mini-skel {
    width: 4.5rem;
    height: 0.75rem;
  }
  .is-muted { color: var(--ink-muted); }
  .is-danger { font-weight: 700; color: var(--danger); }
  .is-warn { font-weight: 600; color: var(--warn); }
  .is-ok { font-weight: 600; color: var(--ok); }
</style>
