<script lang="ts">
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { OperatorMasteryPriorityReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { maxSkillForElite } from "#lib/domains/operators/progression";
  import { MASTERY_TIER_SHORT_LABELS } from "#lib/i18n/combat-core";
  import { formatMasteryExpression } from "#lib/i18n/combat-reports";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";

  const SKILL_SPECS = [
    { idx: 0, key: "attack", label: "普攻", ring: "is-atk" },
    { idx: 1, key: "battle", label: "战技", ring: "is-bat" },
    { idx: 2, key: "combo", label: "连携", ring: "is-cmb" },
    { idx: 3, key: "ultimate", label: "终结", ring: "is-ult" },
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
          title="Lv.9 -> 全专三总提升: 全队秒伤 +{masteryReport.fullM3TeamGainPct.toFixed(1)}%"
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
      <div class="sle-card">
        {#if mastery && mastery.rank > 0}
          <span class={["sle-tier", `is-t${mastery.rank}`]}>{MASTERY_TIER_SHORT_LABELS[mastery.tier]}</span>
        {/if}
        <div class="sle-top">
          <span class={["sle-ring", spec.ring]}>
            {#if skEntry?.icon}
              <EnhancedImg picture={getSkillPicture(skEntry.icon)} alt="" class="sle-img" />
            {/if}
          </span>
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
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.375rem;
  }
  .sle-tier {
    position: absolute; top: -0.45rem; right: 0.25rem; border-radius: 2px; padding: 1px 4px;
    font-size: 0.5625rem; line-height: 1.1; border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary);
  }
  .sle-tier.is-t1 { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .sle-tier.is-t2 { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 600; color: var(--auto); }
  .sle-top { display: flex; align-items: center; gap: 0.35rem; }
  .sle-ring {
    display: inline-flex; width: 1.5rem; height: 1.5rem; flex-shrink: 0; align-items: center; justify-content: center;
    border-radius: 999px; border: 2px solid var(--skill-attack-border); background: var(--skill-attack-bg);
  }
  .sle-ring.is-bat { border-color: var(--skill-battle-border); background: var(--skill-battle-bg); }
  .sle-ring.is-cmb { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); }
  .sle-ring.is-ult { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); }
  :global(.sle-img) { width: 13px; height: 13px; object-fit: contain; display: block; }
  .sle-name { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  :global(.sle-sel) { width: 100%; }
</style>
