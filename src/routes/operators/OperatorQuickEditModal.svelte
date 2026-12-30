<script lang="ts">
  import { BookOpen, Check, Plus, Swords } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import {
    ensureAtlasCatalog,
    getOperatorAtlasEntry,
    isAtlasCatalogLoaded,
  } from "#lib/domains/atlas";
  import {
    ELEMENT_COLORS,
    ensureCombatCatalog,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import { ensureCombatPresets, isCombatPresetsLoaded } from "#lib/domains/combat/presets";
  import type { CombatElement } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { ensureWeaponsMeta, isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
  import { ELEM_LABELS } from "#lib/i18n/combat-core";
  import { combatOperatorHref, operatorAtlasHref } from "#lib/routes";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import OperatorBuildPanel from "./[slug]/OperatorBuildPanel.svelte";

  let {
    operatorId,
    onClose,
  }: {
    operatorId: OperatorId | null;
    onClose: () => void;
  } = $props();

  let catalogsReady = $state(
    isAtlasCatalogLoaded() &&
      isCombatCatalogLoaded() &&
      isCombatPresetsLoaded() &&
      isWeaponsMetaLoaded(),
  );
  let loadError = $state<string | null>(null);

  $effect(() => {
    if (!operatorId || catalogsReady) return;
    let cancelled = false;
    loadError = null;
    void Promise.all([
      ensureAtlasCatalog(),
      ensureCombatCatalog(),
      ensureCombatPresets(),
      ensureWeaponsMeta(),
    ])
      .then(() => {
        if (!cancelled) catalogsReady = true;
      })
      .catch((err) => {
        if (!cancelled) {
          loadError = err instanceof Error ? err.message : "加载干员配置数据失败";
        }
      });
    return () => {
      cancelled = true;
    };
  });

  const meta = $derived(operatorId ? OPERATOR_META[operatorId] : null);
  const elem = $derived<CombatElement | null>(meta ? (meta.element as CombatElement) : null);
  const entry = $derived(
    operatorId && catalogsReady ? getOperatorAtlasEntry(operatorId) : null,
  );
  const rosterEntry = $derived(operatorId ? rosterStore.roster[operatorId] : undefined);
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const inPlanner = $derived(
    operatorId ? plannerStore.plannedOperatorIds.has(operatorId) : false,
  );
</script>

{#if operatorId && meta}
  <ResponsiveModal open={true} title={meta.name} maxWidth="42rem" {onClose}>
    {#snippet titleExtra()}
      <OperatorAvatar name={operatorId} size="xs" />
      <span class="oqm-rarity tabular-nums" style:color={rarityColorVar(meta.rarity)}>
        {meta.rarity}★
      </span>
      {#if elem}
        <span class="ef-badge" style:color={ELEMENT_COLORS[elem]}>
          {ELEM_LABELS[elem]}
        </span>
      {/if}
      <span class="ef-badge">{WEAPON_TYPE_LABEL[meta.weaponType] ?? "武器"}</span>
    {/snippet}

    {#snippet headerActions()}
      <a
        href={combatOperatorHref(operatorId)}
        class="ef-btn ef-btn--xs"
        title="携带 {meta.name} 前往战斗排轴"
        onclick={onClose}
      >
        <Swords size={11} /><span>排轴</span>
      </a>
      <a
        href={operatorAtlasHref(operatorId)}
        class="ef-btn ef-btn--xs"
        title="查看 {meta.name} 完整技能倍率与配队图鉴"
        onclick={onClose}
      >
        <BookOpen size={11} /><span>图鉴</span>
      </a>
      <button
        type="button"
        aria-pressed={inPlanner}
        class={["ef-btn ef-btn--xs", inPlanner && "ef-btn--accent"]}
        onclick={() =>
          plannerStore.toggleOperator(
            operatorId,
            rosterEntry?.weaponId || undefined,
          )}
      >
        {#if inPlanner}<Check size={11} /><span>规划中</span>{:else}<Plus size={11} /><span>养成</span>{/if}
      </button>
      <button
        type="button"
        aria-pressed={isOwned}
        class={["ef-btn ef-btn--xs", isOwned && "ef-btn--dark"]}
        onclick={() => rosterStore.updateEntry(operatorId, { owned: !isOwned })}
      >
        {#if isOwned}<Check size={11} /><span>已持有</span>{:else}<Plus size={11} /><span>未持有</span>{/if}
      </button>
    {/snippet}

    <div class="oqm-body">
      {#if loadError}
        <div class="ef-empty" role="alert">{loadError}</div>
      {:else if !catalogsReady || !entry}
        <div class="oqm-loading">
          <ProgressBar active label="正在加载干员配置" />
          <span>正在加载练度与配装面板...</span>
        </div>
      {:else}
        <OperatorBuildPanel {entry} {rosterEntry} singleColumn />
      {/if}
    </div>
  </ResponsiveModal>
{/if}

<style>
  .oqm-rarity { font-size: 0.72rem; font-weight: 700; flex-shrink: 0; }
  .oqm-body { display: flex; flex-direction: column; gap: 0.75rem; }
  .oqm-loading {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 8rem;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
</style>
