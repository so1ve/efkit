<script lang="ts">
  import { Shield, Users } from "@lucide/svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let { active }: { active: "operators" | "weapons" } = $props();
</script>

<nav aria-label="名册与武器库切换" class="rts-bar">
  <a
    href="/operators"
    aria-current={active === "operators" ? "page" : undefined}
    class={["rts-link", active === "operators" && "is-active"]}
  >
    <Users size={14} />
    <span>干员</span>
    {#if rosterStore.hasPersonalData}
      <span class="rts-count tabular-nums">{rosterStore.ownedCount}</span>
    {/if}
  </a>
  <a
    href="/weapons"
    aria-current={active === "weapons" ? "page" : undefined}
    class={["rts-link", active === "weapons" && "is-active"]}
  >
    <Shield size={14} />
    <span>武器</span>
    {#if rosterStore.hasPersonalData}
      <span class="rts-count tabular-nums">{rosterStore.ownedWeaponCount}</span>
    {/if}
  </a>
</nav>

<style>
  .rts-bar {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--seg-track);
  }
  @media (min-width: 768px) {
    .rts-bar {
      display: none;
    }
  }
  .rts-link {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.35rem;
    height: 2rem;
    border-radius: var(--radius-sm);
    font-size: 0.78rem;
    font-weight: 600;
    color: var(--ink-muted);
    transition: color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .rts-link:hover {
    color: var(--ink);
  }
  .rts-link.is-active {
    background: var(--seg-active);
    color: var(--ink);
    box-shadow: var(--shadow-xs), inset 0 0 0 1px var(--seg-active-border);
  }
  .rts-count {
    padding: 0 0.3rem;
    border-radius: var(--radius-xs);
    background: var(--surface-subtle);
    color: var(--ink-muted);
    font-size: 0.65rem;
    font-weight: 600;
  }
  .rts-link.is-active .rts-count {
    background: var(--accent-bg);
    color: var(--ink);
  }
</style>
