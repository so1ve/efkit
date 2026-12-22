<script lang="ts">
  import { ArrowRight, Check, Plus, Swords } from "@lucide/svelte";
  import { ATTR_LABELS, ELEMENT_COLORS, ELEMENT_LABELS } from "#lib/domains/combat";
  import type { OperatorAtlasEntry } from "#lib/domains/operators/atlas";
  import {
    computeGoalCost,
    formatSkillLevel,
    resolveGoalWithRoster,
    type UpgradeGoal,
  } from "#lib/domains/planner";
  import type { OperatorProfileEntry } from "#lib/domains/roster";
  import {
    openCombatWithOperatorUrl,
    openPlannerForOperator,
    openRosterForOperator,
    plannerStore,
  } from "#lib/stores";
  import { OperatorAvatar } from "#lib/components/game";
  import { ELITE_LABELS, rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    entry,
    rosterEntry,
    plannedGoal,
  }: {
    entry: OperatorAtlasEntry;
    rosterEntry?: OperatorProfileEntry;
    plannedGoal?: UpgradeGoal;
  } = $props();

  const combatOp = $derived(entry.combatOp);
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const resolvedGoal = $derived(
    plannedGoal ? resolveGoalWithRoster(plannedGoal, rosterEntry) : null,
  );
  const plannedCost = $derived(
    plannedGoal ? computeGoalCost(plannedGoal, rosterEntry) : null,
  );
</script>

<section class="ef-panel ah-card">
  <div class="ah-top">
    <div class="ah-id">
      <div class="ah-portrait">
        <OperatorAvatar name={combatOp.id} size="xl" />
        <span class="ah-rbar" aria-hidden="true" style:background={rarityColorVar(combatOp.rarity)}></span>
      </div>
      <div class="ah-meta">
        <div class="ah-name-line">
          <h2>{combatOp.name}</h2>
          <span class="ah-en">{combatOp.enName}</span>
          <span class="ah-rarity tabular-nums" style:color={rarityColorVar(combatOp.rarity)}>
            {combatOp.rarity}★
          </span>
        </div>
        <div class="ah-tags">
          <span class="ef-badge" style:color={ELEMENT_COLORS[combatOp.element]}>
            {ELEMENT_LABELS[combatOp.element]}
          </span>
          {#if entry.professionLabel}
            <span class="ef-badge">{entry.professionLabel}</span>
          {/if}
          <span class="ef-badge">{WEAPON_TYPE_LABEL[combatOp.weaponType] ?? "武器"}</span>
          <span class="ef-badge">
            主 {ATTR_LABELS[combatOp.mainAttr]} / 副 {ATTR_LABELS[combatOp.subAttr]}
          </span>
          <span class={["ef-badge", isOwned && "ef-badge--ok"]}>
            {isOwned && rosterEntry
              ? `已持有 ${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level}`
              : "未持有"}
          </span>
        </div>
      </div>
    </div>

    <div data-tour="atlas-links" class="ah-links">
      <button
        type="button"
        class="ef-btn ef-btn--primary"
        onclick={() => openCombatWithOperatorUrl(combatOp.id)}
      >
        <Swords size={14} /><span>进入排轴</span>
      </button>
      <button
        type="button"
        class={["ef-btn", Boolean(plannedGoal) && "is-planned"]}
        onclick={() => plannerStore.toggleOperator(combatOp.id)}
      >
        {#if plannedGoal}
          <Check size={14} /><span>已在养成</span>
        {:else}
          <Plus size={14} /><span>加入养成</span>
        {/if}
      </button>
      {#if plannedGoal}
        <button
          type="button"
          class="ef-btn"
          onclick={() => openPlannerForOperator(combatOp.id)}
        >
          <span>查看规划</span><ArrowRight size={12} />
        </button>
      {/if}
      <button type="button" class="ef-btn" onclick={() => openRosterForOperator(combatOp.id)}>
        去名册编辑
      </button>
    </div>
  </div>

  <div class="ah-prog">
    <div class="ah-prog-item tabular-nums">
      <span class="ah-prog-k">干员名册</span>
      <span class="ah-prog-v">
        {isOwned && rosterEntry
          ? `${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level} / 技能 ${rosterEntry.skills.map(formatSkillLevel).join("/")}`
          : "未标为持有"}
      </span>
    </div>
    <div class="ah-prog-item tabular-nums">
      <span class="ah-prog-k">养成规划</span>
      <span class="ah-prog-v">
        {resolvedGoal && plannedCost
          ? `E${resolvedGoal.curElite} Lv.${resolvedGoal.curLevel} → E${resolvedGoal.targetElite} Lv.${resolvedGoal.targetLevel}（约 ${Math.ceil(plannedCost.sanityEquiv)} 理智）`
          : "尚未加入队列"}
      </span>
    </div>
  </div>
</section>

<style>
  .ah-card { padding: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .ah-top { display: flex; flex-direction: column; gap: 0.75rem; }
  @media (min-width: 640px) { .ah-top { flex-direction: row; align-items: flex-start; justify-content: space-between; } }
  .ah-id { display: flex; align-items: center; gap: 0.875rem; min-width: 0; }
  .ah-portrait { position: relative; border-radius: 6px; overflow: hidden; border: 1px solid var(--border); flex-shrink: 0; }
  .ah-rbar { position: absolute; inset-inline: 0; bottom: 0; height: 3px; }
  .ah-meta { min-width: 0; display: flex; flex-direction: column; gap: 0.35rem; }
  .ah-name-line { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.5rem; }
  .ah-name-line h2 { margin: 0; font-size: 1.125rem; font-weight: 800; color: var(--ink); }
  .ah-en { font-size: 0.75rem; color: var(--ink-muted); }
  .ah-rarity { font-size: 0.875rem; font-weight: 700; }
  .ah-tags { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .ah-links { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .ah-prog { display: grid; grid-template-columns: 1fr; gap: 0.5rem; padding-top: 0.625rem; border-top: 1px solid var(--border-subtle); }
  @media (min-width: 640px) { .ah-prog { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .ah-prog-item { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.4rem 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); font-size: 0.6875rem; }
  .ah-prog-k { font-weight: 600; color: var(--ink-secondary); flex-shrink: 0; }
  .ah-prog-v { color: var(--ink-muted); text-align: right; }
</style>
