<script lang="ts">
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    getEquipById,
    resolveEquipIcon,
    resolveEquipPartIcon,
    type CombatT4Equip,
  } from "#lib/domains/combat/catalog";
  import type { GearOverrideSource } from "#lib/domains/combat/types";
  import { getEquipPicture } from "#lib/utils/assets/equips";

  let {
    equipOrId = null,
    part = 0,
    size = "md",
    inActiveSuit = false,
    source,
    locked = false,
    class: className = "",
  }: {
    equipOrId?: CombatT4Equip | string | null;
    part?: number;
    size?: "xs" | "sm" | "md" | "lg";
    inActiveSuit?: boolean;
    source?: GearOverrideSource;
    locked?: boolean;
    class?: string;
  } = $props();

  const eq = $derived(
    typeof equipOrId === "string"
      ? getEquipById(equipOrId)
      : (equipOrId ?? undefined),
  );
  const picture = $derived(
    getEquipPicture(resolveEquipIcon(eq, part)) ??
      getEquipPicture(resolveEquipPartIcon(eq?.part ?? part)),
  );
  const isLocked = $derived(locked || source === "locked");
</script>

<span
  class={[
    "eqt-box",
    `eqt-box--${size}`,
    inActiveSuit && "is-suit",
    isLocked && "is-locked",
    className,
  ]}
>
  <EnhancedImg {picture} alt={eq?.name ?? ""} class="eqt-img" />
</span>

<style>
  .eqt-box {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 4px;
    border: 1px solid var(--border);
    border-bottom-color: color-mix(in srgb, #d99b16 75%, transparent);
    background: var(--surface-subtle);
    padding: 2px;
  }
  .eqt-box.is-suit {
    border-color: color-mix(in srgb, var(--accent) 75%, transparent);
    border-bottom-color: #d99b16;
  }
  .eqt-box.is-locked {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .eqt-box--xs {
    width: 18px;
    height: 18px;
    border-radius: 3px;
    padding: 0;
  }
  .eqt-box--sm {
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 3px;
    padding: 1px;
  }
  .eqt-box--md {
    width: 2rem;
    height: 2rem;
  }
  .eqt-box--lg {
    width: 2.5rem;
    height: 2.5rem;
  }
  :global(.eqt-img) {
    width: 100%;
    height: 100%;
    object-fit: contain;
    user-select: none;
    display: block;
  }
</style>
