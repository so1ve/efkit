<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { CueInstructionReport } from "#lib/domains/combat/api.gen";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { formatSpBars } from "#lib/i18n/combat-core";
  import {
    formatHealthShield,
    formatSpDeltaNote,
  } from "#lib/i18n/combat-timeline";
  import { formatWan } from "#lib/utils/format";
  import { spSegmentFillPct } from "./step-inspector-helpers";

  let {
    cue,
    squad,
  }: {
    cue: CueInstructionReport;
    squad: readonly ResolvedSlotLoadout[];
  } = $props();

  const spDeltaText = $derived(
    formatSpDeltaNote(cue.spBefore, cue.spAfter, Boolean(cue.blockedReason)),
  );
  const spDeltaTone = $derived.by(() => {
    if (cue.blockedReason) return "neutral";
    const diff = cue.spAfter - cue.spBefore;
    if (diff >= 1) return "gain";
    if (diff <= -1) return "spend";
    return "neutral";
  });
  const damageSplits = $derived.by(() => {
    if (cue.totalDamage <= 0) return [];
    const items: Array<{ label: string; value: number; tone: string }> = [];
    if (cue.directDamage > 0) items.push({ label: "直伤", value: cue.directDamage, tone: "direct" });
    if (cue.reactionDamage > 0) items.push({ label: "反应", value: cue.reactionDamage, tone: "react" });
    if (cue.followUpDamage > 0) items.push({ label: "追击", value: cue.followUpDamage, tone: "follow" });
    return items.length > 1 ? items : [];
  });
</script>

