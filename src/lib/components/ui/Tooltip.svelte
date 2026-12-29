<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Snippet } from "svelte";
  import type { ClassValue } from "svelte/elements";

  let {
    open = $bindable(false),
    text,
    side = "top",
    sideOffset = 6,
    collisionPadding = 10,
    delayDuration,
    disableCloseOnTriggerClick,
    disabled = false,
    compact = false,
    ariaLabel,
    noDrag = false,
    triggerClass = "",
    contentClass = "",
    onTriggerClick,
    child: userChild,
    trigger,
    content,
    children,
  }: {
    open?: boolean;
    text?: string;
    side?: "top" | "bottom" | "left" | "right";
    sideOffset?: number;
    collisionPadding?: number;
    delayDuration?: number;
    disableCloseOnTriggerClick?: boolean;
    disabled?: boolean;
    compact?: boolean;
    ariaLabel?: string;
    noDrag?: boolean;
    triggerClass?: ClassValue;
    contentClass?: string;
    onTriggerClick?: () => void;
    child?: Snippet<[{ props: Record<string, unknown> }]>;
    trigger?: Snippet;
    content?: Snippet;
    children?: Snippet;
  } = $props();

  let lastPointerType = "";
  const body = $derived(content ?? children);
  const isDisabled = $derived(disabled || (!body && !text));
  const useCompact = $derived(compact || (!body && Boolean(text)));
  const keepOpenOnClick = $derived(disableCloseOnTriggerClick ?? Boolean(trigger));

  function cleanChildProps(props: Record<string, unknown>): Record<string, unknown> {
    const { type: _omitType, tabindex: _omitTabIndex, ...rest } = props;
    return rest;
  }
</script>

<Tooltip.Root
  bind:open
  disabled={isDisabled}
  {delayDuration}
  disableCloseOnTriggerClick={keepOpenOnClick}
>
  {#if userChild}
    <Tooltip.Trigger>
      {#snippet child({ props })}
        {@render userChild({ props: cleanChildProps(props) })}
      {/snippet}
    </Tooltip.Trigger>
  {:else if trigger}
    <Tooltip.Trigger
      type="button"
      class={triggerClass}
      aria-label={ariaLabel}
      data-no-drag={noDrag ? "true" : undefined}
      onpointerdown={(e) => {
        lastPointerType = e.pointerType;
      }}
      onclick={(e) => {
        if (lastPointerType === "touch" || e.detail === 0) {
          open = !open;
        }
        lastPointerType = "";
        onTriggerClick?.();
      }}
    >
      {@render trigger()}
    </Tooltip.Trigger>
  {/if}

  {#if !isDisabled}
    <Tooltip.Portal>
      <Tooltip.Content
        {side}
        {sideOffset}
        {collisionPadding}
        class="ef-tooltip-content {useCompact ? 'ef-tooltip-content--compact' : ''} {contentClass}"
      >
        {#if body}
          {@render body()}
        {:else if text}
          {text}
        {/if}
      </Tooltip.Content>
    </Tooltip.Portal>
  {/if}
</Tooltip.Root>
