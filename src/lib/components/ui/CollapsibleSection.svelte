<script lang="ts">
  import { Collapsible } from "bits-ui";
  import { ChevronDown } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  let {
    open = $bindable(false),
    title,
    summary = "",
    class: className = "",
    headerExtra,
    children,
  }: {
    open?: boolean;
    title: string;
    summary?: string;
    class?: string;
    headerExtra?: Snippet;
    children: Snippet;
  } = $props();
</script>

<Collapsible.Root bind:open class="ef-col-root {className}">
  <div class="ef-col-head">
    <Collapsible.Trigger class="ef-col-trigger">
      <span class={["ef-col-chev", open && "is-open"]}>
        <ChevronDown size={14} />
      </span>
      <span class="ef-col-title">{title}</span>
      {#if summary}
        <span class="ef-col-summary ef-trunc">{summary}</span>
      {/if}
    </Collapsible.Trigger>
    {#if headerExtra}
      <div class="ef-col-extra">
        {@render headerExtra()}
      </div>
    {/if}
  </div>
  <Collapsible.Content class="ef-col-content">
    {@render children()}
  </Collapsible.Content>
</Collapsible.Root>

<style>
  :global(.ef-col-root) {
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--surface-raised);
  }
  .ef-col-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    padding: 0.45rem 0.65rem;
  }
  :global(.ef-col-trigger) {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font-size: 0.75rem;
    font-weight: 600;
    text-align: left;
  }
  .ef-col-chev {
    display: inline-flex;
    color: var(--ink-muted);
    transition: transform 0.15s ease;
    flex-shrink: 0;
  }
  .ef-col-chev.is-open {
    transform: rotate(180deg);
  }
  .ef-col-title {
    flex-shrink: 0;
  }
  .ef-col-summary {
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-muted);
  }
  .ef-col-extra {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
  :global(.ef-col-content) {
    padding: 0 0.65rem 0.65rem;
    border-top: 1px solid var(--border-subtle);
  }
</style>
