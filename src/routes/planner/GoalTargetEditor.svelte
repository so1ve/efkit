<script lang="ts">
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    ELITE_MIN_LEVEL,
    maxSkillForElite,
  } from "#lib/domains/operators/progression";
  import { getPlannerOperator } from "#lib/domains/planner/catalog";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner/goal";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { clamp } from "#lib/utils/math";
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import { ELITE_LABELS, formatSkillLevel } from "#lib/utils/format";

  let {
    goal,
    resolved,
  }: {
    goal: UpgradeGoal;
    resolved: ResolvedUpgradeGoal;
  } = $props();

  const SKILL_QUICK_TARGETS = [
    ["不升", [1, 1, 1, 1], false],
    ["Lv.6", [6, 6, 6, 6], false],
    ["Lv.9", [9, 9, 9, 9], false],
    ["战技+终结专三", [9, 12, 9, 12], true],
    ["全专三", [12, 12, 12, 12], true],
  ] as const;

  const NODE_FIELDS = [
    ["includeTalents", "战斗天赋"],
    ["includeAttributes", "属性节点"],
    ["includeBaseSkills", "基建技能"],
  ] as const;

  const op = $derived(getPlannerOperator(goal.operatorId));
  const tgtMaxSk = $derived(maxSkillForElite(resolved.targetElite));

  function applyQuickSkills(targets: readonly [number, number, number, number], needsE4: boolean) {
    const te = needsE4
      ? 4
      : Math.max(
          resolved.targetElite,
          targets[0] > 6 ? 3 : targets[0] > 3 ? 2 : resolved.targetElite,
        );
    const tl = Math.max(resolved.targetLevel, ELITE_MIN_LEVEL[te]);
    const cap = maxSkillForElite(te);
    plannerStore.updateGoal(goal.operatorId, {
      targetElite: te,
      targetLevel: tl,
      targetSkills: targets.map((t, i) =>
        clamp(t, resolved.curSkills[i], cap),
      ) as [number, number, number, number],
    });
  }

  function setTargetSkill(idx: number, val: number) {
    const next = [...resolved.targetSkills] as [number, number, number, number];
    next[idx] = val;
    plannerStore.updateGoal(goal.operatorId, { targetSkills: next });
  }
</script>

<div class="gte-wrap">
  <div class="gte-stage-row">
    <span class="gte-label">干员目标</span>
    <StageLevelControl
      stageLabels={ELITE_LABELS}
      stage={resolved.targetElite}
      minStage={resolved.curElite}
      level={resolved.targetLevel}
      minLevel={resolved.curLevel}
      tone="target"
      showMilestones={false}
      inline
      ariaLabelPrefix="{OPERATOR_META[goal.operatorId].name} 目标"
      onchange={(nextElite, nextLv) =>
        plannerStore.updateGoal(goal.operatorId, {
          targetElite: nextElite,
          targetLevel: nextLv,
        })}
    />
  </div>

  {#if op}
    <div class="gte-sec">
      <div class="gte-sec-head">
        <span class="gte-label">技能等级</span>
        <div class="gte-quick">
          {#each SKILL_QUICK_TARGETS as [label, targets, needsE4] (label)}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => applyQuickSkills(targets, needsE4)}
            >
              {label}
            </button>
          {/each}
        </div>
      </div>

      <div class="ef-grid-2 gte-sk-grid">
        {#each op.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
          <div class="ef-subcard gte-sk-row">
            <div class="gte-sk-name">
              <span class="ef-badge">{sk.type}</span>
              <span class="ef-trunc">{sk.name}</span>
            </div>
            <div class="gte-sk-ctrl tabular-nums">
              <span class="gte-cur-lv">{formatSkillLevel(resolved.curSkills[idx])}</span>
              <span class="gte-arrow">→</span>
              <SkillLevelSelect
                value={resolved.targetSkills[idx]}
                minLevel={resolved.curSkills[idx]}
                maxLevel={tgtMaxSk}
                highlightMastery
                ariaLabel="{sk.type} {sk.name} 目标等级"
                onchange={(val) => setTargetSkill(idx, val)}
              />
            </div>
          </div>
        {/each}
      </div>

      <div class="gte-nodes">
        <span class="gte-nodes-label">额外节点</span>
        {#each NODE_FIELDS as [field, label] (field)}
          <label class="gte-check">
            <input
              type="checkbox"
              checked={goal[field]}
              onchange={(e) =>
                plannerStore.updateGoal(goal.operatorId, {
                  [field]: e.currentTarget.checked,
                })}
            />
            <span>{label}</span>
          </label>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .gte-wrap { display: flex; flex-direction: column; gap: 0.6rem; }
  .gte-stage-row {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.45rem; padding: 0.45rem 0.6rem; border-radius: 6px;
    border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .gte-label { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .gte-sec { display: flex; flex-direction: column; gap: 0.45rem; }
  .gte-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem; }
  .gte-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .gte-sk-grid { gap: 0.4rem; }
  .gte-sk-row { display: flex; align-items: center; justify-content: space-between; gap: 0.45rem; padding: 0.325rem 0.55rem; }
  .gte-sk-name { display: flex; align-items: center; gap: 0.35rem; min-width: 0; font-size: 0.75rem; font-weight: 500; }
  .gte-sk-ctrl { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .gte-cur-lv { font-size: 0.6875rem; color: var(--ink-muted); font-weight: 600; }
  .gte-arrow { color: var(--ink-muted); font-size: 0.6875rem; }
  .gte-nodes {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.65rem;
    font-size: 0.71875rem; color: var(--ink-secondary);
  }
  .gte-nodes-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .gte-check { display: inline-flex; align-items: center; gap: 0.25rem; cursor: pointer; }
</style>
