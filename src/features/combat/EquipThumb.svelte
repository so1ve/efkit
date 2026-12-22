<script lang="ts">
  import { EQUIP_BY_ID, resolveEquipIcon, resolveEquipPartIcon, type CombatT4Equip } from "#lib/combat";

  let {
    equipOrId = null,
    part = 0,
    size = "md",
    inActiveSuit = false,
    locked = false,
    class: className = "",
  }: {
    equipOrId?: CombatT4Equip | string | null;
    part?: number;
    size?: "xs" | "sm" | "md" | "lg";
    inActiveSuit?: boolean;
    locked?: boolean;
    class?: string;
  } = $props();

  const eq = $derived(
    typeof equipOrId === "string" ? EQUIP_BY_ID.get(equipOrId) : (equipOrId ?? undefined)
  );
  const src = $derived(resolveEquipIcon(eq, part));
</script>

<span
  class={[
    "eqt-box",
    `eqt-box--${size}`,
    inActiveSuit && "is-suit",
    locked && "is-locked",
    className,
  ]}
>
  <img
    {src}
    alt={eq?.name ?? ""}
    loading="lazy"
    draggable="false"
    onerror={(e) => {
      const img = e.currentTarget as HTMLImageElement;
      const fallback = resolveEquipPartIcon(eq?.part ?? part);
      if (!img.src.endsWith(fallback)) img.src = fallback;
    }}
  />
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
  .eqt-box--xs { width: 18px; height: 18px; border-radius: 3px; padding: 0; }
  .eqt-box--sm { width: 1.5rem; height: 1.5rem; border-radius: 3px; padding: 1px; }
  .eqt-box--md { width: 2rem; height: 2rem; }
  .eqt-box--lg { width: 2.5rem; height: 2.5rem; }
  .eqt-box img { width: 100%; height: 100%; object-fit: contain; user-select: none; }
</style>
