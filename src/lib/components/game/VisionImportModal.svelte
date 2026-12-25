<script lang="ts">
  import { untrack } from "svelte";
  import { Camera, Check, ImagePlus, Loader2 } from "@lucide/svelte";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    scanInventoryInWorker,
    scanRosterInWorker,
    type RecognizedInventoryHit,
    type RecognizedRosterHit,
    type VisionScanProgress,
  } from "#lib/domains/vision/vision-client";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { pickFiles } from "#lib/utils/file";
  import VisionPreviewGrid from "./VisionPreviewGrid.svelte";

  let {
    open = $bindable(false),
    kind,
    onApplyInventory,
    onApplyRoster,
  }: {
    open: boolean;
    kind: "inventory" | "roster";
    onApplyInventory?: (updates: Record<string, number>, mergeMode: "merge" | "replace") => void;
    onApplyRoster?: (
      updates: Array<{ id: OperatorId; elite: number; level: number }>,
      mergeMode: "merge" | "replace",
    ) => void;
  } = $props();

  let busy = $state(false);
  let scanProgress = $state<VisionScanProgress | null>(null);
  let error = $state<string | null>(null);
  let invHits = $state<RecognizedInventoryHit[]>([]);
  let rosterHits = $state<RecognizedRosterHit[]>([]);
  let mergeMode = $state<"merge" | "replace">("merge");
  let shotCount = $state(0);
  let sessionId = 0;

  function resetSession() {
    sessionId += 1;
    busy = false;
    scanProgress = null;
    error = null;
    invHits = [];
    rosterHits = [];
    mergeMode = "merge";
    shotCount = 0;
  }

  $effect(() => {
    if (!open) {
      untrack(() => resetSession());
    }
  });

  const busyLabel = $derived.by(() => {
    if (!scanProgress) return "正在后台线程比对图标与数字特征...";
    if (scanProgress.phase === "templates") return "正在后台线程加载图标模板...";
    if (scanProgress.total > 1) {
      const current = Math.min(scanProgress.completed + 1, scanProgress.total);
      return `正在后台线程识别第 ${current} / ${scanProgress.total} 张截图...`;
    }
    return "正在后台线程比对图标与数字特征...";
  });

  function triggerPickImages() {
    if (busy) return;
    void pickFiles({ accept: "image/*", multiple: true }).then((files) => {
      if (files.length > 0) void processFiles(files);
    });
  }

  async function processFiles(files: File[]) {
    if (busy || !open) return;
    const images = files.filter((f) => f.type.startsWith("image/"));
    if (images.length === 0) return;
    const activeSession = sessionId;
    busy = true;
    scanProgress = null;
    error = null;
    const handleProgress = (progress: VisionScanProgress) => {
      if (activeSession !== sessionId || !open) return;
      scanProgress = progress;
    };
    try {
      if (kind === "inventory") {
        const fresh = await scanInventoryInWorker(images, handleProgress);
        if (activeSession !== sessionId || !open) return;
        shotCount += images.length;
        if (fresh.length === 0) {
          error = "未在截图中匹配到养成材料图标。请截取游戏背包材料网格（或清晰局部截图）再试。";
        } else {
          const map = new Map(invHits.map((h) => [h.itemId, h]));
          for (const h of fresh) map.set(h.itemId, h);
          invHits = [...map.values()].sort((a, b) => b.rarity - a.rarity);
        }
      } else {
        const fresh = await scanRosterInWorker(images, handleProgress);
        if (activeSession !== sessionId || !open) return;
        shotCount += images.length;
        if (fresh.length === 0) {
          error = "未在截图中匹配到干员头像。请截取游戏干员列表网格（或包含干员头像的截图）再试。";
        } else {
          const map = new Map(rosterHits.map((h) => [h.operatorId, h]));
          for (const h of fresh) map.set(h.operatorId, h);
          rosterHits = [...map.values()].sort((a, b) => b.rarity - a.rarity);
        }
      }
    } catch (err) {
      if (activeSession !== sessionId || !open) return;
      error = err instanceof Error ? err.message : "截图识别失败";
    } finally {
      if (activeSession === sessionId) {
        busy = false;
        scanProgress = null;
      }
    }
  }

  function handleWindowPaste(e: ClipboardEvent) {
    if (!open || busy) return;
    const items = e.clipboardData?.items;
    if (!items) return;
    const files: File[] = [];
    for (const it of items) {
      if (it.type.startsWith("image/")) {
        const f = it.getAsFile();
        if (f) files.push(f);
      }
    }
    if (files.length > 0) {
      e.preventDefault();
      void processFiles(files);
    }
  }

  const totalSelected = $derived(
    kind === "inventory"
      ? invHits.filter((h) => h.selected).length
      : rosterHits.filter((h) => h.selected).length,
  );
  const unrecognizedUnselectedCount = $derived(
    kind === "inventory"
      ? invHits.filter((h) => !h.selected && !h.countRecognized).length
      : rosterHits.filter((h) => !h.selected && !h.levelRecognized).length,
  );
  const hasResults = $derived(kind === "inventory" ? invHits.length > 0 : rosterHits.length > 0);

  function handleConfirm() {
    if (kind === "inventory" && onApplyInventory) {
      const map: Record<string, number> = {};
      for (const h of invHits) {
        if (h.selected && Number.isFinite(h.count) && h.count >= 0) {
          map[h.itemId] = h.count;
        }
      }
      onApplyInventory(map, mergeMode);
    } else if (kind === "roster" && onApplyRoster) {
      onApplyRoster(
        rosterHits
          .filter((h) => h.selected)
          .map((h) => ({ id: h.operatorId, elite: h.elite, level: h.level })),
        mergeMode,
      );
    }
    open = false;
    resetSession();
  }
