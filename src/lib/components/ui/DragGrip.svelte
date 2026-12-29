<script lang="ts">
  import { GripVertical } from "@lucide/svelte";

  let { title, class: className = "" }: { title?: string; class?: string } = $props();
</script>

<span aria-hidden="true" {title} class="drag-grip {className}">
  <GripVertical size={14} />
</span>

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
