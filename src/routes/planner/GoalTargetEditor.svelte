<script lang="ts">
  import { ExternalLink } from "@lucide/svelte";
  import { getPlannerOperator } from "#lib/domains/planner/catalog";
  import {
    ELITE_MIN_LEVEL,
    formatSkillLevel,
    maxSkillForElite,
  } from "#lib/domains/planner/constants";
  import type { ResolvedUpgradeGoal, UpgradeGoal } from "#lib/domains/planner/goal";
  import { rosterSearchHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { clamp } from "#lib/utils/math";
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import { ELITE_LABELS } from "#lib/utils/format";

  let {
    goal,
    resolved,
  }: {
    goal: UpgradeGoal;
    resolved: ResolvedUpgradeGoal;
  } = $props();

  const SKILL_QUICK_TARGETS = [
    ["不升", [1, 1, 1, 1], false],
    ["全 Lv.6", [6, 6, 6, 6], false],
    ["全 Lv.9", [9, 9, 9, 9], false],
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
  <div class="gte-roster-bar">
    <span class="gte-roster-txt tabular-nums">
      当前起点（名册实时同步）：E{resolved.curElite} Lv.{resolved.curLevel}
      <span class="ef-divider-slash">/</span>
      技能 {resolved.curSkills.map(formatSkillLevel).join(" / ")}
    </span>
    <a href={rosterSearchHref(goal.operatorId)} class="ef-btn ef-btn--xs">
      <ExternalLink size={11} /><span>去名册改起点</span>
    </a>
  </div>

  <StageLevelControl
    title="干员目标"
    stageLabels={ELITE_LABELS}
    stage={resolved.targetElite}
    minStage={resolved.curElite}
    level={resolved.targetLevel}
    minLevel={resolved.curLevel}
    tone="target"
    ariaLabelPrefix="{resolved.operatorName} 目标"
    onchange={(nextElite, nextLv) =>
      plannerStore.updateGoal(goal.operatorId, {
        targetElite: nextElite,
        targetLevel: nextLv,
      })}
  />

  {#if op}
    <div class="gte-sec">
      <div class="gte-sec-head">
        <div class="gte-quick">
          <strong>技能与天赋节点</strong>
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
        <div class="gte-nodes">
          {#each NODE_FIELDS as [field, label] (field)}
            <label class="gte-check">
              <input
                type="checkbox"
                checked={goal[field]}
                onchange={(e) =>
                  plannerStore.updateGoal(goal.operatorId, {
                    [field]: (e.currentTarget as HTMLInputElement).checked,
                  })}
              />
              <span>{label}</span>
            </label>
          {/each}
        </div>
      </div>

      <div class="gte-sk-grid">
        {#each op.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
          <div class="gte-sk-row">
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
    </div>
  {/if}
</div>

<style>
  .gte-wrap { display: flex; flex-direction: column; gap: 0.65rem; padding-top: 0.625rem; }
  .gte-roster-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.4rem; padding: 0.4rem 0.6rem; border-radius: 4px;
    border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary);
  }
  .gte-roster-txt { min-width: 0; }
  .gte-sec { display: flex; flex-direction: column; gap: 0.55rem; }
  .gte-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .gte-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; font-size: 0.75rem; }
  .gte-quick strong { margin-right: 0.2rem; color: var(--ink); }
  .gte-nodes { display: flex; flex-wrap: wrap; gap: 0.6rem; font-size: 0.6875rem; }
  .gte-check { display: inline-flex; align-items: center; gap: 0.25rem; cursor: pointer; color: var(--ink-secondary); }
  .gte-sk-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 640px) { .gte-sk-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .gte-sk-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.375rem 0.6rem; border-radius: 4px;
    border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
  }
  .gte-sk-name { display: flex; align-items: center; gap: 0.35rem; min-width: 0; font-size: 0.75rem; font-weight: 500; }
  .gte-sk-ctrl { display: flex; align-items: center; gap: 0.3rem; flex-shrink: 0; }
  .gte-cur-lv { font-size: 0.6875rem; color: var(--ink-muted); font-weight: 600; }
  .gte-arrow { color: var(--ink-muted); font-size: 0.6875rem; }
</style>
