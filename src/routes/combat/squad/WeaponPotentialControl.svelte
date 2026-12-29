<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import WeaponRankEditor from "#lib/components/game/WeaponRankEditor.svelte";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    decomposeWeaponRanks,
    formatWeaponPotentialLabel,
  } from "#lib/domains/operators/progression";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";

  let {
    operatorId,
    weaponId,
    weaponRanks,
    align = "right",
    onChangeRanks,
  }: {
    operatorId: OperatorId;
    weaponId: string;
    weaponRanks: readonly [number, number, number];
    align?: "left" | "right";
    onChangeRanks: (nextRanks: [number, number, number]) => void;
  } = $props();

  let open = $state(false);
  const operatorLabel = $derived(OPERATOR_META[operatorId].name);

  const skillCount = $derived(weaponSkillCountFor(weaponId));
  const info = $derived(decomposeWeaponRanks(weaponRanks, skillCount));
  const displayRanks = $derived(info.ranks.slice(0, skillCount).join("/"));
  const potShort = $derived(formatWeaponPotentialLabel(info.potential));
  const hasNonDefaultEssence = $derived(info.essencePreset !== "flawless");
  const triggerText = $derived(
    info.essencePreset === "flawless"
      ? potShort
      : info.essencePreset === "none"
        ? `${potShort} 白板`
        : `${potShort} ${displayRanks}`,
  );
</script>

<div class="wpc-wrap">
  <ResponsivePopover
    bind:open
    title="{operatorLabel} 武器潜能与基质"
    align={align === "right" ? "end" : "start"}
    panelClass="wpc-panel"
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-label="{operatorLabel} 武器潜能与基质"
        title="武器潜能: {potShort} / 词条等级 {displayRanks}（点击调整潜能 0-5 与基质词条）"
        class={[
          "wpc-trigger tabular-nums",
          open && "is-open",
          !open && (info.potential > 0 || hasNonDefaultEssence) && "is-set",
        ]}
      >
        <span>{triggerText}</span>
        <span class={["wpc-chev", open && "is-open"]}><ChevronDown size={12} /></span>
      </button>
    {/snippet}

    <WeaponRankEditor {weaponId} {weaponRanks} {onChangeRanks} />
  </ResponsivePopover>
</div>

<style>
  .wpc-wrap {
    display: inline-flex;
    height: 100%;
    min-height: 1.75rem;
    flex-shrink: 0;
  }
  .wpc-trigger {
    display: inline-flex;
    height: 100%;
    align-items: center;
    gap: 0.25rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0 0.375rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink);
    white-space: nowrap;
  }
  .wpc-trigger:hover { border-color: var(--border-strong); }
  .wpc-trigger.is-set { border-color: var(--border-strong); background: var(--surface); }
  .wpc-trigger.is-open { border-color: var(--ink); background: var(--surface); box-shadow: var(--shadow-xs); }
  .wpc-chev { display: inline-flex; color: var(--ink-muted); transition: transform var(--motion-fast) ease; }
  .wpc-chev.is-open { transform: rotate(180deg); }
  :global(.wpc-panel) { width: 18rem; padding: 0.625rem; }
</style>
