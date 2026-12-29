<script lang="ts">
  import { getEnemyPicture } from "#lib/utils/assets/enemies";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { resolveEnemyAvatar } from "./enemy-avatar";

  let {
    enemyId,
    name = "",
    size = "sm",
    class: className = "",
  }: {
    enemyId: string;
    name?: string;
    size?: "xs" | "sm" | "md" | "lg";
    class?: string;
  } = $props();

  const picture = $derived(getEnemyPicture(resolveEnemyAvatar(enemyId)));
</script>

<span class="enemy-avatar enemy-avatar--{size} {className}">
  <EnhancedImg {picture} alt={name} decoding="sync" loading="eager" class="enemy-avatar-img" />
</span>

<style>
  .enemy-avatar {
    display: inline-flex;
    flex-shrink: 0;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    background: var(--avatar-dark-bg);
  }
  :global(.enemy-avatar-img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .enemy-avatar--xs { width: 1.125rem; height: 1.125rem; border-radius: var(--radius-xs); }
  .enemy-avatar--sm { width: 1.5rem; height: 1.5rem; border-radius: var(--radius-sm); }
  .enemy-avatar--md { width: 2rem; height: 2rem; border-radius: var(--radius-sm); }
  .enemy-avatar--lg { width: 2.75rem; height: 2.75rem; border-radius: var(--radius-md); }
</style>
