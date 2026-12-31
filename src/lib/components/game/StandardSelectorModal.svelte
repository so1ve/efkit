<script lang="ts">
  import { Check, Gift, Plus, RefreshCw, Sparkles } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import WeaponSourceBadge from "#lib/components/game/WeaponSourceBadge.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    ensureCombatPresets,
    getCombatPresets,
    isCombatPresetsLoaded,
  } from "#lib/domains/combat/presets";
  import { ensureEssenceCatalog, isEssenceCatalogLoaded } from "#lib/domains/essence/catalog";
  import {
    ALL_OPERATOR_IDS,
    OPERATOR_META,
    type OperatorId,
  } from "#lib/domains/operators/operators.gen";
  import { formatPotentialLabel } from "#lib/domains/operators/progression";
  import {
    rankStandard6StarOperators,
    rankStandard6StarWeapons,
  } from "#lib/domains/roster/standard-selector";
  import {
    ensureWeaponsMeta,
    getAllWeaponsMeta,
    getOperatorWeaponPrefs,
    isWeaponsMetaLoaded,
  } from "#lib/domains/weapons/catalog";
  import { combatPresetHref, operatorAtlasHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { syncHubStore } from "#lib/stores/sync-hub.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";

  type SelectorTab = "operators" | "weapons";

  let {
    open = $bindable(false),
    initialTab = "operators",
  }: {
    open: boolean;
    initialTab?: SelectorTab;
  } = $props();

  let activeTab = $state<SelectorTab>("operators");
  let ready = $state(false);
  let prevOpen = false;

  $effect(() => {
    if (open && !prevOpen) {
      activeTab = initialTab;
      if (isCombatPresetsLoaded() && isWeaponsMetaLoaded() && isEssenceCatalogLoaded()) {
        ready = true;
      } else {
        ready = false;
        void Promise.all([
          ensureCombatPresets(),
          ensureWeaponsMeta(),
          ensureEssenceCatalog(),
        ]).then(() => {
          ready = true;
        });
      }
    }
    prevOpen = open;
  });

  const hasPersonalData = $derived(rosterStore.hasPersonalData);
  const presets = $derived(ready ? getCombatPresets() : []);
  const allWeapons = $derived(ready ? getAllWeaponsMeta() : []);

  const recommendedByOp = $derived.by(() => {
    const map = new Map<OperatorId, readonly string[]>();
    if (!ready) return map;
    for (const id of ALL_OPERATOR_IDS) {
      const prefs = getOperatorWeaponPrefs(id);
      if (prefs?.recommended?.length) {
        map.set(id, prefs.recommended);
      }
    }
    return map;
  });

  const opRecs = $derived(
    ready ? rankStandard6StarOperators(rosterStore.roster, presets) : [],
  );

  const wpnRecs = $derived(
    ready
      ? rankStandard6StarWeapons({
          roster: rosterStore.roster,
          weapons: rosterStore.weapons,
          allWeapons,
          presets,
          recommendedByOp,
          includeEssenceSpot: isEssenceCatalogLoaded(),
        })
      : [],
  );

  const queuedOpIds = $derived(new Set(plannerStore.goals.map((g) => g.operatorId)));
  const selectedEssenceIds = $derived(new Set(essenceStore.selectedWeaponIds));
  const graduatedEssenceIds = $derived(new Set(essenceStore.graduatedWeaponIds));
</script>

<ResponsiveModal
  bind:open
  title="常驻 6★ 自选补缺建议"
  maxWidth="44rem"
>
  <div class="ssm-head">
    <SegmentedControl
      value={activeTab}
      options={[
        { value: "operators" as const, label: `常驻 6★ 干员 (${opRecs.length})` },
        { value: "weapons" as const, label: `常驻 6★ 武器 (${wpnRecs.length})` },
      ]}
      size="sm"
      ariaLabel="常驻 6★ 自选类型切换"
      onchange={(next) => (activeTab = next)}
    />
    {#if !hasPersonalData}
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--auto"
        onclick={() => {
          open = false;
          syncHubStore.openHub("skland");
        }}
      >
        <RefreshCw size={11} />
        <span>同步个人 BOX 获取精准缺口</span>
      </button>
    {/if}
  </div>

  {#if !ready}
    <div class="ef-empty ssm-empty">正在整理常驻池与配队关联...</div>
  {:else if activeTab === "operators"}
    <div class="ssm-list">
      {#each opRecs as rec, idx (rec.operatorId)}
        {const meta = $derived(OPERATOR_META[rec.operatorId])}
        {const inPlanner = $derived(queuedOpIds.has(rec.operatorId))}
        <div class={["ssm-row", !rec.owned && idx === 0 && "is-top"]}>
          <div class="ssm-row-main">
            <div class="ssm-id">
              <a
                href={operatorAtlasHref(rec.operatorId)}
                class="ssm-avatar-link"
                onclick={() => (open = false)}
              >
                <OperatorAvatar name={rec.operatorId} size="sm" />
              </a>
              <div class="ssm-id-txt">
                <div class="ssm-title-line">
                  <a
                    href={operatorAtlasHref(rec.operatorId)}
                    class="ssm-op-link"
                    onclick={() => (open = false)}
                  >
                    <strong>{meta.name}</strong>
                  </a>
                  {#if !rec.owned}
                    <span class="ef-badge ef-badge--accent">未持有</span>
                  {:else}
                    <span class="ef-badge">{formatPotentialLabel(rec.potential)}</span>
                  {/if}
                  {#if !rec.owned && rec.unlockablePresets.length > 0}
                    <span class="ef-badge ef-badge--ok">
                      补齐 {rec.unlockablePresets.length} 套配队
                    </span>
                  {/if}
                </div>
                <div class="ssm-sub">
                  {#if rec.unlockablePresets.length > 0}
                    <span>
                      补齐：{#each rec.unlockablePresets.slice(0, 3) as p, pIdx (p.id)}{#if pIdx > 0} / {/if}<a
                          href={combatPresetHref(p.id)}
                          class="ssm-link"
                          onclick={() => (open = false)}>{p.shortName || p.name}</a>{/each}
                    </span>
                  {:else}
                    <span>覆盖 {rec.totalPresetCount} 套主流配队（精选 {rec.featuredPresetCount} 套）</span>
                  {/if}
                </div>
              </div>
            </div>

            <div class="ssm-actions">
              <button
                type="button"
                class={["ef-btn ef-btn--xs", inPlanner && "ef-btn--ok"]}
                disabled={inPlanner}
                onclick={() => plannerStore.addOperator(rec.operatorId)}
              >
                {#if inPlanner}
                  <Check size={11} />
                  <span>已在规划</span>
                {:else}
                  <Plus size={11} />
                  <span>加入规划</span>
                {/if}
              </button>
            </div>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <div class="ssm-list">
      {#each wpnRecs as rec, idx (rec.weapon.id)}
        {const pic = $derived(getWeaponPicture(rec.weapon.icon))}
        {const isSelected = $derived(selectedEssenceIds.has(rec.weapon.id))}
        {const isGrad = $derived(graduatedEssenceIds.has(rec.weapon.id))}
        <div class={["ssm-row", !rec.owned && idx === 0 && "is-top"]}>
          <div class="ssm-row-main">
            <div class="ssm-id">
              <span class="ssm-wpn-thumb">
                {#if pic}
                  <EnhancedImg picture={pic} alt={rec.weapon.name} class="ssm-wpn-img" />
                {/if}
              </span>
              <div class="ssm-id-txt">
                <div class="ssm-title-line">
                  <strong>{rec.weapon.name}</strong>
                  <WeaponSourceBadge source={rec.weapon.obtainSource} />
                  <span class="ef-badge">{WEAPON_TYPE_LABEL[rec.weapon.weaponType] ?? ""}</span>
                  {#if !rec.owned}
                    <span class="ef-badge ef-badge--accent">未持有</span>
                  {:else}
                    <span class="ef-badge">已持 ×{rec.ownedCount}</span>
                  {/if}
                </div>
                <div class="ssm-sub">
                  {#if rec.matchedOwnedOperators.length > 0}
                    <span>
                      适配已有干员：{rec.matchedOwnedOperators
                        .slice(0, 4)
                        .map((id) => OPERATOR_META[id].name)
                        .join(" / ")}{rec.matchedOwnedOperators.length > 4 ? ` 等 ${rec.matchedOwnedOperators.length} 名` : ""}
                    </span>
                  {:else}
                    <span>通用常驻 6★ 武器</span>
                  {/if}
                  {#if rec.bestEssenceStop}
                    <span class="ssm-spot">基质最优：{rec.bestEssenceStop.spot.shortName}</span>
                  {/if}
                </div>
              </div>
            </div>

            <div class="ssm-actions">
              {#if isGrad}
                <span class="ef-badge ef-badge--ok"><Sparkles size={10} />基质已毕业</span>
              {:else}
                <button
                  type="button"
                  class={["ef-btn ef-btn--xs", isSelected && "ef-btn--primary"]}
                  onclick={() => essenceStore.toggleSelected(rec.weapon.id)}
                >
                  {#if isSelected}
                    <Check size={11} />
                    <span>已在基质队列</span>
                  {:else}
                    <Gift size={11} />
                    <span>加入基质刷取</span>
                  {/if}
                </button>
              {/if}
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</ResponsiveModal>

<style>
  .ssm-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    margin-bottom: 0.65rem;
  }
  .ssm-empty {
    padding: 2rem 1rem;
    font-size: 0.78rem;
  }
  .ssm-list {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    max-height: min(62vh, 32rem);
    overflow-y: auto;
    padding-right: 0.15rem;
  }
  .ssm-row {
    padding: 0.55rem 0.65rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--surface-inset);
  }
  .ssm-row.is-top {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
    background: color-mix(in srgb, var(--accent-soft) 55%, var(--surface-inset));
  }
  .ssm-row-main {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .ssm-id {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    min-width: 0;
    flex: 1;
    color: inherit;
  }
  .ssm-avatar-link,
  .ssm-op-link {
    color: inherit;
    text-decoration: none;
  }
  .ssm-op-link:hover {
    text-decoration: underline;
  }
  .ssm-id-txt {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    min-width: 0;
  }
  .ssm-title-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.84rem;
    color: var(--ink);
  }
  .ssm-sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.65rem;
    font-size: 0.72rem;
    color: var(--ink-secondary);
  }
  .ssm-spot {
    color: var(--ink-muted);
  }
  .ssm-link {
    color: var(--accent);
    text-decoration: none;
  }
  .ssm-link:hover {
    text-decoration: underline;
  }
  .ssm-wpn-thumb {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background: var(--avatar-dark-bg);
    overflow: hidden;
  }
  :global(.ssm-wpn-img) {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .ssm-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    flex-shrink: 0;
  }
</style>
