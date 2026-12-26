<script lang="ts">
  import { afterNavigate, replaceState } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";
  import { getEssenceCatalog, getEssenceWeapon, hasEssenceWeapon } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { defaultWeaponForOperator } from "#lib/domains/planner/catalog";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import type { Snapshot } from "./$types";
  import EssenceEngraveRecommendations from "./EssenceEngraveRecommendations.svelte";
  import EssenceRawLookup from "./EssenceRawLookup.svelte";
  import EssenceWeaponQueue from "./EssenceWeaponQueue.svelte";
  import type { EquippedWeaponOwner } from "./EssenceWeaponRow.svelte";

  type ViewTab = "engrave" | "raw";

  const VIEW_TABS: readonly TabItem<ViewTab>[] = [
    { value: "engrave", label: "最优淤积点与预刻写" },
    { value: "raw", label: "掉落基质防误拆速查" },
  ];

  const MODE_OPTIONS = [
    { value: "engrave" as const, label: "预刻写联刷" },
    { value: "raw" as const, label: "无券裸刷" },
  ];

  const REGION_OPTIONS = [
    { value: "all" as const, label: "全地区" },
    { value: "四号谷地" as const, label: "谷地" },
    { value: "武陵" as const, label: "武陵" },
  ];

  let viewTab = $state<ViewTab>("engrave");
  let regionFilter = $state<"all" | "四号谷地" | "武陵">("all");
  let focusWeaponId = $state<string | null>(null);

  export const snapshot: Snapshot<{
    focusWeaponId: string | null;
    viewTab: "engrave" | "raw";
  }> = {
    capture: () => ({ focusWeaponId, viewTab }),
    restore: (value) => {
      focusWeaponId = value.focusWeaponId;
      viewTab = value.viewTab;
    },
  };

  onMount(() => {
    const cat = getEssenceCatalog();
    plannerStore.hydrateMissingWeaponIds();
    essenceStore.reconcileWithCatalog();
    const initialFocus = page.url.searchParams.get("focus");
    if (hasEssenceWeapon(cat, initialFocus) && !focusWeaponId) {
      focusWeaponId = initialFocus;
    } else if (focusWeaponId && !hasEssenceWeapon(cat, focusWeaponId)) {
      focusWeaponId = null;
    }
    essenceStore.ensureInitialized([
      ...plannerStore.weaponIds,
      ...rosterStore.weaponIds.slice(0, 5),
    ]);
    if (hasEssenceWeapon(cat, focusWeaponId)) {
      essenceStore.ensureSelected(focusWeaponId);
    }
  });

  afterNavigate(({ to, type }) => {
    if (type === "popstate") return;
    const cat = getEssenceCatalog();
    const nextFocus = to?.url.searchParams.get("focus");
    if (hasEssenceWeapon(cat, nextFocus)) {
      essenceStore.ensureSelected(nextFocus);
      focusWeaponId = nextFocus;
      viewTab = "engrave";
    }
  });

  const catalog = $derived(getEssenceCatalog());
  const gradSet = $derived(new Set(essenceStore.graduatedWeaponIds));
  const activeTargetIds = $derived(
    essenceStore.selectedWeaponIds.filter(
      (id) => hasEssenceWeapon(catalog, id) && !gradSet.has(id),
    ),
  );
  const effectiveFocusId = $derived(
    focusWeaponId &&
      hasEssenceWeapon(catalog, focusWeaponId) &&
      activeTargetIds.includes(focusWeaponId)
      ? focusWeaponId
      : null,
  );

  const equippedOwnerByWeapon = $derived.by(() => {
    const map = new Map<string, EquippedWeaponOwner>();
    const entries = Object.values(rosterStore.roster).filter((entry) => entry.owned);
    for (const entry of entries) {
      if (entry.weaponId && !map.has(entry.weaponId)) {
        map.set(entry.weaponId, {
          operatorId: entry.id,
          name: OPERATOR_META[entry.id].name,
          weaponLevel: entry.weaponLevel,
        });
      }
    }
    for (const entry of entries) {
      if (entry.weaponId) continue;
      const wid = defaultWeaponForOperator(entry.id);
      if (wid && !map.has(wid)) {
        map.set(wid, {
          operatorId: entry.id,
          name: OPERATOR_META[entry.id].name,
          weaponLevel: entry.weaponLevel,
        });
      }
    }
    return map;
  });

  function setFocusWeapon(wid: string | null) {
    focusWeaponId = wid;
    if (wid) viewTab = "engrave";
    const url = new URL(page.url.href);
    if (wid) url.searchParams.set("focus", wid);
    else url.searchParams.delete("focus");
    void replaceState(url, page.state);
  }
