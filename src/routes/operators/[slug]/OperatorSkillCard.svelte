<script lang="ts">
  import type { Snippet } from "svelte";
  import { ChevronDown, ChevronUp, Zap } from "@lucide/svelte";
  import {
    formatSpBars,
    stripTriggerSentenceFromDesc,
  } from "#lib/domains/combat/catalog";
  import type { SkillSlotKey } from "#lib/domains/combat/api.gen";
  import type { AtlasSkillEntry } from "#lib/domains/operators/atlas";
  import { formatSkillLevel } from "#lib/domains/planner/constants";
  import { SKILL_SLOT_FULL_LABELS } from "#lib/i18n/combat-core";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";

  let {
    slotKey,
    children,
    embedded,
    skill,
    skillLevel,
    defaultTriggerRule,
  }: {
    slotKey: SkillSlotKey;
    children: Snippet;
    embedded: boolean;
    skill: AtlasSkillEntry;
    skillLevel: number;
    defaultTriggerRule: string;
  } = $props();

  let formKey = $state("0");
  let showCompareTable = $state(false);

  function splitParagraphs(text: string): string[] {
    return text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  }

  const dualForms = $derived(skill.dualForms ?? []);
  const formTabs = $derived<TabItem<string>[]>(
    dualForms.map((df, idx) => ({ value: String(idx), label: df.name })),
  );
  const activeDual = $derived(dualForms[Number(formKey)]);
  const showCooldown = $derived(skill.cd > 0 && (!embedded || slotKey !== "combo"));
  const activeRawDesc = $derived(activeDual?.desc ?? skill.desc);
  const activeTriggerRule = $derived.by(() => {
    if (slotKey !== "combo") return null;
    if (activeDual) {
      const firstLine = splitParagraphs(activeDual.desc)[0] ?? "";
      if (firstLine.includes("发动")) return firstLine;
    }
    return (defaultTriggerRule || skill.triggerHint || "").trim() || null;
  });
  const effectParagraphs = $derived(
    splitParagraphs(
      activeTriggerRule
        ? stripTriggerSentenceFromDesc(activeRawDesc, activeTriggerRule)
        : activeRawDesc,
    ),
  );

  const rows = $derived(skill.subSkills.flatMap((sub) => sub.subDescs ?? []));
  const visibleSummaryRows = $derived(rows.slice(0, 6));
  const hasScalingRows = $derived(rows.some(({ values }) => values.some((value) => value !== values[0])));
  const comparisonLevels = $derived([...new Set([1, 9, 12, skillLevel])].sort((a, b) => a - b));
</script>

