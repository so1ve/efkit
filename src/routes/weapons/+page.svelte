<script lang="ts">
  import { afterNavigate, replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount, untrack } from "svelte";
  import RosterTabSwitch from "#lib/components/game/RosterTabSwitch.svelte";
  import StandardSelectorModal from "#lib/components/game/StandardSelectorModal.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import { ensureAtlasCatalog, isAtlasCatalogLoaded } from "#lib/domains/atlas";
  import {
    ensureEssenceCatalog,
    getEssenceCatalog,
    isEssenceCatalogLoaded,
    termName,
  } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { ensurePlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
  import {
    ensureWeaponsMeta,
    getAllWeaponsMeta,
    getWeaponMeta,
    isSignatureWeapon,
    isWeaponsMetaLoaded,
    weaponObtainSourceSearchText,
  } from "#lib/domains/weapons/catalog";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { useCatalogGate } from "#lib/utils/catalog-gate.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import type { Snapshot } from "./$types";
  import WeaponDetailModal from "./WeaponDetailModal.svelte";
  import WeaponFilterBar, {
    type WeaponEssenceFilter,
    type WeaponOwnedFilter,
    type WeaponRarityFilter,
    type WeaponSortKey,
    type WeaponSourceFilter,
  } from "./WeaponFilterBar.svelte";
  import WeaponGridCard from "./WeaponGridCard.svelte";
  import WeaponToolbar from "./WeaponToolbar.svelte";

  const gate = useCatalogGate(
    () =>
      isWeaponsMetaLoaded() &&
      isAtlasCatalogLoaded() &&
      isEssenceCatalogLoaded() &&
      isPlannerCatalogLoaded(),
    () =>
      Promise.all([
        ensureWeaponsMeta(),
        ensureAtlasCatalog(),
        ensureEssenceCatalog(),
        ensurePlannerCatalog(),
      ]),
  );

  const allWeapons = $derived(gate.ready ? getAllWeaponsMeta() : []);

  let query = $state("");
  let ownedFilter = $state<WeaponOwnedFilter>("all");
  let rarityFilter = $state<WeaponRarityFilter>("all");
  let sourceFilter = $state<WeaponSourceFilter>("all");
  let typeFilter = $state("all");
  let essenceFilter = $state<WeaponEssenceFilter>("all");
  let sortBy = $state<WeaponSortKey>("default");
  let batchMode = $state(false);
  let selectorOpen = $state(false);
  let activeWeaponId = $state<string | null>(null);

  let initializedWeaponParam = false;
  let pendingWeaponParam: string | null = null;

  onMount(() => {
    const initialQuery = page.url.searchParams.get("q") ?? "";
    if (initialQuery && !query) query = initialQuery;
  });

  $effect(() => {
    if (!gate.ready || initializedWeaponParam) return;
    initializedWeaponParam = true;
    untrack(() => {
      const target = pendingWeaponParam ?? page.url.searchParams.get("weapon");
      pendingWeaponParam = null;
      if (target && getWeaponMeta(target)) {
        activeWeaponId = target;
      }
    });
  });

  afterNavigate(({ from, to, type }) => {
    if (type === "popstate") return;
    const nextWeapon = to?.url.searchParams.get("weapon");
    if (!nextWeapon) return;
    if (!gate.ready) {
      if (from && to && from.route.id === to.route.id) {
        pendingWeaponParam = nextWeapon;
      }
      return;
    }
    if (getWeaponMeta(nextWeapon)) {
      activeWeaponId = nextWeapon;
    }
  });

  export const snapshot: Snapshot<{ query: string; filter: string; batchMode: boolean }> = {
    capture: () => ({
      query,
      filter: JSON.stringify({
        owned: ownedFilter,
        rarity: rarityFilter,
        source: sourceFilter,
        type: typeFilter,
        essence: essenceFilter,
        sort: sortBy,
      }),
      batchMode,
    }),
    restore: (saved) => {
      query = saved.query ?? "";
      batchMode = Boolean(saved.batchMode);
      try {
        const p = JSON.parse(saved.filter) as Record<string, unknown>;
        if (
          p.owned === "all" ||
          p.owned === "owned" ||
          p.owned === "unowned" ||
          p.owned === "equipped" ||
          p.owned === "idle"
        ) {
          ownedFilter = p.owned;
        }
        if (p.rarity === "all" || p.rarity === "6" || p.rarity === "5" || p.rarity === "4" || p.rarity === "3") {
          rarityFilter = p.rarity;
        }
        if (
          p.source === "all" ||
          p.source === "limited_signature" ||
          p.source === "standard_signature" ||
          p.source === "battle_pass" ||
          p.source === "standard" ||
          p.source === "activity" ||
          p.source === "explore"
        ) {
          sourceFilter = p.source;
        }
        if (typeof p.type === "string") typeFilter = p.type;
        if (p.essence === "all" || p.essence === "graduated" || p.essence === "queued" || p.essence === "pending") {
          essenceFilter = p.essence;
        }
        if (p.sort === "default" || p.sort === "level" || p.sort === "rarity" || p.sort === "name") {
          sortBy = p.sort;
        }
      } catch {
        // Ignore malformed snapshot payload
      }
    },
  };

  function currentHref(): string {
    return typeof window !== "undefined" ? window.location.href : page.url.href;
  }

  function handleQueryChange(next: string) {
    query = next;
    const baseHref = currentHref();
    const url = new URL(baseHref);
    const trimmed = next.trim();
    if (trimmed) url.searchParams.set("q", trimmed);
    else url.searchParams.delete("q");
    if (url.href !== baseHref) void replaceState(url, page.state);
  }

  function openWeaponDetail(weaponId: string | null) {
    activeWeaponId = weaponId;
    const baseHref = currentHref();
    const url = new URL(baseHref);
    if (weaponId) url.searchParams.set("weapon", weaponId);
    else url.searchParams.delete("weapon");
    if (url.href !== baseHref) void replaceState(url, page.state);
  }

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const essenceCatalog = $derived(gate.ready ? getEssenceCatalog() : null);
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const selectedSet = $derived(new Set(essenceStore.selectedWeaponIds));
  const equippedByWeapon = $derived(rosterStore.equippedByWeapon);
  const activeSquadWeaponIds = $derived(
    new Set(
      combatStore.resolvedSquad
        .map((s) => s.weaponId)
        .filter((wid): wid is string => Boolean(wid)),
    ),
  );

  const stats = $derived.by(() => {
    let owned = 0;
    let equipped = 0;
    let graduated = 0;
    for (const w of allWeapons) {
      if (rosterStore.isWeaponOwned(w.id)) owned++;
      if ((equippedByWeapon.get(w.id)?.length ?? 0) > 0) equipped++;
      if (gradSet.has(w.id)) graduated++;
    }
    return { total: allWeapons.length, owned, equipped, graduated };
  });

  const filtered = $derived.by(() => {
    if (!gate.ready || !essenceCatalog) return [];
    const q = query.trim().toLowerCase();
    const list = allWeapons.filter((w) => {
      const isOwned = rosterStore.isWeaponOwned(w.id);
      const owners = equippedByWeapon.get(w.id) ?? [];
      const isEquipped = owners.length > 0;
      const ew = essenceCatalog.weapons[w.id];
      const isGrad = gradSet.has(w.id);
      const isQueued = selectedSet.has(w.id) && !isGrad;

      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (ownedFilter === "equipped" && !isEquipped) return false;
      if (ownedFilter === "idle" && (!isOwned || isEquipped)) return false;
      if (rarityFilter !== "all" && String(w.rarity) !== rarityFilter) return false;
      if (sourceFilter !== "all" && w.obtainSource !== sourceFilter) return false;
      if (typeFilter !== "all" && String(w.weaponType) !== typeFilter) return false;
      if (essenceFilter === "graduated" && !isGrad) return false;
      if (essenceFilter === "queued" && !isQueued) return false;
      if (essenceFilter === "pending" && (!ew || isGrad)) return false;

      if (!q) return true;
      const ownerNames = owners.map((id) => OPERATOR_META[id].name).join(" ");
      const sigNames = w.signatureFor.map((id) => OPERATOR_META[id].name).join(" ");
      const recNames = w.recommendedFor.map((id) => OPERATOR_META[id].name).join(" ");
      const termNames = ew ? `${ew.terms.map(termName).join(" ")} ${ew.specialtySkill}` : "";
      const sourceText = weaponObtainSourceSearchText(w.obtainSource);
      const hay = `${w.name} ${w.enName} ${sourceText} ${WEAPON_TYPE_LABEL[w.weaponType] ?? ""} ${ownerNames} ${sigNames} ${recNames} ${termNames}`.toLowerCase();
      return hay.includes(q);
    });

    return [...list].sort((a, b) => {
      const pa = rosterStore.getWeaponProgress(a.id);
      const pb = rosterStore.getWeaponProgress(b.id);
      const aOwned = pa.owned ? 1 : 0;
      const bOwned = pb.owned ? 1 : 0;
      const aLv = aOwned ? pa.breakStage * 100 + pa.level : -1;
      const bLv = bOwned ? pb.breakStage * 100 + pb.level : -1;

      if (sortBy === "name") {
        return a.name.localeCompare(b.name, "zh-CN");
      }
      if (sortBy === "rarity") {
        if (a.rarity !== b.rarity) return b.rarity - a.rarity;
        if (aOwned !== bOwned) return bOwned - aOwned;
      } else if (sortBy === "level") {
        if (aOwned !== bOwned) return bOwned - aOwned;
        if (aLv !== bLv) return bLv - aLv;
      } else {
        if (hasPersonalData && aOwned !== bOwned) return bOwned - aOwned;
        const aEq = (equippedByWeapon.get(a.id)?.length ?? 0) > 0 ? 1 : 0;
        const bEq = (equippedByWeapon.get(b.id)?.length ?? 0) > 0 ? 1 : 0;
        if (hasPersonalData && aEq !== bEq) return bEq - aEq;
      }

      if (a.rarity !== b.rarity) return b.rarity - a.rarity;
      const aSig = isSignatureWeapon(a.obtainSource) ? 1 : 0;
      const bSig = isSignatureWeapon(b.obtainSource) ? 1 : 0;
      if (aSig !== bSig) return bSig - aSig;
      return a.name.localeCompare(b.name, "zh-CN");
    });
  });

  function resetFilters() {
    handleQueryChange("");
    ownedFilter = "all";
    rarityFilter = "all";
    sourceFilter = "all";
    typeFilter = "all";
    essenceFilter = "all";
  }
</script>

<svelte:head>
  <title>武器库与图鉴 | EFKit</title>
</svelte:head>

{#if gate.ready}
  <div class="wpn-page">
    <RosterTabSwitch active="weapons" />

    <section data-tour="weapons-toolbar" class="ef-panel wpn-toolbar">
      <WeaponToolbar
        ownedCount={stats.owned}
        totalCount={stats.total}
        equippedCount={stats.equipped}
        graduatedCount={stats.graduated}
        {hasPersonalData}
        bind:batchMode
        onOpenStandardSelector={() => (selectorOpen = true)}
      />
      <WeaponFilterBar
        {query}
        bind:ownedFilter
        bind:rarityFilter
        bind:sourceFilter
        bind:typeFilter
        bind:essenceFilter
        bind:sortBy
        onQueryChange={handleQueryChange}
        onReset={resetFilters}
      />
    </section>

    {#if filtered.length === 0}
      <div class="ef-empty">
        <span>当前筛选条件下没有匹配的武器。</span>
        <button type="button" class="ef-btn ef-btn--sm" onclick={resetFilters}>
          重置筛选条件
        </button>
      </div>
    {:else}
      <div class={["wpn-grid", batchMode && "is-batch"]}>
        {#each filtered as weapon (weapon.id)}
          <WeaponGridCard
            {weapon}
            equippedBy={equippedByWeapon.get(weapon.id) ?? []}
            {batchMode}
            inActiveSquad={activeSquadWeaponIds.has(weapon.id)}
            onOpenDetail={(wid) => openWeaponDetail(wid)}
          />
        {/each}
      </div>
    {/if}

    <WeaponDetailModal weaponId={activeWeaponId} onClose={() => openWeaponDetail(null)} />
    <StandardSelectorModal bind:open={selectorOpen} initialTab="weapons" />
  </div>
{:else if gate.error}
  <div class="ef-empty" role="alert">
    <span>武器数据加载失败：{gate.error}</span>
    <button type="button" class="ef-btn ef-btn--sm" onclick={gate.retry}>
      重试
    </button>
  </div>
{:else}
  <ProgressBar fixedTop active label="正在加载武器数据" />
{/if}

<style>
  .wpn-page { display: flex; flex-direction: column; gap: 0.75rem; max-width: 78rem; margin: 0 auto; }
  .wpn-toolbar { display: flex; flex-direction: column; gap: 0.65rem; padding: 0.75rem 0.9rem; }
  .wpn-grid { display: grid; grid-template-columns: repeat(1, minmax(0, 1fr)); gap: 0.625rem; }
  @media (min-width: 640px) { .wpn-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .wpn-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .wpn-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .wpn-grid.is-batch { grid-template-columns: repeat(1, minmax(0, 1fr)); }
  @media (min-width: 768px) { .wpn-grid.is-batch { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .wpn-grid.is-batch { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
