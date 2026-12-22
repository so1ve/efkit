<script lang="ts">
  import { Check, ChevronDown, ChevronUp, Plus } from "@lucide/svelte";
  import {
    getShipCatalogOperator,
    maxSkillNodesFor,
    operatorTagSummary,
  } from "#lib/domains/dijiang/catalog";
  import {
    defaultWeaponForOperator,
    getPlannerCatalog,
    type PlannerOperatorCatalog,
  } from "#lib/domains/planner/catalog";
  import { formatSkillLevel } from "#lib/domains/planner/constants";
  import { operatorAtlasHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import {
    ELITE_LABELS,
    rarityColorVar,
    WEAPON_TYPE_LABEL,
  } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import RosterCardDetail from "./RosterCardDetail.svelte";

  let {
    op,
    expanded,
    onToggleExpand,
  }: {
    op: PlannerOperatorCatalog;
    expanded: boolean;
    onToggleExpand: () => void;
  } = $props();

  const entry = $derived(rosterStore.roster[op.id]);
  const catOp = $derived(getShipCatalogOperator(op.id));
  const tags = $derived(catOp ? operatorTagSummary(catOp) : []);
  const plannedGoal = $derived(plannerStore.plannedGoalsByOperator.get(op.id));
  const inPlanner = $derived(Boolean(plannedGoal));
  const effectiveWeaponId = $derived(entry.weaponId || defaultWeaponForOperator(op.id));
  const curWpn = $derived(
    effectiveWeaponId ? getPlannerCatalog().weapons[effectiveWeaponId] : undefined,
  );
  const wpnEssenceGrad = $derived(
    effectiveWeaponId ? essenceStore.graduatedWeaponIds.includes(effectiveWeaponId) : false,
  );
  const allSameSk = $derived(entry.skills.every((v) => v === entry.skills[0]));
  const skillSummary = $derived(
    allSameSk
      ? `四技能 ${formatSkillLevel(entry.skills[0])}`
      : `技能 ${entry.skills.map(formatSkillLevel).join("/")}`,
  );
</script>

<article data-tour="roster-card" class={["ros-card", !entry.owned && "is-unowned"]}>
  <div class="ros-card-head">
    <div class="ros-card-id">
      <a
        href={operatorAtlasHref(op.id)}
        class="ros-avatar-btn"
        title="查看 {op.name} 技能与能力详情"
      >
        <OperatorAvatar name={op.name} size="lg" />
      </a>
      <div class="ros-id-meta">
        <div class="ros-name-line">
          <a href={operatorAtlasHref(op.id)} class="ros-name-btn ef-trunc">
            {op.name}
          </a>
          <span class="ros-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
          <span class="ros-prof">{catOp?.profession || WEAPON_TYPE_LABEL[op.weaponType]}</span>
        </div>
        <div class="ros-tags">
          <span class="ef-badge">{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</span>
          {#each tags as t (t)}
            <span class="ef-badge">{t}</span>
          {/each}
        </div>
      </div>
    </div>

    <div class="ros-card-btns">
      <button
        type="button"
        data-tour="roster-plan-btn"
        class={["ef-btn ef-btn--sm", inPlanner && "is-planned"]}
        title={plannedGoal ? `当前规划目标：E${plannedGoal.targetElite} Lv.${plannedGoal.targetLevel}（点击移出）` : "以当前名册状态加入养成规划"}
        onclick={() => plannerStore.toggleOperator(op.id, effectiveWeaponId || undefined)}
      >
        {#if inPlanner}<Check size={12} /><span>规划中</span>{:else}<Plus size={12} /><span>养成</span>{/if}
      </button>
      <button
        type="button"
        aria-pressed={entry.owned}
        class={["ef-btn ef-btn--sm", entry.owned && "ef-btn--dark"]}
        onclick={() => rosterStore.updateEntry(op.id, { owned: !entry.owned })}
      >
        {#if entry.owned}<Check size={12} /><span>已持有</span>{:else}<Plus size={12} /><span>未持有</span>{/if}
      </button>
    </div>
  </div>

  {#if entry.owned}
    <div class="ros-card-body">
      <StageLevelControl
        stageLabels={ELITE_LABELS}
        stage={entry.elite}
        level={entry.level}
        showMilestones={false}
        ariaLabelPrefix="{op.name} 当前"
        onchange={(nextElite, nextLv) =>
          rosterStore.updateEntry(op.id, {
            elite: nextElite,
            level: nextLv,
            latestSpaceshipSkillNodes:
              nextElite !== entry.elite && catOp
                ? maxSkillNodesFor(catOp, nextElite)
                : entry.latestSpaceshipSkillNodes,
          })}
      />

      <button type="button" class="ros-disclosure" aria-expanded={expanded} onclick={onToggleExpand}>
        <span class="ros-disc-sum ef-trunc tabular-nums">
          <span>{skillSummary}</span>
          {#if curWpn}
            <span class="ef-divider-slash">/</span>
            <EnhancedImg picture={getWeaponPicture(curWpn.icon)} alt="" class="ros-disc-wpn-icon" />
            <span class="ef-trunc">{curWpn.name} Lv.{entry.weaponLevel}</span>
            {#if wpnEssenceGrad}
              <span class="ef-badge ef-badge--ok">基质已毕业</span>
            {/if}
          {/if}
        </span>
        <span class="ros-disc-toggle">
          <span>{expanded ? "收起" : "展开微调"}</span>
          {#if expanded}<ChevronUp size={14} />{:else}<ChevronDown size={14} />{/if}
        </span>
      </button>

      {#if expanded}
        <RosterCardDetail {op} {entry} {effectiveWeaponId} {catOp} />
      {/if}
    </div>
  {/if}
</article>

<style>
  .ros-card {
    display: flex; flex-direction: column; padding: 0.875rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface);
  }
  .ros-card.is-unowned {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    opacity: 0.78;
  }
  .ros-card-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ros-card-id { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .ros-avatar-btn { display: inline-flex; border: 0; padding: 0; background: transparent; flex-shrink: 0; border-radius: 6px; }
  .ros-id-meta { min-width: 0; }
  .ros-name-line { display: flex; align-items: center; gap: 0.375rem; }
  .ros-name-btn {
    border: 0; padding: 0; background: transparent; font-size: 0.875rem;
    font-weight: 600; color: var(--ink);
  }
  .ros-name-btn:hover { text-decoration: underline; text-underline-offset: 2px; }
  .ros-rarity { font-size: 0.75rem; font-weight: 700; }
  .ros-prof { font-size: 0.75rem; color: var(--ink-muted); }
  .ros-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 0.25rem; }
  .ros-card-btns { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .ros-card-body {
    display: flex; flex-direction: column; gap: 0.625rem;
    margin-top: 0.75rem; padding-top: 0.75rem;
    border-top: 1px solid var(--border-subtle);
  }
  .ros-disclosure {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    height: 1.75rem; width: 100%; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    color: var(--ink-secondary); font-size: 0.6875rem;
  }
  .ros-disclosure:hover { border-color: var(--border-strong); color: var(--ink); }
  .ros-disc-sum { display: flex; align-items: center; gap: 0.25rem; }
  :global(.ros-disc-wpn-icon) { width: 0.875rem; height: 0.875rem; object-fit: contain; flex-shrink: 0; }
  .ros-disc-toggle { display: inline-flex; align-items: center; gap: 2px; color: var(--ink-muted); flex-shrink: 0; }
</style>
