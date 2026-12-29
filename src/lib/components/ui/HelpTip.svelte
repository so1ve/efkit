<script lang="ts">
  import { HelpCircle } from "@lucide/svelte";
  import type { Snippet } from "svelte";
  import RichTooltip from "./RichTooltip.svelte";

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
</script>

<RichTooltip
  {side}
  delayDuration={180}
  disableCloseOnTriggerClick={true}
  ariaLabel={ariaLabel ?? title}
  triggerClass="help-tip-btn"
>
  {#snippet trigger()}
    <HelpCircle size={13} />
  {/snippet}
  <div class="help-tip-title">{title}</div>
  <div class="help-tip-text">{@render children()}</div>
</RichTooltip>

<style>
  :global(.help-tip-btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    margin: -0.35rem;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--ink-muted);
    vertical-align: middle;
    transition: color var(--motion-fast) ease;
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
  .help-tip-text :global(p) {
    margin: 0;
  }
  .help-tip-text :global(p + p) {
    margin-top: 0.35rem;
  }
</style>
