<script lang="ts" generics="T extends string | number">
  import { RadioGroup } from "bits-ui";

  let {
    value,
    options,
    size = "sm",
    fullWidth = false,
    ariaLabel,
    onchange,
  }: {
    value: T | null;
    options: readonly { value: T; label: string; title?: string; disabled?: boolean }[];
    size?: "sm" | "md";
    fullWidth?: boolean;
    ariaLabel?: string;
    onchange: (next: T) => void;
  } = $props();

  const strValue = $derived(value == null ? "" : String(value));

  function handleChange(v: string) {
    const found = options.find((o) => String(o.value) === v);
    if (found) onchange(found.value);
  }
</script>

<RadioGroup.Root
  orientation="horizontal"
  value={strValue}
  onValueChange={handleChange}
  aria-label={ariaLabel}
  class="seg-root seg-root--{size} {fullWidth ? "is-full" : ""} no-scrollbar"
>
  {#each options as opt (String(opt.value))}
    <RadioGroup.Item
      value={String(opt.value)}
      disabled={opt.disabled}
      title={opt.title}
      class="seg-item {fullWidth ? "is-full" : ""}"
    >
      {opt.label}
    </RadioGroup.Item>
  {/each}
</RadioGroup.Root>

<style>
  :global(.seg-root) {
    display: inline-flex;
    align-items: center;
    height: 1.75rem;
    min-width: 0;
    max-width: 100%;
    overflow-x: auto;
    padding: 2px;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  :global(.seg-root--md) {
    height: 2rem;
  }
  :global(.seg-root.is-full) {
    display: flex;
    width: 100%;
  }
  :global(.seg-item) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    padding: 0 0.5rem;
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--ink-muted);
    font-size: 0.75rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    transition: background-color 0.12s ease, color 0.12s ease;
  }
  :global(.seg-item.is-full) {
    flex: 1 0 auto;
  }
  :global(.seg-item:hover:not(:disabled)) {
    color: var(--ink);
  }
  :global(.seg-item[data-state="checked"]) {
    background: var(--surface);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }
  :global(.seg-item:disabled) {
    opacity: 0.3;
    cursor: not-allowed;
  }
</style>
