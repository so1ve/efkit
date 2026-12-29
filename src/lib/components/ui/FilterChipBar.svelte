<script lang="ts" generics="T extends string">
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

  function handleSelect(key: T) {
    if (multiple) {
      const cur = values ?? [];
      const next = cur.includes(key) ? cur.filter((k) => k !== key) : [...cur, key];
      values = next;
      onChangeValues?.(next);
      return;
    }
    if (deselectable && value === key) {
      const next = (emptyValue ?? "") as T;
      value = next;
      onchange?.(next);
      return;
    }
    value = key;
    onchange?.(key);
  }
</script>

<div role="group" aria-label={ariaLabel} class={["fcb-row no-scrollbar", wrap && "is-wrap", className]}>
  {#each options as chip (chip.key)}
    {const active = $derived(multiple ? Boolean(values?.includes(chip.key)) : value === chip.key)}
    <button
      type="button"
      aria-pressed={active}
      class={["fcb-chip", active && "is-active", active && tone === "accent" && "is-accent"]}
      onclick={() => handleSelect(chip.key)}
    >
      {#if chip.color}
        <span class="fcb-dot" style:background={chip.color}></span>
      {/if}
      <span>{chip.label}</span>
      {#if chip.count != null}
        <span class="fcb-count tabular-nums">{chip.count}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .fcb-row {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    padding-bottom: 2px;
  }
  .fcb-row.is-wrap {
    flex-wrap: wrap;
    overflow-x: visible;
  }
  .fcb-chip {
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
  .fcb-chip:hover:not(.is-active) {
    border-color: var(--border-strong);
    color: var(--ink);
  }
  .fcb-chip.is-active {
    background: var(--ink);
    border-color: var(--ink);
    color: var(--surface);
  }
  .fcb-chip.is-active.is-accent {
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
