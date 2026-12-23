<script lang="ts">
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { AtlasOperator } from "#lib/domains/operators/atlas";
  import { atlasText as t } from "#lib/i18n/operator-atlas";

  let { op }: { op: AtlasOperator } = $props();
  let tier = $state<0 | 1>(1);
</script>

<aside class="ef-panel traits">
  <section>
    <header>
      <h2 class="ef-sec-title">{t.talents}</h2>
      <SegmentedControl
        value={tier}
        ariaLabel={t.talentLevel}
        options={[{ value: 0, label: t.level1 }, { value: 1, label: t.level2 }]}
        onchange={(value) => (tier = value)}
      />
    </header>
    {#each op.talents as tiers, index (index)}
      {const talent = $derived(tiers[tier] ?? tiers[0])}
      {#if talent}
        <div class="entry">
          <h3>
            <span class="rank">{t.talent} {index + 1}</span>
            {talent.name}
            <span class="ef-sec-meta tabular-nums">E{talent.breakStage}{t.unlock}</span>
          </h3>
          <p>{talent.desc}</p>
        </div>
      {/if}
    {/each}
  </section>

  <section>
    <h2 class="ef-sec-title">{t.potentials}</h2>
    {#each op.potentials as potential (potential.level)}
      {const energy = $derived(potential.ultCostMult ?? 1)}
      {const cooldown = $derived(potential.comboCdDelta ?? 0)}
      {const reducesCost = $derived(energy < 0.999)}
      {const changesCooldown = $derived(Math.abs(cooldown) > 0.01)}
      <div class={["entry", (reducesCost || changesCooldown) && "breakpoint"]}>
        <h3>
          <span class="rank">{potential.level}{t.potential}</span>
          {potential.name}
          {#if reducesCost}
            <span class="ef-badge ef-badge--accent">{t.energy} ×{energy.toFixed(2)}</span>
          {/if}
          {#if changesCooldown}
            <span class="ef-badge ef-badge--accent">
              {t.comboCooldown} {cooldown > 0 ? "+" : ""}{cooldown}s
            </span>
          {/if}
        </h3>
        <p>{potential.desc}</p>
      </div>
    {/each}
  </section>
</aside>

<style>
  .traits { --inset: 1rem; background: var(--surface-raised); }
  section { padding: 0.875rem var(--inset) 0.25rem; }
  section + section { border-top: 1px solid var(--border); }
  header, h3 { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .entry { position: relative; padding: 0.625rem 0; }
  .entry + .entry { border-top: 1px solid var(--border-subtle); }
  h3 { flex-wrap: wrap; justify-content: flex-start; margin: 0; font-size: 0.8125rem; }
  .rank { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .ef-sec-meta { margin-left: auto; font-weight: 400; }
  .ef-badge { margin-left: auto; }
  p { margin: 0.25rem 0 0; white-space: pre-line; font-size: 0.75rem; line-height: 1.6; color: var(--ink-secondary); }
  .breakpoint::before {
    content: ""; position: absolute; inset: 0.625rem auto 0.625rem calc(-1 * var(--inset));
    width: 2px; background: var(--accent);
  }
  @media (max-width: 639px) { .traits { --inset: 0.75rem; } }
</style>
