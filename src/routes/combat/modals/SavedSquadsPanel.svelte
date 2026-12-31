<script lang="ts">
  import { BookmarkPlus, Check, Pencil, RefreshCw, Trash2 } from "@lucide/svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import { buildSquadMemberPreviewsFromIds } from "#lib/domains/combat/presets";
  import {
    defaultSavedSquadName,
    MAX_SAVED_SQUADS,
  } from "#lib/domains/combat/state";
  import {
    PROGRESSION_SOURCE_LABELS,
    SCENARIO_LABELS,
  } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";

  let {
    onClose,
    onLoaded,
  }: {
    onClose: () => void;
    onLoaded?: () => void;
  } = $props();

  let draftName = $state("");
  let editingId = $state<string | null>(null);
  let editingName = $state("");

  const savedSquads = $derived(combatStore.state.savedSquads);
  const currentPresetId = $derived(combatStore.state.presetId);
  const isFull = $derived(savedSquads.length >= MAX_SAVED_SQUADS);
  const placeholderName = $derived(defaultSavedSquadName(combatStore.state.squad));

  function handleSaveCurrent(e: SubmitEvent) {
    e.preventDefault();
    if (isFull) return;
    const txId = combatStore.saveCurrentSquad(draftName.trim() || placeholderName);
    if (txId !== null) {
      draftName = "";
    }
  }

  function startRename(id: string, name: string) {
    editingId = id;
    editingName = name;
  }

  function commitRename(id: string) {
    const trimmed = editingName.trim();
    if (trimmed) {
      combatStore.renameSavedSquad(id, trimmed);
    }
    editingId = null;
    editingName = "";
  }
</script>

<div class="ssp-root">
  <form class="ssp-save-bar" onsubmit={handleSaveCurrent}>
    <input
      type="text"
      class="ef-input ssp-name-input"
      bind:value={draftName}
      maxlength={32}
      placeholder={placeholderName}
      aria-label="编队名称"
      disabled={isFull}
    />
    <button
      type="submit"
      class="ef-btn ef-btn--sm ef-btn--primary ssp-save-btn"
      disabled={isFull}
    >
      <BookmarkPlus size={13} />
      <span>{isFull ? `已满 ${MAX_SAVED_SQUADS}/${MAX_SAVED_SQUADS}` : "保存当前编队"}</span>
    </button>
  </form>

  <ScrollArea class="ssp-scroll" contentClass="ssp-list">
    {#if savedSquads.length === 0}
      <div class="ef-empty ssp-empty">
        <span>尚未保存编队（上限 {MAX_SAVED_SQUADS} 套），保存后可一键切换配置、约束与自定义轴</span>
      </div>
    {:else}
      {#each savedSquads as item (item.id)}
        {const isCurrent = $derived(currentPresetId === `saved:${item.id}`)}
        {const members = $derived(
          buildSquadMemberPreviewsFromIds(item.squad.map((s) => s.operatorId)),
        )}
        <div class={["ssp-card", isCurrent && "is-active"]}>
          <div class="ssp-card-head">
            {#if editingId === item.id}
              <form
                class="ssp-rename-form"
                onsubmit={(e) => {
                  e.preventDefault();
                  commitRename(item.id);
                }}
              >
                <input
                  type="text"
                  class="ef-input ssp-rename-input"
                  bind:value={editingName}
                  maxlength={32}
                  aria-label="修改编队名称"
                  onblur={() => commitRename(item.id)}
                />
              </form>
            {:else}
              <button
                type="button"
                class="ssp-load-trigger"
                onclick={() => {
                  combatStore.loadSavedSquad(item.id);
                  onLoaded?.();
                  onClose();
                }}
              >
                <span class="ssp-card-name ef-trunc">{item.name}</span>
                {#if isCurrent}
                  <span class="ef-badge ef-badge--accent"><Check size={10} />当前</span>
                {/if}
              </button>
            {/if}

            <div class="ssp-actions">
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                title="用当前排轴配置覆盖此编队"
                onclick={() => combatStore.overwriteSavedSquad(item.id)}
              >
                <RefreshCw size={11} />
                <span>覆盖</span>
              </button>
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                title="重命名编队"
                aria-label={`重命名 ${item.name}`}
                onclick={() => startRename(item.id, item.name)}
              >
                <Pencil size={11} />
              </button>
              <button
                type="button"
                class="ef-btn ef-btn--xs ef-btn--danger"
                title="删除编队"
                aria-label={`删除 ${item.name}`}
                onclick={() => combatStore.deleteSavedSquad(item.id)}
              >
                <Trash2 size={11} />
              </button>
            </div>
          </div>

          <button
            type="button"
            class="ssp-card-body"
            onclick={() => {
              combatStore.loadSavedSquad(item.id);
              onLoaded?.();
              onClose();
            }}
          >
            <SquadLineupStrip {members} size="sm" />
            <div class="ssp-meta">
              <span class="ef-badge">{SCENARIO_LABELS[item.scenario]}</span>
              <span class="ef-badge">{PROGRESSION_SOURCE_LABELS[item.progressionSource]}</span>
              {#if item.customProgram}
                <span class="ef-badge ef-badge--auto">含自定义轴</span>
              {/if}
            </div>
          </button>
        </div>
      {/each}
    {/if}
  </ScrollArea>
</div>

<style>
  .ssp-root {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .ssp-save-bar {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.625rem 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
  }
  .ssp-name-input {
    flex: 1;
    min-width: 0;
    height: 1.875rem;
    font-size: 0.75rem;
  }
  .ssp-save-btn {
    flex-shrink: 0;
  }
  :global(.ssp-scroll) {
    flex: 1;
    min-height: 0;
  }
  :global(.ssp-list) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(17.5rem, 1fr));
    gap: 0.5rem;
    padding: 0.75rem;
  }
  .ssp-empty {
    grid-column: 1 / -1;
    padding: 2rem 1rem;
    font-size: 0.75rem;
  }
  .ssp-card {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding: 0.55rem 0.65rem;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background: var(--surface-inset);
    transition: border-color var(--dur-fast) var(--ease-out);
  }
  .ssp-card:hover {
    border-color: var(--border-strong);
  }
  .ssp-card.is-active {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .ssp-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    min-width: 0;
  }
  .ssp-load-trigger {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    flex: 1;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font-weight: 600;
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .ssp-card-name {
    min-width: 0;
  }
  .ssp-rename-form {
    flex: 1;
    min-width: 0;
  }
  .ssp-rename-input {
    width: 100%;
    height: 1.625rem;
    font-size: 0.75rem;
  }
  .ssp-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    flex-shrink: 0;
  }
  .ssp-card-body {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .ssp-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
</style>
