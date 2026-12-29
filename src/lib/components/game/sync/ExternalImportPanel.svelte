<script lang="ts">
  import {
    AlertCircle,
    AlertTriangle,
    Check,
    FileUp,
    RotateCcw,
  } from "@lucide/svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";
  import type { ExternalImportInspection } from "#lib/domains/archive";
  import type { SklandApplyOptions } from "#lib/domains/integrations/skland-parser";
  import {
    applyMaaEndEssenceGraduation,
    applySklandSync,
    commitSnapshotAtomically,
    inspectExternalInput,
  } from "#lib/stores/archive-actions";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { pickJsonFile } from "#lib/utils/file";
  import { rarityColorVar } from "#lib/utils/format";
  import SklandPreviewCard from "./SklandPreviewCard.svelte";

  let {
    onApplied,
  }: {
    onApplied?: () => void;
  } = $props();

  let inputText = $state("");
  let busy = $state(false);
  let errorMsg = $state<string | null>(null);
  let inspection = $state<ExternalImportInspection | null>(null);

  // MaaEnd weapon selection state
  let selectedMaaEndIds = $state<string[]>([]);
  let syncWeaponRanks = $state(true);

  const selectedMaaEndSet = $derived(new Set(selectedMaaEndIds));

  function resetPreview() {
    inspection = null;
    errorMsg = null;
    selectedMaaEndIds = [];
  }

  async function inspectText(text = inputText) {
    if (!text.trim() || busy) return;
    busy = true;
    errorMsg = null;
    try {
      const next = await inspectExternalInput(text);
      inspection = next;
      if (next.kind === "maaend-essence") {
        selectedMaaEndIds =
          next.preview.ownedNewlyGraduableWeaponIds.length > 0
            ? [...next.preview.ownedNewlyGraduableWeaponIds]
            : [...next.preview.newlyGraduableWeaponIds];
        syncWeaponRanks = true;
      }
    } catch (err) {
      inspection = null;
      errorMsg = err instanceof Error ? err.message : "数据解析失败";
    } finally {
      busy = false;
    }
  }

  async function handlePickFile() {
    const file = await pickJsonFile();
    if (!file) return;
    const text = await file.text();
    inputText = text;
    await inspectText(text);
  }

  function toggleMaaEndWeapon(weaponId: string) {
    if (selectedMaaEndSet.has(weaponId)) {
      selectedMaaEndIds = selectedMaaEndIds.filter((id) => id !== weaponId);
    } else {
      selectedMaaEndIds = [...selectedMaaEndIds, weaponId];
    }
  }

  async function handleApplyStandard() {
    if (!inspection || busy) return;
    if (
      inspection.kind !== "efkit-archive" &&
      inspection.kind !== "riic-web" &&
      inspection.kind !== "endfield-is"
    ) {
      return;
    }
    busy = true;
    try {
      const ok = commitSnapshotAtomically(
        inspection.result.snapshot,
        inspection.result.summary,
      );
      if (ok) {
        resetPreview();
        inputText = "";
        onApplied?.();
      }
    } finally {
      busy = false;
    }
  }

  async function handleApplySkland(options: SklandApplyOptions) {
    if (!inspection || inspection.kind !== "skland-raw" || busy) return;
    busy = true;
    try {
      const ok = await applySklandSync(inspection.preview, options);
      if (ok) {
        resetPreview();
        inputText = "";
        onApplied?.();
      }
    } finally {
      busy = false;
    }
  }

  async function handleApplyMaaEnd() {
    if (!inspection || inspection.kind !== "maaend-essence" || busy) return;
    if (selectedMaaEndIds.length === 0) return;
    busy = true;
    try {
      const ok = await applyMaaEndEssenceGraduation(
        selectedMaaEndIds,
        syncWeaponRanks,
      );
      if (ok) {
        resetPreview();
        inputText = "";
        onApplied?.();
      }
    } finally {
      busy = false;
    }
  }

  const FORMAT_LABEL = {
    "efkit-archive": "EFKit 完整本地档案 (v2)",
    "riic-web": "RIIC-Web / 可露希尔基建终端",
    "endfield-is": "Endfield-IS 分享链接",
  } as const;
</script>

