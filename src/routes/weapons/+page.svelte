<script lang="ts">
  import { afterNavigate, replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import RosterTabSwitch from "#lib/components/game/RosterTabSwitch.svelte";
  import { getEssenceCatalog, termName } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getAllWeaponsMeta, getWeaponMeta } from "#lib/domains/weapons/catalog";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import type { Snapshot } from "./$types";
  import WeaponDetailModal from "./WeaponDetailModal.svelte";
  import WeaponFilterBar, {
    type WeaponEssenceFilter,
    type WeaponOwnedFilter,
    type WeaponRarityFilter,
  } from "./WeaponFilterBar.svelte";
  import WeaponGridCard from "./WeaponGridCard.svelte";
  import WeaponToolbar from "./WeaponToolbar.svelte";

  const allWeapons = getAllWeaponsMeta();

  let query = $state("");
  let ownedFilter = $state<WeaponOwnedFilter>("all");
  let rarityFilter = $state<WeaponRarityFilter>("all");
  let typeFilter = $state("all");
  let essenceFilter = $state<WeaponEssenceFilter>("all");
  let batchMode = $state(false);
  let activeWeaponId = $state<string | null>(null);

  onMount(() => {
    const initialQuery = page.url.searchParams.get("q") ?? "";
    if (initialQuery && !query) query = initialQuery;
    const initialWeapon = page.url.searchParams.get("weapon");
    if (initialWeapon && getWeaponMeta(initialWeapon)) {
      activeWeaponId = initialWeapon;
    }
  });

  afterNavigate(({ to, type }) => {
    if (type === "popstate") return;
    const nextWeapon = to?.url.searchParams.get("weapon");
    if (nextWeapon && getWeaponMeta(nextWeapon)) {
      activeWeaponId = nextWeapon;
    }
  });

  export const snapshot: Snapshot<{ query: string; filter: string; batchMode: boolean }> = {
    capture: () => ({
      query,
      filter: JSON.stringify({
        owned: ownedFilter,
        rarity: rarityFilter,
        type: typeFilter,
        essence: essenceFilter,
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
        if (typeof p.type === "string") typeFilter = p.type;
        if (p.essence === "all" || p.essence === "graduated" || p.essence === "queued" || p.essence === "pending") {
          essenceFilter = p.essence;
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

  const essenceCatalog = $derived(getEssenceCatalog());
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const selectedSet = $derived(new Set(essenceStore.selectedWeaponIds));
  const equippedByWeapon = $derived(rosterStore.equippedByWeapon);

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
      if (typeFilter !== "all" && String(w.weaponType) !== typeFilter) return false;
      if (essenceFilter === "graduated" && !isGrad) return false;
      if (essenceFilter === "queued" && !isQueued) return false;
      if (essenceFilter === "pending" && (!ew || isGrad)) return false;

      if (!q) return true;
      const ownerNames = owners.map((id) => OPERATOR_META[id].name).join(" ");
      const sigNames = w.signatureFor.map((id) => OPERATOR_META[id].name).join(" ");
      const recNames = w.recommendedFor.map((id) => OPERATOR_META[id].name).join(" ");
      const termNames = ew ? `${ew.terms.map(termName).join(" ")} ${ew.specialtySkill}` : "";
      const hay = `${w.name} ${w.enName} ${WEAPON_TYPE_LABEL[w.weaponType] ?? ""} ${ownerNames} ${sigNames} ${recNames} ${termNames}`.toLowerCase();
      return hay.includes(q);
    });

    // Show owned & equipped weapons first in browse view when not filtered solely by unowned
    return list.sort((a, b) => {
      const aOwned = rosterStore.isWeaponOwned(a.id) ? 1 : 0;
      const bOwned = rosterStore.isWeaponOwned(b.id) ? 1 : 0;
      if (aOwned !== bOwned) return bOwned - aOwned;
      const aEq = (equippedByWeapon.get(a.id)?.length ?? 0) > 0 ? 1 : 0;
      const bEq = (equippedByWeapon.get(b.id)?.length ?? 0) > 0 ? 1 : 0;
      if (aEq !== bEq) return bEq - aEq;
      if (a.rarity !== b.rarity) return b.rarity - a.rarity;
      const aSig = a.signatureFor.length > 0 ? 1 : 0;
      const bSig = b.signatureFor.length > 0 ? 1 : 0;
      if (aSig !== bSig) return bSig - aSig;
      return a.name.localeCompare(b.name, "zh-CN");
    });
  });

  function resetFilters() {
    handleQueryChange("");
    ownedFilter = "all";
    rarityFilter = "all";
    typeFilter = "all";
    essenceFilter = "all";
  }
</script>

<svelte:head>
  <title>武器库与图鉴 | EFKit</title>
</svelte:head>

<div class="wpn-page">
  <RosterTabSwitch active="weapons" />

  <section data-tour="weapons-toolbar" class="ef-panel wpn-toolbar">
    <WeaponToolbar
      ownedCount={stats.owned}
      totalCount={stats.total}
      equippedCount={stats.equipped}
      graduatedCount={stats.graduated}
      bind:batchMode
    />
    <WeaponFilterBar
      {query}
      bind:ownedFilter
      bind:rarityFilter
      bind:typeFilter
      bind:essenceFilter
      onQueryChange={handleQueryChange}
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
          onOpenDetail={(wid) => openWeaponDetail(wid)}
        />
      {/each}
    </div>
  {/if}

  <WeaponDetailModal weaponId={activeWeaponId} onClose={() => openWeaponDetail(null)} />
</div>

<style>
  .wpn-page { display: flex; flex-direction: column; gap: 0.875rem; max-width: 76rem; margin: 0 auto; }
  .wpn-toolbar { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem 1rem; }
  .wpn-grid { display: grid; grid-template-columns: repeat(1, minmax(0, 1fr)); gap: 0.625rem; }
  @media (min-width: 640px) { .wpn-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .wpn-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .wpn-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .wpn-grid.is-batch { grid-template-columns: repeat(1, minmax(0, 1fr)); }
  @media (min-width: 768px) { .wpn-grid.is-batch { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .wpn-grid.is-batch { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
