<script lang="ts">
  import { Lock, Sliders, Sparkles, X } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";

  let {
    tag,
    operatorId,
    detail,
    tone = "locked",
    title,
    clearLabel,
    onClick,
    onClear,
  }: {
    tag: string;
    operatorId?: OperatorId;
    detail?: string;
    tone?: "locked" | "auto" | "custom";
    title?: string;
    clearLabel: string;
    onClick?: () => void;
    onClear: () => void;
  } = $props();

  const operatorName = $derived(operatorId ? OPERATOR_META[operatorId].name : "");
</script>

{#snippet bodyContent()}
  <span class="pill-icon" aria-hidden="true">
    {#if tone === "auto"}<Sparkles size={10} />
    {:else if tone === "custom"}<Sliders size={10} />
    {:else}<Lock size={10} />{/if}
  </span>
  <span class="pill-tag">{tag}</span>
  {#if operatorId}
    <span class="pill-op">
      <OperatorAvatar name={operatorId} size="xs" />
      <strong>{operatorName}</strong>
    </span>
  {/if}
  {#if detail}
    <span class="pill-detail">{detail}</span>
  {/if}
{/snippet}

<span class={["constraint-pill", tone === "auto" && "ef-state--auto", tone]} {title}>
  {#if onClick}
    <button type="button" class="pill-body is-clickable" onclick={onClick}>
      {@render bodyContent()}
    </button>
  {:else}
    <span class="pill-body">
      {@render bodyContent()}
    </span>
  {/if}
  <button
    type="button"
    class="pill-clear"
    aria-label={clearLabel}
    title={clearLabel}
    onclick={onClear}
  >
    <X size={12} />
  </button>
</span>

<style>
  .constraint-pill {
    display: inline-flex; align-items: stretch; max-width: 100%; height: 1.625rem;
    overflow: hidden; white-space: nowrap; border-width: 1px; border-radius: var(--radius-sm);
    color: var(--ink); font-size: 0.7rem; font-weight: 600; line-height: 1;
  }
  .constraint-pill.locked {
    border-style: solid;
    border-color: color-mix(in srgb, var(--accent) 42%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 72%, var(--surface));
  }
  .pill-body {
    display: inline-flex; min-width: 0; align-items: center; gap: 0.275rem;
    padding: 0 0.425rem; border: 0; background: transparent; color: inherit;
    font: inherit; text-align: left;
  }
  .pill-body.is-clickable {
    cursor: pointer;
    transition: background-color var(--motion-fast) ease;
  }
  .pill-body.is-clickable:hover {
    background: color-mix(in srgb, var(--ink) 6%, transparent);
  }
  .pill-body.is-clickable:focus-visible,
  .pill-clear:focus-visible {
    outline-offset: -2px;
  }
  .pill-icon { display: inline-flex; flex-shrink: 0; color: var(--warn); }
  .pill-tag {
    flex-shrink: 0; font-size: 0.656rem; font-weight: 700;
    color: var(--ink-secondary);
  }
  .pill-op {
    display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.2rem;
  }
  .pill-op strong { font-weight: 700; color: var(--ink); }
  .pill-detail {
    max-width: 11rem; overflow: hidden; text-overflow: ellipsis;
    color: var(--ink-secondary); font-weight: 600; font-variant-numeric: tabular-nums;
  }
  .constraint-pill.auto {
    color: var(--auto);
  }
  .auto .pill-icon, .auto .pill-tag { color: var(--auto); }
  .auto .pill-detail { color: var(--ink); }
  .constraint-pill.custom {
    border-style: solid;
    background: var(--surface-subtle);
    border-color: var(--border-strong);
  }
  .custom .pill-icon, .custom .pill-tag { color: var(--ink); }
  .pill-clear {
    display: grid; width: 1.5rem; flex-shrink: 0; place-items: center; padding: 0;
    border: 0; border-left: 1px solid color-mix(in srgb, currentColor 16%, transparent);
    background: transparent; color: var(--ink-muted); cursor: pointer;
    transition: background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .pill-clear:hover { background: color-mix(in srgb, var(--ink) 8%, transparent); color: var(--ink); }
</style>
