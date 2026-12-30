<script lang="ts">
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import { getEquipById } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import EquipThumb from "./EquipThumb.svelte";
  import EquipTooltipContent from "./EquipTooltipContent.svelte";

  const PART_MAP = [0, 1, 2, 2] as const;

  let {
    equipIds,
    equipSources,
    isAutoScope = false,
    activeSuitId = null,
    forge = 3,
    mainLabel = "主能力",
    subLabel = "副能力",
    size = "xs",
  }: {
    equipIds: readonly string[];
    equipSources?: readonly GearOverrideSource[];
    isAutoScope?: boolean;
    activeSuitId?: string | null;
    forge?: number;
    mainLabel?: string;
    subLabel?: string;
    size?: "xs" | "sm";
  } = $props();
</script>

<span class="ems-root">
  {#each equipIds.slice(0, 4) as eid, idx (`${eid}-${idx}`)}
    {const eq = $derived(getEquipById(eid))}
    {const part = $derived(PART_MAP[idx] ?? 2)}
    {const inSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId))}
    {const isPieceLocked = $derived(equipSources?.[idx] === "locked")}
    <Tooltip side="top" delayDuration={150}>
      {#snippet child({ props })}
        <span {...props} class="ems-item">
          <EquipThumb
            equipOrId={eq}
            {part}
            {size}
            inActiveSuit={inSuit}
            locked={isAutoScope && isPieceLocked}
          />
          {#if isAutoScope && isPieceLocked}
            <span class="ems-lock-dot" aria-hidden="true"></span>
          {/if}
        </span>
      {/snippet}
      {#snippet content()}
        <EquipTooltipContent
          {eq}
          slotIndex={idx}
          {activeSuitId}
          {forge}
          {mainLabel}
          {subLabel}
          {isAutoScope}
          isLocked={isPieceLocked}
        />
      {/snippet}
    </Tooltip>
  {/each}
</span>

<style>
  .ems-root {
    display: inline-flex;
    flex-shrink: 0;
    flex-wrap: nowrap;
    align-items: center;
    gap: 0.25rem;
  }
  .ems-item {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
  }
  .ems-lock-dot {
    pointer-events: none;
    position: absolute;
    top: -2px;
    right: -2px;
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--accent);
    box-shadow: 0 0 0 1px var(--surface);
  }
</style>
