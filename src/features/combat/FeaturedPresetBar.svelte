<script lang="ts">
  import { ChevronDown, ChevronUp, LayoutGrid } from "@lucide/svelte";
  import {
    COMBAT_SQUAD_PRESETS,
    FEATURED_SQUAD_PRESETS,
    SQUAD_PRESET_GROUP_BY_KEY,
  } from "#lib/combat";
  import { HorizontalScrollStrip, rarityColorVar } from "#ui/index";

  let {
    activePresetId,
    browserOpen,
    triggerEl = $bindable<HTMLButtonElement | null>(null),
    onSelectPreset,
    onToggleBrowser,
  }: {
    activePresetId: string;
    browserOpen: boolean;
    triggerEl?: HTMLButtonElement | null;
    onSelectPreset: (presetId: string) => void;
    onToggleBrowser: () => void;
  } = $props();

  const activePreset = $derived(
    COMBAT_SQUAD_PRESETS.find((p) => p.id === activePresetId) ?? null
  );
  const activeNonFeatured = $derived(
    activePreset && !activePreset.featured ? activePreset : null
  );
  const barPresets = $derived(
    activeNonFeatured
      ? [activeNonFeatured, ...FEATURED_SQUAD_PRESETS]
      : FEATURED_SQUAD_PRESETS
  );
</script>

<div class="fpb-root">
  <button
    bind:this={triggerEl}
    type="button"
    aria-haspopup="dialog"
    aria-expanded={browserOpen}
    class={["fpb-lib-btn", browserOpen && "is-open"]}
    onclick={onToggleBrowser}
  >
    <LayoutGrid size={14} />
    <span>配队库</span>
    <span class={["fpb-count", "font-display-num", browserOpen && "is-open"]}>
      {COMBAT_SQUAD_PRESETS.length}
    </span>
    {#if browserOpen}
      <ChevronUp size={12} />
    {:else}
      <ChevronDown size={12} />
    {/if}
  </button>

  <span class="fpb-sep" aria-hidden="true"></span>

  <HorizontalScrollStrip class="fpb-strip" ariaLabel="快捷配队预设">
    <div class="fpb-list">
      {#each barPresets as preset (preset.id)}
        {const grp = $derived(SQUAD_PRESET_GROUP_BY_KEY[preset.group])}
        {const active = $derived(activePresetId === preset.id)}
        <button
          type="button"
          class={["fpb-chip", active && "is-active"]}
          title="{preset.name} ({preset.badge})：{preset.description}"
          onclick={() => onSelectPreset(preset.id)}
        >
          <span class="fpb-portraits">
            {#each preset.members as m (m.operatorId)}
              <span class={["fpb-mini", active && "is-active"]}>
                <img src={m.portrait} alt={m.name} decoding="async" />
                {#if m.isMainControl}
                  <span class="fpb-main-pip" aria-hidden="true"></span>
                {/if}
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
</div>

<style>
  .fpb-root {
    display: flex;
    min-width: 0;
    flex: 1;
    align-items: center;
    gap: 0.375rem;
  }
  .fpb-lib-btn {
    display: inline-flex;
    height: 2rem;
    flex-shrink: 0;
    align-items: center;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    padding: 0 0.625rem;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
    white-space: nowrap;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .fpb-lib-btn:hover { border-color: var(--ink); }
  .fpb-lib-btn.is-open {
    border-color: var(--ink);
    background: var(--ink);
    color: var(--surface);
  }
  .fpb-count {
    border-radius: 3px;
    background: var(--surface-subtle);
    padding: 0.125rem 0.25rem;
    font-size: 0.656rem;
    line-height: 1;
    color: var(--ink-secondary);
    font-variant-numeric: tabular-nums;
  }
  .fpb-count.is-open {
    background: color-mix(in srgb, var(--surface) 22%, transparent);
    color: var(--surface);
  }
  .fpb-sep {
    display: none;
    height: 1rem;
    width: 1px;
    flex-shrink: 0;
    background: var(--border);
  }
  @media (min-width: 640px) { .fpb-sep { display: inline-block; } }
  :global(.fpb-strip) { min-width: 0; flex: 1; }
  .fpb-list {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 0.375rem;
    padding: 2px 0;
  }
  .fpb-chip {
    display: inline-flex;
    height: 2rem;
    flex-shrink: 0;
    align-items: center;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface) 92%, transparent);
    padding: 0 0.375rem;
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink);
    white-space: nowrap;
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .fpb-chip:hover {
    border-color: var(--border-strong);
    background: var(--surface);
  }
  .fpb-chip.is-active {
    border-color: var(--ink);
    background: var(--ink);
    font-weight: 700;
    color: var(--surface);
    box-shadow: var(--shadow-xs);
  }
  .fpb-portraits { display: flex; flex-shrink: 0; align-items: center; gap: 2px; }
  .fpb-mini {
    position: relative;
    width: 1.25rem;
    height: 1.25rem;
    flex-shrink: 0;
    overflow: hidden;
    border-radius: 3px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .fpb-mini.is-active { border-color: rgba(255, 255, 255, 0.25); }
  .fpb-mini img { width: 100%; height: 100%; object-fit: cover; object-position: top; }
  .fpb-main-pip {
    position: absolute;
    top: 0;
    left: 0;
    width: 6px;
    height: 6px;
    border-bottom-right-radius: 2px;
    background: var(--accent-bright);
  }
  .fpb-rarity-bar { position: absolute; inset-inline: 0; bottom: 0; height: 1.5px; }
  .fpb-chip-lbl { display: inline-flex; align-items: center; gap: 0.25rem; padding-right: 0.125rem; }
  .fpb-grp-dot { width: 6px; height: 6px; flex-shrink: 0; border-radius: 999px; }
</style>
