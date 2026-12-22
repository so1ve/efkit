<script lang="ts">
  import { resolveOperatorPortraitUrl } from "#lib/game-data";

  let {
    name,
    size = "sm",
    class: className = "",
  }: {
    name: string;
    size?: "xs" | "sm" | "md" | "lg" | "xl";
    class?: string;
  } = $props();

  const portrait = $derived(resolveOperatorPortraitUrl(name));
</script>

{#if portrait}
  <img
    src={portrait}
    alt={name}
    decoding="sync"
    class="op-avatar op-avatar--{size} {className}"
  />
{:else}
  <span aria-hidden="true" class="op-avatar op-avatar--fallback op-avatar--{size} {className}">
    {name.slice(0, 1)}
  </span>
{/if}

<style>
  .op-avatar {
    flex-shrink: 0;
    object-fit: cover;
    background: var(--surface-subtle);
  }
  .op-avatar--fallback {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--border);
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--ink-muted);
  }
  .op-avatar--xs { width: 1rem; height: 1rem; border-radius: 3px; }
  .op-avatar--sm { width: 1.5rem; height: 1.5rem; border-radius: 4px; }
  .op-avatar--md { width: 2rem; height: 2rem; border-radius: 4px; }
  .op-avatar--lg { width: 2.75rem; height: 2.75rem; border-radius: 6px; }
  .op-avatar--xl { width: 4rem; height: 4rem; border-radius: 8px; }
</style>
