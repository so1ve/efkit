<script lang="ts">
  import { GripVertical } from "@lucide/svelte";
  import Tooltip from "./Tooltip.svelte";

  let { title, class: className = "" }: { title?: string; class?: string } = $props();
</script>

{#if title}
  <Tooltip text={title}>
    {#snippet child({ props })}
      <span {...props} aria-hidden="true" class="drag-grip {className}">
        <GripVertical size={14} />
      </span>
    {/snippet}
  </Tooltip>
{:else}
  <span aria-hidden="true" class="drag-grip {className}">
    <GripVertical size={14} />
  </span>
{/if}

<style>
  .drag-grip {
    display: inline-flex;
    flex-shrink: 0;
    cursor: grab;
    align-items: center;
    justify-content: center;
    color: var(--ink-muted);
    transition: color var(--motion-fast) ease;
  }
  .drag-grip:hover {
    color: var(--ink);
  }
  .drag-grip:active {
    cursor: grabbing;
  }
</style>
