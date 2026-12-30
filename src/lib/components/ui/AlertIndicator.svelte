<script lang="ts">
  import { CircleAlert } from "@lucide/svelte";
  import { mergeProps } from "bits-ui";
  import type { Snippet } from "svelte";
  import ResponsivePopover from "./ResponsivePopover.svelte";
  import Tooltip from "./Tooltip.svelte";

  let {
    open = $bindable(false),
    label,
    tooltip,
    title,
    tone = "danger",
    size = 13,
    align = "end",
    side = "bottom",
    tooltipSide = "top",
    embedded = false,
    panelClass = "",
    class: className = "",
    children,
  }: {
    open?: boolean;
    label: string;
    tooltip?: string;
    title?: string;
    tone?: "danger" | "warn";
    size?: number;
    align?: "start" | "center" | "end";
    side?: "bottom" | "top" | "left" | "right";
    tooltipSide?: "top" | "bottom" | "left" | "right";
    embedded?: boolean;
    panelClass?: string;
    class?: string;
    children?: Snippet<[{ close: () => void }]>;
  } = $props();

  const resolvedTooltip = $derived(tooltip ?? label);
  const resolvedTitle = $derived(title ?? label);
  const triggerClass = $derived(
    [
      "ef-alert-ind",
      `ef-alert-ind--${tone}`,
      embedded && "ef-alert-ind--embedded",
      open && "is-open",
      className,
    ]
      .filter(Boolean)
      .join(" "),
  );

  function close() {
    open = false;
  }
</script>

{#if children}
  <ResponsivePopover
    bind:open
    title={resolvedTitle}
    {align}
    {side}
    scrollable={false}
    panelClass="ef-alert-pop {panelClass}"
  >
    {#snippet trigger({ props: popProps })}
      <Tooltip text={resolvedTooltip} side={tooltipSide} delayDuration={150} disabled={open}>
        {#snippet child({ props: tipProps })}
          <button
            {...mergeProps(tipProps, popProps, {
              class: triggerClass,
              "aria-label": label,
            })}
            type="button"
          >
            <CircleAlert {size} aria-hidden="true" />
          </button>
        {/snippet}
      </Tooltip>
    {/snippet}
    {@render children({ close })}
  </ResponsivePopover>
{:else}
  <Tooltip
    text={resolvedTooltip}
    side={tooltipSide}
    delayDuration={150}
    ariaLabel={label}
    triggerClass={triggerClass}
  >
    {#snippet trigger()}
      <CircleAlert {size} aria-hidden="true" />
    {/snippet}
  </Tooltip>
{/if}

<style>
  :global(.ef-alert-ind) {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: transparent;
    cursor: pointer;
    transition:
      background-color var(--motion-fast) ease,
      color var(--motion-fast) ease;
  }
  :global(.ef-alert-ind--danger) {
    color: var(--danger);
  }
  :global(.ef-alert-ind--danger:hover),
  :global(.ef-alert-ind--danger.is-open) {
    background: var(--danger-bg);
  }
  :global(.ef-alert-ind--danger:focus-visible) {
    outline: 2px solid var(--danger);
    outline-offset: 1px;
  }
  :global(.ef-alert-ind--warn) {
    color: var(--warn);
  }
  :global(.ef-alert-ind--warn:hover),
  :global(.ef-alert-ind--warn.is-open) {
    background: var(--warn-bg);
  }
  :global(.ef-alert-ind--warn:focus-visible) {
    outline: 2px solid var(--warn);
    outline-offset: 1px;
  }
  :global(.ef-alert-ind--embedded) {
    width: 1.375rem;
    height: 1.375rem;
    margin-right: 0.2rem;
    border-radius: var(--radius-xs);
  }
  :global(.ef-alert-ind--embedded.ef-alert-ind--danger) {
    background: var(--danger-bg);
  }
  :global(.ef-alert-ind--embedded.ef-alert-ind--danger:hover),
  :global(.ef-alert-ind--embedded.ef-alert-ind--danger.is-open) {
    background: color-mix(in srgb, var(--danger) 20%, transparent);
  }
  :global(.ef-alert-ind--embedded.ef-alert-ind--warn) {
    background: var(--warn-bg);
  }
  :global(.ef-alert-ind--embedded.ef-alert-ind--warn:hover),
  :global(.ef-alert-ind--embedded.ef-alert-ind--warn.is-open) {
    background: color-mix(in srgb, var(--warn) 20%, transparent);
  }
  :global(.ef-popover-content.ef-alert-pop) {
    padding: 0.55rem 0.65rem;
    min-width: 12.5rem;
    max-width: min(17.5rem, calc(100vw - 16px));
  }
</style>
