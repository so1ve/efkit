<script lang="ts">
  import { clampInt } from "#lib/utils/math";
  let {
    value,
    min = 1,
    max = 90,
    ariaLabel,
    surface = "raised",
    compact = false,
    onchange,
  }: {
    value: number;
    min?: number;
    max?: number;
    ariaLabel: string;
    surface?: "raised" | "subtle";
    compact?: boolean;
    onchange: (nextLevel: number) => void;
  } = $props();
</script>

<label class={[`lv-box lv-box--${surface}`, compact && "is-compact"]}>
  <span class="lv-prefix">Lv.</span>
  <input
    type="number"
    {min}
    {max}
    aria-label={ariaLabel}
    {value}
    oninput={(e) => {
      const raw = Number((e.currentTarget as HTMLInputElement).value);
      if (!Number.isFinite(raw)) return;
      onchange(clampInt(raw, min, max, min));
    }}
  />
</label>

<style>
  .lv-box {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    height: 1.75rem;
    width: 4.25rem;
    padding: 0 0.5rem;
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .lv-box--subtle {
    background: var(--surface-subtle);
  }
  .lv-box.is-compact {
    width: 3.65rem;
    padding: 0 0.375rem;
  }
  .lv-box:focus-within {
    border-color: var(--border-strong);
  }
  .lv-prefix {
    user-select: none;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-muted);
  }
  input {
    width: 1.75rem;
    border: 0;
    padding: 0;
    background: transparent;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }
</style>
