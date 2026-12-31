<script lang="ts">
  import { ChevronDown, ChevronUp, LayoutGrid } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import HorizontalScrollStrip from "#lib/components/ui/HorizontalScrollStrip.svelte";
  import {
    getCombatPresetById,
    getCombatPresets,
    getFeaturedCombatPresets,
    SQUAD_PRESET_GROUP_BY_KEY,
  } from "#lib/domains/combat/presets";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { rarityColorVar } from "#lib/utils/format";
  import { useCombatUi } from "../context";

  let {
    browserOpen = false,
  }: {
    browserOpen?: boolean;
  } = $props();

  const ui = useCombatUi();
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let stripMode = $state<"featured" | "buildable">("featured");

  const hasPersonal = $derived(rosterStore.hasPersonalData);
  const allPresets = $derived(combatStore.catalogReady ? getCombatPresets() : []);
  const featuredPresets = $derived(combatStore.catalogReady ? getFeaturedCombatPresets() : []);
  const buildablePresets = $derived.by(() => {
    if (!hasPersonal) return [];
    const roster = rosterStore.roster;
    return allPresets.filter((p) => p.members.every((m) => roster[m.operatorId]?.owned));
  });
  const activePresetId = $derived(combatStore.state.presetId);
  const activePreset = $derived(
    combatStore.catalogReady ? (getCombatPresetById(activePresetId) ?? null) : null,
  );
  const barPresets = $derived.by(() => {
    if (hasPersonal && stripMode === "buildable") {
      return buildablePresets;
    }
    return activePreset && !activePreset.featured
      ? [activePreset, ...featuredPresets]
      : featuredPresets;
  });
</script>

