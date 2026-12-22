<script lang="ts">
  import { getEquipById } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import { getEquipStatChips } from "../equip-helpers";
  import EquipThumb from "./EquipThumb.svelte";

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
    showNames = false,
  }: {
    equipIds: readonly string[];
    equipSources?: readonly GearOverrideSource[];
    isAutoScope?: boolean;
    activeSuitId?: string | null;
    forge?: number;
    mainLabel?: string;
    subLabel?: string;
    size?: "xs" | "sm";
    showNames?: boolean;
  } = $props();
</script>

<span class={["ems-root", showNames && "is-wrap"]}>
  {#each equipIds.slice(0, 4) as eid, idx (`${eid}-${idx}`)}
    {const eq = $derived(getEquipById(eid))}
    {const part = $derived(PART_MAP[idx] ?? 2)}
    {const chips = $derived(getEquipStatChips(eq, forge, mainLabel, subLabel))}
    {const statText = $derived(chips.map((c) => `${c.label}${c.value}`).join(" "))}
    {const inSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId))}
    {const isPieceLocked = $derived(equipSources?.[idx] === "locked")}
    {const modeNote = $derived(
      isAutoScope ? (isPieceLocked ? " [手动锁定]" : " [自动推荐]") : "",
    )}
    <span
      class="ems-item"
      title={eq ? `${eq.name}${statText ? ` (${statText})` : ""}${modeNote}` : "未装备"}
    >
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
      {#if showNames && eq}
        <span class="ems-name">{eq.name}</span>
      {/if}
    </span>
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
  .ems-root.is-wrap {
    flex-shrink: 1;
    flex-wrap: wrap;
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
  .ems-name {
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
</style>
