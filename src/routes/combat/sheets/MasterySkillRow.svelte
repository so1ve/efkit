<script lang="ts">
  import type { SkillMasteryEntryReport } from "#lib/domains/combat/api.gen";
  import type { CombatCatalogOperator } from "#lib/domains/combat/catalog";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { MASTERY_TIER_SHORT_LABELS, SKILL_SLOT_LABELS } from "#lib/i18n/combat-core";
  import { formatSkillMasteryNote } from "#lib/i18n/combat-reports";
  import { EMPTY_CELL, formatSkillLevel } from "#lib/utils/format";
  import SkillIconRing from "../SkillIconRing.svelte";
  import DeltaBarCell from "./DeltaBarCell.svelte";

  let {
    skill,
    operator,
    currentLevel,
    isPlannedM3 = false,
    maxSkillGain,
    variant = "row",
    onUpgradeM3,
    onSetPlannerGoal,
  }: {
    skill: SkillMasteryEntryReport;
    operator?: CombatCatalogOperator;
    currentLevel: number;
    isPlannedM3?: boolean;
    maxSkillGain: number;
    variant?: "row" | "card";
    onUpgradeM3: () => void;
    onSetPlannerGoal?: () => void;
  } = $props();

  const iconPath = $derived(operator ? operator.skills[skill.skillSlot].icon : "");
  const iconPic = $derived(getSkillPicture(iconPath));
  const slotLabel = $derived(SKILL_SLOT_LABELS[skill.skillSlot]);
  const skillName = $derived(operator ? operator.skills[skill.skillSlot].name : slotLabel);
  const tierLabel = $derived(MASTERY_TIER_SHORT_LABELS[skill.tier]);
  const highlightNote = $derived(formatSkillMasteryNote(skill));
  const gainText = $derived(
    skill.teamDpsGainPct > 0.02 ? `+${skill.teamDpsGainPct.toFixed(1)}%` : "0.0%",
  );
  const usageText = $derived(
    skill.casts === 0 ? "未施放" : skill.skillSlot === "attack" ? `${skill.casts} 套` : `${skill.casts} 次`,
  );
</script>

{#if variant === "card"}
  <div class="ef-subcard">
    <div class="msr-top">
      <div class="msr-id">
        <SkillIconRing slot={skill.skillSlot} picture={iconPic} size="sm" />
        <div>
          <strong>{skillName}</strong>
          <span class="msr-meta">{slotLabel} / {usageText}</span>
        </div>
      </div>
      <div class="msr-acts">
        {#if currentLevel >= 12}
          <span class="msr-m3">专三</span>
        {:else}
          <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
            {formatSkillLevel(currentLevel)} → 专三
          </button>
          {#if onSetPlannerGoal}
            {#if isPlannedM3}
              <span class="ef-badge ef-badge--ok">已设目标</span>
            {:else}
              <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost" onclick={onSetPlannerGoal}>
                设为目标
              </button>
            {/if}
          {/if}
        {/if}
      </div>
    </div>
    {#if highlightNote}
      <div class="msr-note">{tierLabel}: {highlightNote}</div>
    {/if}
    <div class="msr-bar-card">
      <DeltaBarCell
        pct={skill.teamDpsGainPct}
        maxBar={maxSkillGain}
        allowZero
        size="sm"
        tone={skill.rank === 1 ? "accent" : "default"}
        label="全队 {gainText}"
      />
    </div>
  </div>
{:else}
  <tr>
    <td>
      <div class="msr-id">
        <SkillIconRing slot={skill.skillSlot} picture={iconPic} size="sm" />
        <div>
          <strong>{skillName}</strong>
          <span class="msr-meta">{slotLabel}</span>
        </div>
      </div>
    </td>
    <td class="nowrap">
      <span
        class={[
          "ef-badge",
          skill.rank === 1 && "ef-badge--accent",
          skill.rank === 2 && "ef-badge--auto",
        ]}
      >{tierLabel}</span>
    </td>
    <td class="is-num msr-sec">{usageText}</td>
    <td class="msr-note-d">{highlightNote || EMPTY_CELL}</td>
    <td class="is-num msr-semi">{skill.personalGainPct > 0.04 ? `+${skill.personalGainPct.toFixed(1)}%` : EMPTY_CELL}</td>
    <td>
      <DeltaBarCell
        pct={skill.teamDpsGainPct}
        maxBar={maxSkillGain}
        allowZero
        size="sm"
        tone={skill.rank === 1 ? "accent" : "default"}
        label={gainText}
      />
    </td>
    <td class="is-num nowrap">
      <div class="msr-acts msr-acts--end">
        {#if currentLevel >= 12}
          <span class="msr-m3">专三</span>
        {:else}
          <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
            <span>{formatSkillLevel(currentLevel)}</span>
            <span class="msr-muted">→</span>
            <span>专三</span>
          </button>
          {#if onSetPlannerGoal}
            {#if isPlannedM3}
              <span class="ef-badge ef-badge--ok">已设目标</span>
            {:else}
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--ghost"
                title="将该技能专三加入养成规划目标"
                onclick={onSetPlannerGoal}
              >
                设为目标
              </button>
            {/if}
          {/if}
        {/if}
      </div>
    </td>
  </tr>
{/if}

<style>
  .msr-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .msr-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .msr-meta { margin-left: 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .msr-note { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-note-d { font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-m3 { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .msr-muted { color: var(--ink-muted); }
  .msr-sec { color: var(--ink-secondary); }
  .msr-semi { font-weight: 600; color: var(--ink); }
  .msr-bar-card { margin-top: 0.375rem; }
  .msr-acts { display: inline-flex; align-items: center; gap: 0.25rem; flex-wrap: wrap; }
  .msr-acts--end { justify-content: flex-end; }
  .nowrap { white-space: nowrap; }
</style>
