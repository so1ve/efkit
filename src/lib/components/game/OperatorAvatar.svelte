<script lang="ts">
  import { resolveOperatorName, resolveOperatorPortrait } from "#lib/domains/operators/operators.gen";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";

  let {
    name,
    size = "sm",
    shape = "rounded",
    class: className = "",
  }: {
    name: string;
    size?: "xs" | "sm" | "md" | "lg" | "xl" | number;
    shape?: "rounded" | "circle";
    class?: string;
  } = $props();

  const displayName = $derived(resolveOperatorName(name));
  const portraitPath = $derived(resolveOperatorPortrait(name));
  const picture = $derived(getOperatorPicture(portraitPath));
  const isCustomSize = $derived(typeof size === "number");
  const sizeClass = $derived(typeof size === "string" ? `op-avatar--${size}` : "");
  const inlineStyle = $derived(
    isCustomSize ? `width:${size}px;height:${size}px;` : "",
  );
</script>

{#if picture}
  <span
    class={["op-avatar-wrap", sizeClass, shape === "circle" && "is-circle", className]}
    style={inlineStyle}
  >
    <EnhancedImg
      {picture}
      alt={displayName}
      decoding="sync"
      loading="eager"
      class="op-avatar-img"
    />
  </span>
{:else}
  <span
    aria-hidden="true"
    class={["op-avatar-wrap op-avatar--fallback", sizeClass, shape === "circle" && "is-circle", className]}
    style={inlineStyle}
  >
    {displayName.slice(0, 1)}
  </span>
{/if}

<style>
  .op-avatar-wrap {
    display: inline-flex;
    flex-shrink: 0;
    overflow: hidden;
    background: var(--surface-subtle);
  }
  :global(.op-avatar-img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top;
    display: block;
  }
  .op-avatar--fallback {
    align-items: center;
    justify-content: center;
    background: var(--border);
    font-size: 0.65rem;
    font-weight: 700;
    color: var(--ink-muted);
  }
  .op-avatar--xs { width: 1rem; height: 1rem; border-radius: var(--radius-xs); }
  .op-avatar--sm { width: 1.5rem; height: 1.5rem; border-radius: var(--radius-sm); }
  .op-avatar--md { width: 2rem; height: 2rem; border-radius: var(--radius-sm); }
  .op-avatar--lg { width: 2.75rem; height: 2.75rem; border-radius: var(--radius-md); }
  .op-avatar--xl { width: 4rem; height: 4rem; border-radius: var(--radius-lg); }
  .op-avatar-wrap.is-circle { border-radius: 9999px; }
</style>
