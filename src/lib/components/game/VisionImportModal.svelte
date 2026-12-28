<script lang="ts" generics="THit extends { selected: boolean }">
  import { untrack, type Snippet } from "svelte";
  import { Camera, Check, ImagePlus, Loader2, Trash2 } from "@lucide/svelte";
  import type { VisionScanProgress } from "#lib/domains/vision/vision-client";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { pickFiles } from "#lib/utils/file";

  let {
    open = $bindable(false),
    title,
    emptyError,
    mergeLabel,
    replaceLabel,
    unrecognizedBanner,
    scan,
    merge,
    getKey,
    isUnrecognized,
    onConfirm,
    row,
  }: {
    open: boolean;
    title: string;
    emptyError: string;
    mergeLabel: string;
    replaceLabel: string;
    unrecognizedBanner: (count: number) => string;
    scan: (files: File[], onProgress: (progress: VisionScanProgress) => void) => Promise<THit[]>;
    merge: (prev: THit[], fresh: THit[]) => THit[];
    getKey: (hit: THit) => string;
    isUnrecognized: (hit: THit) => boolean;
    onConfirm: (selectedHits: THit[], mergeMode: "merge" | "replace") => void;
    row: Snippet<[{ hit: THit; update: (patch: Partial<THit>) => void }]>;
  } = $props();

  let busy = $state(false);
  let scanProgress = $state<VisionScanProgress | null>(null);
  let error = $state<string | null>(null);
  let hits = $state<THit[]>([]);
  let mergeMode = $state<"merge" | "replace">("merge");
  let shotCount = $state(0);
  let sessionId = 0;

  function resetSession() {
    sessionId += 1;
    busy = false;
    scanProgress = null;
    error = null;
    hits = [];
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

  const totalSelected = $derived(hits.filter((h) => h.selected).length);
  const unrecognizedUnselectedCount = $derived(
    hits.filter((h) => !h.selected && isUnrecognized(h)).length,
  );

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
      const fresh = await scan(images, handleProgress);
      if (activeSession !== sessionId || !open) return;
      shotCount += images.length;
      if (fresh.length === 0) {
        error = emptyError;
      } else {
        hits = merge(hits, fresh);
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

  function updateHit(idx: number, patch: Partial<THit>) {
    const cur = hits[idx];
    if (!cur) return;
    hits[idx] = { ...cur, ...patch };
  }

  function handleConfirm() {
    onConfirm(
      hits.filter((h) => h.selected),
      mergeMode,
    );
    open = false;
    resetSession();
  }
</script>

<svelte:window onpaste={handleWindowPaste} />

<ResponsiveModal bind:open maxWidth="42rem" {title}>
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
        {unrecognizedBanner(unrecognizedUnselectedCount)}
      </div>
    {/if}

    {#if hits.length > 0}
      <div class="vis-results">
        <div class="vis-res-head">
          <span class="vis-res-title">识别结果校对（已选 {totalSelected} 项，黄框数字建议顺手核对）</span>
          <button
            type="button"
            class="vis-clear-btn"
            onclick={() => {
              hits = [];
              shotCount = 0;
            }}
          >
            <Trash2 size={12} />
            清空重扫
          </button>
        </div>
        <div class="vis-list">
          {#each hits as hit, idx (getKey(hit))}
            <div class={["vis-row", !hit.selected && "is-dim"]}>
              {@render row({ hit, update: (patch) => updateHit(idx, patch) })}
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="vis-footer">
      <SegmentedControl
        value={mergeMode}
        ariaLabel="写入模式"
        options={[
          { value: "merge", label: mergeLabel },
          { value: "replace", label: replaceLabel },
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
    </div>
  {/snippet}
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
  .vis-results { display: flex; flex-direction: column; gap: 0.5rem; }
  .vis-res-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; }
  .vis-res-title { font-weight: 600; color: var(--ink); }
  .vis-clear-btn { display: inline-flex; align-items: center; gap: 0.25rem; border: 0; background: transparent; color: var(--ink-muted); font-size: 0.6875rem; }
  .vis-clear-btn:hover { color: var(--danger); }
  .vis-list { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); overflow: hidden; }
  .vis-row {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.625rem; padding: 0.5rem 0.75rem; font-size: 0.75rem;
    border-bottom: 1px solid var(--border-subtle);
  }
  .vis-row:last-child { border-bottom: 0; }
  .vis-row.is-dim { opacity: 0.5; }
  .vis-footer {
    display: flex; width: 100%; flex-wrap: wrap; align-items: center;
    justify-content: space-between; gap: 0.5rem;
  }
  .vis-footer-btns { display: flex; align-items: center; gap: 0.5rem; }
</style>
