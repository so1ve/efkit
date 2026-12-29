<script lang="ts">
  import { clamp } from "#lib/utils/math";
  let {
    pct,
    maxBar,
    ceilingPct = null,
    tone = "default",
    size = "md",
    allowZero = false,
    label,
    title,
  }: {
    pct: number;
    maxBar: number;
    ceilingPct?: number | null;
    tone?: "default" | "accent" | "ok" | "warn";
    size?: "sm" | "md";
    allowZero?: boolean;
    label?: string;
    title?: string;
  } = $props();

  const safeMax = $derived(Math.max(1, maxBar));
  const solidWidth = $derived(
    allowZero && pct <= 0.02 ? 0 : clamp((pct / safeMax) * 100, 4, 100),
  );
  const ceilingWidth = $derived(
    ceilingPct != null
      ? clamp((ceilingPct / safeMax) * 100, solidWidth, 100)
      : solidWidth,
  );
  const displayLabel = $derived(label ?? `${pct.toFixed(1)}%`);
</script>

<div class="dbc-root" {title}>
  <div class={["ef-meter dbc-track", size === "sm" && "is-sm"]}>
    {#if ceilingPct != null && ceilingWidth > solidWidth + 0.5}
      <div class="dbc-ceil" style:width="{ceilingWidth}%"></div>
    {/if}
    {#if solidWidth > 0}
      <div class={["ef-meter-fill dbc-fill", `tone-${tone}`]} style:width="{solidWidth}%"></div>
    {/if}
  </div>
  <span class={["dbc-val font-display-num tabular-nums", label && "is-auto"]}>{displayLabel}</span>
</div>

<style>
  .dbc-root { display: flex; align-items: center; gap: 0.5rem; }
  .dbc-track { height: 0.625rem; flex: 1; }
  .dbc-track.is-sm { height: 0.5rem; }
  .dbc-ceil { position: absolute; inset: 0 auto 0 0; border-radius: 999px; background: color-mix(in srgb, var(--cat-op) 26%, transparent); }
  .dbc-fill { position: relative; background: var(--cat-op); }
  .dbc-fill.tone-accent { background: var(--accent-bright); }
  .dbc-fill.tone-ok { background: var(--ok); }
  .dbc-fill.tone-warn { background: var(--warn); }
  .dbc-val { width: 3rem; flex-shrink: 0; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
  .dbc-val.is-auto { width: auto; min-width: 2.75rem; }
</style>
