<script lang="ts">
  import { goto } from "$app/navigation";
  import { ArrowLeft, ChevronDown, ChevronLeft, ChevronRight } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import OperatorPicker from "#lib/components/game/OperatorPicker.svelte";
  import { getAllAtlasOperatorIds } from "#lib/domains/operators/atlas";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref, operatorBuildHref } from "#lib/routes";
  import { rosterStore } from "#lib/stores/roster.svelte";

  let {
    operatorId,
    activeTab,
  }: {
    operatorId: OperatorId;
    activeTab: "dossier" | "build";
  } = $props();

  const allIds = $derived(getAllAtlasOperatorIds());
  const curIdx = $derived(Math.max(0, allIds.indexOf(operatorId)));
  const prevId = $derived(allIds[(curIdx - 1 + allIds.length) % allIds.length]!);
  const nextId = $derived(allIds[(curIdx + 1) % allIds.length]!);
  const curMeta = $derived(OPERATOR_META[operatorId]);

  function targetHref(id: OperatorId): string {
    return activeTab === "build" ? operatorBuildHref(id) : operatorAtlasHref(id);
  }
</script>

<div data-tour="atlas-directory" class="odn-bar">
  <a href="/operators" class="ef-btn ef-btn--sm">
    <ArrowLeft size={14} />
    <span>全部干员</span>
  </a>

  <div class="odn-switcher">
    <a
      href={targetHref(prevId)}
      class="ef-btn ef-btn--sm odn-step"
      aria-label="上一位干员：{OPERATOR_META[prevId].name}"
      title="上一位：{OPERATOR_META[prevId].name}"
    >
      <ChevronLeft size={14} />
    </a>

    <OperatorPicker
      selectedId={operatorId}
      title="切换干员 ({allIds.length})"
      align="end"
      onSelect={(pickedId) => {
        if (pickedId !== operatorId) void goto(targetHref(pickedId));
      }}
    >
      {#snippet trigger({ props })}
        <button
          {...props}
          type="button"
          class="ef-btn ef-btn--sm odn-pick-btn"
          aria-label="切换干员（当前：{curMeta.name}）"
        >
          <OperatorAvatar name={operatorId} size="xs" />
          <span class="odn-pick-name">{curMeta.name}</span>
          <span class="odn-pick-idx tabular-nums">{curIdx + 1}/{allIds.length}</span>
          <ChevronDown size={13} />
        </button>
      {/snippet}

      {#snippet trailing({ op })}
        {#if !rosterStore.roster[op.id]?.owned}
          <span class="ef-badge">未持有</span>
        {/if}
      {/snippet}
    </OperatorPicker>

    <a
      href={targetHref(nextId)}
      class="ef-btn ef-btn--sm odn-step"
      aria-label="下一位干员：{OPERATOR_META[nextId].name}"
      title="下一位：{OPERATOR_META[nextId].name}"
    >
      <ChevronRight size={14} />
    </a>
  </div>
</div>

<style>
  .odn-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .odn-switcher {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
  }
  .odn-step {
    padding: 0 0.45rem;
  }
  .odn-pick-btn {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
  }
  .odn-pick-name {
    font-weight: 700;
    color: var(--ink);
  }
  .odn-pick-idx {
    font-size: 0.6875rem;
    color: var(--ink-muted);
  }
  @media (max-width: 359px) {
    .odn-pick-btn { padding-inline: 0.375rem; gap: 0.25rem; }
    .odn-step { padding-inline: 0.375rem; }
  }
</style>
