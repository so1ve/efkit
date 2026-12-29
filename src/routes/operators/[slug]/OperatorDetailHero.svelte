<script lang="ts">
  import { ArrowRight, Check, Plus, SlidersHorizontal, Swords } from "@lucide/svelte";
  import { detectActiveSuitId } from "#lib/components/game/equip-helpers";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import {
    ELEMENT_COLORS,
    getCombatCatalog,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import {
    decomposeWeaponRanks,
    formatPotentialLabel,
  } from "#lib/domains/operators/progression";
  import { getPlannerCatalog } from "#lib/domains/planner/catalog";
  import { computeGoalCost } from "#lib/domains/planner/cost";
  import { resolveGoalWithRoster, type UpgradeGoal } from "#lib/domains/planner/goal";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { ATTR_KEY_LABELS, ELEM_LABELS } from "#lib/i18n/combat-core";
  import { combatOperatorHref, plannerHref } from "#lib/routes";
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
    entry,
    rosterEntry,
    plannedGoal,
    activeTab,
    onSelectTab,
  }: {
    entry: OperatorAtlasEntry;
    rosterEntry?: OperatorProfileEntry;
    plannedGoal?: UpgradeGoal;
    activeTab: "dossier" | "build";
    onSelectTab: (tab: "dossier" | "build") => void;
  } = $props();

  const op = $derived(entry.op);
  const built = $derived(
    rosterStore.resolveBuild(op.id, essenceStore.graduatedWeaponIds),
  );
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const equippedWeaponId = $derived(built.hasExplicitWeapon ? (rosterEntry?.weaponId ?? "") : "");
  const curWpn = $derived(
    equippedWeaponId ? getPlannerCatalog().weapons[equippedWeaponId] : undefined,
  );
  const wpnPot = $derived(
    equippedWeaponId
      ? decomposeWeaponRanks(built.weapon.ranks, weaponSkillCountFor(equippedWeaponId)).potential
      : 0,
  );
  const activeSuitName = $derived.by(() => {
    if (!built.equipIds || !isCombatCatalogLoaded()) return null;
    const suitId = detectActiveSuitId(built.equipIds);
    return suitId ? (getCombatCatalog().suits[suitId]?.name ?? null) : null;
  });
  const resolvedGoal = $derived(
    plannedGoal
      ? resolveGoalWithRoster(plannedGoal, rosterEntry, rosterStore.weapons)
      : null,
  );
  const plannedCost = $derived(
    plannedGoal
      ? computeGoalCost(plannedGoal, rosterEntry, rosterStore.weapons)
      : null,
  );
  const skillSummary = $derived.by(() => {
    if (!rosterEntry) return "";
    const allSame = rosterEntry.skills.every((v) => v === rosterEntry.skills[0]);
    return allSame
      ? `四技能 ${formatSkillLevel(rosterEntry.skills[0])}`
      : `技能 ${rosterEntry.skills.map(formatSkillLevel).join("/")}`;
  });
</script>