<div class="im-wrap">
  <ProgressBar active={busy} label="正在解析数据" class="im-progress" />

  {#if !inspection}
    <div class="im-top-bar">
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        disabled={busy}
        onclick={() => void handlePickFile()}
      >
        <FileUp size={13} />
        <span>选择 JSON 文件</span>
      </button>
      <div class="im-formats">
        <span class="ef-badge">EFKit 档案</span>
        <span class="ef-badge">MaaEnd 基质库存</span>
        <span class="ef-badge">RIIC-Web</span>
        <span class="ef-badge">Endfield-IS 链接</span>
        <span class="ef-badge">森空岛 JSON</span>
      </div>
    </div>

    <label class="im-field">
      <span class="im-label">粘贴工具导出的 JSON 或 Endfield-IS 分享链接</span>
      <textarea
        bind:value={inputText}
        rows="6"
        spellcheck="false"
        placeholder="支持粘贴 EssenceInventory.json、endfield-workspace.json、efkit-profile.json、森空岛 JSON 或 https://www.endfieldis.dpdns.org/#config=..."
        class="ef-input im-textarea"
      ></textarea>
    </label>

    <div class="im-actions">
      <button
        type="button"
        class="ef-btn ef-btn--primary"
        disabled={busy || !inputText.trim()}
        onclick={() => void inspectText()}
      >
        <span>识别并预览</span>
      </button>
    </div>
  {:else if inspection.kind === "skland-raw"}
    <SklandPreviewCard
      preview={inspection.preview}
      {busy}
      resetLabel="重新选择"
      onApply={handleApplySkland}
      onReset={resetPreview}
    />
  {:else if inspection.kind === "maaend-essence"}
    {const preview = $derived(inspection.preview)}
    <div class="im-preview-head">
      <div class="im-badges">
        <span class="ef-badge ef-badge--accent">MaaEnd 基质库存</span>
        <span class="ef-badge tabular-nums">共 {preview.totalItemCount} 颗</span>
        <span class="ef-badge ef-badge--ok tabular-nums">无瑕金 {preview.flawlessGoldCount}</span>
        <span class="ef-badge tabular-nums">匹配武器 {preview.matchedWeapons.length} 把</span>
        {#if preview.skippedNonGoldCount > 0}
          <span class="ef-badge tabular-nums">略过非无瑕 {preview.skippedNonGoldCount}</span>
        {/if}
      </div>
      <button type="button" class="ef-btn ef-btn--xs" disabled={busy} onclick={resetPreview}>
        <RotateCcw size={12} />
        <span>重新选择</span>
      </button>
    </div>

    {#if preview.coverageComplete === false}
      <div class="ef-banner ef-banner--warn">
        <AlertTriangle size={14} />
        <span>该库存文件标记为未完整扫描全部基质，部分已持有的无瑕基质可能未包含在内。</span>
      </div>
    {/if}

    {#if preview.matchedWeapons.length === 0}
      <div class="ef-empty">
        未在本次无瑕金基质中匹配到可毕业武器（共检查 {preview.flawlessGoldCount} 颗无瑕金基质）。
      </div>
    {:else}
      <div class="im-maa-controls">
        <div class="im-maa-btns">
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            disabled={preview.newlyGraduableWeaponIds.length === 0}
            onclick={() => (selectedMaaEndIds = [...preview.newlyGraduableWeaponIds])}
          >
            全选待毕业 ({preview.newlyGraduableWeaponIds.length})
          </button>
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            disabled={preview.ownedNewlyGraduableWeaponIds.length === 0}
            onclick={() => (selectedMaaEndIds = [...preview.ownedNewlyGraduableWeaponIds])}
          >
            仅选已持有 ({preview.ownedNewlyGraduableWeaponIds.length})
          </button>
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            disabled={selectedMaaEndIds.length === 0}
            onclick={() => (selectedMaaEndIds = [])}
          >
            清空勾选
          </button>
        </div>

        <label class="im-switch-inline">
          <span>同步更新武器库基质阶数</span>
          <Switch
            checked={syncWeaponRanks}
            disabled={busy}
            ariaLabel="同步更新武器库基质阶数"
            onchange={(v) => (syncWeaponRanks = v)}
          />
        </label>
      </div>

      <div class="ef-list im-maa-list">
        {#each preview.matchedWeapons as w (w.weaponId)}
          {const checked = $derived(selectedMaaEndSet.has(w.weaponId))}
          <label class={["im-maa-row", w.alreadyGraduated && "is-graduated"]}>
            <input
              type="checkbox"
              {checked}
              onchange={() => toggleMaaEndWeapon(w.weaponId)}
            />
            <ItemIconBox
              picture={getWeaponPicture(w.icon)}
              src={w.icon}
              name={w.name}
              rarity={w.rarity}
              size="sm"
            />
            <div class="im-maa-main">
              <div class="im-maa-title">
                <strong>{w.name}</strong>
                <span class="tabular-nums" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
                {#if w.owned}
                  <span class="ef-badge ef-badge--accent">已持有</span>
                {/if}
                {#if w.alreadyGraduated}
                  <span class="ef-badge ef-badge--ok">已毕业</span>
                {:else}
                  <span class="ef-badge">可毕业</span>
                {/if}
              </div>
              <div class="im-maa-terms">
                <span>{w.termNames.join(" / ")}</span>
              </div>
            </div>
            <div class="im-maa-score tabular-nums">
              <strong>{w.bestLevels.join("/")}</strong>
              <span>{w.bestScore} 分{w.matchCount > 1 ? ` (x${w.matchCount})` : ""}</span>
            </div>
          </label>
        {/each}
      </div>

      <div class="im-actions">
        <span class="im-hint">将勾选武器标记为「基质已毕业」，自动从基质联刷推荐中排除</span>
        <button
          type="button"
          class="ef-btn ef-btn--primary"
          disabled={busy || selectedMaaEndIds.length === 0}
          onclick={() => void handleApplyMaaEnd()}
        >
          <Check size={14} />
          <span>标记 {selectedMaaEndIds.length} 把武器毕业</span>
        </button>
      </div>
    {/if}
  {:else}
    <div class="im-preview-head">
      <div class="im-badges">
        <span class="ef-badge ef-badge--accent">{FORMAT_LABEL[inspection.kind]}</span>
      </div>
      <button type="button" class="ef-btn ef-btn--xs" disabled={busy} onclick={resetPreview}>
        <RotateCcw size={12} />
        <span>重新选择</span>
      </button>
    </div>

    <div class="ef-subcard im-std-summary">
      <strong>{inspection.result.summary}</strong>
      {#if inspection.kind === "endfield-is" && inspection.parsed.unmatchedIds.length > 0}
        <p class="im-hint">
          已跳过未识别的干员标识：{inspection.parsed.unmatchedIds.join("、")}
        </p>
      {/if}
    </div>

    <div class="im-actions">
      <button
        type="button"
        class="ef-btn ef-btn--primary"
        disabled={busy}
        onclick={() => void handleApplyStandard()}
      >
        <Check size={14} />
        <span>确认导入</span>
      </button>
    </div>
  {/if}

  {#if errorMsg}
    <div role="alert" class="ef-banner ef-banner--danger">
      <AlertCircle size={14} />
      <span>{errorMsg}</span>
    </div>
  {/if}
</div>

<style>
  .im-wrap {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  :global(.im-progress) {
    margin: -0.85rem -0.85rem -0.25rem;
    width: calc(100% + 1.7rem);
  }
  .im-top-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .im-formats,
  .im-badges,
  .im-maa-btns {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .im-field {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .im-label {
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink-secondary);
  }
  .im-textarea {
    height: auto;
    min-height: 6.5rem;
    padding: 0.5rem 0.625rem;
    font-family: var(--font-mono, ui-monospace, monospace);
    font-size: 0.75rem;
    line-height: 1.5;
    resize: vertical;
  }
  .im-preview-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .im-maa-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .im-switch-inline {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.75rem;
    color: var(--ink-secondary);
  }
  .im-maa-list {
    max-height: 18rem;
    overflow-y: auto;
  }
  .im-maa-row {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.55rem 0.75rem;
    cursor: pointer;
  }
  .im-maa-row:hover {
    background: var(--surface-subtle);
  }
  .im-maa-row.is-graduated {
    opacity: 0.72;
  }
  .im-maa-main {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
  }
  .im-maa-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.8125rem;
    color: var(--ink);
  }
  .im-maa-terms {
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.35;
  }
  .im-maa-score {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 0.1rem;
    flex-shrink: 0;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .im-maa-score span {
    font-size: 0.6875rem;
    color: var(--ink-muted);
  }
  .im-std-summary {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    font-size: 0.8125rem;
    color: var(--ink);
  }
  .im-hint {
    margin: 0;
    font-size: 0.6875rem;
    color: var(--ink-muted);
    line-height: 1.5;
  }
  .im-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0.5rem 0.75rem;
  }
  .im-actions > .im-hint {
    margin-right: auto;
  }
</style>
