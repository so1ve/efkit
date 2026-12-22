<script lang="ts">
  import { ESSENCE_CATALOG } from "#lib/essence-data";
  import { account } from "#stores/account.svelte";
  import { HelpTip, SegmentedControl } from "#ui/index";
  import EssenceEngraveRecommendations from "./EssenceEngraveRecommendations.svelte";
  import EssenceRawLookup from "./EssenceRawLookup.svelte";
  import EssenceWeaponQueue from "./EssenceWeaponQueue.svelte";

  let { focusWeaponId: initialFocus = null }: { focusWeaponId?: string | null } = $props();

  let rightView = $state<"recommend" | "lookup">("recommend");
  let regionFilter = $state<"all" | "四号谷地" | "武陵">("all");
  let focusWeaponId = $state<string | null>(null);
  let lastInitial = $state<string | null>(null);

  $effect(() => {
    if (initialFocus && initialFocus !== lastInitial) {
      lastInitial = initialFocus;
      rightView = "recommend";
      focusWeaponId = initialFocus;
    }
  });

  const gradSet = $derived(new Set(account.essenceState.graduatedWeaponIds));
  const activeTargetIds = $derived(
    account.essenceState.selectedWeaponIds.filter((id) => !gradSet.has(id))
  );
  const effectiveFocusId = $derived(
    focusWeaponId && activeTargetIds.includes(focusWeaponId) ? focusWeaponId : null
  );

  const equippedOwnerByWeapon = $derived.by(() => {
    const map = new Map<string, { name: string; weaponLevel: number }>();
    for (const entry of Object.values(account.profileRoster)) {
      if (entry.owned && entry.weaponId && !map.has(entry.weaponId)) {
        map.set(entry.weaponId, { name: entry.name, weaponLevel: entry.weaponLevel });
      }
    }
    return map;
  });
</script>

<div class="es-grid">
  <div class="es-left">
    <EssenceWeaponQueue
      {activeTargetIds}
      {effectiveFocusId}
      {equippedOwnerByWeapon}
      onFocusWeapon={(wid) => {
        focusWeaponId = wid;
        rightView = "recommend";
      }}
    />
  </div>

  <div data-tour="essence-step2" class="es-right">
    <section class="ef-panel es-panel">
      <header data-tour="essence-mode" class="es-head">
        <div class="es-head-left">
          <span class="es-num">2</span>
          <SegmentedControl
            value={rightView}
            ariaLabel="基质工具视图"
            options={[
              { value: "recommend", label: "最优淤积点与预刻写" },
              { value: "lookup", label: "掉落基质防误拆速查" },
            ]}
            onchange={(v) => (rightView = v)}
          />
          <HelpTip title="基质预刻写联刷原理">
            <p>每个重度能量淤积点包含 5 种基础属性、8 种附加属性与 8 种技能属性。裸刷单把武器全中仅 1/320（0.31%）。</p>
            <p>使用刻写券预刻写限定 3 种基础属性 + 锁定 1 条附加或技能属性后，可能组合降至 24 种（4.17%，提升 13.3 倍）。</p>
          </HelpTip>
        </div>

        {#if rightView === "recommend"}
          <div class="es-head-right">
            <SegmentedControl
              value={account.essenceState.mode}
              ariaLabel="刻写券策略"
              options={[
                { value: "engrave", label: "预刻写联刷" },
                { value: "raw", label: "无券裸刷" },
              ]}
              onchange={(m) =>
                account.setEssenceState((prev) => ({ ...prev, mode: m }), {
                  label: m === "engrave" ? "切换为预刻写联刷" : "切换为无券裸刷",
                })}
            />
            <SegmentedControl
              value={regionFilter}
              ariaLabel="地区筛选"
              options={[
                { value: "all", label: "全地区" },
                { value: "四号谷地", label: "谷地" },
                { value: "武陵", label: "武陵" },
              ]}
              onchange={(v) => (regionFilter = v)}
            />
          </div>
        {/if}
      </header>

      {#if rightView === "recommend" && activeTargetIds.length > 1}
        <div class="es-focus-bar" role="group" aria-label="按目标武器筛选刷取方案">
          <span class="es-focus-label">目标筛选</span>
          <button
            type="button"
            class={["ef-btn ef-btn--sm", effectiveFocusId === null && "ef-btn--dark"]}
            onclick={() => (focusWeaponId = null)}
          >
            全部联刷 ({activeTargetIds.length})
          </button>
          {#each activeTargetIds as wid (wid)}
            {const w = $derived(ESSENCE_CATALOG.weapons[wid])}
            {#if w}
              <button
                type="button"
                class={["ef-btn ef-btn--sm", effectiveFocusId === w.id && "es-focus-active"]}
                onclick={() => (focusWeaponId = effectiveFocusId === w.id ? null : w.id)}
              >
                <img src={w.icon} alt="" class="es-focus-ic" /><span>{w.name}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}

      {#if rightView === "recommend"}
        <EssenceEngraveRecommendations
          {activeTargetIds}
          {effectiveFocusId}
          {regionFilter}
          onFocusWeapon={(wid) => (focusWeaponId = wid)}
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
  .es-panel { overflow: hidden; }
  .es-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.75rem 1rem; border-bottom: 1px solid var(--border-subtle);
  }
  .es-head-left, .es-head-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .es-num { display: inline-flex; align-items: center; justify-content: center; width: 1.25rem; height: 1.25rem; border-radius: 999px; background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700; }
  .es-focus-bar {
    display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem;
    padding: 0.625rem 1rem; border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
  }
  .es-focus-label { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); margin-right: 0.25rem; }
  .es-focus-active { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .es-focus-ic { width: 1rem; height: 1rem; object-fit: contain; }
</style>
