<script lang="ts">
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

  const src = $derived(resolveEnemyAvatar(enemyId));
</script>

<img
  {src}
  alt={name}
  decoding="sync"
  class="enemy-avatar enemy-avatar--{size} {className}"
/>

<style>
  .enemy-avatar {
    flex-shrink: 0;
    border: 1px solid var(--border-subtle);
    background: #1e2026;
    object-fit: cover;
  }
  .enemy-avatar--xs { width: 1.125rem; height: 1.125rem; border-radius: 3px; }
  .enemy-avatar--sm { width: 1.5rem; height: 1.5rem; border-radius: 4px; }
  .enemy-avatar--md { width: 2rem; height: 2rem; border-radius: 4px; }
  .enemy-avatar--lg { width: 2.75rem; height: 2.75rem; border-radius: 6px; }
</style>
