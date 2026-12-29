<script lang="ts">
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import type { OperatorMasteryPriorityReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { maxSkillForElite } from "#lib/domains/operators/progression";
  import { MASTERY_TIER_SHORT_LABELS } from "#lib/i18n/combat-core";
  import { formatMasteryExpression } from "#lib/i18n/combat-reports";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import SkillIconRing from "../SkillIconRing.svelte";

  const SKILL_SPECS = [
    { idx: 0, key: "attack", label: "普攻" },
    { idx: 1, key: "battle", label: "战技" },
    { idx: 2, key: "combo", label: "连携" },
    { idx: 3, key: "ultimate", label: "终结" },
  ] as const;

  let {
    slotIndex,
    masteryReport,
  }: {
    slotIndex: number;
    masteryReport?: OperatorMasteryPriorityReport;
  } = $props();

  const resolved = $derived(combatStore.resolvedSquad[slotIndex]);
  const op = $derived(getCombatOperator(resolved.operatorId));
  const maxSk = $derived(maxSkillForElite(resolved.elite));

  function setSkillLevel(idx: number, lv: number) {
    const next: [number, number, number, number] = [...resolved.skillLevels];
    next[idx] = lv;
    combatStore.updateSlot(slotIndex, { skillLevels: next }, true);
  }
</script>

<div class="sle-sec">
  <div class="sle-head">
    <div class="sle-left">
      <span class="sle-lbl">技能等级</span>
      {#if masteryReport}
        <span
          class="ef-badge"
          title="Lv.9 → 全专三总提升: 全队秒伤 +{masteryReport.fullM3TeamGainPct.toFixed(1)}%"
        >
          优先级 <strong>{formatMasteryExpression(masteryReport.tierGroups)}</strong>
        </span>
      {/if}
    </div>
    <div class="sle-btns">
      <button
        type="button"
        class="ef-btn ef-btn--xs"
        disabled={maxSk < 9}
        onclick={() => {
          const lv = Math.min(9, maxSk);
          combatStore.updateSlot(slotIndex, { skillLevels: [lv, lv, lv, lv] }, true);
        }}
      >
        全Lv.9
      </button>
      <button
        type="button"
        class="ef-btn ef-btn--xs"
        disabled={maxSk < 12}
        onclick={() => combatStore.updateSlot(slotIndex, { skillLevels: [12, 12, 12, 12] }, true)}
      >
        全专三
      </button>
    </div>
  </div>

  <div class="ef-grid-4 sle-grid">
    {#each SKILL_SPECS as spec (spec.key)}
      {const skEntry = $derived(op?.skills[spec.key])}
      {const mastery = $derived(masteryReport?.skills[spec.idx])}
      <div class="ef-panel--subtle sle-card">
        {#if mastery && mastery.rank > 0}
          <span
            class={[
              "ef-badge sle-tier",
              mastery.rank === 1 && "ef-badge--accent",
              mastery.rank === 2 && "ef-badge--auto",
            ]}
          >{MASTERY_TIER_SHORT_LABELS[mastery.tier]}</span>
        {/if}
        <div class="sle-top">
          <SkillIconRing
            slot={spec.key}
            picture={skEntry?.icon ? getSkillPicture(skEntry.icon) : undefined}
            size="sm"
          />
          <span class="sle-name">{spec.label}</span>
        </div>
        <SkillLevelSelect
          value={resolved.skillLevels[spec.idx]}
          maxLevel={maxSk}
          compact
          highlightMastery
          surface="raised"
          ariaLabel="{OPERATOR_META[resolved.operatorId].name} {spec.label}等级"
          class="sle-sel"
          onchange={(lv) => setSkillLevel(spec.idx, lv)}
        />
      </div>
    {/each}
  </div>
</div>

<style>
  .sle-sec { display: flex; flex-direction: column; gap: 0.4rem; }
  .sle-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .sle-left, .sle-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; }
  .sle-lbl { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .sle-grid { gap: 0.375rem; padding-top: 0.2rem; }
  .sle-card {
    position: relative; display: flex; flex-direction: column; gap: 0.3rem;
    border-color: var(--border); padding: 0.375rem;
  }
  .sle-tier {
    position: absolute; top: -0.45rem; right: 0.25rem; padding: 1px 4px;
    font-size: 0.5625rem; line-height: 1.1;
  }
  .sle-tier:not(.ef-badge--accent):not(.ef-badge--auto) { background: var(--surface); }
  .sle-top { display: flex; align-items: center; gap: 0.35rem; }
  .sle-name { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  :global(.sle-sel) { width: 100%; }
</style>