</script>

<svelte:window onpaste={handleWindowPaste} />

<ResponsiveModal
  bind:open
  maxWidth="42rem"
  title={kind === "inventory" ? "背包截图识别录入（纯本地运行）" : "干员名册截图识别（纯本地运行）"}
>
  <div class="vis-body">
    <div
      role="button"
      tabindex={busy ? -1 : 0}
      aria-busy={busy}
      aria-disabled={busy}
      class={["vis-dropzone", busy && "is-busy"]}
      ondragover={(e) => e.preventDefault()}
      ondrop={(e) => {
        e.preventDefault();
        void processFiles(Array.from(e.dataTransfer?.files ?? []));
      }}
      onclick={triggerPickImages}
      onkeydown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          triggerPickImages();
        }
      }}
    >
      {#if busy}
        <span class="ef-spin"><Loader2 size={20} /></span>
        <span class="vis-dz-title tabular-nums">{busyLabel}</span>
        {#if scanProgress && scanProgress.phase === "scanning" && scanProgress.total > 1}
          <div class="vis-progress-track" aria-hidden="true">
            <div
              class="vis-progress-fill"
              style:width={`${Math.round((scanProgress.completed / scanProgress.total) * 100)}%`}
            ></div>
          </div>
        {/if}
      {:else}
        <ImagePlus size={20} />
        <div class="vis-dz-title">直接按 Ctrl+V 粘贴剪贴板截图，或点击 / 拖入多张截图</div>
        <div class="vis-dz-sub">所有图像仅在浏览器本地比对，不上传任何服务器；可连续粘贴多屏截图自动累加去重</div>
      {/if}
    </div>

    {#if shotCount > 0}
      <div class="vis-meta">
        <span class="ef-badge tabular-nums"><Camera size={12} />已读 {shotCount} 张图</span>
      </div>
    {/if}

    {#if error}
      <div class="ef-banner ef-banner--warn vis-err">{error}</div>
    {/if}

    {#if unrecognizedUnselectedCount > 0}
      <div class="ef-banner ef-banner--accent" role="status">
        {kind === "inventory"
          ? `有 ${unrecognizedUnselectedCount} 项未识别到数量或折金票单位，默认未勾选；核对填写后再勾选写入。`
          : `有 ${unrecognizedUnselectedCount} 名干员未识别到等级，默认未勾选；核对精阶与等级后再勾选写入。`}
      </div>
    {/if}

    {#if hasResults}
      <VisionPreviewGrid
        {kind}
        bind:invHits
        bind:rosterHits
        {totalSelected}
        onClear={() => {
          invHits = [];
          rosterHits = [];
          shotCount = 0;
        }}
      />
    {/if}

    <footer class="vis-footer">
      <SegmentedControl
        value={mergeMode}
        ariaLabel="写入模式"
        options={[
          {
            value: "merge",
            label: kind === "inventory" ? "合并更新（保留未拍到材料）" : "合并更新（保留未拍到干员）",
          },
          {
            value: "replace",
            label: kind === "inventory" ? "仅保留本次识别材料" : "仅将本次识别设为已持有",
          },
        ]}
        onchange={(v) => (mergeMode = v)}
      />
      <div class="vis-footer-btns">
        <button type="button" class="ef-btn" onclick={() => (open = false)}>取消</button>
        <button
          type="button"
          class="ef-btn ef-btn--primary"
          disabled={totalSelected === 0 || busy}
          onclick={handleConfirm}
        >
          <Check size={14} />
          <span>确认写入 {totalSelected} 项</span>
        </button>
      </div>
    </footer>
  </div>
</ResponsiveModal>

<style>
  .vis-body { display: flex; flex-direction: column; gap: 0.75rem; }
  .vis-dropzone {
    display: flex; flex-direction: column; align-items: center; justify-content: center;
    gap: 0.375rem; padding: 1.25rem 1rem; text-align: center; cursor: pointer;
    border-radius: 6px; border: 1px dashed var(--border-strong);
    background: color-mix(in srgb, var(--surface-subtle) 60%, transparent);
    color: var(--ink-secondary);
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .vis-dropzone:hover:not(.is-busy) { border-color: var(--accent); background: var(--accent-bg); }
  .vis-dropzone.is-busy { cursor: progress; opacity: 0.85; }
  .vis-dz-title { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .vis-dz-sub { font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-progress-track {
    width: min(14rem, 100%); height: 4px; margin-top: 0.25rem;
    border-radius: 999px; background: var(--border); overflow: hidden;
  }
  .vis-progress-fill {
    height: 100%; border-radius: 999px; background: var(--accent);
    transition: width 0.16s ease;
  }
  .vis-meta { display: flex; gap: 0.5rem; }
  .vis-err { color: var(--warn); }
  .vis-footer {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding-top: 0.75rem; margin-top: 0.25rem;
    border-top: 1px solid var(--border);
  }
  .vis-footer-btns { display: flex; align-items: center; gap: 0.5rem; }
</style>
