<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type {
    OperatorMasteryPriorityReport,
    SkillMasteryEntryReport,
    TierSolutionReport,
  } from "#lib/domains/combat/api.gen";
  import {
    getCombatOperator,
    type CombatCatalogOperator,
  } from "#lib/domains/combat/catalog";
  import {
    formatBuildRegionBadge,
    SKILL_SLOT_INDEX,
    SKILL_SLOT_LABELS,
  } from "#lib/i18n/combat-core";
  import {
    formatMasteryExpression,
    formatSkillMasteryNote,
  } from "#lib/i18n/combat-reports";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { appHistory, toastWithUndo } from "#lib/stores/history.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import SkillIconRing from "../SkillIconRing.svelte";
  import MasterySkillRow from "./MasterySkillRow.svelte";

  let {
    squad,
    solution,
    activeSlotIdx,
    onSelectSlot,
  }: {
    squad: readonly ResolvedSlotLoadout[];
    solution: TierSolutionReport;
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  const masteryList = $derived(solution.masteryBySlot ?? []);
  const focusSlot = $derived(squad[activeSlotIdx] ?? squad[0]);
  const focusReport = $derived(
    masteryList.find((m) => m.slot === activeSlotIdx) ?? masteryList[0],
  );
  const focusOp = $derived(
    focusSlot ? getCombatOperator(focusSlot.operatorId) : undefined,
  );

  const sortedFocusSkills = $derived.by(() => {
    if (!focusReport) return [];
    return [...focusReport.skills].sort((a, b) => {
      const ta = a.rank === 0 ? 99 : a.rank;
      const tb = b.rank === 0 ? 99 : b.rank;
      if (ta !== tb) return ta - tb;
      return b.teamDpsGainPct - a.teamDpsGainPct;
    });
  });

  const maxSkillGain = $derived(
    Math.max(4, ...sortedFocusSkills.map((s) => s.teamDpsGainPct)),
  );

  function getTiers(report: OperatorMasteryPriorityReport): SkillMasteryEntryReport[][] {
    const out: SkillMasteryEntryReport[][] = [];
    for (const t of [1, 2, 3]) {
      const group = report.skills.filter((s) => s.rank === t);
      if (group.length > 0) out.push(group);
    }
    return out;
  }

  function skillIconForKey(op: CombatCatalogOperator | undefined, key: string): string {
    if (!op) return "";
    if (key === "attack" || key === "battle" || key === "combo" || key === "ultimate") {
      return op.skills[key].icon;
    }
    return op.skills.battle.icon;
  }

  const focusGoal = $derived(
    focusSlot ? (plannerStore.plannedGoalsByOperator.get(focusSlot.operatorId) ?? null) : null,
  );

  function upgradeSkillToM3(sk: SkillMasteryEntryReport) {
    if (!focusSlot) return;
    const next: [number, number, number, number] = [...focusSlot.skillLevels];
    next[SKILL_SLOT_INDEX[sk.skillSlot]] = 12;
    const txId = combatStore.updateSlot(activeSlotIdx, { skillLevels: next }, true);
    toastWithUndo(
      `已将「${OPERATOR_META[focusSlot.operatorId].name}」${SKILL_SLOT_LABELS[sk.skillSlot]}升至专三`,
      txId,
      "success",
    );
  }

  function setSkillAsPlannerGoal(sk: SkillMasteryEntryReport) {
    if (!focusSlot) return;
    const opId = focusSlot.operatorId;
    const opName = OPERATOR_META[opId].name;
    const skLabel = SKILL_SLOT_LABELS[sk.skillSlot];
    const skIdx = SKILL_SLOT_INDEX[sk.skillSlot];
    const txId = appHistory.transaction(
      { label: `将「${opName}」${skLabel}专三设为养成目标` },
      () => {
        if (!plannerStore.plannedGoalsByOperator.has(opId)) {
          plannerStore.addOperator(opId, "core_m3", focusSlot.weaponId || undefined);
        }
        const goal = plannerStore.plannedGoalsByOperator.get(opId);
        if (!goal) return;
        const nextSkills: [number, number, number, number] = [...goal.targetSkills];
        nextSkills[skIdx] = 12;
        plannerStore.updateGoal(opId, { targetSkills: nextSkills });
      },
    );
    toastWithUndo(`已将「${opName}」${skLabel}专三加入养成目标`, txId, "success");
  }
</script>

{#snippet priorityChain(rep: OperatorMasteryPriorityReport)}
  {const tiers = $derived(getTiers(rep))}
  {const op = $derived(getCombatOperator(rep.operatorId))}
  <div class="mps-chain">
    {#if tiers.length === 0}
      <span class="mps-muted">{formatMasteryExpression(rep.tierGroups)}</span>
    {:else}
      {#each tiers as group, gIdx (gIdx)}
        {#if gIdx > 0}
          <span aria-label="高于" class="mps-gt font-display-num">&gt;</span>
        {/if}
        {#each group as entry, eIdx (entry.skillSlot)}
          {const iconPic = $derived(getSkillPicture(skillIconForKey(op, entry.skillSlot)))}
          {const slotLabel = $derived(SKILL_SLOT_LABELS[entry.skillSlot])}
          {const skName = $derived(op ? op.skills[entry.skillSlot].name : slotLabel)}
          {#if eIdx > 0}
            <span aria-label="同优先级" title="同优先级，无严格先后顺序" class="mps-eq font-display-num">=</span>
          {/if}
          <span
            title="{slotLabel} ({skName}): 全队 +{entry.teamDpsGainPct.toFixed(1)}% / {formatSkillMasteryNote(entry)}"
            class={["ef-badge mps-pill", gIdx === 0 && "ef-badge--accent"]}
          >
            <SkillIconRing slot={entry.skillSlot} picture={iconPic} size="xs" />
            <span>{slotLabel}</span>
          </span>
        {/each}
      {/each}
    {/if}
  </div>
{/snippet}

<div class="mps-root">
  <div class="ef-resp-cards tabular-nums">
    {#each squad as slot, idx (`m-mst-${idx}-${slot.operatorId}`)}
      {const rep = $derived(masteryList.find((m) => m.slot === idx))}
      {const cap = $derived(solution.slotCapabilities.find((r) => r.slot === idx))}
      {const badgeLabel = $derived(formatBuildRegionBadge(cap?.buildRegionBadge))}
      {#if rep}
        {const skipped = $derived(rep.skills.filter((s) => s.rank === 0))}
        <button type="button" class={["ef-subcard mps-mcard", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
          <div class="mps-mtop">
            <div class="mps-op-id">
              <OperatorAvatar name={slot.operatorId} size="xs" />
              <strong>{OPERATOR_META[slot.operatorId].name}</strong>
              {#if badgeLabel}<span class="ef-badge">{badgeLabel}</span>{/if}
            </div>
            <span class="mps-gain font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</span>
          </div>
          {@render priorityChain(rep)}
          {#if skipped.length > 0}
            <div class="mps-skip">可缓: {skipped.map((s) => SKILL_SLOT_LABELS[s.skillSlot]).join(" / ")}</div>
          {/if}
        </button>
      {/if}
    {/each}
  </div>

  <div class="ef-resp-table mps-desktop">
    <table class="ef-table mps-table tabular-nums">
      <thead>
        <tr>
          <th>干员</th>
          <th>本轴专精优先级 (= 同级并列，无严格先后)</th>
          <th>可缓 / 未施放</th>
          <th class="is-num">全专三总收益</th>
        </tr>
      </thead>
      <tbody>
        {#each squad as slot, idx (`mst-row-${idx}-${slot.operatorId}`)}
          {const rep = $derived(masteryList.find((m) => m.slot === idx))}
          {const cap = $derived(solution.slotCapabilities.find((r) => r.slot === idx))}
          {const badgeLabel = $derived(formatBuildRegionBadge(cap?.buildRegionBadge))}
          {#if rep}
            {const skipped = $derived(rep.skills.filter((s) => s.rank === 0))}
            <tr
              class={["mps-row", idx === activeSlotIdx && "is-cur"]}
              tabindex="0"
              aria-selected={idx === activeSlotIdx}
              onclick={() => onSelectSlot(idx)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelectSlot(idx);
                }
              }}
            >
              <td class="nowrap">
                <div class="mps-op-id">
                  <OperatorAvatar name={slot.operatorId} size="xs" />
                  <strong>{OPERATOR_META[slot.operatorId].name}</strong>
                  {#if badgeLabel}<span class="ef-badge">{badgeLabel}</span>{/if}
                </div>
              </td>
              <td>{@render priorityChain(rep)}</td>
              <td class="mps-muted-sm">{skipped.length > 0 ? skipped.map((s) => SKILL_SLOT_LABELS[s.skillSlot]).join(" / ") : "四技能均有效"}</td>
              <td class="is-num mps-gain-lg font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>

  {#if focusReport && focusSlot}
    <div class="ef-resp-cards tabular-nums">
      {#each sortedFocusSkills as sk (`m-sk-${sk.skillSlot}`)}
        {const skIdx = $derived(SKILL_SLOT_INDEX[sk.skillSlot])}
        <MasterySkillRow
          skill={sk}
          operator={focusOp}
          currentLevel={focusSlot.skillLevels[skIdx] ?? 12}
          isPlannedM3={Boolean(focusGoal && (focusGoal.targetSkills[skIdx] ?? 0) >= 12)}
          {maxSkillGain}
          variant="card"
          onUpgradeM3={() => upgradeSkillToM3(sk)}
          onSetPlannerGoal={() => setSkillAsPlannerGoal(sk)}
        />
      {/each}
    </div>

    <div class="ef-resp-table mps-desktop">
      <table class="ef-table mps-table mps-table--wide tabular-nums">
        <thead>
          <tr>
            <th>{OPERATOR_META[focusSlot.operatorId].name} 四技能专三拆解 (对比 Lv.9)</th>
            <th>优先级档位</th>
            <th class="is-num">本轴用量</th>
            <th>专三关键变化</th>
            <th class="is-num">个人伤害提升</th>
            <th class="mps-col-bar">全队秒伤提升</th>
            <th class="is-num">当前等级 / 养成目标</th>
          </tr>
        </thead>
        <tbody>
          {#each sortedFocusSkills as sk (sk.skillSlot)}
            {const skIdx = $derived(SKILL_SLOT_INDEX[sk.skillSlot])}
            <MasterySkillRow
              skill={sk}
              operator={focusOp}
              currentLevel={focusSlot.skillLevels[skIdx] ?? 12}
              isPlannedM3={Boolean(focusGoal && (focusGoal.targetSkills[skIdx] ?? 0) >= 12)}
              {maxSkillGain}
              variant="row"
              onUpgradeM3={() => upgradeSkillToM3(sk)}
              onSetPlannerGoal={() => setSkillAsPlannerGoal(sk)}
            />
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .mps-root { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .mps-mcard { width: 100%; text-align: left; font-size: 0.75rem; color: var(--ink); }
  .mps-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .mps-op-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .mps-gain { font-size: 0.75rem; font-weight: 700; color: var(--ok); }
  .mps-gain-lg { font-size: 0.875rem; font-weight: 700; color: var(--ok); }
  .mps-chain { margin-top: 0.375rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .mps-desktop .mps-chain { margin-top: 0; }
  .mps-gt { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-muted); }
  .mps-eq { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-secondary); }
  .mps-pill { font-size: 0.72rem; }
  .mps-pill:not(.ef-badge--accent) { background: var(--surface); color: var(--ink); }
  .mps-pill.ef-badge--accent { font-weight: 700; }
  .mps-skip { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-muted { color: var(--ink-muted); }
  .mps-muted-sm { font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-table { min-width: 660px; }
  .mps-table--wide { min-width: 680px; }
  .mps-row { cursor: pointer; }
  .mps-col-bar { width: 10rem; }
  .nowrap { white-space: nowrap; }
</style>
