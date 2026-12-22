<script lang="ts">
  import { onDestroy } from "svelte";
  import { Check, ClipboardPaste, Copy, FileWarning, X } from "@lucide/svelte";
  import {
    buildSampleFlawedRotationText,
    buildSquadMemberPreviewsFromNames,
    formatInstructionToken,
    formatProgramBlueprint,
    parseRotationText,
    type ProgramInstruction,
    type ScenarioMode,
    type SlotLoadoutState,
  } from "#lib/combat";
  import { ResponsiveModal, SquadLineupStrip, Switch } from "#ui/index";

  let {
    open = $bindable(false),
    squad,
    mainControlOp,
    scenario,
    currentProgram,
    onClose,
    onImportProgram,
  }: {
    open: boolean;
    squad: readonly SlotLoadoutState[];
    mainControlOp: string;
    scenario: ScenarioMode;
    currentProgram: readonly ProgramInstruction[];
    onClose: () => void;
    onImportProgram: (opts: {
      program: ProgramInstruction[];
      syncSquadOperators: boolean;
      mentionedOperators: string[];
      detectedMainControl?: string;
      detectedScenario?: ScenarioMode;
    }) => void;
  } = $props();

  let text = $state("");
  let syncSquad = $state(true);
  let copiedCurrent = $state(false);
  let copyTimer: number | null = null;

  $effect(() => {
    if (!open) {
      text = "";
      syncSquad = true;
      copiedCurrent = false;
      if (copyTimer !== null) {
        window.clearTimeout(copyTimer);
        copyTimer = null;
      }
    }
  });

  onDestroy(() => {
    if (copyTimer !== null) window.clearTimeout(copyTimer);
  });

  const sampleFlawed = $derived(buildSampleFlawedRotationText(squad, mainControlOp));
  const currentBlueprint = $derived(
    formatProgramBlueprint(currentProgram, squad, mainControlOp, scenario)
  );
  const parsed = $derived(parseRotationText(text, squad, mainControlOp));
  const previewMembers = $derived(
    parsed.mentionedOperators.length > 0
      ? buildSquadMemberPreviewsFromNames(
          parsed.mentionedOperators.slice(0, 4),
          parsed.detectedMainControl ?? mainControlOp,
          new Set(parsed.missingFromSquad)
        )
      : []
  );
  const canSyncSquad = $derived(
    parsed.missingFromSquad.length > 0 &&
      parsed.mentionedOperators.length >= 1 &&
      parsed.mentionedOperators.length <= 4
  );

  async function handleCopyCurrent() {
    try {
      await navigator.clipboard.writeText(currentBlueprint);
      copiedCurrent = true;
      if (copyTimer !== null) window.clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => {
        copiedCurrent = false;
        copyTimer = null;
      }, 1800);
    } catch {
      text = currentBlueprint;
    }
  }
</script>

<ResponsiveModal
  bind:open
  title="排轴文本导入与导出"
  maxWidth="36rem"
  bodyClass="imp-body"
  {onClose}
