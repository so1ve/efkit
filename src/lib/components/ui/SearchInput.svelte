<script lang="ts">
  import { Search, X } from "@lucide/svelte";

  let {
    value = $bindable(""),
    placeholder = "搜索...",
    size = "sm",
    surface = "subtle",
    allowClear = false,
    ariaLabel,
    role,
    ariaExpanded,
    ariaControls,
    ariaActivedescendant,
    ariaAutocomplete,
    class: className = "",
    inputEl = $bindable<HTMLInputElement | null>(null),
    oninput,
    onkeydown,
  }: {
    value?: string;
    placeholder?: string;
    size?: "sm" | "md";
    surface?: "raised" | "subtle";
    allowClear?: boolean;
    ariaLabel?: string;
    role?: string;
    ariaExpanded?: boolean;
    ariaControls?: string;
    ariaActivedescendant?: string;
    ariaAutocomplete?: "list" | "none";
    class?: string;
    inputEl?: HTMLInputElement | null;
    oninput?: (next: string) => void;
    onkeydown?: (e: KeyboardEvent) => void;
  } = $props();
</script>

<div class="search-wrap search-wrap--{size} {className}">
  <span class="search-icon" aria-hidden="true">
    <Search size={14} />
  </span>
  <input
    bind:this={inputEl}
    type="text"
    {value}
    {placeholder}
    {role}
    aria-label={ariaLabel}
    aria-expanded={ariaExpanded}
    aria-controls={ariaControls}
    aria-activedescendant={ariaActivedescendant}
    aria-autocomplete={ariaAutocomplete}
    class={[`search-input search-input--${surface}`, allowClear && Boolean(value) && "has-clear"]}
    {onkeydown}
    oninput={(e) => {
      const v = e.currentTarget.value;
      value = v;
      oninput?.(v);
    }}
  />
  {#if allowClear && value}
    <button
      type="button"
      class="search-clear"
      aria-label="清空搜索"
      onclick={() => {
        value = "";
        oninput?.("");
        inputEl?.focus();
      }}
    >
      <X size={14} />
    </button>
  {/if}
</div>

<style>
  .search-wrap {
    position: relative;
    min-width: 0;
    flex-shrink: 0;
  }
  .search-icon {
    position: absolute;
    left: 0.6rem;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
    display: flex;
    color: var(--ink-muted);
  }
  .search-input {
    width: 100%;
    height: 2.125rem;
    padding: 0 0.625rem 0 2rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    color: var(--ink);
    font-size: 1rem;
  }
  .search-wrap--md .search-input {
    height: 2.25rem;
  }
  @media (min-width: 640px) {
    .search-input {
      height: 1.75rem;
      font-size: 0.75rem;
    }
    .search-wrap--md .search-input {
      height: 2rem;
    }
  }
  .search-input--subtle {
    background: var(--surface-subtle);
  }
  .search-input--raised {
    background: var(--surface);
  }
  .search-input::placeholder {
    color: var(--ink-muted);
  }
  .search-input.has-clear {
    padding-right: 1.85rem;
  }
  .search-clear {
    position: absolute;
    right: 0.45rem;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    padding: 2px;
    border: 0;
    background: transparent;
    color: var(--ink-muted);
  }
  .search-clear:hover {
    color: var(--ink);
  }
</style>
