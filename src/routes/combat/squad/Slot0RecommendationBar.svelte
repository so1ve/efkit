<script lang="ts">
  import { ArrowLeftRight, Sparkles } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { formatWan } from "#lib/utils/format";

  const rec = $derived(combatStore.slot0Recommendation);
  const providerName = $derived(rec ? OPERATOR_META[rec.providerOperatorId].name : "");
  const recName = $derived(rec ? OPERATOR_META[rec.recommendedOperatorId].name : "");
  const pctLabel = $derived(
    rec && rec.currentDps > 0 ? `+${(rec.dpsGainPct * 100).toFixed(1)}%` : null,
  );
</script>

{#if rec}
  <div class="ef-banner ef-banner--accent ef-banner--center s0b-bar tabular-nums" role="status" aria-live="polite">
    <div class="s0b-main">
      <span class="ef-badge ef-badge--solid-accent">
        <Sparkles size={11} />
        <span>01 号位建议</span>
      </span>

      <div class="s0b-copy">
        <span class="s0b-lead">
          放
          <span class="s0b-op">
            <OperatorAvatar name={rec.recommendedOperatorId} size="xs" />
            <strong>{recName}</strong>
          </span>
          更好
        </span>

        <span class="s0b-metric">
          {#if rec.fixesInfeasible}
            <strong class="s0b-gain">可闭环 {formatWan(rec.recommendedDps)}/s</strong>
          {:else}
            <span>实机秒伤 {formatWan(rec.currentDps)} →</span>
            <strong class="s0b-gain font-display-num">{formatWan(rec.recommendedDps)}/s</strong>
            {#if pctLabel}
              <span class="ef-badge ef-badge--ok font-display-num">{pctLabel}</span>
            {/if}
          {/if}
        </span>

        <div class="s0b-chips">
          <span class="ef-badge">
            {providerName} -{Number(rec.cdReduceSec.toFixed(1))}s 冷却
          </span>
          {#each rec.reasonTags as tag (tag)}
            <span class="ef-badge ef-badge--accent">{tag}</span>
          {/each}
        </div>
      </div>
    </div>

    <button
      type="button"
      class="ef-btn ef-btn--sm ef-btn--primary s0b-btn"
      onclick={() => combatStore.applySlot0Recommendation()}
    >
      <ArrowLeftRight size={13} />
      <span>将 {recName} 换至 01 号位</span>
    </button>
  </div>
{/if}

<style>
  .s0b-bar {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.5rem 0.75rem;
    margin-top: 0.5rem;
    border-radius: var(--radius-md);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--accent-bg) 75%, var(--surface)),
      var(--surface-raised) 60%
    );
    padding: 0.45rem 0.65rem;
  }
  .s0b-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem 0.6rem;
    min-width: 0;
    flex: 1;
  }
  .s0b-copy {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.6rem;
    min-width: 0;
    font-size: 0.78rem;
    color: var(--ink);
  }
  .s0b-lead,
  .s0b-op {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
  }
  .s0b-lead { font-weight: 600; }
  .s0b-op strong { font-weight: 800; color: var(--ink); }
  .s0b-metric {
    display: inline-flex;
    align-items: baseline;
    gap: 0.25rem;
    font-size: 0.75rem;
    color: var(--ink-secondary);
  }
  .s0b-gain { font-size: 0.9rem; font-weight: 800; color: var(--accent-text); }
  .s0b-chips {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
  }
  .s0b-btn { flex-shrink: 0; }
  @media (max-width: 639px) {
    .s0b-btn { width: 100%; }
  }
</style>
