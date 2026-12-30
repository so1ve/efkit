<script lang="ts">
  import {
    WEAPON_OBTAIN_SOURCE_META,
    type WeaponObtainSource,
  } from "#lib/domains/weapons/catalog";

  let {
    source,
    compact = false,
  }: {
    source: WeaponObtainSource | null | undefined;
    compact?: boolean;
  } = $props();

  const meta = $derived(source ? WEAPON_OBTAIN_SOURCE_META[source] : null);
</script>

{#if source && meta}
  <span
    class={["ef-badge wsb-pill", `is-${source}`, compact && "is-compact"]}
    title={meta.title}
  >
    {meta.label}
  </span>
{/if}

<style>
  .wsb-pill {
    flex-shrink: 0;
  }
  .wsb-pill.is-compact {
    padding: 0.05rem 0.3rem;
    font-size: 0.6rem;
    line-height: 1.25;
  }
  .wsb-pill.is-limited_signature {
    border-color: color-mix(in srgb, var(--accent) 48%, transparent);
    background: var(--accent-bg);
    color: var(--accent-text);
  }
  .wsb-pill.is-standard_signature {
    border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 42%, var(--surface-subtle));
    color: var(--ink-secondary);
  }
  .wsb-pill.is-battle_pass {
    border-color: color-mix(in srgb, var(--rarity-4) 44%, transparent);
    background: color-mix(in srgb, var(--rarity-4) 13%, transparent);
    color: var(--rarity-4);
  }
  .wsb-pill.is-activity {
    border-color: color-mix(in srgb, var(--ok) 36%, transparent);
    background: var(--ok-bg);
    color: var(--ok);
  }
  .wsb-pill.is-standard,
  .wsb-pill.is-explore {
    border-color: var(--border);
    background: var(--surface-subtle);
    color: var(--ink-muted);
  }
</style>
