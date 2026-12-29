<script lang="ts">
  import { ArrowUpRight, Check, ChevronRight, Plus } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import PotentialSelect from "#lib/components/game/PotentialSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";
  import { getShipCatalogOperator } from "#lib/domains/dijiang/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    formatPotentialLabel,
  } from "#lib/domains/operators/progression";
  import {
    getPlannerCatalog,
    type PlannerOperatorCatalog,
  } from "#lib/domains/planner/catalog";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { ELEM_LABELS } from "#lib/i18n/combat-core";
  import { operatorTagSummary } from "#lib/i18n/dijiang";
  import { operatorAtlasHref, operatorBuildHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import {
    ELITE_LABELS,
    formatSkillLevel,
    rarityColorVar,
    WEAPON_TYPE_LABEL,
  } from "#lib/utils/format";

  let {
    op,
    batchMode = false,
  }: {
    op: PlannerOperatorCatalog;
    batchMode?: boolean;
  } = $props();

  const built = $derived(
    rosterStore.resolveBuild(op.id, essenceStore.graduatedWeaponIds),
  );
  const entry = $derived(built.entry);
  const meta = $derived(OPERATOR_META[op.id]);
  const elem = $derived(meta.element as CombatElement);
  const catOp = $derived(getShipCatalogOperator(op.id));
  const shipTags = $derived(catOp ? operatorTagSummary(catOp) : []);
  const plannedGoal = $derived(plannerStore.plannedGoalsByOperator.get(op.id));
  const inPlanner = $derived(Boolean(plannedGoal));
  const equippedWeaponId = $derived(built.hasExplicitWeapon ? entry.weaponId : "");
  const curWpn = $derived(
    equippedWeaponId ? getPlannerCatalog().weapons[equippedWeaponId] : undefined,
  );
  const wpnPot = $derived(
    equippedWeaponId
      ? decomposeWeaponRanks(built.weapon.ranks, weaponSkillCountFor(equippedWeaponId)).potential
      : 0,
  );
  const wpnEssenceGrad = $derived(
    equippedWeaponId ? essenceStore.graduatedWeaponIds.includes(equippedWeaponId) : false,
  );
  const skillBadge = $derived.by(() => {
    const allSame = entry.skills.every((v) => v === entry.skills[0]);
    return allSame
      ? `技能 ${formatSkillLevel(entry.skills[0])}`
      : entry.skills.map(formatSkillLevel).join("/");
  });
</script>

{#if !batchMode}
  <a
    href={operatorAtlasHref(op.id)}
    data-tour="roster-card"
    class={["ef-panel ogc-card", !entry.owned && "is-unowned"]}
  >
    <div class="ogc-top">
      <div class="ogc-avatar-wrap">
        <OperatorAvatar name={op.id} size="lg" />
        <span class="ogc-rbar" aria-hidden="true" style:background={rarityColorVar(op.rarity)}></span>
        {#if entry.owned}
          <span class="ogc-owned-dot" title="已持有" aria-hidden="true"></span>
          <span class="sr-only">已持有</span>
        {/if}
      </div>

      <div class="ogc-id">
        <div class="ogc-name-row">
          <span class="ogc-name ef-trunc">{op.name}</span>
          <span class="ogc-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
          <ChevronRight size={14} class="ogc-arrow" />
        </div>

        <div class="ogc-meta-row">
          <span class="ogc-elem" style:color={ELEMENT_COLORS[elem]}>{ELEM_LABELS[elem]}</span>
          <span class="ef-divider-slash">/</span>
          <span class="ef-trunc">{catOp?.profession || WEAPON_TYPE_LABEL[op.weaponType]}</span>
        </div>

        {#if shipTags.length > 0 || inPlanner}
          <div class="ogc-tags">
            {#if inPlanner}
              <span class="ef-badge ef-badge--accent">规划中</span>
            {/if}
            {#each shipTags.slice(0, 2) as t (t)}
              <span class="ef-badge">{t}</span>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <div class="ogc-foot tabular-nums">
      {#if entry.owned}
        <span class="ef-badge ogc-lv-pill">{ELITE_LABELS[entry.elite] ?? `E${entry.elite}`} Lv.{entry.level}</span>
        {#if entry.potential > 0}
          <span class="ef-badge ef-badge--accent">{formatPotentialLabel(entry.potential)}</span>
        {/if}
        <span class="ogc-sk ef-trunc">{skillBadge}</span>
        {#if curWpn}
          <span class="ogc-wpn ef-trunc">
            <EnhancedImg picture={getWeaponPicture(curWpn.icon)} alt="" class="ogc-wpn-ic" />
            <span class="ef-trunc">{curWpn.name}</span>
            {#if wpnEssenceGrad}
              <span class="ogc-grad-dot" title="武器基质已毕业" aria-hidden="true"></span>
              <span class="sr-only">武器基质已毕业</span>
            {/if}
          </span>
        {:else}
          <span class="ogc-wpn ogc-unowned-txt">未装武器</span>
        {/if}
      {:else}
        <span class="ogc-unowned-txt">未持有</span>
        <span class="ogc-open-hint">查看档案</span>
      {/if}
    </div>
  </a>
{:else}
  <article
    data-tour="roster-card"
    class={["ef-panel ogc-batch", !entry.owned && "is-unowned"]}
  >
    <div class="ogc-batch-head">
      <a href={operatorBuildHref(op.id)} class="ogc-batch-id" title="前往 {op.name} 练度与配装详情">
        <div class="ogc-avatar-wrap">
          <OperatorAvatar name={op.id} size="md" />
          <span class="ogc-rbar" aria-hidden="true" style:background={rarityColorVar(op.rarity)}></span>
        </div>
        <div class="ogc-id">
          <div class="ogc-name-row">
            <span class="ogc-name ef-trunc">{op.name}</span>
            <span class="ogc-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
          </div>
          <span class="ogc-meta-row" style:color={ELEMENT_COLORS[elem]}>
            {ELEM_LABELS[elem]} / {catOp?.profession || WEAPON_TYPE_LABEL[op.weaponType]}
          </span>
        </div>
      </a>

      <div class="ogc-batch-btns">
        <button
          type="button"
          data-tour="roster-plan-btn"
          aria-pressed={inPlanner}
          class={["ef-btn ef-btn--xs", inPlanner && "ef-btn--accent"]}
          onclick={() => plannerStore.toggleOperator(op.id, equippedWeaponId || undefined)}
        >
          {#if inPlanner}<Check size={11} /><span>规划中</span>{:else}<Plus size={11} /><span>养成</span>{/if}
        </button>
        <button
          type="button"
          aria-pressed={entry.owned}
          class={["ef-btn ef-btn--xs", entry.owned && "ef-btn--dark"]}
          onclick={() => rosterStore.updateEntry(op.id, { owned: !entry.owned })}
        >
          {#if entry.owned}<Check size={11} /><span>已持有</span>{:else}<Plus size={11} /><span>未持有</span>{/if}
        </button>
      </div>
    </div>

    {#if entry.owned}
      <div class="ogc-batch-body">
        <div class="ogc-batch-controls">
          <StageLevelControl
            stageLabels={ELITE_LABELS}
            stage={entry.elite}
            level={entry.level}
            showMilestones={false}
            inline
            ariaLabelPrefix="{op.name} 当前"
            onchange={(nextElite, nextLv) =>
              rosterStore.updateEntry(op.id, {
                elite: nextElite,
                level: nextLv,
              })}
          />
          <PotentialSelect
            value={entry.potential}
            ariaLabel="{op.name} 潜能"
            surface="subtle"
            compact
            highlighted={entry.potential > 0}
            onchange={(potential) => rosterStore.updateEntry(op.id, { potential })}
          />
        </div>
        <div class="ogc-batch-foot tabular-nums">
          <span class="ogc-sk ef-trunc">
            {skillBadge}{curWpn
              ? ` / ${curWpn.name} Lv.${built.weapon.level}${wpnPot > 0 ? ` ${formatPotentialLabel(wpnPot)}` : ""}`
              : ""}
          </span>
          <a href={operatorBuildHref(op.id)} class="ogc-deep-link">
            <span>技能与配装</span>
            <ArrowUpRight size={12} />
          </a>
        </div>
      </div>
    {/if}
  </article>
{/if}

<style>
  .ogc-card {
    display: flex; flex-direction: column; justify-content: space-between; gap: 0.625rem;
    padding: 0.75rem; text-decoration: none;
    transition: border-color var(--motion-fast) ease, transform var(--motion-fast) ease, box-shadow var(--motion-fast) ease;
  }
  .ogc-card:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-xs);
    transform: translateY(-1px);
  }
  .ogc-card:hover :global(.ogc-arrow) { transform: translateX(2px); color: var(--ink); }
  @media (prefers-reduced-motion: reduce) {
    .ogc-card:hover,
    .ogc-card:hover :global(.ogc-arrow) {
      transform: none;
    }
  }
  .ogc-card.is-unowned, .ogc-batch.is-unowned {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    opacity: 0.72;
  }
  .ogc-card.is-unowned:hover { opacity: 0.95; }

  .ogc-top { display: flex; align-items: flex-start; gap: 0.625rem; min-width: 0; }
  .ogc-avatar-wrap {
    position: relative; flex-shrink: 0; border-radius: var(--radius-md); overflow: hidden;
    border: 1px solid var(--border);
  }
  .ogc-rbar { position: absolute; inset-inline: 0; bottom: 0; height: 2.5px; }
  .ogc-owned-dot {
    position: absolute; top: 3px; right: 3px; width: 7px; height: 7px;
    border-radius: 999px; background: var(--ok); box-shadow: 0 0 0 1.5px var(--surface);
  }
  .ogc-id { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 0.2rem; }
  .ogc-name-row { display: flex; align-items: center; gap: 0.3rem; min-width: 0; }
  .ogc-name { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ogc-rarity { font-size: 0.72rem; font-weight: 700; flex-shrink: 0; }
  :global(.ogc-arrow) { margin-left: auto; color: var(--ink-muted); flex-shrink: 0; transition: transform var(--motion-fast) ease, color var(--motion-fast) ease; }
  .ogc-meta-row { display: flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); min-width: 0; }
  .ogc-elem { font-weight: 600; flex-shrink: 0; }
  .ogc-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 0.15rem; }

  .ogc-foot {
    display: flex; align-items: center; gap: 0.35rem;
    padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary); min-width: 0;
  }
  .ogc-lv-pill { color: var(--ink); font-weight: 700; flex-shrink: 0; }
  .ogc-sk { color: var(--ink-muted); }
  .ogc-wpn { margin-left: auto; display: inline-flex; align-items: center; gap: 0.25rem; color: var(--ink-muted); min-width: 0; }
  :global(.ogc-wpn-ic) { width: 0.9rem; height: 0.9rem; object-fit: contain; flex-shrink: 0; }
  .ogc-grad-dot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); flex-shrink: 0; }
  .ogc-unowned-txt { color: var(--ink-muted); }
  .ogc-open-hint { margin-left: auto; font-weight: 600; color: var(--ink-secondary); }

  .ogc-batch { display: flex; flex-direction: column; gap: 0.625rem; padding: 0.75rem; }
  .ogc-batch-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ogc-batch-id { display: flex; align-items: center; gap: 0.55rem; min-width: 0; text-decoration: none; }
  .ogc-batch-id:hover .ogc-name { text-decoration: underline; text-underline-offset: 2px; }
  .ogc-batch-btns { display: flex; align-items: center; gap: 0.3rem; flex-shrink: 0; }
  .ogc-batch-body {
    display: flex; flex-direction: column; gap: 0.45rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .ogc-batch-controls {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem;
  }
  .ogc-batch-foot { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.6875rem; }
  .ogc-deep-link {
    display: inline-flex; align-items: center; gap: 0.15rem; flex-shrink: 0;
    font-weight: 600; color: var(--ink-secondary);
  }
  .ogc-deep-link:hover { color: var(--ink); text-decoration: underline; text-underline-offset: 2px; }
</style>
