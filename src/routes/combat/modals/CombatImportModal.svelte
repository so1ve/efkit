<script lang="ts">
  import { snapshotClone } from "#lib/utils/snapshot.svelte";
  import { Check, ClipboardPaste, Copy, FileWarning, X } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import SquadLineupStrip from "#lib/components/game/SquadLineupStrip.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import { createSlotUserInput } from "#lib/domains/combat/loadout";
  import { buildSquadMemberPreviewsFromNames } from "#lib/domains/combat/presets";
  import {
    buildMisalignedSampleBlueprint,
    formatInstructionToken,
    formatProgramBlueprint,
  } from "#lib/domains/combat/rotation-io/formatter";
  import { parseRotationText } from "#lib/domains/combat/rotation-io/parser";
  import type { CombatPlannerState, SlotUserInput } from "#lib/domains/combat/types";
  import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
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
  const mainControlOp = $derived(combatStore.mainControlName);
  const currentProgram = $derived(
    combatStore.state.customProgram ?? combatStore.activeAutoSolution?.program ?? [],
  );
  const sampleMisaligned = $derived(buildMisalignedSampleBlueprint(squad, mainControlOp));
  const currentBlueprint = $derived(
    formatProgramBlueprint(currentProgram, squad, mainControlOp, combatStore.state.scenario),
  );
  const parsed = $derived(parseRotationText(text, squad, mainControlOp));
  const previewMembers = $derived(
    parsed.mentionedOperators.length > 0
      ? buildSquadMemberPreviewsFromNames(
          parsed.mentionedOperators.slice(0, 4),
          parsed.detectedMainControl ?? mainControlOp,
          new Set(parsed.missingFromSquad),
        )
      : [],
  );
  const canSyncSquad = $derived(
    parsed.missingFromSquad.length > 0 &&
      parsed.mentionedOperators.length >= 1 &&
      parsed.mentionedOperators.length <= 4,
  );

  function closeModal() {
    open = false;
    text = "";
    syncSquad = true;
  }

  async function handleCopyCurrent() {
    const ok = await clipboard.copy(currentBlueprint, "已复制当前排轴文本");
    if (!ok) text = currentBlueprint;
  }

  function handleImport() {
    if (parsed.program.length === 0) return;
    const prev = snapshotClone(combatStore.state);
    let nextSquad: CombatPlannerState["squad"] = [...prev.squad] as CombatPlannerState["squad"];

    if (canSyncSquad && syncSquad && parsed.mentionedOperators.length > 0) {
      const mentionedIds = parsed.mentionedOperators
        .map((nm) => resolveOperatorId(nm))
        .filter((id): id is NonNullable<typeof id> => id !== null);
      const kept = prev.squad.filter((s) => mentionedIds.includes(s.operatorId));
      const added = mentionedIds
        .filter((id) => !kept.some((s) => s.operatorId === id))
        .map((id) =>
          createSlotUserInput(id, {
            rosterEntry: prev.progressionSource === "roster" ? rosterStore.roster[id] : undefined,
          }),
        );
      const merged: SlotUserInput[] = [];
      for (const item of [...kept, ...added, ...prev.squad]) {
        if (merged.length < 4 && !merged.some((x) => x.operatorId === item.operatorId)) {
          merged.push(item);
        }
      }
      if (merged.length === 4) {
        nextSquad = merged as CombatPlannerState["squad"];
      }
    }

    const reindexedProgram = parsed.program.map((inst) => {
      const idx = nextSquad.findIndex(
        (s) => (inst.operatorId && s.operatorId === inst.operatorId) || s.operatorName === inst.operatorName,
      );
      return idx >= 0 ? { ...inst, slot: idx } : inst;
    });
    const detectedMainId = resolveOperatorId(parsed.detectedMainControl);
    const nextPinned =
      detectedMainId && nextSquad.some((s) => s.operatorId === detectedMainId)
        ? detectedMainId
        : prev.pinnedMainControl && nextSquad.some((s) => s.operatorId === prev.pinnedMainControl)
          ? prev.pinnedMainControl
          : null;

    combatStore.replaceState({
      ...prev,
      scenario: parsed.detectedScenario ?? prev.scenario,
      pinnedMainControl: nextPinned,
      squad: nextSquad,
      customProgram: reindexedProgram,
    });
    toast.success(`已导入 ${reindexedProgram.length} 步排轴`);
    onImported?.();
    closeModal();
  }
</script>

