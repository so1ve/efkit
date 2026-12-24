<script lang="ts">
  import { Lock, Sliders, Sparkles, X } from "@lucide/svelte";

  let {
    label,
    detail,
    tone = "locked",
    title,
    clearLabel,
    onClear,
  }: {
    label: string;
    detail?: string;
    tone?: "locked" | "auto" | "custom";
    title?: string;
    clearLabel: string;
    onClear: () => void;
  } = $props();
</script>

<span class={["constraint-pill", tone]} {title}>
  <span class="pill-content">
    <span class="pill-icon" aria-hidden="true">
      {#if tone === "auto"}<Sparkles size={10} />
      {:else if tone === "custom"}<Sliders size={10} />
      {:else}<Lock size={10} />{/if}
    </span>
    <span>{label}</span>
    {#if detail}<span class="pill-detail">{detail}</span>{/if}
  </span>
  <button type="button" aria-label={clearLabel} title={clearLabel} onclick={onClear}><X size={12} /></button>
</span>

<style>
  .constraint-pill {
    display: inline-flex; align-items: stretch; max-width: 100%; height: 1.625rem;
    overflow: hidden; white-space: nowrap; border-radius: 5px;
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
    color: var(--ink); font-size: 0.7rem; font-weight: 600; line-height: 1;
  }
  .pill-content { display: flex; min-width: 0; align-items: center; gap: 0.3rem; padding: 0 0.4rem; }
  .pill-icon { display: flex; flex-shrink: 0; color: var(--warn); }
  .pill-detail { overflow: hidden; text-overflow: ellipsis; color: var(--ink-secondary); font-variant-numeric: tabular-nums; }
  .constraint-pill.auto { background: var(--auto-bg); border: 1px dashed var(--auto-border); color: var(--auto); }
  .auto .pill-icon { color: var(--auto); }
  .constraint-pill.custom { background: var(--surface-subtle); border-color: var(--border-strong); }
  .custom .pill-icon { color: var(--ink-secondary); }
  button {
    display: grid; width: 1.5rem; flex-shrink: 0; place-items: center; padding: 0;
    border: 0; border-left: 1px solid color-mix(in srgb, currentColor 16%, transparent);
    background: transparent; color: var(--ink-muted);
    transition: background-color 0.12s ease, color 0.12s ease;
  }
  button:hover { background: color-mix(in srgb, var(--ink) 7%, transparent); color: var(--ink); }
  button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
</style>
