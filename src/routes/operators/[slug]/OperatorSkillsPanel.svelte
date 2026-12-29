<script lang="ts">
  import { ChevronsDownUp, ChevronsUpDown } from "@lucide/svelte";
  import { Tabs } from "bits-ui";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import type { SkillSlotKey } from "#lib/domains/combat/api.gen";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import {
    formatSpBars,
    SKILL_SLOT_FULL_LABELS,
    SKILL_SLOT_INDEX,
    SKILL_SLOT_LABELS,
  } from "#lib/i18n/combat-core";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { formatSkillLevel } from "#lib/utils/format";
  import OperatorSkillCard from "./OperatorSkillCard.svelte";

  let { entry, rosterEntry }: { entry: OperatorAtlasEntry; rosterEntry?: OperatorProfileEntry } = $props();

  const slots = ["battle", "combo", "ultimate", "attack"] as const;
  const levels = [1, 6, 9, 10, 11, 12].map((value) => ({ value, label: formatSkillLevel(value) }));
  let expanded = $state(false);
  let selected = $state("battle");
  let preview = $state<number | "roster" | null>(null);
  const effectivePreview = $derived(preview ?? (rosterEntry?.owned ? "roster" : 12));
  const level = $derived(
    effectivePreview === "roster"
      ? (rosterEntry?.owned ? rosterEntry.skills : 12)
      : effectivePreview,
  );
  const synced = $derived(Array.isArray(level));
  const skills = $derived(entry.op.skills);
</script>

{#snippet icon(slot: SkillSlotKey)}
  <span class="ring {slot}">
    <EnhancedImg picture={getSkillPicture(skills[slot].icon)} alt="" class="skill-icon" />
  </span>
{/snippet}

{#snippet detail(slot: SkillSlotKey)}
  <OperatorSkillCard
    slotKey={slot}
    skill={skills[slot]}
    skillLevel={typeof level === "number" ? level : level[SKILL_SLOT_INDEX[slot]]}
    defaultTriggerRule={entry.comboTriggerRule}
    embedded={!expanded}
  >
    {@render icon(slot)}
  </OperatorSkillCard>
{/snippet}

<section class="ef-panel skills" data-tour="atlas-skills">
  <header>
    <h2 class="ef-sec-title">{t.skills}</h2>
    <div class="levels">
      <SegmentedControl
        value={typeof level === "number" ? level : "roster"}
        options={levels}
        ariaLabel={t.previewLevel}
        onchange={(value) => (preview = value)}
      />
    </div>
    {#if rosterEntry?.owned}
      <button
        type="button"
        class={["ef-btn ef-btn--sm", synced && "ef-btn--dark"]}
        aria-pressed={synced}
        onclick={() => (preview = "roster")}
      >{t.syncBuild}</button>
    {/if}
    <button
      type="button"
      class="ef-btn ef-btn--sm"
      aria-expanded={expanded}
      onclick={() => (expanded = !expanded)}
    >
      {#if expanded}
        <ChevronsDownUp size={14} />{t.focus}
      {:else}
        <ChevronsUpDown size={14} />{t.expand}
      {/if}
    </button>
  </header>

  {#if expanded}
    {#each slots as slot (slot)}
      <div class="skill-row">{@render detail(slot)}</div>
    {/each}
  {:else}
    <Tabs.Root bind:value={selected}>
      <Tabs.List class="skill-tabs" aria-label={t.skills}>
        {#each slots as slot (slot)}
          {const skill = $derived(skills[slot])}
          <Tabs.Trigger value={slot} class="skill-tab">
            {@render icon(slot)}
            <span class="identity">
              <strong>{skill.name}</strong>
              <span class="meta tabular-nums">
                {#if slot === "attack"}
                  {SKILL_SLOT_LABELS[slot]}
                {:else}
                  <span>{SKILL_SLOT_FULL_LABELS[slot]}</span>
                  {#if slot === "battle"}
                    {t.cost} {formatSpBars(skill.spCost)}
                  {:else if slot === "combo"}
                    {t.cooldown} {skill.cd}s
                  {:else}
                    {t.energy} {skill.ultCost}
                  {/if}
                {/if}
              </span>
            </span>
          </Tabs.Trigger>
        {/each}
      </Tabs.List>
      {#each slots as slot (slot)}
        <Tabs.Content value={slot} class="skill-content">
          {#if selected === slot}
            {@render detail(slot)}
          {/if}
        </Tabs.Content>
      {/each}
    </Tabs.Root>
  {/if}
</section>

<style>
  .skills {
    --inset: 1.125rem;
    min-width: 0; border-top: 2px solid var(--accent); box-shadow: var(--shadow-xs);
    container-type: inline-size;
  }
  header { display: flex; align-items: center; flex-wrap: wrap; gap: 0.5rem; padding: 0.875rem var(--inset); }
  h2 { font-size: 1rem; margin-right: auto; }
  .levels { min-width: 0; display: flex; }
  .skills :global(.skill-tabs) {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.375rem; padding: 0 var(--inset);
  }
  .skills :global(.skill-tab) {
    display: flex; align-items: center; gap: 0.5rem; padding: 0.75rem 0.5rem;
    background: var(--surface-subtle); color: var(--ink-secondary);
    border: 0; border-radius: var(--radius-sm); text-align: left;
    transition: background-color 0.14s ease, color 0.14s ease;
  }
  .skills :global(.skill-tab:hover) { background: var(--border-subtle); color: var(--ink); }
  .skills :global(.skill-tab[data-state="active"]) {
    background: var(--accent-bg); color: var(--ink); box-shadow: inset 0 -2px var(--accent);
  }
  .ring {
    display: inline-grid; place-items: center; width: 2.25rem; height: 2.25rem;
    flex-shrink: 0; border-radius: 50%; border: 2px solid;
  }
  .battle { border-color: var(--skill-battle-border); background: var(--skill-battle-bg); }
  .combo { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); }
  .ultimate { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); }
  .attack { border-color: var(--skill-attack-border); background: var(--skill-attack-bg); }
  .ring :global(.skill-icon) { width: 1.5rem; height: 1.5rem; object-fit: contain; }
  .identity { display: grid; gap: 0.1875rem; font-size: 0.8125rem; min-width: 0; overflow-wrap: anywhere; }
  .meta { display: flex; align-items: center; gap: 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); white-space: nowrap; }
  .meta span { border-right: 1px solid var(--border-strong); padding-right: 0.375rem; }
  :global(.skill-tab[data-state="active"]) .meta { color: var(--ink-secondary); }
  .skill-row, .skills :global(.skill-content) { padding: 1.125rem var(--inset); }
  .skill-row { border-top: 1px solid var(--border); }
  .skills :global(.skill-content:focus-visible) { outline: 2px solid var(--accent); outline-offset: -3px; }
  @container (max-width: 40rem) {
    .meta { gap: 0.25rem; flex-wrap: wrap; font-size: 0.625rem; }
    .meta span { padding-right: 0.25rem; }
    .skills :global(.skill-tab) { gap: 0.375rem; padding: 0.625rem 0.375rem; }
    .ring { width: 2rem; height: 2rem; }
  }
  @container (max-width: 32rem) {
    .skills :global(.skill-tabs) { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .levels { order: 1; width: 100%; }
    .levels :global(.seg-root) { width: 100%; }
    .levels :global(.seg-item) { flex: 1; padding: 0 0.25rem; }
    header { padding-block: 0.75rem; }
  }
  @media (max-width: 639px) { .skills { --inset: 0.75rem; } }
</style>