<ResponsiveModal bind:open title="排轴文本导入与导出" maxWidth="36rem" bodyClass="imp-body" onClose={closeModal}>
  {#snippet header()}
    <div class="imp-head">
      <div class="imp-head-left">
        <ClipboardPaste size={16} class="imp-ico-accent" />
        <h3 class="imp-title">排轴文本导入与导出</h3>
      </div>
      <div class="imp-head-actions">
        <button
          type="button"
          class="ef-btn ef-btn--sm imp-btn-warn"
          title={sampleMisaligned.title}
          onclick={() => (text = sampleMisaligned.text)}
        >
          <FileWarning size={13} />
          <span>错轴示例</span>
        </button>
        <button type="button" class="ef-btn ef-btn--sm" onclick={handleCopyCurrent}>
          {#if clipboard.copied}
            <Check size={13} class="imp-ico-ok" />
            <span class="imp-txt-ok">已复制</span>
          {:else}
            <Copy size={13} />
            <span>复制当前文本</span>
          {/if}
        </button>
        <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭" onclick={closeModal}>
          <X size={14} />
        </button>
      </div>
    </div>
  {/snippet}

  <div class="imp-stack">
    <textarea
      rows={5}
      bind:value={text}
      placeholder="粘贴排轴文本（如: 祀战技 > 汤汤战技 > 别礼连携 > 祀终结 > 诀终结 > 别礼终结），主控普攻与重击会自动补齐..."
      class="imp-textarea"
    ></textarea>

    {#if parsed.program.length > 0}
      <div class="imp-preview">
        <div class="imp-preview-head">
          <span class="imp-preview-count">已识别 {parsed.program.length} 个操作步骤</span>
          {#if parsed.unparsedTokens.length > 0}
            <span class="imp-unparsed">忽略未识别词条: {parsed.unparsedTokens.join(", ")}</span>
          {/if}
        </div>
        <div class="imp-tokens">
          {#each parsed.program.slice(0, 28) as inst, idx (idx)}
            <span class="imp-token">#{idx + 1} {formatInstructionToken(inst)}</span>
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
      <label class="imp-sync">
        <span>
          同步切换编队干员（含不在当前队伍中的 <strong>{parsed.missingFromSquad.join("、")}</strong>）
        </span>
        <Switch checked={syncSquad} ariaLabel="同步切换编队干员" onchange={(next) => (syncSquad = next)} />
      </label>
    {/if}

    <div class="imp-foot">
      <button type="button" class="ef-btn" onclick={closeModal}>取消</button>
      <button type="button" disabled={parsed.program.length === 0} class="ef-btn ef-btn--primary" onclick={handleImport}>
        导入排轴
      </button>
    </div>
  </div>
</ResponsiveModal>

<style>
  .imp-head { display: flex; width: 100%; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .imp-head-left { display: flex; align-items: center; gap: 0.5rem; }
  .imp-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .imp-head-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .imp-btn-warn { border-color: color-mix(in srgb, var(--warn) 45%, transparent); background: var(--warn-bg); font-weight: 600; color: var(--warn); }
  :global(.imp-body) { padding: 0.875rem; }
  @media (min-width: 640px) { :global(.imp-body) { padding: 1rem; } }
  .imp-stack { display: flex; flex-direction: column; gap: 0.75rem; }
  .imp-textarea {
    width: 100%; border-radius: 4px; border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.625rem; font-size: 1rem; line-height: 1.5; color: var(--ink); resize: vertical;
  }
  @media (min-width: 640px) { .imp-textarea { font-size: 0.75rem; } }
  .imp-preview {
    border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); padding: 0.5rem; font-size: 0.75rem;
  }
  .imp-preview-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .imp-preview-count { font-weight: 600; color: var(--ink); }
  .imp-unparsed { font-size: 0.6875rem; color: var(--warn); }
  .imp-tokens { margin-top: 0.375rem; display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .imp-token { border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 0.125rem 0.375rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink); }
  .imp-more { font-size: 0.6875rem; color: var(--ink-muted); }
  .imp-lineup { margin-top: 0.5rem; border-top: 1px solid var(--border-subtle); padding-top: 0.5rem; }
  .imp-sync {
    display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 35%, transparent); padding: 0.375rem 0.625rem; font-size: 0.75rem; color: var(--ink);
  }
  .imp-foot { display: flex; align-items: center; justify-content: flex-end; gap: 0.5rem; }
  .imp-txt-ok { color: var(--ok); }
  :global(.imp-ico-accent) { color: var(--accent); flex-shrink: 0; }
  :global(.imp-ico-ok) { color: var(--ok); flex-shrink: 0; }
</style>
