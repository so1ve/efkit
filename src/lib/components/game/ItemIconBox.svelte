<script lang="ts">
  import type { Picture } from "@sveltejs/enhanced-img";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { rarityColorVar } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";

  let {
    icon,
    picture,
    src,
    name = "",
    rarity,
    size = "md",
    surface = "subtle",
    class: className = "",
  }: {
    icon?: string;
    picture?: Picture;
    src?: string;
    name?: string;
    rarity?: number;
    size?: "sm" | "md" | "lg";
    surface?: "subtle" | "raised";
    class?: string;
  } = $props();

  const resolvedPicture = $derived(
    picture ?? (icon ? getItemPicture(icon) : undefined),
  );
</script>

<span
  class={[
    "item-box",
    `item-box--${size}`,
    `item-box--${surface}`,
    rarity != null && "has-rarity",
    className,
  ]}
  style:border-bottom-color={rarity != null ? rarityColorVar(rarity) : undefined}
>
  <EnhancedImg
    picture={resolvedPicture}
    fallbackSrc={src}
    alt={name}
    class="item-box-img"
  />
</span>

<style>
  .item-box {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-subtle);
  }
  .item-box--raised {
    background: var(--surface);
  }
  .item-box.has-rarity {
    border-bottom-width: 2px;
  }
  .item-box--sm { width: 1.75rem; height: 1.75rem; padding: 2px; }
  .item-box--md { width: 2.25rem; height: 2.25rem; padding: 3px; }
  .item-box--lg { width: 2.5rem; height: 2.5rem; padding: 3px; }
  :global(.item-box-img) {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
</style>
