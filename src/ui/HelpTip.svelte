<script lang="ts">
  import { HelpCircle } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import ResponsivePopover from "./ResponsivePopover.svelte";

  let {
    title,
    ariaLabel,
    children,
  }: {
    title: string;
    ariaLabel?: string;
    children: Snippet;
  } = $props();

  let open = $state(false);
</script>

<ResponsivePopover bind:open {title} disableMobileSheet align="center" side="top" panelClass="help-tip-panel">
  {#snippet trigger({ props })}
    <button
      {...props}
      type="button"
      class="help-tip-btn"
      aria-label={ariaLabel ?? title}
    >
      <HelpCircle size={13} />
    </button>
  {/snippet}
  <div class="help-tip-body">
    <div class="help-tip-title">{title}</div>
    <div class="help-tip-text">{@render children()}</div>
  </div>
</ResponsivePopover>

<style>
  .help-tip-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
    vertical-align: middle;
  }
  .help-tip-btn:hover {
    color: var(--ink);
  }
  :global(.help-tip-panel) {
    width: min(280px, calc(100vw - 1rem));
    padding: 0.65rem 0.75rem;
  }
  .help-tip-title {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
    margin-bottom: 0.3rem;
  }
  .help-tip-text {
    font-size: 0.72rem;
    line-height: 1.55;
    color: var(--ink-secondary);
  }
</style>
