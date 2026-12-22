<script lang="ts">
  import {
    AlertTriangle,
    ArrowRight,
    CheckCircle2,
    GitBranch,
    Info,
    Repeat,
    ShieldAlert,
    Sparkles,
  } from "@lucide/svelte";
  import { ELEMENT_COLORS, type SquadSynergyReport } from "#lib/combat";
  import { OperatorAvatar } from "#ui/index";

  let {
    synergy,
    onInspectOperator,
  }: {
    synergy: SquadSynergyReport;
    onInspectOperator?: (operatorIdOrName: string) => void;
  } = $props();

  const DIM_COLORS: Record<string, string> = {
    combo: "var(--ok)",
    coherence: "var(--cat-op)",
    sp: "var(--accent)",
    charge: "var(--cat-wp)",
  };
</script>

<div class="syn-grid">
  <!-- Left Column -->
  <div class="syn-col syn-col--left">
    <section data-tour="combat-synergy" class="syn-card">
      <div class="syn-head">
        <div class="syn-head-copy">
          <h2 class="syn-title">配队契合度评估</h2>
          <p class="syn-summary">{synergy.summary}</p>
        </div>
        <div class="syn-score-box">
          <div class="syn-score-row tabular-nums">
            <span class={["syn-score font-display-num", `tone-${synergy.verdictTone}`]}>
              {synergy.compatibilityScore}
            </span>
            <span class="syn-score-max font-display-num">/100</span>
          </div>
          <span class={["syn-verdict", `tone-${synergy.verdictTone}`]}>
            {synergy.verdictLabel}
          </span>
        </div>
      </div>

      <div class="syn-dims tabular-nums">
        {#each synergy.dimensionScores as dim (dim.key)}
          {const pct = $derived(dim.max > 0 ? Math.min(100, (dim.score / dim.max) * 100) : 0)}
          <div class="syn-dim">
            <div class="syn-dim-row">
              <div class="syn-dim-left">
                <span class="syn-dim-label">{dim.label}</span>
                <span class="syn-dim-note">{dim.note}</span>
              </div>
              <span class="syn-dim-val font-display-num">
                {dim.score}<span class="syn-dim-max">/{dim.max}</span>
              </span>
            </div>
            <div class="syn-track">
              <div
                class="syn-fill"
                style={`width:${Math.max(4, pct)}%;background:${DIM_COLORS[dim.key] ?? "var(--ink)"};`}
              ></div>
            </div>
          </div>
        {/each}
      </div>

      {#if synergy.penaltyNote}
        <div class="syn-penalty">
          <AlertTriangle size={14} class="syn-ico syn-ico--danger" />
          <span>{synergy.penaltyNote}</span>
        </div>
      {/if}

      {#if synergy.diagnostics.length > 0}
        <div class="syn-diags">
          {#each synergy.diagnostics as d, idx (`${d.title}-${idx}`)}
            <div class={["syn-diag", `sev-${d.severity}`]}>
              {#if d.severity === "warn"}
                <AlertTriangle size={14} class="syn-ico syn-ico--warn" />
              {:else if d.severity === "ok"}
                <CheckCircle2 size={14} class="syn-ico syn-ico--ok" />
              {:else}
                <Info size={14} class="syn-ico syn-ico--muted" />
              {/if}
              <div class="syn-diag-body">
                <div class="syn-diag-title">{d.title}</div>
                <div class="syn-diag-detail">{d.detail}</div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="syn-card">
      <div class="syn-section-head">
        <h2 class="syn-title">团队协同增益与脆弱</h2>
        <span class="syn-meta tabular-nums">共 {synergy.buffCoverage.length} 项生效</span>
      </div>

      {#if synergy.buffCoverage.length === 0}
        <div class="syn-empty-plain">当前轴内未检测到持续性团队增益或易伤覆盖</div>
      {:else}
        <div class="syn-buffs tabular-nums">
          {#each synergy.buffCoverage.slice(0, 12) as b (b.key)}
            <div class="syn-buff">
              <div class="syn-buff-row">
                <div class="syn-buff-left">
                  {#if b.ownerName}
                    <OperatorAvatar name={b.ownerName} size="xs" />
                  {:else}
                    <Sparkles size={14} class="syn-ico--muted" />
                  {/if}
                  <span class="syn-buff-label">{b.label}</span>
                  {#if b.valueLabel}
                    <span class="syn-buff-val font-display-num">{b.valueLabel}</span>
                  {/if}
                </div>
                <span class="syn-buff-pct font-display-num">{b.uptimePct.toFixed(0)}%</span>
              </div>
              <div class="syn-track syn-track--sm">
                <div
                  class="syn-fill"
                  style={`width:${Math.max(3, b.uptimePct)}%;background:${b.element ? ELEMENT_COLORS[b.element] : "var(--ink-secondary)"};`}
                ></div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>

  <!-- Right Column -->
  <div class="syn-col syn-col--right">
    <section class="syn-card">
      <div class="syn-section-head">
        <div class="syn-title-row">
          <GitBranch size={15} class="syn-ico--sec" />
          <h2 class="syn-title">连携触发链路</h2>
        </div>
        <span class="syn-meta tabular-nums">共 {synergy.edges.length} 条触发链</span>
      </div>

      {#if synergy.edges.length === 0}
        <div class="syn-empty-dashed">
          当前排轴中未产生连携技触发链路，请检查下方干员触发条件
        </div>
      {:else}
        <div class="syn-edges">
          {#each synergy.edges as edge, idx (`${edge.fromSlot}-${edge.toSlot}-${idx}`)}
            <div class="syn-edge">
              <div class="syn-edge-flow">
                <span class="syn-op-inline">
                  <OperatorAvatar name={edge.fromName} size="xs" />
                  <span>{edge.fromName}</span>
                </span>
                <span class="syn-action-tag">{edge.sourceAction}</span>
                {#if edge.isSelfTrigger}
                  <Repeat size={13} class="syn-ico--ok" />
                {:else}
                  <ArrowRight size={13} class="syn-ico--muted" />
                {/if}
                <span class="syn-op-inline">
                  <OperatorAvatar name={edge.toName} size="xs" />
                  <span>{edge.toName}连携</span>
                </span>
                <span class="syn-edge-reason">{edge.reason}</span>
              </div>
              <span class="syn-edge-count font-display-num tabular-nums">×{edge.castCount}</span>
            </div>
          {/each}
        </div>
      {/if}

      {#if synergy.unmetTriggers.length > 0}
        <div class="syn-unmet">
          {#each synergy.unmetTriggers as u (`unmet-${u.slot}-${u.operatorName}`)}
            <div class={["syn-unmet-item", `kind-${u.kind}`]}>
              {#if u.kind === "reactive_hit"}
                <ShieldAlert size={14} class="syn-ico syn-ico--muted" />
              {:else}
                <AlertTriangle
                  size={14}
                  class={u.kind === "idle_slot" ? "syn-ico syn-ico--danger" : "syn-ico syn-ico--warn"}
                />
              {/if}
              <div class="syn-unmet-body">
                <span class="syn-unmet-op">{u.operatorName}</span>
                <span class={["syn-unmet-tag", u.kind === "idle_slot" && "is-danger"]}>
                  {u.kind === "idle_slot"
                    ? "全程未出手（挂机）"
                    : u.kind === "reactive_hit"
                      ? "受击/防反型连携"
                      : u.kind === "unused_prompt"
                        ? "窗口亮起未编入"
                        : "连携未触发"}
                </span>
                <div class="syn-unmet-reason">{u.reason}</div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="syn-card">
      <div class="syn-section-head">
        <h2 class="syn-title">队伍分工与连携条件</h2>
      </div>

      <div class="syn-loops">
        {#each synergy.operatorLoops as op (`loop-${op.slot}-${op.operatorName}`)}
          <div class="syn-loop-card">
            <div class="syn-loop-top">
              <div class="syn-loop-id">
                <span class="syn-slot-num font-display-num">0{op.slot + 1}</span>
                {#if onInspectOperator}
                  <button
                    type="button"
                    class="syn-op-btn"
                    title={`查看 ${op.operatorName} 能力详情`}
                    onclick={() => onInspectOperator(op.operatorName)}
                  >
                    <OperatorAvatar name={op.operatorName} size="xs" />
                    <span class="syn-op-name">{op.operatorName}</span>
                  </button>
                {:else}
                  <OperatorAvatar name={op.operatorName} size="xs" />
                  <span class="syn-op-name">{op.operatorName}</span>
                {/if}
                <span class="syn-chip">{op.roleLabel}</span>
                {#if op.comboStatus === "idle"}
                  <span class="syn-chip is-danger">未参战</span>
                {/if}
                {#if op.activeStance}
                  <span class="syn-chip is-auto">{op.activeStance}</span>
                {/if}
              </div>
              <span class="syn-casts font-display-num tabular-nums">
                战{op.battleCasts} / 连{op.comboCasts} / 终{op.ultCasts}
              </span>
            </div>

            <div class="syn-loop-rel">
              <span>
                触发来源：
                <strong>
                  {op.comboStatus === "idle"
                    ? "全程未出手"
                    : op.triggeredBy.length > 0
                      ? op.triggeredBy.join("、")
                      : op.comboStatus === "reactive_hit"
                        ? "敌方攻击"
                        : "无触发"}
                </strong>
              </span>
              <span>
                触发队友：
                <strong>
                  {op.triggersOthers.length > 0 ? op.triggersOthers.join("、") : "直伤/增益"}
                </strong>
              </span>
            </div>

            <p class="syn-loop-hint">{op.triggerHint}</p>
          </div>
        {/each}
      </div>
    </section>
  </div>
</div>

<style>
  .syn-grid {
    display: grid;
    grid-template-columns: 1fr;
    align-items: start;
    gap: 1rem;
  }
  @media (min-width: 1024px) {
    .syn-grid {
      grid-template-columns: repeat(12, minmax(0, 1fr));
    }
    .syn-col--left {
      grid-column: span 5 / span 5;
    }
    .syn-col--right {
      grid-column: span 7 / span 7;
    }
  }
  .syn-col {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    min-width: 0;
  }
  .syn-card {
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.875rem;
  }
  @media (min-width: 640px) {
    .syn-card {
      padding: 1rem;
    }
  }
  .syn-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.75rem;
  }
  .syn-head-copy {
    min-width: 0;
  }
  .syn-section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.625rem;
  }
  .syn-title-row {
    display: flex;
    align-items: center;
    gap: 0.375rem;
  }
  .syn-title {
    margin: 0;
    font-size: 0.875rem;
    font-weight: 700;
    color: var(--ink);
  }
  .syn-summary {
    margin: 0.25rem 0 0;
    font-size: 0.75rem;
    line-height: 1.5;
    color: var(--ink-secondary);
  }
  .syn-meta {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    white-space: nowrap;
  }
  .syn-score-box {
    display: flex;
    flex-shrink: 0;
    flex-direction: column;
    align-items: flex-end;
  }
  .syn-score-row {
    display: flex;
    align-items: baseline;
    gap: 0.125rem;
  }
  .syn-score {
    font-size: 1.875rem;
    line-height: 1;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .syn-score.tone-ok { color: var(--ok); }
  .syn-score.tone-accent { color: var(--ink); }
  .syn-score.tone-warn { color: var(--warn); }
  .syn-score.tone-danger { color: var(--danger); }
  .syn-score-max {
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink-muted);
  }
  .syn-verdict {
    margin-top: 0.25rem;
    display: inline-flex;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    padding: 0.125rem 0.375rem;
    font-size: 0.656rem;
    font-weight: 700;
  }
  .syn-verdict.tone-ok {
    border-color: color-mix(in srgb, var(--ok) 40%, transparent);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .syn-verdict.tone-accent {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .syn-verdict.tone-warn {
    border-color: color-mix(in srgb, var(--warn) 45%, transparent);
    background: var(--warn-bg);
    color: var(--warn);
  }
  .syn-verdict.tone-danger {
    border-color: color-mix(in srgb, var(--danger) 45%, transparent);
    background: var(--danger-bg);
    color: var(--danger);
  }
  .syn-dims {
    margin-top: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    font-size: 0.75rem;
  }
  .syn-dim {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .syn-dim-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .syn-dim-left {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }
  .syn-dim-label { font-weight: 600; color: var(--ink); }
  .syn-dim-note { font-size: 0.6875rem; color: var(--ink-muted); }
  .syn-dim-val { font-weight: 700; color: var(--ink); white-space: nowrap; }
  .syn-dim-max { font-weight: 400; color: var(--ink-muted); }
  .syn-track {
    height: 0.375rem;
    width: 100%;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface-subtle);
  }
  .syn-track--sm { height: 0.25rem; }
  .syn-fill {
    height: 100%;
    border-radius: 999px;
    transition: width 0.2s ease;
  }
  .syn-penalty {
    margin-top: 0.75rem;
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg);
    padding: 0.375rem 0.625rem;
    font-size: 0.6875rem;
    line-height: 1.4;
    color: var(--ink);
  }
  .syn-diags {
    margin-top: 0.875rem;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.75rem;
  }
  .syn-diag {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 70%, transparent);
    padding: 0.375rem 0.625rem;
    font-size: 0.75rem;
    color: var(--ink-secondary);
  }
  .syn-diag.sev-warn {
    border-color: color-mix(in srgb, var(--warn) 40%, transparent);
    background: var(--warn-bg);
    color: var(--ink);
  }
  .syn-diag.sev-ok {
    border-color: color-mix(in srgb, var(--ok) 35%, transparent);
    background: var(--ok-bg);
    color: var(--ink);
  }
  .syn-diag-body { min-width: 0; flex: 1; }
  .syn-diag-title { font-weight: 600; color: var(--ink); }
  .syn-diag-detail {
    margin-top: 0.125rem;
    font-size: 0.6875rem;
    line-height: 1.5;
    color: var(--ink-secondary);
  }
  .syn-empty-plain {
    padding: 1.25rem 0;
    text-align: center;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  .syn-empty-dashed {
    margin-top: 0.75rem;
    border-radius: 4px;
    border: 1px dashed var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 50%, transparent);
    padding: 1.25rem 0.75rem;
    text-align: center;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  .syn-buffs {
    margin-top: 0.625rem;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    font-size: 0.75rem;
  }
  .syn-buff { display: flex; flex-direction: column; gap: 0.25rem; }
  .syn-buff-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .syn-buff-left {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 0.375rem;
  }
  .syn-buff-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
    color: var(--ink);
  }
  .syn-buff-val {
    flex-shrink: 0;
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 0.0625rem 0.25rem;
    font-size: 0.656rem;
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .syn-buff-pct {
    flex-shrink: 0;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .syn-edges {
    margin-top: 0.625rem;
    display: flex;
    flex-direction: column;
  }
  .syn-edge {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.5rem 0;
    border-bottom: 1px solid var(--border-subtle);
    font-size: 0.75rem;
  }
  .syn-edge:last-child { border-bottom: 0; }
  .syn-edge-flow {
    display: flex;
    min-width: 0;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
  }
  .syn-op-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    font-weight: 700;
    color: var(--ink);
  }
  .syn-action-tag {
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 0.125rem 0.375rem;
    font-size: 0.656rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .syn-edge-reason { font-size: 0.6875rem; color: var(--ink-muted); }
  .syn-edge-count {
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    font-weight: 700;
    color: var(--ink);
  }
  .syn-unmet {
    margin-top: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.625rem;
  }
  .syn-unmet-item {
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
    background: var(--warn-bg);
    padding: 0.5rem 0.625rem;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .syn-unmet-item.kind-idle_slot {
    border-color: color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg);
  }
  .syn-unmet-item.kind-reactive_hit {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    color: var(--ink-secondary);
  }
  .syn-unmet-body { min-width: 0; flex: 1; }
  .syn-unmet-op { font-weight: 700; color: var(--ink); }
  .syn-unmet-tag {
    margin-left: 0.375rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .syn-unmet-tag.is-danger { color: var(--danger); }
  .syn-unmet-reason {
    margin-top: 0.125rem;
    font-size: 0.6875rem;
    line-height: 1.5;
    color: var(--ink-secondary);
  }
  .syn-loops {
    margin-top: 0.75rem;
    display: grid;
    grid-template-columns: 1fr;
    gap: 0.625rem;
  }
  @media (min-width: 640px) {
    .syn-loops {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .syn-loop-card {
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
    padding: 0.625rem;
    font-size: 0.75rem;
  }
  .syn-loop-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .syn-loop-id {
    display: flex;
    min-width: 0;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
  }
  .syn-slot-num {
    border-radius: 4px;
    background: var(--surface);
    padding: 0.0625rem 0.25rem;
    font-size: 0.625rem;
    font-weight: 700;
    color: var(--ink-muted);
  }
  .syn-op-btn {
    display: inline-flex;
    min-width: 0;
    align-items: center;
    gap: 0.375rem;
    border: 0;
    background: transparent;
    padding: 0;
    color: var(--ink);
  }
  .syn-op-btn:hover { text-decoration: underline; }
  .syn-op-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 700;
    color: var(--ink);
  }
  .syn-chip {
    flex-shrink: 0;
    border-radius: 4px;
    background: var(--surface);
    padding: 0.0625rem 0.25rem;
    font-size: 0.625rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .syn-chip.is-danger {
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg);
    font-weight: 700;
    color: var(--danger);
  }
  .syn-chip.is-auto {
    background: var(--auto-bg);
    color: var(--auto);
  }
  .syn-casts {
    flex-shrink: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    white-space: nowrap;
  }
  .syn-loop-rel {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.625rem;
    row-gap: 0.125rem;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .syn-loop-rel strong { font-weight: 600; color: var(--ink); }
  .syn-loop-hint {
    margin: 0;
    font-size: 0.6875rem;
    line-height: 1.4;
    color: var(--ink-muted);
  }
  :global(.syn-ico) { flex-shrink: 0; margin-top: 0.125rem; }
  :global(.syn-ico--danger) { color: var(--danger); }
  :global(.syn-ico--warn) { color: var(--warn); }
  :global(.syn-ico--ok) { color: var(--ok); flex-shrink: 0; }
  :global(.syn-ico--muted) { color: var(--ink-muted); flex-shrink: 0; }
  :global(.syn-ico--sec) { color: var(--ink-secondary); flex-shrink: 0; }
</style>