</script>

<svelte:head>
  <title>武器基质联刷 | efkit</title>
</svelte:head>

<div class="es-grid">
  <div class="es-left">
    <EssenceWeaponQueue
      {activeTargetIds}
      {effectiveFocusId}
      {equippedOwnerByWeapon}
      onFocusWeapon={setFocusWeapon}
    />
  </div>

  <div data-tour="essence-step2" class="es-right">
    <section class="ef-panel ef-panel--clip">
      <header data-tour="essence-mode" class="es-head">
        <div class="es-head-left">
          <span class="ef-step-num">2</span>
          <TabsBar
            bind:value={viewTab}
            items={VIEW_TABS}
            variant="segment"
            size="sm"
            ariaLabel="基质工具视图"
          />
          <HelpTip title="基质预刻写联刷原理">
            <p>每个重度能量淤积点包含 5 种基础属性、8 种附加属性与 8 种技能属性。裸刷单把武器全中仅 1/320（0.31%）。</p>
            <p>使用刻写券预刻写限定 3 种基础属性 + 锁定 1 条附加或技能属性后，可能组合降至 24 种（4.17%，提升 13.3 倍）。</p>
          </HelpTip>
        </div>

        {#if viewTab === "engrave"}
          <div class="es-head-right">
            <SegmentedControl
              value={essenceStore.mode}
              ariaLabel="刻写券策略"
              options={MODE_OPTIONS}
              onchange={(m) => essenceStore.setMode(m)}
            />
            <SegmentedControl
              value={regionFilter}
              ariaLabel="地区筛选"
              options={REGION_OPTIONS}
              onchange={(v) => (regionFilter = v)}
            />
          </div>
        {/if}
      </header>

      {#if viewTab === "engrave" && activeTargetIds.length > 1}
        <div class="es-focus-bar" role="group" aria-label="按目标武器筛选刷取方案">
          <span class="es-focus-label">目标筛选</span>
          <button
            type="button"
            class={["ef-btn ef-btn--sm", effectiveFocusId === null && "ef-btn--dark"]}
            onclick={() => setFocusWeapon(null)}
          >
            全部联刷 ({activeTargetIds.length})
          </button>
          {#each activeTargetIds as wid (wid)}
            {const w = $derived(getEssenceWeapon(catalog, wid))}
            {#if w}
              <button
                type="button"
                class={["ef-btn ef-btn--sm", effectiveFocusId === w.id && "es-focus-active"]}
                onclick={() => setFocusWeapon(effectiveFocusId === w.id ? null : w.id)}
              >
                <EnhancedImg picture={getWeaponPicture(w.icon)} alt="" class="es-focus-ic" />
                <span>{w.name}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}

      {#if viewTab === "engrave"}
        <EssenceEngraveRecommendations
          {activeTargetIds}
          {effectiveFocusId}
          {regionFilter}
          onFocusWeapon={setFocusWeapon}
        />
      {:else}
        <EssenceRawLookup {equippedOwnerByWeapon} />
      {/if}
    </section>
  </div>
</div>

<style>
  .es-grid { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .es-grid { grid-template-columns: minmax(0, 5fr) minmax(0, 7fr); gap: 1.25rem; } }
  .es-left, .es-right { min-width: 0; }
  .es-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.75rem 1rem; border-bottom: 1px solid var(--border-subtle); }
  .es-head-left, .es-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .es-focus-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; padding: 0.625rem 1rem; border-bottom: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .es-focus-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); margin-right: 0.25rem; }
  .es-focus-active { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  :global(.es-focus-ic) { width: 1rem; height: 1rem; object-fit: contain; }
</style>
