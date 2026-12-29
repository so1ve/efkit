<script lang="ts">
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { maxSkillNodesFor, type CatalogOperator } from "#lib/domains/dijiang/catalog";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";

  let {
    shipOp,
    elite,
    selectedNodes,
    variant = "detailed",
  }: {
    shipOp: CatalogOperator;
    elite: number;
    selectedNodes?: readonly string[];
    variant?: "detailed" | "compact";
  } = $props();

  const unlockedIds = $derived(
    new Set(shipOp.skills.filter((s) => s.unlock <= elite).map((s) => s.skillId)),
  );
  const activeSet = $derived(
    new Set(
      (selectedNodes ?? maxSkillNodesFor(shipOp, elite)).filter((id) =>
        unlockedIds.has(id),
      ),
    ),
  );
</script>

{#if shipOp.skills.length > 0}
  <div class={["ssng-grid", `ssng-grid--${variant}`]}>
    {#each shipOp.skills as s (s.skillId)}
      {const active = $derived(activeSet.has(s.skillId))}
      {const pic = $derived(getSkillPicture(s.icon))}
      {#if variant === "compact"}
        <button
          type="button"
          class={["ssng-compact-btn", active && "is-active"]}
          aria-pressed={active}
          title={s.desc}
          onclick={() => rosterStore.toggleShipSkillNode(shipOp.id, s.skillId, shipOp)}
        >
          {#if pic}<EnhancedImg picture={pic} alt="" class="ssng-compact-ic" />{/if}
          <span class="ef-trunc ssng-compact-name">{s.name}</span>
          <span class="ssng-muted tabular-nums">E{s.unlock}</span>
        </button>
      {:else}
        <button
          type="button"
          class={["ssng-detail-btn", active && "is-active"]}
          aria-pressed={active}
          title="{s.roomName} / {s.desc}"
          onclick={() => rosterStore.toggleShipSkillNode(shipOp.id, s.skillId, shipOp)}
        >
          {#if pic}<EnhancedImg picture={pic} alt="" class="ssng-detail-ic" />{/if}
          <div class="ssng-detail-meta">
            <div class="ssng-detail-top">
              <span class="ef-trunc ssng-detail-name">{s.name}</span>
              <span class="ssng-muted tabular-nums">{s.roomName} / E{s.unlock}</span>
            </div>
            <span class="ssng-detail-desc ef-trunc">{s.desc}</span>
          </div>
        </button>
      {/if}
    {/each}
  </div>
{:else if variant === "detailed"}
  <div class="ssng-empty">该干员无帝江号舱室技能</div>
{/if}

<style>
  .ssng-grid { display: grid; }
  .ssng-grid--detailed { grid-template-columns: 1fr; gap: 0.45rem; }
  .ssng-grid--compact { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.25rem; }

  .ssng-detail-btn {
    display: flex; align-items: center; gap: 0.5rem; width: 100%; padding: 0.45rem 0.6rem;
    border-radius: var(--radius-sm); border: 1px solid var(--border);
    background: var(--surface-subtle); text-align: left; color: var(--ink-secondary);
    transition: border-color 0.12s ease, background-color 0.12s ease;
  }
  .ssng-detail-btn:hover { border-color: var(--border-strong); }
  .ssng-detail-btn.is-active {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  :global(.ssng-detail-ic) { width: 1.5rem; height: 1.5rem; object-fit: contain; flex-shrink: 0; }
  .ssng-detail-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .ssng-detail-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ssng-detail-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .ssng-detail-desc { font-size: 0.6875rem; color: var(--ink-muted); }

  .ssng-compact-btn {
    display: flex; align-items: center; gap: 0.35rem; padding: 0.25rem 0.4rem;
    border-radius: var(--radius-sm); border: 1px solid var(--border);
    background: var(--surface-subtle); color: var(--ink-muted);
    font-size: 0.6875rem; text-align: left;
    transition: border-color 0.12s ease, background-color 0.12s ease, color 0.12s ease;
  }
  .ssng-compact-btn:hover { border-color: var(--border-strong); color: var(--ink); }
  .ssng-compact-btn.is-active {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  :global(.ssng-compact-ic) { width: 1rem; height: 1rem; border-radius: var(--radius-xs); flex-shrink: 0; object-fit: cover; }
  .ssng-compact-name { flex: 1; }
  .ssng-muted { font-size: 0.6875rem; color: var(--ink-muted); flex-shrink: 0; }
  .ssng-empty { font-size: 0.75rem; color: var(--ink-muted); padding: 0.25rem 0; }
</style>