<section class="ef-panel odh-card">
  <div class="odh-id">
    <div class="odh-portrait">
      <OperatorAvatar name={op.id} size="xl" />
      <span class="odh-rbar" aria-hidden="true" style:background={rarityColorVar(op.rarity)}></span>
    </div>
    <div class="odh-meta">
      <div class="odh-name-line">
        <h1>{op.name}</h1>
        <span class="odh-en">{op.enName}</span>
        <span class="odh-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
          {op.rarity}★
        </span>
      </div>
      <div class="odh-tags">
        <span class="ef-badge" style:color={ELEMENT_COLORS[op.element]}>
          {ELEM_LABELS[op.element]}
        </span>
        {#if entry.professionLabel}
          <span class="ef-badge">{entry.professionLabel}</span>
        {/if}
        <span class="ef-badge">{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</span>
        <span class="ef-badge">
          主 {ATTR_KEY_LABELS[op.mainAttr]} / 副 {ATTR_KEY_LABELS[op.subAttr]}
        </span>
      </div>
    </div>
  </div>

  {#if isOwned || plannedGoal}
    <div class="odh-strip tabular-nums">
      {#if isOwned && rosterEntry}
        <button
          type="button"
          aria-current={activeTab === "build" ? "true" : undefined}
          aria-label="查看或编辑 {op.name} 练度与配装"
          class={["odh-pill", activeTab === "build" && "is-active"]}
          onclick={() => onSelectTab("build")}
        >
          <SlidersHorizontal size={12} />
          <strong class="odh-seg">
            {ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.{rosterEntry.level}
          </strong>
          <span class="odh-seg">{formatPotentialLabel(rosterEntry.potential)}</span>
          <span class="ef-divider-slash" aria-hidden="true">/</span>
          <span class="odh-seg">{skillSummary}</span>
          {#if curWpn}
            <span class="ef-divider-slash" aria-hidden="true">/</span>
            <span class="odh-wpn-seg">
              <EnhancedImg picture={getWeaponPicture(curWpn.icon)} alt="" class="odh-wpn-ic" />
              <span class="ef-trunc">{curWpn.name}</span>
              <span class="odh-seg">
                Lv.{built.weapon.level}{wpnPot > 0 ? ` ${formatPotentialLabel(wpnPot)}` : ""}
              </span>
            </span>
          {:else}
            <span class="ef-divider-slash" aria-hidden="true">/</span>
            <span class="odh-seg">未装武器</span>
          {/if}
          {#if activeSuitName}
            <span class="ef-divider-slash" aria-hidden="true">/</span>
            <span class="odh-seg">{activeSuitName} 3件 +{built.equipForge}</span>
          {/if}
        </button>
      {/if}

      {#if resolvedGoal && plannedCost}
        <a href={plannerHref()} class="odh-goal-link">
          <span>
            养成规划 E{resolvedGoal.curElite} Lv.{resolvedGoal.curLevel} → E{resolvedGoal.targetElite} Lv.{resolvedGoal.targetLevel}（约 {Math.ceil(plannedCost.sanityEquiv)} 理智）
          </span>
          <ArrowRight size={12} />
        </a>
      {/if}
    </div>
  {/if}

  <div data-tour="atlas-links" class="odh-links">
    <a href={combatOperatorHref(op.id)} class="ef-btn ef-btn--primary">
      <Swords size={14} /><span>进入排轴</span>
    </a>
    <button
      type="button"
      aria-pressed={Boolean(plannedGoal)}
      class={["ef-btn", Boolean(plannedGoal) && "ef-btn--accent"]}
      onclick={() => plannerStore.toggleOperator(op.id, equippedWeaponId || undefined)}
    >
      {#if plannedGoal}
        <Check size={14} /><span>已在养成</span>
      {:else}
        <Plus size={14} /><span>加入养成</span>
      {/if}
    </button>
    <button
      type="button"
      aria-pressed={isOwned}
      class={["ef-btn", isOwned && "ef-btn--dark"]}
      onclick={() => rosterStore.updateEntry(op.id, { owned: !isOwned })}
    >
      {#if isOwned}<Check size={14} /><span>已持有</span>{:else}<Plus size={14} /><span>未持有</span>{/if}
    </button>
  </div>
</section>

<style>
  .odh-card {
    display: grid; grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center; gap: 0.75rem 1.5rem; padding: 0.875rem 1rem;
  }
  .odh-id { display: flex; align-items: center; gap: 0.875rem; min-width: 0; }
  .odh-portrait { display: flex; position: relative; border-radius: var(--radius-md); overflow: hidden; border: 1px solid var(--border); flex-shrink: 0; }
  .odh-rbar { position: absolute; inset-inline: 0; bottom: 0; height: 3px; }
  .odh-meta { min-width: 0; display: flex; flex-direction: column; gap: 0.35rem; }
  .odh-name-line { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.5rem; }
  .odh-name-line h1 { margin: 0; font-size: 1.25rem; font-weight: 800; color: var(--ink); letter-spacing: -0.01em; }
  .odh-en { font-size: 0.75rem; color: var(--ink-muted); }
  .odh-rarity { font-size: 0.875rem; font-weight: 700; }
  .odh-tags { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .odh-links { grid-column: 3; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .odh-strip {
    display: flex; flex-direction: column; align-items: flex-start; gap: 0.375rem; min-width: 0;
  }
  .odh-pill {
    display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.25rem 0.35rem;
    min-width: 0; max-width: 100%; text-align: left;
    padding: 0.3rem 0.6rem; border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    font-size: 0.72rem; color: var(--ink-secondary);
    transition: border-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .odh-pill:hover, .odh-pill.is-active { border-color: var(--border-strong); color: var(--ink); }
  .odh-pill strong { color: var(--ink); }
  .odh-seg { white-space: nowrap; flex-shrink: 0; }
  .odh-wpn-seg { display: inline-flex; align-items: center; gap: 0.25rem; min-width: 0; max-width: 100%; }
  :global(.odh-wpn-ic) { width: 0.95rem; height: 0.95rem; object-fit: contain; flex-shrink: 0; }
  .odh-goal-link {
    display: inline-flex; align-items: center; gap: 0.3rem;
    font-size: 0.72rem; font-weight: 600; color: var(--ink-secondary);
  }
  .odh-goal-link:hover { color: var(--ink); text-decoration: underline; text-underline-offset: 2px; }
  @media (max-width: 1023px) {
    .odh-card { grid-template-columns: minmax(0, 1fr) auto; }
    .odh-links { grid-area: 1 / 2; }
    .odh-strip { grid-column: 1 / -1; flex-direction: row; flex-wrap: wrap; align-items: center; }
  }
  @media (max-width: 767px) {
    .odh-card { grid-template-columns: minmax(0, 1fr); padding: 0.75rem; gap: 0.5rem; }
    .odh-links { grid-area: auto; }
    .odh-pill { padding-inline: 0.45rem; gap: 0.25rem; }
    .ef-divider-slash { margin-inline: 0.125rem; }
    .odh-id { gap: 0.625rem; }
    .odh-links > .ef-btn { flex: 1 1 auto; }
  }
</style>
