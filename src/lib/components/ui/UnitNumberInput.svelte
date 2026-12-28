<script lang="ts">
  import { clamp } from "#lib/utils/math";

  let {
    value,
    min,
    max,
    step = 1,
    integer = false,
    prefix = "",
    suffix = "",
    ariaLabel,
    title,
    disabled = false,
    size = "sm",
    surface = "subtle",
    borderless = false,
    displayNum = false,
    commitMode = "blur",
    class: className = "",
    inputClass = "",
    onchange,
  }: {
    value: number;
    min?: number;
    max?: number;
    step?: number;
    integer?: boolean;
    prefix?: string;
    suffix?: string;
    ariaLabel: string;
    title?: string;
    disabled?: boolean;
    size?: "sm" | "md";
    surface?: "raised" | "subtle";
    borderless?: boolean;
    displayNum?: boolean;
    commitMode?: "blur" | "immediate";
    class?: string;
    inputClass?: string;
    onchange: (next: number) => void;
  } = $props();

  let draft = $state<string | null>(null);
  const displayValue = $derived(draft ?? String(value));

  function normalize(rawNum: number): number {
    const lo = min ?? -Infinity;
    const hi = max ?? Infinity;
    const clamped = clamp(rawNum, lo, hi);
    return integer ? Math.round(clamped) : clamped;
  }

  function handleInput(raw: string) {
    draft = raw;
    if (commitMode !== "immediate") return;
    if (raw.trim() === "") return;
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) return;
    if ((min != null && parsed < min) || (max != null && parsed > max)) return;
    const next = integer ? Math.round(parsed) : parsed;
    if (next !== value) onchange(next);
  }

  function commit() {
    if (draft === null) return;
    const raw = draft.trim();
    draft = null;
    if (raw === "") return;
    const parsed = Number(raw);
    if (!Number.isFinite(parsed)) return;
    const next = normalize(parsed);
    if (next !== value) onchange(next);
  }
</script>

<label
  class={[
    "uni-box",
    `uni-box--${size}`,
    `uni-box--${surface}`,
    borderless && "is-borderless",
    disabled && "is-disabled",
    className,
  ]}
  {title}
>
  {#if prefix}
    <span class="uni-affix">{prefix}</span>
  {/if}
  <input
    type="number"
    inputmode={integer ? "numeric" : "decimal"}
    {min}
    {max}
    {step}
    {disabled}
    aria-label={ariaLabel}
    value={displayValue}
    class={["uni-input tabular-nums", displayNum && "font-display-num", inputClass]}
    onfocus={() => {
      if (draft === null) draft = String(value);
    }}
    oninput={(e) => handleInput(e.currentTarget.value)}
    onkeydown={(e) => {
      if (e.key === "Enter") {
        commit();
        e.currentTarget.blur();
      } else if (e.key === "Escape") {
        draft = null;
        e.currentTarget.blur();
      }
    }}
    onblur={commit}
  />
  {#if suffix}
    <span class="uni-affix">{suffix}</span>
  {/if}
</label>

<style>
  .uni-box {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem;
    height: 1.75rem;
    padding: 0 0.45rem;
    flex-shrink: 0;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  .uni-box--md {
    height: 2rem;
    padding: 0 0.5rem;
  }
  .uni-box--subtle {
    background: var(--surface-subtle);
  }
  .uni-box.is-borderless {
    border: 0;
    background: transparent;
    padding: 0;
    height: auto;
  }
  .uni-box.is-disabled {
    opacity: 0.55;
  }
  .uni-box:focus-within:not(.is-borderless) {
    border-color: var(--border-strong);
  }
  .uni-affix {
    user-select: none;
    white-space: nowrap;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink-muted);
  }
  .uni-input {
    width: 2.5rem;
    min-width: 0;
    border: 0;
    padding: 0;
    background: transparent;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink);
    outline: none;
  }
  .uni-input:focus-visible {
    outline: none;
  }
  .uni-box:has(.uni-input:focus-visible) {
    outline: 1.5px solid var(--accent);
    outline-offset: 1px;
    border-color: var(--accent);
  }
</style>