<article class="sk-card">
  {#if !embedded || dualForms.length || showCooldown}
    <div class="sk-head">
      {#if !embedded}
        {@render children()}
        <h3 class="ef-sec-title">{skill.name}</h3>
        <span class="ef-badge">{SKILL_SLOT_FULL_LABELS[slotKey]}</span>
        {#if skill.spCost > 0}
          <span class="ef-badge">{t.cost} {formatSpBars(skill.spCost)}</span>
        {/if}
        {#if skill.ultCost > 0}
          <span class="ef-badge ef-badge--accent">{t.energy} {skill.ultCost}</span>
        {/if}
      {/if}
      {#if showCooldown}
        <span class="ef-badge">{t.cooldown} {skill.cd}s</span>
      {/if}
      {#if dualForms.length > 0}
        <TabsBar
          bind:value={formKey}
          items={formTabs}
          variant="segment"
          size="sm"
          ariaLabel="{skill.name} {t.forms}"
        />
      {/if}
    </div>
  {/if}

  {#if activeTriggerRule}
    <div class="ef-banner ef-banner--ok sk-trigger">
      <span class="sk-trigger-badge"><Zap size={12} />{t.trigger}</span>
      <p>{activeTriggerRule}</p>
    </div>
  {/if}

  <div class="sk-effect">
    {#each effectParagraphs as line}
      {const parts = $derived(line.match(/^([^：:\n]{2,12}[：:])\s*(.*)$/))}
      <p class={{ prefix: parts?.[2] === "" }}>
        {#if parts}<strong>{parts[1]}</strong>{parts[2]}{:else}{line}{/if}
      </p>
    {/each}
  </div>

  {#if rows.length > 0}
    <div class="sk-nums">
      <div class="sk-nums-head">
        <span>{t.currentValues}（{formatSkillLevel(skillLevel)}）</span>
        {#if hasScalingRows || rows.length > visibleSummaryRows.length}
          <button type="button" class="ef-btn ef-btn--sm" aria-expanded={showCompareTable} onclick={() => (showCompareTable = !showCompareTable)}>
            <span>{showCompareTable ? t.hideMultipliers : `${t.showMultipliers} (${rows.length})`}</span>
            {#if showCompareTable}<ChevronUp size={12} />{:else}<ChevronDown size={12} />{/if}
          </button>
        {/if}
      </div>

      {#if showCompareTable}
        <ScrollArea axis="x" class="sk-table-wrap">
          <table class="ef-table ef-table--compact sk-table tabular-nums">
            <thead>
              <tr>
                <th>{t.item}</th>
                {#each comparisonLevels as level (level)}
                  <th class={{ "is-cur": level === skillLevel }}>{formatSkillLevel(level)}</th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each rows as row}
                <tr>
                  <td class="sk-td-label">{row.label}</td>
                  {#each comparisonLevels as level (level)}
                    <td class={{ "is-cur": level === skillLevel }}>{row.values[level - 1] ?? row.values[0]}</td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </ScrollArea>
      {:else}
        <div class="sk-sum-grid">
          {#each visibleSummaryRows as row}
            <div class="sk-sum-cell tabular-nums">
              <span>{row.label}</span>
              <strong class="font-display-num">{row.values[skillLevel - 1] ?? row.values[0]}</strong>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .sk-card { display: flex; flex-direction: column; gap: 0.875rem; }
  .sk-head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
  .sk-trigger { padding: 0.625rem 0.75rem; }
  .sk-trigger-badge {
    display: inline-flex; align-items: center; gap: 0.25rem; flex-shrink: 0;
    font-weight: 700; color: var(--ok);
  }
  .sk-trigger p, .sk-effect p { margin: 0; }
  .sk-effect {
    display: flex; flex-direction: column; gap: 0.625rem;
    font-size: 0.875rem; line-height: 1.75; color: var(--ink-secondary);
  }
  .sk-effect strong { color: var(--ink); font-weight: 700; }
  .sk-effect .prefix:not(:last-child) { margin-bottom: -0.375rem; }
  .sk-nums { padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); }
  .sk-nums-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; margin-bottom: 0.5rem; font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary);
  }
  :global(.sk-table-wrap) { border-radius: var(--radius-sm); border: 1px solid var(--border-subtle); }
  .sk-table { min-width: 300px; }
  .sk-table th, .sk-table td { text-align: right; white-space: nowrap; }
  .sk-table th:first-child { text-align: left; }
  .sk-table td { color: var(--ink-muted); }
  .sk-table td.sk-td-label { text-align: left; white-space: normal; color: var(--ink-secondary); }
  .sk-table .is-cur { color: var(--ink); font-weight: 700; background: var(--accent-bg); }
  .sk-sum-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem 0.75rem; }
  .sk-sum-cell {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.5rem 0.625rem; border-radius: var(--radius-sm); background: var(--surface-subtle);
    font-size: 0.75rem; color: var(--ink-secondary);
  }
  .sk-sum-cell strong { flex-shrink: 0; color: var(--ink); font-size: 0.9375rem; }
  @media (max-width: 479px) {
    .sk-sum-grid { grid-template-columns: minmax(0, 1fr); }
    .sk-effect { font-size: 0.8125rem; }
    .sk-trigger { flex-direction: column; gap: 0.25rem; }
  }
</style>
