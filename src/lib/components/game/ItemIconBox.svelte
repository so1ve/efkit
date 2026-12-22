<script lang="ts">
  import { getItemPicture } from "#lib/utils/assets/items";
  import { rarityColorVar } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";

  let {
    icon,
    name,
    rarity,
    size = "md",
  }: {
    icon: string;
    name: string;
    rarity: number;
    size?: "sm" | "md";
  } = $props();

  const picture = $derived(getItemPicture(icon));
</script>

<div class="item-box item-box--{size}" style:border-bottom-color={rarityColorVar(rarity)}>
  <EnhancedImg {picture} alt={name} class="item-box-img" />
</div>

<style>
  .item-box {
    position: relative;
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    border-bottom-width: 2px;
    background: var(--surface-subtle);
  }
  .item-box--sm { width: 1.75rem; height: 1.75rem; padding: 2px; }
  .item-box--md { width: 2.25rem; height: 2.25rem; padding: 4px; }
  :global(.item-box-img) {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
</style>
