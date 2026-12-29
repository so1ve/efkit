<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Snippet } from "svelte";
  import type { ClassValue } from "svelte/elements";

  let {
    open = $bindable(false),
    side = "top",
    sideOffset = 6,
    collisionPadding = 10,
    delayDuration = 140,
    disableCloseOnTriggerClick = true,
    ariaLabel,
    noDrag = false,
    triggerClass = "",
    contentClass = "",
    onTriggerClick,
    trigger,
    children,
  }: {
    open?: boolean;
    side?: "top" | "bottom" | "left" | "right";
    sideOffset?: number;
    collisionPadding?: number;
    delayDuration?: number;
    disableCloseOnTriggerClick?: boolean;
    ariaLabel?: string;
    noDrag?: boolean;
    triggerClass?: ClassValue;
    contentClass?: string;
    onTriggerClick?: () => void;
    trigger: Snippet;
    children: Snippet;
  } = $props();

  let lastPointerType = "";
</script>

<Tooltip.Root bind:open {delayDuration} {disableCloseOnTriggerClick}>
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
  <Tooltip.Portal>
    <Tooltip.Content
      {side}
      {sideOffset}
      {collisionPadding}
      class="ef-tooltip-content {contentClass}"
    >
      {@render children()}
    </Tooltip.Content>
  </Tooltip.Portal>
</Tooltip.Root>
