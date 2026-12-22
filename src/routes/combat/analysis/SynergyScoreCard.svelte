<script lang="ts">
  import { AlertTriangle, CheckCircle2, Info } from "@lucide/svelte";
  import type { SquadSynergyReport } from "#lib/domains/combat/synergy/types";

  const DIM_COLORS: Record<string, string> = {
    combo: "var(--ok)",
    coherence: "var(--cat-op)",
    sp: "var(--accent)",
    charge: "var(--cat-wp)",
  };

  let { synergy }: { synergy: SquadSynergyReport } = $props();

  const totalFactor = $derived(
    synergy.penalties.reduce((acc, p) => acc * p.factor, 1),
  );
</script>

<section data-tour="combat-synergy" class="ssc-card">
  <div class="ssc-head">
    <div class="ssc-head-copy">
      <h2 class="ssc-title">配队契合度评估</h2>
      <p class="ssc-summary">{synergy.summary}</p>
    </div>
    <div class="ssc-score-box">
      <div class="ssc-score-row tabular-nums">
        <span class={["ssc-score font-display-num", `tone-${synergy.verdictTone}`]}>
          {synergy.compatibilityScore}
        </span>
        <span class="ssc-score-max font-display-num">/100</span>
      </div>
      <span class={["ssc-verdict", `tone-${synergy.verdictTone}`]}>
        {synergy.verdictLabel}
      </span>
    </div>
  </div>

  <div class="ssc-dims tabular-nums">
    {#each synergy.dimensionScores as dim (dim.key)}
      {const pct = $derived(dim.max > 0 ? Math.min(100, (dim.score / dim.max) * 100) : 0)}
      <div class="ssc-dim">
        <div class="ssc-dim-row">
          <div class="ssc-dim-left">
            <span class="ssc-dim-label">{dim.label}</span>
            <span class="ssc-dim-note">{dim.note}</span>
          </div>
          <span class="ssc-dim-val font-display-num">
            {dim.score}<span class="ssc-dim-max">/{dim.max}</span>
          </span>
        </div>
        <div class="ssc-track">
          <div class="ssc-fill" style:width="{Math.max(4, pct)}%" style:background={DIM_COLORS[dim.key] ?? "var(--ink)"}></div>
        </div>
      </div>
    {/each}
  </div>

  {#if synergy.penalties.length > 0}
    <div class="ssc-pen-box tabular-nums">
      <div class="ssc-pen-head">
        <span class="ssc-pen-eq">
          <AlertTriangle size={13} class="ssc-ico-danger" />
          <span>结构折扣</span>
          <strong class="font-display-num">基础分 {synergy.baseScore}</strong>
          <span>× {totalFactor.toFixed(2)} =</span>
          <strong class="font-display-num">{synergy.compatibilityScore}</strong>
        </span>
      </div>
      <div class="ssc-pen-list">
        {#each synergy.penalties as pen, idx (`${pen.label}-${idx}`)}
          <div class="ssc-pen-item">
            <span class="ssc-pen-tag">
              {pen.label} <b class="font-display-num">×{pen.factor.toFixed(2)}</b>
            </span>
            <span class="ssc-pen-detail">{pen.detail}</span>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  {#if synergy.diagnostics.length > 0}
    <div class="ssc-diags">
      {#each synergy.diagnostics as d, idx (`${d.title}-${idx}`)}
        <div class={["ssc-diag", `sev-${d.severity}`]}>
          {#if d.severity === "warn"}
            <AlertTriangle size={14} class="ssc-ico ssc-ico-warn" />
          {:else if d.severity === "ok"}
            <CheckCircle2 size={14} class="ssc-ico ssc-ico-ok" />
          {:else}
            <Info size={14} class="ssc-ico ssc-ico-muted" />
          {/if}
          <div class="ssc-diag-body">
            <div class="ssc-diag-title">{d.title}</div>
            <div class="ssc-diag-detail">{d.detail}</div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .ssc-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; }
  @media (min-width: 640px) { .ssc-card { padding: 1rem; } }
  .ssc-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.75rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.75rem; }
  .ssc-head-copy { min-width: 0; }
  .ssc-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ssc-summary { margin: 0.25rem 0 0; font-size: 0.75rem; line-height: 1.5; color: var(--ink-secondary); }
  .ssc-score-box { display: flex; flex-shrink: 0; flex-direction: column; align-items: flex-end; }
  .ssc-score-row { display: flex; align-items: baseline; gap: 0.125rem; }
  .ssc-score { font-size: 1.875rem; line-height: 1; font-weight: 700; letter-spacing: -0.02em; }
  .ssc-score.tone-ok { color: var(--ok); }
  .ssc-score.tone-accent { color: var(--ink); }
  .ssc-score.tone-warn { color: var(--warn); }
  .ssc-score.tone-danger { color: var(--danger); }
  .ssc-score-max { font-size: 0.75rem; font-weight: 500; color: var(--ink-muted); }
  .ssc-verdict { margin-top: 0.25rem; display: inline-flex; align-items: center; border-radius: 4px; border: 1px solid var(--border); padding: 0.125rem 0.375rem; font-size: 0.656rem; font-weight: 700; }
  .ssc-verdict.tone-ok { border-color: color-mix(in srgb, var(--ok) 40%, transparent); background: var(--ok-bg); color: var(--ok); }
  .ssc-verdict.tone-accent { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .ssc-verdict.tone-warn { border-color: color-mix(in srgb, var(--warn) 45%, transparent); background: var(--warn-bg); color: var(--warn); }
  .ssc-verdict.tone-danger { border-color: color-mix(in srgb, var(--danger) 45%, transparent); background: var(--danger-bg); color: var(--danger); }
  .ssc-dims { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.625rem; font-size: 0.75rem; }
  .ssc-dim { display: flex; flex-direction: column; gap: 0.25rem; }
  .ssc-dim-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ssc-dim-left { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; min-width: 0; }
  .ssc-dim-label { font-weight: 600; color: var(--ink); }
  .ssc-dim-note { font-size: 0.6875rem; color: var(--ink-muted); }
  .ssc-dim-val { font-weight: 700; color: var(--ink); white-space: nowrap; }
  .ssc-dim-max { font-weight: 400; color: var(--ink-muted); }
  .ssc-track { height: 0.375rem; width: 100%; overflow: hidden; border-radius: 999px; background: var(--surface-subtle); }
  .ssc-fill { height: 100%; border-radius: 999px; transition: width 0.2s ease; }
  .ssc-pen-box { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.375rem; border-radius: 4px; border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent); background: var(--danger-bg); padding: 0.5rem 0.625rem; font-size: 0.6875rem; color: var(--ink); }
  .ssc-pen-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ssc-pen-eq { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; font-weight: 600; }
  .ssc-pen-list { display: flex; flex-direction: column; gap: 0.25rem; border-top: 1px solid color-mix(in srgb, var(--danger) 25%, transparent); padding-top: 0.35rem; }
  .ssc-pen-item { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .ssc-pen-tag { display: inline-flex; align-items: center; gap: 0.25rem; border-radius: 3px; background: var(--surface); border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent); padding: 0 0.35rem; font-weight: 700; color: var(--danger); }
  .ssc-pen-detail { color: var(--ink-secondary); }
  .ssc-diags { margin-top: 0.875rem; display: flex; flex-direction: column; gap: 0.375rem; border-top: 1px solid var(--border-subtle); padding-top: 0.75rem; }
  .ssc-diag { display: flex; align-items: flex-start; gap: 0.5rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 70%, transparent); padding: 0.375rem 0.625rem; font-size: 0.75rem; color: var(--ink-secondary); }
  .ssc-diag.sev-warn { border-color: color-mix(in srgb, var(--warn) 40%, transparent); background: var(--warn-bg); color: var(--ink); }
  .ssc-diag.sev-ok { border-color: color-mix(in srgb, var(--ok) 35%, transparent); background: var(--ok-bg); color: var(--ink); }
  .ssc-diag-body { min-width: 0; flex: 1; }
  .ssc-diag-title { font-weight: 600; color: var(--ink); }
  .ssc-diag-detail { margin-top: 0.125rem; font-size: 0.6875rem; line-height: 1.5; color: var(--ink-secondary); }
  :global(.ssc-ico) { flex-shrink: 0; margin-top: 0.125rem; }
  :global(.ssc-ico-danger) { color: var(--danger); flex-shrink: 0; }
  :global(.ssc-ico-warn) { color: var(--warn); }
  :global(.ssc-ico-ok) { color: var(--ok); }
  :global(.ssc-ico-muted) { color: var(--ink-muted); }
</style>
