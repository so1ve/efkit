<script lang="ts">
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    getEquipById,
    resolveEquipIcon,
    resolveEquipPartIcon,
  } from "#lib/domains/combat/catalog";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { getEquipStatChips } from "../equip-helpers";

  const PART_MAP = [0, 1, 2, 2] as const;

  let {
    equipIds,
    activeSuitId = null,
    forge = 3,
    mainLabel = "主能力",
    subLabel = "副能力",
    size = "xs",
  }: {
    equipIds: readonly string[];
    activeSuitId?: string | null;
    forge?: number;
    mainLabel?: string;
    subLabel?: string;
    size?: "xs" | "sm";
  } = $props();
</script>

<span class="ets-root">
  {#each equipIds.slice(0, 4) as eid, idx (`${eid}-${idx}`)}
    {const eq = $derived(getEquipById(eid))}
    {const part = $derived(PART_MAP[idx] ?? 2)}
    {const chips = $derived(getEquipStatChips(eq, forge, mainLabel, subLabel))}
    {const statText = $derived(chips.map((c) => `${c.label}${c.value}`).join(" "))}
    {const inSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId))}
    {const iconPic = $derived(getEquipPicture(resolveEquipIcon(eq ?? eid, part)) ?? getEquipPicture(resolveEquipPartIcon(eq?.part ?? part)))}
    <span
      class={["ets-box", `ets-box--${size}`, inSuit && "is-suit"]}
      title={eq ? `${eq.name}${statText ? ` (${statText})` : ""}` : "未装备"}
    >
      <EnhancedImg picture={iconPic} alt={eq?.name ?? ""} class="ets-img" />
    </span>
  {/each}
</span>

<style>
  .ets-root { display: inline-flex; flex-shrink: 0; flex-wrap: nowrap; align-items: center; gap: 0.25rem; }
  .ets-box {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 3px;
    border: 1px solid var(--border);
    border-bottom-color: color-mix(in srgb, #d99b16 75%, transparent);
    background: var(--surface-subtle);
  }
  .ets-box.is-suit { border-color: color-mix(in srgb, var(--accent) 75%, transparent); border-bottom-color: #d99b16; }
  .ets-box--xs { width: 18px; height: 18px; padding: 0; }
  .ets-box--sm { width: 1.5rem; height: 1.5rem; padding: 1px; }
  .ets-box :global(.ets-img) { width: 100%; height: 100%; object-fit: contain; pointer-events: none; }
</style>
