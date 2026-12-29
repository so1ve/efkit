<script lang="ts" generics="T extends string">
  import { ToggleGroup } from "bits-ui";

  export interface FilterChipOption<V extends string = string> {
    key: V;
    label: string;
    color?: string;
    count?: number;
  }

  let {
    value = $bindable("" as T),
    values = $bindable<T[]>([]),
    multiple = false,
    deselectable = false,
    emptyValue,
    tone = "dark",
    options,
    ariaLabel = "筛选条件",
    wrap = false,
    class: className = "",
    onchange,
    onChangeValues,
  }: {
    value?: T;
    values?: T[];
    multiple?: boolean;
    deselectable?: boolean;
    emptyValue?: T;
    tone?: "dark" | "accent";
    options: readonly FilterChipOption<T>[];
    ariaLabel?: string;
    wrap?: boolean;
    class?: string;
    onchange?: (next: T) => void;
    onChangeValues?: (next: T[]) => void;
  } = $props();

  function getSingleValue(): string {
    return value ?? "";
  }

  function setSingleValue(next: string) {
    if (!next) {
      if (!deselectable) return;
      const cleared = (emptyValue ?? "") as T;
      value = cleared;
      onchange?.(cleared);
      return;
    }
    value = next as T;
    onchange?.(next as T);
  }

  function getMultiValue(): string[] {
    return values ?? [];
  }

  function setMultiValue(next: string[]) {
    const typed = next as T[];
    values = typed;
    onChangeValues?.(typed);
  }
</script>

{#snippet chipItems()}
  {#each options as chip (chip.key)}
    <ToggleGroup.Item value={chip.key} class="fcb-chip">
      {#if chip.color}
        <span class="fcb-dot" style:background={chip.color}></span>
      {/if}
      <span>{chip.label}</span>
      {#if chip.count != null}
        <span class="fcb-count tabular-nums">{chip.count}</span>
      {/if}
    </ToggleGroup.Item>
  {/each}
{/snippet}

{#if multiple}
  <ToggleGroup.Root
    type="multiple"
    orientation="horizontal"
    bind:value={getMultiValue, setMultiValue}
    aria-label={ariaLabel}
    class={["fcb-row no-scrollbar", wrap && "is-wrap", tone === "accent" && "is-accent", className]}
  >
    {@render chipItems()}
  </ToggleGroup.Root>
{:else}
  <ToggleGroup.Root
    type="single"
    orientation="horizontal"
    bind:value={getSingleValue, setSingleValue}
    aria-label={ariaLabel}
    class={["fcb-row no-scrollbar", wrap && "is-wrap", tone === "accent" && "is-accent", className]}
  >
    {@render chipItems()}
  </ToggleGroup.Root>
{/if}

<style>
  :global(.fcb-row) {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    padding-bottom: 2px;
  }
  :global(.fcb-row.is-wrap) {
    flex-wrap: wrap;
    overflow-x: visible;
  }
  :global(.fcb-chip) {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
    height: 1.625rem;
    padding: 0 0.5rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink-secondary);
    font-size: 0.6875rem;
    font-weight: 600;
    white-space: nowrap;
    transition:
      border-color var(--motion-fast) ease,
      background-color var(--motion-fast) ease,
      color var(--motion-fast) ease;
  }
  :global(.fcb-chip:hover:not([data-state="on"])) {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  :global(.fcb-chip[data-state="on"]) {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--surface);
  }
  :global(.fcb-row.is-accent .fcb-chip[data-state="on"]) {
    background: var(--accent-bright);
    border-color: transparent;
    color: var(--accent-ink);
  }
  .fcb-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    flex-shrink: 0;
  }
  .fcb-count {
    opacity: 0.72;
    font-size: 0.625rem;
  }
</style>
