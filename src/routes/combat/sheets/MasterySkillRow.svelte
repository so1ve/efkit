<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { SkillMasteryEntryReport } from "#lib/domains/combat/api.gen";
  import type { CombatCatalogOperator } from "#lib/domains/combat/catalog";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { MASTERY_TIER_SHORT_LABELS, SKILL_SLOT_LABELS } from "#lib/i18n/combat-core";
  import { formatSkillMasteryNote } from "#lib/i18n/combat-reports";
  import { EMPTY_CELL, formatSkillLevel } from "#lib/utils/format";

  let {
    skill,
    operator,
    currentLevel,
    maxSkillGain,
    variant = "row",
    onUpgradeM3,
  }: {
    skill: SkillMasteryEntryReport;
    operator?: CombatCatalogOperator;
    currentLevel: number;
    maxSkillGain: number;
    variant?: "row" | "card";
    onUpgradeM3: () => void;
  } = $props();

  const iconPath = $derived(operator ? operator.skills[skill.skillSlot].icon : "");
  const iconPic = $derived(getSkillPicture(iconPath));
  const slotLabel = $derived(SKILL_SLOT_LABELS[skill.skillSlot]);
  const skillName = $derived(operator ? operator.skills[skill.skillSlot].name : slotLabel);
  const tierLabel = $derived(MASTERY_TIER_SHORT_LABELS[skill.tier]);
  const highlightNote = $derived(formatSkillMasteryNote(skill));
  const barWidth = $derived(
    skill.teamDpsGainPct > 0.02
      ? clamp((skill.teamDpsGainPct / Math.max(1, maxSkillGain)) * 100, 5, 100)
      : 0,
  );
  const usageText = $derived(
    skill.casts === 0 ? "未施放" : skill.skillSlot === "attack" ? `${skill.casts} 套` : `${skill.casts} 次`,
  );
</script>

{#if variant === "card"}
  <div class="ef-subcard">
    <div class="msr-top">
      <div class="msr-id">
        <span class={["msr-ring", `slot-${skill.skillSlot}`]}>
          {#if iconPic}<EnhancedImg picture={iconPic} alt="" class="msr-ic" />{/if}
        </span>
        <div>
          <strong>{skillName}</strong>
          <span class="msr-meta">{slotLabel} / {usageText}</span>
        </div>
      </div>
      {#if currentLevel >= 12}
        <span class="msr-m3">专三</span>
      {:else}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
          {formatSkillLevel(currentLevel)} -&gt; 专三
        </button>
      {/if}
    </div>
    {#if highlightNote}
      <div class="msr-note">{tierLabel}: {highlightNote}</div>
    {/if}
    <div class="msr-bar-row">
      <div class="msr-track">
        {#if barWidth > 0}
          <div class={["msr-fill", skill.rank === 1 && "is-top"]} style:width="{barWidth}%"></div>
        {/if}
      </div>
      <span class="msr-val font-display-num">
        全队 {skill.teamDpsGainPct > 0.02 ? `+${skill.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
      </span>
    </div>
  </div>
{:else}
  <tr>
    <td>
      <div class="msr-id">
        <span class={["msr-ring", `slot-${skill.skillSlot}`]}>
          {#if iconPic}<EnhancedImg picture={iconPic} alt="" class="msr-ic" />{/if}
        </span>
        <div>
          <strong>{skillName}</strong>
          <span class="msr-meta">{slotLabel}</span>
        </div>
      </div>
    </td>
    <td class="nowrap">
      <span class={["msr-tier", `t-${skill.rank}`]}>{tierLabel}</span>
    </td>
    <td class="is-num msr-sec">{usageText}</td>
    <td class="msr-note-d">{highlightNote || EMPTY_CELL}</td>
    <td class="is-num msr-semi">{skill.personalGainPct > 0.04 ? `+${skill.personalGainPct.toFixed(1)}%` : EMPTY_CELL}</td>
    <td>
      <div class="msr-bar-row is-desk">
        <div class="msr-track">
          {#if barWidth > 0}
            <div class={["msr-fill", skill.rank === 1 && "is-top"]} style:width="{barWidth}%"></div>
          {/if}
        </div>
        <span class="msr-val-d font-display-num">
          {skill.teamDpsGainPct > 0.02 ? `+${skill.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
        </span>
      </div>
    </td>
    <td class="is-num nowrap">
      {#if currentLevel >= 12}
        <span class="msr-m3">专三</span>
      {:else}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
          <span>{formatSkillLevel(currentLevel)}</span>
          <span class="msr-muted">-&gt;</span>
          <span>专三</span>
        </button>
      {/if}
    </td>
  </tr>
{/if}

<style>
  .msr-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .msr-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .msr-ring { display: inline-flex; height: 1.5rem; width: 1.5rem; flex-shrink: 0; align-items: center; justify-content: center; border-radius: 999px; border: 2px solid var(--skill-attack-border); background: var(--skill-attack-bg); }
  .msr-ring.slot-battle { border-color: var(--skill-battle-border); background: var(--skill-battle-bg); }
  .msr-ring.slot-combo { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); }
  .msr-ring.slot-ultimate { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); }
  .msr-ring :global(.msr-ic) { height: 0.875rem; width: 0.875rem; object-fit: contain; pointer-events: none; }
  .msr-meta { margin-left: 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .msr-note { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-note-d { font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-m3 { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .msr-muted { color: var(--ink-muted); }
  .msr-sec { color: var(--ink-secondary); }
  .msr-semi { font-weight: 600; color: var(--ink); }
  .msr-bar-row { margin-top: 0.375rem; display: flex; align-items: center; gap: 0.5rem; }
  .msr-bar-row.is-desk { margin-top: 0; }
  .msr-track { height: 0.5rem; flex: 1; overflow: hidden; border-radius: 999px; background: var(--surface-subtle); }
  .msr-fill { height: 100%; border-radius: 999px; background: var(--cat-op); }
  .msr-fill.is-top { background: var(--accent-bright); }
  .msr-val { font-size: 0.75rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
  .msr-val-d { width: 2.75rem; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .msr-tier { display: inline-flex; align-items: center; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); padding: 0.125rem 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .msr-tier.t-1 { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .msr-tier.t-2 { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 600; color: var(--auto); }
  .msr-tier.t-3 { border-color: var(--border); background: var(--surface-subtle); font-weight: 500; color: var(--ink-secondary); }
  .nowrap { white-space: nowrap; }
</style>
