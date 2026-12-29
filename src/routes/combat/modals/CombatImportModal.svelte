<script lang="ts">
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { Copy, FileWarning } from "@lucide/svelte";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import { createSlotUserInput } from "#lib/domains/combat/loadout";
  import { buildSquadMemberPreviewsFromIds } from "#lib/domains/combat/presets";
  import {
    buildMisalignedSampleBlueprint,
    formatInstructionToken,
    formatProgramBlueprint,
    formatProgramJson,
  } from "#lib/domains/combat/rotation-io/formatter";
  import {
    parseRotationText,
    resolveImportedPinnedMainControl,
    resolveRotationImportSquad,
  } from "#lib/domains/combat/rotation-io/parser";
  import type { CombatPlannerState } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { useClipboardCopy } from "#lib/utils/clipboard.svelte";

  let {
    open = $bindable(false),
    onImported,
  }: {
    open: boolean;
    onImported?: () => void;
  } = $props();

  const clipboard = useClipboardCopy();
  let text = $state("");
  let syncSquad = $state(true);

  const squad = $derived(combatStore.resolvedSquad);
  const squadIds = $derived(squad.map((s) => s.operatorId));
  const mainControlOperatorId = $derived(combatStore.mainControlOperatorId);
  const currentProgram = $derived(
    combatStore.state.customProgram ?? combatStore.activeAutoSolution?.program ?? [],
  );
  const sampleMisaligned = $derived(
    buildMisalignedSampleBlueprint(squad, mainControlOperatorId),
  );
  const currentBlueprint = $derived(
    formatProgramBlueprint(
      currentProgram,
      squad,
      mainControlOperatorId,
      combatStore.state.scenario,
    ),
  );
  const parsed = $derived(parseRotationText(text, squad, mainControlOperatorId));
  const importPlan = $derived(resolveRotationImportSquad(parsed, squadIds, syncSquad));
  const previewIds = $derived(
    parsed.detectedSquad && parsed.detectedSquad.length > 0
      ? parsed.detectedSquad
      : parsed.mentionedOperators,
  );
  const previewMembers = $derived(
    previewIds.length > 0
      ? buildSquadMemberPreviewsFromIds(
          previewIds.slice(0, 4),
          parsed.detectedMainControl ?? mainControlOperatorId,
          new Set(parsed.missingFromSquad),
        )
      : [],
  );
  const hasImportContent = $derived(
    parsed.program.length > 0 || Boolean(parsed.detectedSquad?.length),
  );
  const missingOperators = $derived(importPlan.missingInstructionOperators);
  const canImport = $derived(hasImportContent && missingOperators.length === 0);
  const canSyncSquad = $derived(importPlan.canSyncSquad);

  function closeModal() {
    open = false;
    text = "";
    syncSquad = true;
  }

  async function copyProgram(json: boolean) {
    const value = json
      ? formatProgramJson(currentProgram, squad, mainControlOperatorId, combatStore.state.scenario)
      : currentBlueprint;
    const ok = await clipboard.copy(value, json ? "已复制排轴 JSON" : "已复制排轴文本");
    if (!ok) text = value;
  }

  function handleImport() {
    if (!canImport) return;
    const prev = snapshotClone(combatStore.state);
    const nextSquad = importPlan.targetSquad.map((id) =>
      prev.squad.find((s) => s.operatorId === id) ??
        createSlotUserInput(id, {
          rosterEntry:
            prev.progressionSource === "roster" || prev.progressionSource === "custom"
              ? combatStore.combatRoster[id]
              : undefined,
        }),
    ) as CombatPlannerState["squad"];

    const reindexedProgram = importPlan.reindexedProgram;
    const nextScenario = parsed.detectedScenario ?? prev.scenario;
    const nextPinned = resolveImportedPinnedMainControl({
      prevPinnedMainControl: prev.pinnedMainControl,
      prevSquad: prev.squad.map((s) => s.operatorId),
      nextSquad: nextSquad.map((s) => s.operatorId),
      prevScenario: prev.scenario,
      nextScenario,
      activeMainControlId: mainControlOperatorId,
      detectedMainControl: parsed.detectedMainControl,
    });

    const txId = combatStore.replaceState(
      {
        ...prev,
        scenario: nextScenario,
        pinnedMainControl: nextPinned,
        squad: nextSquad,
        customProgram: reindexedProgram,
      },
      "导入排轴",
    );
    toastWithUndo(`已导入 ${reindexedProgram.length} 步排轴`, txId, "success");
    onImported?.();
    closeModal();
  }
</script>

