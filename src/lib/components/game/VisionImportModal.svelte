<script module lang="ts">
  export interface VisionImportRowMeta {
    name: string;
    cropDataUrl: string;
    matchScore: number;
    rarity?: number;
  }
</script>

<script lang="ts" generics="THit extends { selected: boolean; userEdited?: boolean }">
  import { untrack, type Snippet } from "svelte";
  import { ArrowRight, Camera, Check, ImagePlus, Loader2, Trash2 } from "@lucide/svelte";
  import type { VisionScanProgress } from "#lib/domains/vision/vision-client";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import { viewport } from "#lib/stores/viewport.svelte";
  import { pickFiles } from "#lib/utils/file";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    open = $bindable(false),
    title,
    emptyError,
    mergeLabel,
    replaceLabel,
    mergeTitle,
    replaceTitle,
    reviewHint = "",
    unrecognizedBanner,
    scan,
    merge,
    getKey,
    isUnrecognized,
    onConfirm,
    getRowMeta,
    rowThumb,
    rowControl,
  }: {
    open: boolean;
    title: string;
    emptyError: string;
    mergeLabel: string;
    replaceLabel: string;
    mergeTitle?: string;
    replaceTitle?: string;
    reviewHint?: string;
    unrecognizedBanner: (count: number) => string;
    scan: (files: File[], onProgress: (progress: VisionScanProgress) => void) => Promise<THit[]>;
    merge: (prev: THit[], fresh: THit[]) => THit[];
    getKey: (hit: THit) => string;
    isUnrecognized: (hit: THit) => boolean;
    onConfirm: (selectedHits: THit[], mergeMode: "merge" | "replace") => void;
    getRowMeta: (hit: THit) => VisionImportRowMeta;
    rowThumb: Snippet<[{ hit: THit }]>;
    rowControl: Snippet<[{ hit: THit; update: (patch: Partial<THit>) => void }]>;
  } = $props();

  let busy = $state(false);
  let dragOver = $state(false);
  let scanProgress = $state<VisionScanProgress | null>(null);
  let error = $state<string | null>(null);
  let hits = $state<THit[]>([]);
  let mergeMode = $state<"merge" | "replace">("merge");
  let shotCount = $state(0);
  let sessionId = 0;

  function resetSession() {
    sessionId += 1;
    busy = false;
    dragOver = false;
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

  const progressPct = $derived(
    scanProgress && scanProgress.phase === "scanning" && scanProgress.total > 1
      ? Math.round((scanProgress.completed / scanProgress.total) * 100)
      : null,
  );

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
    dragOver = false;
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
    <button
      type="button"
      disabled={busy}
      aria-busy={busy}
      class={["vis-dropzone", busy && "is-busy", dragOver && !busy && "ef-drop-active"]}
      ondragenter={(e) => {
        e.preventDefault();
        if (!busy) dragOver = true;
      }}
      ondragover={(e) => {
        e.preventDefault();
        if (!busy) dragOver = true;
      }}
      ondragleave={(e) => {
        if (
          e.currentTarget === e.target ||
          !e.currentTarget.contains(e.relatedTarget as Node | null)
        ) {
          dragOver = false;
        }
      }}
      ondrop={(e) => {
        e.preventDefault();
        dragOver = false;
        void processFiles(Array.from(e.dataTransfer?.files ?? []));
      }}
      onclick={triggerPickImages}
    >
      {#if busy}
        <span class="ef-spin"><Loader2 size={18} /></span>
        <span class="vis-dz-title tabular-nums">{busyLabel}</span>
        <ProgressBar
          variant="inline"
          active={busy}
          value={progressPct}
          label={busyLabel}
          class="vis-progress"
        />
      {:else}
        <ImagePlus size={20} />
        <span class="vis-dz-title">直接按 Ctrl+V 粘贴剪贴板截图，或点击 / 拖入多张截图</span>
        <span class="vis-dz-sub">所有图像仅在浏览器本地比对，不上传任何服务器；可连续粘贴多屏截图自动累加去重</span>
      {/if}
    </button>

    {#if shotCount > 0}
      <div class="vis-meta">
        <span class="ef-badge tabular-nums"><Camera size={12} />已读 {shotCount} 张图</span>
      </div>
    {/if}

    {#if error}
      <div class="ef-banner ef-banner--warn" role="alert">{error}</div>
    {/if}

    {#if unrecognizedUnselectedCount > 0}
      <div class="ef-banner ef-banner--accent" role="status">
        {unrecognizedBanner(unrecognizedUnselectedCount)}
      </div>
    {/if}

    {#if hits.length > 0}
      <div class="vis-results">
        <div class="vis-res-head">
          <span class="vis-res-title">
            识别结果校对（已选 {totalSelected} 项{reviewHint ? `，${reviewHint}` : ""}）
          </span>
          <button
            type="button"
            class="ef-btn ef-btn--xs ef-btn--ghost vis-clear-btn"
            onclick={() => {
              hits = [];
              shotCount = 0;
              error = null;
            }}
          >
            <Trash2 size={12} />
            <span>清空重扫</span>
          </button>
        </div>
        <div class="ef-list">
          {#each hits as hit, idx (getKey(hit))}
            {const update = (patch: Partial<THit>) => updateHit(idx, patch)}
            {const meta = $derived(getRowMeta(hit))}
            <div class={["vis-row", !hit.selected && "is-dim"]}>
              <div class="vis-row-left">
                <input
                  type="checkbox"
                  checked={hit.selected}
                  aria-label="选择 {meta.name}"
                  onchange={(e) =>
                    update({
                      selected: e.currentTarget.checked,
                      userEdited: true,
                    } as Partial<THit>)}
                />
                <img src={meta.cropDataUrl} alt="{meta.name} 截图切片" class="vis-crop" />
                <ArrowRight size={12} aria-hidden="true" class="vis-arrow" />
                {@render rowThumb({ hit })}
                <div class="vis-row-info">
                  <div class="vis-row-name-line">
                    <span class="ef-trunc vis-row-name">{meta.name}</span>
                    {#if meta.rarity != null}
                      <span class="vis-row-rarity tabular-nums" style:color={rarityColorVar(meta.rarity)}>
                        {meta.rarity}★
                      </span>
                    {/if}
                  </div>
                  <div class="vis-row-score tabular-nums">
                    匹配度 {Math.round(meta.matchScore * 100)}%
                  </div>
                </div>
              </div>
              <div class="vis-row-right">
                {@render rowControl({ hit, update })}
              </div>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <div class="vis-footer">
      <div class="vis-footer-mode">
        <SegmentedControl
          value={mergeMode}
          size="xs"
          fullWidth={viewport.isMobile}
          ariaLabel="写入模式"
          options={[
            { value: "merge", label: mergeLabel, title: mergeTitle },
            { value: "replace", label: replaceLabel, title: replaceTitle },
          ]}
          onchange={(v) => (mergeMode = v)}
        />
      </div>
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
    gap: 0.375rem; width: 100%; min-height: 6.5rem; padding: 1.125rem 1rem; text-align: center;
    border-radius: var(--radius-md); border: 1px dashed var(--border-strong);
    background: color-mix(in srgb, var(--surface-subtle) 60%, transparent);
    color: var(--ink-secondary);
    transition: border-color 0.14s ease, background-color 0.14s ease;
  }
  .vis-dropzone:hover:not(:disabled) { border-color: var(--accent); background: var(--accent-bg); }
  .vis-dropzone.is-busy { cursor: progress; opacity: 0.85; }
  .vis-dz-title { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .vis-dz-sub { font-size: 0.6875rem; color: var(--ink-muted); }
  :global(.vis-progress) { width: min(14rem, 100%); margin-top: 0.25rem; }
  .vis-meta { display: flex; gap: 0.5rem; }
  .vis-results { display: flex; flex-direction: column; gap: 0.5rem; }
  .vis-res-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; }
  .vis-res-title { font-weight: 600; color: var(--ink); }
  .vis-clear-btn:hover:not(:disabled) { color: var(--danger); }
  .vis-row {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.625rem; padding: 0.5rem 0.75rem; font-size: 0.75rem;
  }
  .vis-row.is-dim { opacity: 0.5; }
  .vis-row-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; color: var(--ink-muted); }
  .vis-row-right { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .vis-crop {
    width: 2.25rem; height: 2.25rem; border-radius: var(--radius-sm);
    border: 1px solid var(--border); object-fit: cover; flex-shrink: 0;
  }
  :global(.vis-arrow) { flex-shrink: 0; }
  .vis-row-info { min-width: 0; }
  .vis-row-name-line { display: flex; align-items: center; gap: 0.375rem; }
  .vis-row-name { font-weight: 600; color: var(--ink); }
  .vis-row-rarity { font-weight: 700; flex-shrink: 0; }
  .vis-row-score { font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-footer {
    display: flex; width: 100%; flex-direction: column; align-items: stretch;
    gap: 0.5rem; min-width: 0;
  }
  .vis-footer-mode { min-width: 0; max-width: 100%; }
  .vis-footer-btns { display: flex; align-items: center; justify-content: flex-end; gap: 0.5rem; flex-shrink: 0; }
  @media (min-width: 640px) {
    .vis-footer { flex-direction: row; align-items: center; justify-content: space-between; }
  }
</style>