<div class="fpb-root">
  <div class="fpb-head">
    <button
      bind:this={triggerEl}
      type="button"
      aria-haspopup="dialog"
      aria-expanded={browserOpen}
      class={["ef-btn fpb-lib-btn", browserOpen && "ef-btn--dark is-open"]}
      onclick={() => ui.openPresetBrowser(triggerEl)}
    >
      <LayoutGrid size={14} />
      <span>配队库</span>
      <span class={["fpb-count font-display-num", browserOpen && "is-open"]}>
        {allPresets.length}
      </span>
      {#if hasPersonal && buildablePresets.length > 0}
        <span
          class={["fpb-buildable-tag font-display-num", browserOpen && "is-open"]}
          title="个人名册可直接组建 {buildablePresets.length} 套完整预设"
        >
          可组 {buildablePresets.length}
        </span>
      {/if}
      {#if browserOpen}
        <ChevronUp size={12} />
      {:else}
        <ChevronDown size={12} />
      {/if}
    </button>

    {#if hasPersonal}
      <div class="fpb-mode-sw" role="group" aria-label="快捷配队筛选">
        <button
          type="button"
          aria-pressed={stripMode === "featured"}
          class={["fpb-sw-btn", stripMode === "featured" && "is-on"]}
          onclick={() => (stripMode = "featured")}
        >
          精选
        </button>
        <button
          type="button"
          aria-pressed={stripMode === "buildable"}
          class={["fpb-sw-btn", stripMode === "buildable" && "is-on"]}
          onclick={() => (stripMode = "buildable")}
        >
          可组
        </button>
      </div>
    {/if}
  </div>

  <span class="ef-vdiv fpb-sep" aria-hidden="true"></span>

  {#if hasPersonal && stripMode === "buildable" && barPresets.length === 0}
    <div class="fpb-empty-buildable">
      <span>当前名册暂无 4/4 全齐的内置预设</span>
      <button
        type="button"
        class="ef-btn ef-btn--xs ef-btn--primary"
        onclick={() => ui.openPresetBrowser(triggerEl, "box")}
      >
        用我的干员组队
      </button>
    </div>
  {:else}
    <HorizontalScrollStrip class="fpb-strip" fadeFrom="raised" ariaLabel="快捷配队预设">
      <div class="fpb-list">
        {#each barPresets as preset (preset.id)}
          {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
          {const active = $derived(activePresetId === preset.id)}
          <button
            type="button"
            class={["fpb-chip", active && "is-active"]}
            title="{preset.name} ({preset.badge}): {preset.description}"
            onclick={() => {
              ui.selectedStepIndex = null;
              combatStore.selectPreset(preset);
            }}
          >
            <span class="fpb-portraits">
              {#each preset.members as m (m.operatorId)}
                <span class={["fpb-mini", active && "is-active"]}>
                  <EnhancedImg
                    picture={getOperatorPicture(m.portrait)}
                    alt={m.name}
                    class="fpb-mini-img"
                  />
                  <span
                    class="fpb-rarity-bar"
                    aria-hidden="true"
                    style:background={rarityColorVar(m.rarity)}
                  ></span>
                </span>
              {/each}
            </span>
            <span class="fpb-chip-lbl">
              <span class="fpb-grp-dot" aria-hidden="true" style:background={grp.color}></span>
              <span>{preset.shortName}</span>
            </span>
          </button>
        {/each}
      </div>
    </HorizontalScrollStrip>
  {/if}
</div>

<style>
  .fpb-root {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    align-items: stretch;
    gap: 0.45rem;
  }
  .fpb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.375rem;
    flex-shrink: 0;
  }
  @media (min-width: 640px) {
    .fpb-root {
      flex-direction: row;
      align-items: center;
      gap: 0.375rem;
    }
    .fpb-head {
      justify-content: flex-start;
    }
  }
  .fpb-lib-btn {
    flex-shrink: 0; border-radius: var(--radius-sm); font-weight: 700;
  }
  .fpb-lib-btn:not(.ef-btn--dark) { border-color: var(--border-strong); color: var(--ink); }
  .fpb-lib-btn:not(.ef-btn--dark):hover { border-color: var(--ink); }
  .fpb-count {
    border-radius: var(--radius-xs); background: var(--surface-subtle); padding: 0.125rem 0.25rem;
    font-size: 0.656rem; line-height: 1; color: var(--ink-secondary); font-variant-numeric: tabular-nums;
  }
  .fpb-count.is-open { background: color-mix(in srgb, var(--surface) 22%, transparent); color: var(--surface); }
  .fpb-buildable-tag {
    display: inline-flex;
    border-radius: var(--radius-xs);
    background: var(--ok-bg);
    color: var(--ok);
    padding: 0.125rem 0.25rem;
    font-size: 0.625rem;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
  }
  .fpb-buildable-tag.is-open { background: color-mix(in srgb, var(--surface) 22%, transparent); color: var(--surface); }
  .fpb-mode-sw {
    display: inline-flex; flex-shrink: 0; align-items: center; height: 2rem; padding: 2px;
    border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .fpb-sw-btn {
    height: 100%; border: 0; border-radius: var(--radius-xs); background: transparent;
    padding: 0 0.4rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted);
    cursor: pointer; white-space: nowrap;
  }
  .fpb-sw-btn:hover { color: var(--ink); }
  .fpb-sw-btn.is-on { background: var(--surface); color: var(--ink); box-shadow: var(--shadow-xs); }
  .fpb-sep { display: none; }
  @media (min-width: 640px) { .fpb-sep { display: inline-block; } }
  .fpb-empty-buildable {
    display: flex; min-width: 0; flex: 1; align-items: center; gap: 0.5rem;
    font-size: 0.72rem; color: var(--ink-muted);
  }
  :global(.fpb-strip) { min-width: 0; flex: 1; }
  .fpb-list { display: flex; flex-wrap: nowrap; align-items: center; gap: 0.375rem; padding: 2px 0; }
  .fpb-chip {
    display: inline-flex; height: 2rem; flex-shrink: 0; align-items: center; gap: 0.375rem;
    border-radius: var(--radius-sm); border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 92%, transparent);
    padding: 0 0.375rem; font-size: 0.75rem; font-weight: 500; color: var(--ink);
    white-space: nowrap; transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .fpb-chip:hover { border-color: var(--border-strong); background: var(--surface); }
  .fpb-chip.is-active {
    border-color: var(--ink); background: var(--ink); font-weight: 700; color: var(--surface);
    box-shadow: var(--shadow-xs);
  }
  .fpb-portraits { display: flex; flex-shrink: 0; align-items: center; gap: 2px; }
  .fpb-mini {
    position: relative; width: 1.25rem; height: 1.25rem; flex-shrink: 0; overflow: hidden;
    border-radius: var(--radius-xs); border: 1px solid var(--border); background: var(--surface);
  }
  .fpb-mini.is-active { border-color: color-mix(in srgb, var(--surface) 25%, transparent); }
  :global(.fpb-mini-img) { width: 100%; height: 100%; object-fit: cover; object-position: top; display: block; }
  .fpb-rarity-bar { position: absolute; inset-inline: 0; bottom: 0; height: 1.5px; }
  .fpb-chip-lbl { display: inline-flex; align-items: center; gap: 0.25rem; padding-right: 0.125rem; }
  .fpb-grp-dot { width: 6px; height: 6px; flex-shrink: 0; border-radius: 999px; }
</style>