<ResponsiveModal bind:open title="排轴文本导入与导出" maxWidth="36rem" bodyClass="imp-body" onClose={closeModal}>
  {#snippet toolbar()}
    <div class="imp-toolbar">
      <button
        type="button"
        class="ef-btn ef-btn--sm imp-btn-warn"
        title={sampleMisaligned.title}
        onclick={() => (text = sampleMisaligned.text)}
      >
        <FileWarning size={13} />
        <span>错轴示例</span>
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => copyProgram(false)}>
        <Copy size={13} /><span>复制文本</span>
      </button>
      <button type="button" class="ef-btn ef-btn--sm" onclick={() => copyProgram(true)}>
        <Copy size={13} /><span>复制 JSON</span>
      </button>
    </div>
  {/snippet}

  <div class="imp-stack">
    <textarea
      rows={5}
      bind:value={text}
      aria-label="排轴文本或 JSON"
      placeholder="粘贴排轴文本或 JSON"
      class="imp-textarea"
    ></textarea>

    {#if hasImportContent}
      <div class="ef-subcard imp-preview">
        <div class="imp-preview-head">
          <span class="imp-preview-count">已识别 {parsed.program.length} 个操作步骤</span>
          {#if parsed.unparsedTokens.length > 0}
            <span class="imp-unparsed">忽略未识别词条: {parsed.unparsedTokens.join(", ")}</span>
          {/if}
        </div>
        <div class="imp-tokens">
          {#each parsed.program.slice(0, 28) as inst, idx (idx)}
            <span class="ef-badge imp-token">#{idx + 1} {formatInstructionToken(inst)}</span>
          {/each}
          {#if parsed.program.length > 28}
            <span class="imp-more">...共 {parsed.program.length} 步</span>
          {/if}
        </div>
        {#if previewMembers.length > 0}
          <div class="imp-lineup">
            <SquadLineupStrip members={previewMembers} size="sm" showWeapons={false} />
          </div>
        {/if}
      </div>
    {/if}

    {#if canSyncSquad}
      <label class="ef-banner ef-banner--accent ef-banner--center imp-sync">
        <span>
          同步编队与站位{#if parsed.missingFromSquad.length}，加入 <strong>{parsed.missingFromSquad.map((id) => OPERATOR_META[id].name).join("、")}</strong>{/if}
        </span>
        <Switch checked={syncSquad} ariaLabel="同步编队与站位" onchange={(next) => (syncSquad = next)} />
      </label>
    {/if}

    {#if missingOperators.length > 0}
      <div class="ef-banner ef-banner--danger" role="alert">
        <span>
          以下动作所属干员不在当前编队中，无法导入：<strong>{missingOperators.map((id) => OPERATOR_META[id].name).join("、")}</strong>{canSyncSquad && !syncSquad ? "（可开启上方「同步编队与站位」）" : ""}
        </span>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="imp-foot">
      <button type="button" class="ef-btn" onclick={closeModal}>取消</button>
      <button type="button" disabled={!canImport} class="ef-btn ef-btn--primary" onclick={handleImport}>
        导入排轴
      </button>
    </div>
  {/snippet}
</ResponsiveModal>

<style>
  .imp-toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .imp-btn-warn { border-color: color-mix(in srgb, var(--warn) 45%, transparent); background: var(--warn-bg); font-weight: 600; color: var(--warn); }
  :global(.imp-body) { padding: 0.875rem; }
  @media (min-width: 640px) { :global(.imp-body) { padding: 1rem; } }
  .imp-stack { display: flex; flex-direction: column; gap: 0.75rem; }
  .imp-textarea {
    width: 100%; border-radius: var(--radius-sm); border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.625rem; font-size: 1rem; line-height: 1.5; color: var(--ink); resize: vertical;
  }
  @media (min-width: 640px) { .imp-textarea { font-size: 0.75rem; } }
  .imp-preview { padding: 0.5rem; font-size: 0.75rem; }
  .imp-preview-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .imp-preview-count { font-weight: 600; color: var(--ink); }
  .imp-unparsed { font-size: 0.6875rem; color: var(--warn); }
  .imp-tokens { margin-top: 0.375rem; display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .imp-token { background: var(--surface); color: var(--ink); font-weight: 500; }
  .imp-more { font-size: 0.6875rem; color: var(--ink-muted); }
  .imp-lineup { margin-top: 0.5rem; border-top: 1px solid var(--border-subtle); padding-top: 0.5rem; }
  .imp-sync { justify-content: space-between; gap: 0.75rem; padding: 0.375rem 0.625rem; }
  .imp-foot { display: flex; width: 100%; align-items: center; justify-content: flex-end; gap: 0.5rem; }
</style>
