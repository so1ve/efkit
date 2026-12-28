<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    Info,
    RotateCcw,
    Sparkles,
  } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getTacticalItemById } from "#lib/domains/combat/catalog";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatAuditIssue, formatDamageDelta } from "#lib/i18n/combat-audit";
  import { CONSUMABLE_LABELS, formatTacticalItemTriggerEnergy, formatTacticalItemTriggerTime } from "#lib/i18n/combat-consumables";
  import { TIER_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import RotationStepLedger from "./RotationStepLedger.svelte";

  const ui = useCombatUi();

  const solution = $derived(combatStore.activeSolution);
  const benchmark = $derived(combatStore.activeAutoSolution?.feasible ? combatStore.activeAutoSolution : null);
  const comparison = $derived(combatStore.isCustom && !combatStore.isReplaying && benchmark ? combatStore.customReplay?.comparison : null);
  const actionableIssues = $derived(
    (solution?.issues ?? []).filter((iss) => iss.severity === "error" || iss.severity === "warn"),
  );
  const infoIssues = $derived(
    (solution?.issues ?? []).filter(
      (iss) => iss.severity === "info" && iss.code !== "healthy_clean" && iss.code !== "healthy_with_coverage",
    ),
  );
  const tacticalEvents = $derived.by(() => {
    const usesBySlot = [0, 0, 0, 0];
    return (solution?.tacticalItemEvents ?? []).map((event) => ({
      event,
      item: getTacticalItemById(event.itemId),
      use: ++usesBySlot[event.slot],
    }));
  });
</script>

{#if solution}
  <div class="aud-wrap">
    <section aria-label="排轴诊断" class="ef-panel aud-card">
      <div class="ef-sec-head aud-head">
        <div class="aud-head-left">
          <span class="aud-title">{combatStore.isCustom && comparison && benchmark ? "自定义轴检查与对比" : "排轴检查"}</span>
          {#if actionableIssues.length > 0}
            <span class="ef-badge ef-badge--warn">发现 {actionableIssues.length} 项问题</span>
          {:else}
            <span class="ef-badge ef-badge--ok">{solution.tightestSlackMs != null ? "全部步骤合法，核心爆发已覆盖" : "未发现受阻步骤"}</span>
          {/if}
        </div>

        {#if combatStore.isCustom}
          <div class="aud-actions">
            <button
              type="button"
              disabled={combatStore.isOptimizingCustomGear}
              class="ef-btn ef-btn--sm"
              onclick={() => combatStore.optimizeGearForCustomProgram()}
            >
              <Sparkles size={12} class="aud-ico-accent" />
              <span>{combatStore.isOptimizingCustomGear ? "配装中..." : "按当前轴自动配装"}</span>
            </button>
            <button
              type="button"
              class="ef-btn ef-btn--sm aud-btn-reset"
              onclick={() => {
                ui.selectedStepIndex = null;
                combatStore.exitCustomProgram();
              }}
            >
              <RotateCcw size={12} /><span>恢复自动排轴</span>
            </button>
          </div>
        {/if}
      </div>

      {#if combatStore.isCustom && comparison && benchmark}
        <div class="aud-cmp">
          <div class="ef-grid-4 aud-kpis tabular-nums">
            <div class="ef-subcard aud-kpi">
              <div class="aud-kpi-lbl">自定义实机秒伤</div>
              <div class="aud-kpi-val font-display-num">{formatWan(comparison.manualElapsedDps)}/s</div>
              <div class="aud-kpi-sub">耗时 {comparison.manualElapsedSec.toFixed(1)}s ({comparison.manualPresses}键)</div>
            </div>
            <div class="ef-subcard aud-kpi">
              <div class="aud-kpi-lbl">推荐轴 ({TIER_LABELS[benchmark.tier]})</div>
              <div class="aud-kpi-val font-display-num">{formatWan(comparison.benchmarkElapsedDps)}/s</div>
              <div class="aud-kpi-sub">耗时 {comparison.benchmarkElapsedSec.toFixed(1)}s ({comparison.benchmarkPresses}键)</div>
            </div>
            <div class="ef-subcard aud-kpi">
              <div class="aud-kpi-lbl">秒伤差距</div>
              <div class={["aud-kpi-val font-display-num", comparison.elapsedDpsDeltaPct == null || comparison.elapsedDpsDeltaPct >= -0.2 ? "is-ok" : "is-warn"]}>
                {formatDamageDelta(comparison.elapsedDpsDeltaPct, comparison.manualElapsedDps)}
              </div>
              <div class="aud-kpi-sub">总伤 {formatWan(comparison.manualTotalDamage)} vs {formatWan(comparison.benchmarkTotalDamage)}</div>
            </div>
            <div class="ef-subcard aud-kpi">
              <div class="aud-kpi-lbl">停表秒伤</div>
              <div class="aud-kpi-val is-sec font-display-num">{formatWan(comparison.manualCombatDps)}/s</div>
              <div class="aud-kpi-sub">推荐 {formatWan(comparison.benchmarkCombatDps)}/s</div>
            </div>
          </div>

          {#if comparison.byOperator.length > 0}
            <div class="aud-op-chips tabular-nums">
              {#each comparison.byOperator as row (row.operatorId)}
                <span class="aud-op-chip">
                  <OperatorAvatar name={row.operatorId} size="xs" />
                  <span class="aud-op-name">{resolveOperatorName(row.operatorId)}</span>
                  <span class="aud-op-dmg">{formatWan(row.manualDamage)}</span>
                  <span class={["aud-op-delta", row.deltaPct == null || row.deltaPct >= -0.5 ? "is-ok" : "is-warn"]}>
                    ({formatDamageDelta(row.deltaPct, row.manualDamage)})
                  </span>
                </span>
              {/each}
            </div>
          {/if}
        </div>
      {/if}

      {#if actionableIssues.length > 0 || infoIssues.length > 0}
        <div class="aud-issues">
          {#each [...actionableIssues, ...infoIssues] as iss, iIdx (`iss-${iIdx}`)}
            {const fmt = $derived(formatAuditIssue(iss))}
            <div class={["ef-banner aud-issue", iss.severity === "error" ? "ef-banner--danger" : iss.severity === "warn" ? "ef-banner--warn" : "aud-issue-info"]}>
              <div class="aud-issue-main">
                {#if iss.severity === "error"}
                  <AlertCircle size={14} class="aud-ico" />
                {:else if iss.severity === "warn"}
                  <AlertTriangle size={14} class="aud-ico" />
                {:else}
                  <Info size={14} class="aud-ico" />
                {/if}
                <div class="aud-issue-body">
                  <div class="aud-issue-title">
                    {#if iss.pressNumber != null}<span class="aud-press font-display-num">#{iss.pressNumber}</span>{/if}
                    {#if iss.operatorId}<OperatorAvatar name={iss.operatorId} size="xs" />{/if}
                    <span>{fmt.title}</span>
                  </div>
                  <p class="aud-issue-detail">{fmt.detail}</p>
                  {#if fmt.suggestion}<p class="aud-issue-tip">建议：{fmt.suggestion}</p>{/if}
                </div>
              </div>
              {#if iss.programIndex != null}
                <button type="button" class="aud-loc-btn" onclick={() => (ui.selectedStepIndex = iss.programIndex ?? null)}>定位步骤</button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
      {#if tacticalEvents.length > 0}
        <div class="aud-items">
          <h3>{CONSUMABLE_LABELS.triggerLog}</h3>
          <ul class="tabular-nums">
            {#each tacticalEvents as { event, item, use } (`${event.slot}-${use}`)}
              <li>
                <span class="aud-item-id">
                  <OperatorAvatar name={event.operatorId} size="xs" />
                  <EnhancedImg picture={getItemPicture(item?.icon)} class="aud-item-img" />
                  <strong>{item?.name ?? event.itemId}</strong>
                </span>
                <span class="aud-item-time">{formatTacticalItemTriggerTime(event, 1)}</span>
                <span class="ef-badge ef-badge--accent">{formatTacticalItemTriggerEnergy(event)}</span>
                <span class="aud-item-time">#{use}</span>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
    </section>

    <RotationStepLedger
      cues={solution.cues}
      squadOperatorIds={combatStore.resolvedSquad.map((slot) => slot.operatorId)}
      selectedStepIndex={ui.selectedStepIndex}
      onSelectStep={(idx) => (ui.selectedStepIndex = idx)}
    />
  </div>
{/if}

<style>
  .aud-wrap { display: flex; flex-direction: column; gap: 0.75rem; }
  .aud-card { display: flex; flex-direction: column; gap: 0.625rem; padding: 0.75rem; }
  .aud-head { padding-bottom: 0.5rem; }
  .aud-head-left { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; font-size: 0.75rem; }
  .aud-title { font-weight: 700; color: var(--ink); }
  .aud-actions { display: flex; align-items: center; gap: 0.375rem; }
  .aud-btn-reset { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .aud-cmp { display: flex; flex-direction: column; gap: 0.5rem; }
  .aud-kpis { font-size: 0.75rem; }
  .aud-kpi { padding: 0.5rem; }
  .aud-kpi-lbl { font-size: 0.6875rem; color: var(--ink-muted); }
  .aud-kpi-val { margin-top: 0.125rem; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .aud-kpi-val.is-sec { color: var(--ink-secondary); }
  .aud-kpi-val.is-ok { color: var(--ok); }
  .aud-kpi-val.is-warn { color: var(--warn); }
  .aud-kpi-sub { font-size: 0.625rem; color: var(--ink-muted); }
  .aud-op-chips { display: flex; flex-wrap: wrap; gap: 0.375rem; font-size: 0.6875rem; }
  .aud-op-chip { display: inline-flex; align-items: center; gap: 0.375rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); padding: 0.25rem 0.5rem; }
  .aud-op-name { font-weight: 600; color: var(--ink); }
  .aud-op-dmg { color: var(--ink-secondary); }
  .aud-op-delta { font-weight: 600; }
  .aud-op-delta.is-ok { color: var(--ok); }
  .aud-op-delta.is-warn { color: var(--warn); }
  .aud-issues { display: flex; flex-direction: column; gap: 0.375rem; }
  .aud-issue { flex-wrap: wrap; justify-content: space-between; padding: 0.5rem; color: var(--ink); }
  .aud-issue-info { border-color: var(--auto-border); background: var(--auto-bg); }
  .aud-items { display: grid; gap: 0.3rem; }
  .aud-items h3 { margin: 0; font-size: 0.75rem; }
  .aud-items ul { display: flex; flex-wrap: wrap; gap: 0.3rem; margin: 0; padding: 0; list-style: none; }
  .aud-items li {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem;
    border: 1px solid var(--border-subtle); border-radius: 4px; background: var(--surface-subtle);
    padding: 0.25rem 0.4rem; font-size: 0.6875rem;
  }
  .aud-item-id { display: flex; align-items: center; gap: 0.25rem; }
  .aud-item-id :global(.aud-item-img) { display: block; width: 1rem; height: 1rem; object-fit: contain; }
  .aud-item-time { color: var(--ink-secondary); white-space: nowrap; }
  .aud-issue-main { display: flex; min-width: 0; flex: 1; align-items: flex-start; gap: 0.5rem; }
  .aud-issue-body { display: flex; min-width: 0; flex-direction: column; gap: 0.125rem; }
  .aud-issue-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; font-weight: 700; color: var(--ink); }
  .aud-press { border-radius: 4px; background: var(--ink); padding: 0.0625rem 0.25rem; font-size: 0.625rem; color: var(--surface); }
  .aud-issue-detail { margin: 0; font-size: 0.6875rem; color: var(--ink-secondary); }
  .aud-issue-tip { margin: 0; font-size: 0.6875rem; font-weight: 500; color: var(--ink); }
  .aud-loc-btn { flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 0.25rem 0.5rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .aud-loc-btn:hover { border-color: var(--accent); }
  :global(.aud-ico) { flex-shrink: 0; margin-top: 0.125rem; color: var(--ink); }
  :global(.aud-ico-accent) { color: var(--accent-text); }
</style>