<div class="csi-kpis tabular-nums">
  <div class={["csi-kpi", cue.totalDamage > 0 && "is-hero"]}>
    <span class="csi-kpi-lbl">本步伤害</span>
    {#if cue.totalDamage > 0}
      <strong class="csi-kpi-val is-dmg font-display-num">{formatWan(cue.totalDamage)}</strong>
      {#if damageSplits.length > 0}
        <div class="csi-kpi-sub-chips">
          {#each damageSplits as sp (sp.label)}
            <span class={["csi-split-chip", `is-${sp.tone}`]}>
              {sp.label} <b>{formatWan(sp.value)}</b>
            </span>
          {/each}
        </div>
      {/if}
    {:else}
      <strong class="csi-kpi-val is-dim">无直接伤害</strong>
      <span class="csi-kpi-sub">{cue.action === "hold" ? "驻场平A等待" : "功能 / 增益步"}</span>
    {/if}
  </div>

  <div class="csi-kpi">
    <span class="csi-kpi-lbl">停表时间</span>
    <div class="csi-kpi-line">
      <strong class="csi-kpi-val font-display-num">{(cue.pressCombatMs / 1000).toFixed(2)}s</strong>
      {#if cue.cinematicMs > 0}
        <span class="csi-mini-tag is-warn">时停 +{(cue.cinematicMs / 1000).toFixed(2)}s</span>
      {/if}
    </div>
    <span class="csi-kpi-sub">
      实机 {(cue.pressElapsedMs / 1000).toFixed(2)}–{(cue.releaseElapsedMs / 1000).toFixed(2)}s
    </span>
  </div>

  <div class="csi-kpi">
    <div class="csi-kpi-head">
      <span class="csi-kpi-lbl">队伍技力</span>
      {#if spDeltaText}
        <span class={["csi-mini-tag", spDeltaTone === "gain" && "is-ok", spDeltaTone === "spend" && "is-muted"]}>
          {spDeltaText}
        </span>
      {/if}
    </div>
    <strong class="csi-kpi-val font-display-num">
      {formatSpBars(cue.spBefore)}
      <span class="csi-arrow">→</span>
      {formatSpBars(cue.spAfter)}
    </strong>
    <div class="csi-sp-gauge" aria-hidden="true">
      {#each [0, 1, 2] as seg (seg)}
        <span class="csi-sp-seg">
          <span class="csi-sp-fill" style:width="{spSegmentFillPct(cue.spAfter, seg)}%"></span>
        </span>
      {/each}
    </div>
  </div>

  <div class="csi-kpi csi-kpi--ult">
    <span class="csi-kpi-lbl">全队能量</span>
    <div class="csi-ult-grid">
      {#each squad as s, idx (idx)}
        {const pct = $derived(Math.round(cue.ultPctAfter[idx] ?? 0))}
        {const ready = $derived(pct >= 100)}
        {const health = $derived(cue.squadHealthShields?.[idx] ? formatHealthShield(cue.squadHealthShields[idx]) : "")}
        <div class={["csi-ult-slot", ready && "is-ready"]}>
          <div class="csi-ult-top">
            <OperatorAvatar name={s.operatorId} size="xs" />
            <span class="csi-ult-pct font-display-num">{pct}%</span>
          </div>
          <div class="csi-ult-bar" aria-hidden="true">
            <span class="csi-ult-fill" style:width="{Math.min(100, pct)}%"></span>
          </div>
          {#if health}
            <span class="csi-ult-hp">{health}</span>
          {/if}
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .csi-kpis {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.5rem;
  }
  @media (min-width: 960px) {
    .csi-kpis {
      grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 0.95fr) minmax(0, 1.45fr);
    }
  }
  .csi-kpi {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 0.25rem;
    border-radius: 6px;
    border: 1px solid var(--border-subtle);
    background: var(--surface-raised);
    padding: 0.5rem 0.65rem;
    min-width: 0;
  }
  .csi-kpi.is-hero {
    border-color: color-mix(in srgb, var(--accent) 38%, var(--border-subtle));
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent-bg) 55%, var(--surface-raised)),
      var(--surface-raised) 65%
    );
  }
  .csi-kpi-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.3rem;
  }
  .csi-kpi-lbl {
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-kpi-line {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.35rem;
  }
  .csi-kpi-val {
    font-size: 1.15rem;
    font-weight: 800;
    line-height: 1.15;
    color: var(--ink);
  }
  .csi-kpi-val.is-dmg {
    font-size: 1.35rem;
    color: var(--accent-text);
  }
  .csi-kpi-val.is-dim {
    font-size: 0.9rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .csi-arrow {
    font-family: var(--font-sans);
    font-size: 0.85rem;
    font-weight: 500;
    color: var(--ink-muted);
    margin-inline: 1px;
  }
  .csi-kpi-sub {
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .csi-kpi-sub-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  .csi-split-chip {
    font-size: 0.656rem;
    color: var(--ink-muted);
    background: var(--surface-subtle);
    border-radius: 3px;
    padding: 1px 5px;
  }
  .csi-split-chip b {
    font-weight: 700;
    color: var(--ink-secondary);
  }
  .csi-split-chip.is-react b {
    color: var(--warn);
  }
  .csi-mini-tag {
    border-radius: 3px;
    padding: 1px 5px;
    font-size: 0.625rem;
    font-weight: 700;
    background: var(--surface-subtle);
    color: var(--ink-secondary);
  }
  .csi-mini-tag.is-warn {
    background: var(--warn-bg);
    color: var(--warn);
  }
  .csi-mini-tag.is-ok {
    background: var(--ok-bg);
    color: var(--ok);
  }
  .csi-mini-tag.is-muted {
    color: var(--ink-muted);
  }
  .csi-sp-gauge {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 3px;
    margin-top: 2px;
  }
  .csi-sp-seg {
    height: 4px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
  }
  .csi-sp-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--accent);
  }
  .csi-ult-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.3rem;
  }
  @media (min-width: 640px) {
    .csi-ult-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 0.35rem;
    }
  }
  .csi-ult-slot {
    display: flex;
    flex-direction: column;
    gap: 3px;
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 3px 5px 4px;
    min-width: 0;
  }
  .csi-ult-slot.is-ready {
    background: color-mix(in srgb, var(--accent-bg) 65%, var(--surface-subtle));
    outline: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .csi-ult-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 2px;
  }
  .csi-ult-pct {
    font-size: 0.78rem;
    font-weight: 800;
    color: var(--ink);
  }
  .csi-ult-slot.is-ready .csi-ult-pct {
    color: var(--accent-text);
  }
  .csi-ult-bar {
    height: 3px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
  }
  .csi-ult-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--auto);
  }
  .csi-ult-slot.is-ready .csi-ult-fill {
    background: var(--accent);
  }
  .csi-ult-hp {
    font-size: 0.5625rem;
    color: var(--ink-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
