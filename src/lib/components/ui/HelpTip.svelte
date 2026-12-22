<script lang="ts">
  import { Tooltip } from "bits-ui";
  import { HelpCircle } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  let {
    title,
    ariaLabel,
    side = "top",
    children,
  }: {
    title: string;
    ariaLabel?: string;
    side?: "top" | "bottom" | "left" | "right";
    children: Snippet;
  } = $props();

  let open = $state(false);
</script>

<Tooltip.Root bind:open delayDuration={180}>
  <Tooltip.Trigger
    type="button"
    class="help-tip-btn"
    aria-label={ariaLabel ?? title}
    onclick={() => (open = !open)}
  >
    <HelpCircle size={13} />
  </Tooltip.Trigger>
  <Tooltip.Portal>
    <Tooltip.Content {side} sideOffset={6} collisionPadding={10} class="ef-tooltip-content">
      <div class="help-tip-title">{title}</div>
      <div class="help-tip-text">{@render children()}</div>
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>

<style>
  :global(.help-tip-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
    vertical-align: middle;
  }
  :global(.help-tip-btn:hover) {
    color: var(--ink);
  }
  .help-tip-title {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
    margin-bottom: 0.25rem;
  }
  .help-tip-text {
    font-size: 0.72rem;
    line-height: 1.55;
    color: var(--ink-secondary);
  }
</style>