>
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
          onclick={() => (text = sampleFlawed.text)}
        >
          <FileWarning size={13} />
          <span>错轴示例</span>
        </button>
        <button type="button" class="ef-btn ef-btn--sm" onclick={handleCopyCurrent}>
          {#if copiedCurrent}
            <Check size={13} class="imp-ico-ok" />
            <span class="imp-txt-ok">已复制</span>
          {:else}
            <Copy size={13} />
            <span>复制当前文本</span>
          {/if}
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm ef-btn--icon"
          aria-label="关闭"
          onclick={onClose}
        >
          <X size={14} />
        </button>
      </div>
    </div>
  {/snippet}

  <div class="imp-stack">
    <textarea
      rows={5}
      bind:value={text}
      placeholder="粘贴排轴文本（如：祀战技 > 汤汤战技 > 别礼连携 > 祀终结 > 诀终结 > 别礼终结），主控普攻与重击会自动补齐..."
      class="imp-textarea"
    ></textarea>

    {#if parsed.program.length > 0}
      <div class="imp-preview">
        <div class="imp-preview-head">
          <span class="imp-preview-count">已识别 {parsed.program.length} 个操作步骤</span>
          {#if parsed.unparsedTokens.length > 0}
            <span class="imp-unparsed">忽略未识别词条：{parsed.unparsedTokens.join(", ")}</span>
          {/if}
        </div>
        <div class="imp-tokens">
          {#each parsed.program.slice(0, 28) as inst, idx (inst.id)}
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
        <Switch
          checked={syncSquad}
          ariaLabel="同步切换编队干员"
          onchange={(next) => (syncSquad = next)}
        />
      </label>
    {/if}

    <div class="imp-foot">
      <button type="button" class="ef-btn imp-foot-btn" onclick={onClose}>取消</button>
      <button
        type="button"
        disabled={parsed.program.length === 0}
        class="ef-btn imp-submit"
        onclick={() => {
          onImportProgram({
            program: parsed.program,
            syncSquadOperators: canSyncSquad && syncSquad,
            mentionedOperators: parsed.mentionedOperators,
            detectedMainControl: parsed.detectedMainControl,
            detectedScenario: parsed.detectedScenario,
          });
          onClose();
        }}
      >
        导入排轴
      </button>
    </div>
  </div>
</ResponsiveModal>

<style>
  .imp-head {
    display: flex;
    width: 100%;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .imp-head-left { display: flex; align-items: center; gap: 0.5rem; }
  .imp-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .imp-head-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .imp-btn-warn {
    border-color: color-mix(in srgb, var(--warn) 45%, transparent);
    background: var(--warn-bg);
    font-weight: 600;
    color: var(--warn);
  }
  :global(.imp-body) { padding: 0.875rem; }
  @media (min-width: 640px) { :global(.imp-body) { padding: 1rem; } }
  .imp-stack { display: flex; flex-direction: column; gap: 0.75rem; }
  .imp-textarea {
    width: 100%;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.625rem;
    font-size: 1rem;
    line-height: 1.5;
    color: var(--ink);
    resize: vertical;
  }
  @media (min-width: 640px) { .imp-textarea { font-size: 0.75rem; } }
  .imp-textarea:focus { border-color: var(--border-strong); outline: none; }
  .imp-preview {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    padding: 0.5rem;
    font-size: 0.75rem;
  }
  .imp-preview-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .imp-preview-count { font-weight: 600; color: var(--ink); }
  .imp-unparsed { font-size: 0.6875rem; color: var(--warn); }
  .imp-tokens { margin-top: 0.375rem; display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .imp-token {
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    font-weight: 500;
    color: var(--ink);
  }
  .imp-more { font-size: 0.6875rem; color: var(--ink-muted); }
  .imp-lineup {
    margin-top: 0.5rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.5rem;
  }
  .imp-sync {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 35%, transparent);
    padding: 0.375rem 0.625rem;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .imp-foot { display: flex; align-items: center; justify-content: flex-end; gap: 0.5rem; }
  .imp-foot-btn { height: 2.25rem; padding: 0 0.875rem; font-size: 0.75rem; }
  .imp-submit {
    height: 2.25rem;
    padding: 0 0.875rem;
    border: 0;
    background: var(--accent-bright);
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--accent-ink);
  }
  .imp-submit:hover:not(:disabled) { filter: brightness(0.95); }
  .imp-submit:disabled { opacity: 0.45; cursor: not-allowed; }
  @media (min-width: 640px) {
    .imp-foot-btn, .imp-submit { height: 2rem; padding: 0 0.75rem; }
  }
  .imp-txt-ok { color: var(--ok); }
  :global(.imp-ico-accent) { color: var(--accent); flex-shrink: 0; }
  :global(.imp-ico-ok) { color: var(--ok); flex-shrink: 0; }
</style>
