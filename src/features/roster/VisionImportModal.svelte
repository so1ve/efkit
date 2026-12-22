<script lang="ts">
  import { ArrowRight, Camera, Check, ImagePlus, Loader2, Trash2 } from "@lucide/svelte";
  import {
    recognizeInventoryScreenshots,
    recognizeRosterScreenshots,
    type RecognizedInventoryHit,
    type RecognizedRosterHit,
  } from "#lib/vision-import";
  import {
    ELITE_LABELS,
    ItemIconBox,
    LevelInput,
    OperatorAvatar,
    rarityColorVar,
    ResponsiveModal,
    SegmentedControl,
  } from "#ui/index";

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
      updates: Array<{ name: string; elite: number; level: number }>,
      mergeMode: "merge" | "replace"
    ) => void;
  } = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let invHits = $state<RecognizedInventoryHit[]>([]);
  let rosterHits = $state<RecognizedRosterHit[]>([]);
  let mergeMode = $state<"merge" | "replace">("merge");
  let shotCount = $state(0);
  let fileInputEl: HTMLInputElement | undefined = $state();

  async function processFiles(files: File[]) {
    const images = files.filter((f) => f.type.startsWith("image/"));
    if (images.length === 0) return;
    busy = true;
    error = null;
    try {
      if (kind === "inventory") {
        const fresh = await recognizeInventoryScreenshots(images);
        shotCount += images.length;
        if (fresh.length === 0) {
          error = "未在截图中匹配到养成材料图标。请截取游戏背包材料网格（或清晰局部截图）再试。";
        } else {
          const map = new Map(invHits.map((h) => [h.itemId, h]));
          for (const h of fresh) map.set(h.itemId, h);
          invHits = [...map.values()].sort((a, b) => b.rarity - a.rarity);
        }
      } else {
        const fresh = await recognizeRosterScreenshots(images);
        shotCount += images.length;
        if (fresh.length === 0) {
          error = "未在截图中匹配到干员头像。请截取游戏干员列表网格（或包含干员头像的截图）再试。";
        } else {
          const map = new Map(rosterHits.map((h) => [h.operatorName, h]));
          for (const h of fresh) map.set(h.operatorName, h);
          rosterHits = [...map.values()].sort((a, b) => b.rarity - a.rarity);
        }
      }
    } catch (err) {
      error = err instanceof Error ? err.message : "截图识别失败";
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    if (!open) return;
    const onPaste = (e: ClipboardEvent) => {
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
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  });

  const totalSelected = $derived(
    kind === "inventory"
      ? invHits.filter((h) => h.selected).length
      : rosterHits.filter((h) => h.selected).length
  );
  const hasResults = $derived(kind === "inventory" ? invHits.length > 0 : rosterHits.length > 0);

  function handleConfirm() {
    if (kind === "inventory" && onApplyInventory) {
      const map: Record<string, number> = {};
      for (const h of invHits) {
        if (h.selected && h.count >= 0) map[h.itemId] = h.count;
      }
      onApplyInventory(map, mergeMode);
    } else if (kind === "roster" && onApplyRoster) {
      onApplyRoster(
        rosterHits
          .filter((h) => h.selected)
          .map((h) => ({ name: h.operatorName, elite: h.elite, level: h.level })),
        mergeMode
      );
    }
    open = false;
  }
</script>

<ResponsiveModal
  bind:open
  maxWidth="42rem"
  title={kind === "inventory" ? "背包截图识别录入（纯本地运行）" : "干员名册截图识别（纯本地运行）"}
>
  <input
    bind:this={fileInputEl}
    type="file"
    accept="image/*"
    multiple
    class="sr-only"
    onchange={(e) => {
      const input = e.currentTarget as HTMLInputElement;
      const list = input.files ? Array.from(input.files) : [];
      input.value = "";
      void processFiles(list);
    }}
  />

  <div class="vis-body">
    <div
      role="button"
      tabindex="0"
      class="vis-dropzone"
      ondragover={(e) => e.preventDefault()}
      ondrop={(e) => {
        e.preventDefault();
        void processFiles(Array.from(e.dataTransfer?.files ?? []));
      }}
      onclick={() => fileInputEl?.click()}
      onkeydown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          fileInputEl?.click();
        }
      }}
    >
      {#if busy}
        <span class="ef-spin"><Loader2 size={20} /></span>
        <span class="vis-dz-title">正在本地比对图标与数字特征...</span>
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
      <div class="vis-err">{error}</div>
    {/if}

    {#if hasResults}
      <div class="vis-results">
        <div class="vis-res-head">
          <span class="vis-res-title">识别结果校对（已选 {totalSelected} 项，黄框数字建议顺手核对）</span>
          <button
            type="button"
            class="vis-clear-btn"
            onclick={() => {
              invHits = [];
              rosterHits = [];
              shotCount = 0;
            }}
          >
            <Trash2 size={12} />
            清空重扫
          </button>
        </div>

        {#if kind === "inventory"}
          <div class="vis-list">
            {#each invHits as hit, idx (hit.itemId)}
              <div class={["vis-row", !hit.selected && "is-dim"]}>
                <div class="vis-row-left">
                  <input
                    type="checkbox"
                    checked={hit.selected}
                    onchange={(e) => {
                      invHits[idx].selected = (e.currentTarget as HTMLInputElement).checked;
                    }}
                  />
                  <img src={hit.cropDataUrl} alt="截图切片" class="vis-crop" />
                  <ArrowRight size={12} />
                  <ItemIconBox icon={hit.icon} name={hit.name} rarity={hit.rarity} />
                  <div class="vis-info">
                    <div class="ef-trunc vis-name">{hit.name}</div>
                    <div class="vis-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
                  </div>
                </div>
                <div class="vis-row-right">
                  <input
                    type="number"
                    min={0}
                    value={hit.count}
                    class={["ef-input vis-count tabular-nums", hit.countConfidence === "low" && "is-low"]}
                    oninput={(e) => {
                      const v = Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0);
                      invHits[idx].count = v;
                      invHits[idx].countConfidence = "high";
                    }}
                  />
                  <span class="vis-unit">{hit.unit}</span>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div class="vis-list">
            {#each rosterHits as hit, idx (hit.operatorName)}
              <div class={["vis-row", !hit.selected && "is-dim"]}>
                <div class="vis-row-left">
                  <input
                    type="checkbox"
                    checked={hit.selected}
                    onchange={(e) => {
                      rosterHits[idx].selected = (e.currentTarget as HTMLInputElement).checked;
                    }}
                  />
                  <img src={hit.cropDataUrl} alt="截图切片" class="vis-crop" />
                  <ArrowRight size={12} />
                  <OperatorAvatar name={hit.operatorName} size="md" />
                  <div class="vis-info">
                    <div class="vis-name-row">
                      <span class="ef-trunc vis-name">{hit.operatorName}</span>
                      <span class="vis-rarity tabular-nums" style:color={rarityColorVar(hit.rarity)}>
                        {hit.rarity}★
                      </span>
                    </div>
                    <div class="vis-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
                  </div>
                </div>
                <div class="vis-row-right">
                  <div class="vis-elite-group">
                    {#each ELITE_LABELS as lb, e (lb)}
                      <button
                        type="button"
                        class={["vis-elite-btn", hit.elite === e && "is-active"]}
                        onclick={() => (rosterHits[idx].elite = e)}
                      >
                        {lb}
                      </button>
                    {/each}
                  </div>
                  <LevelInput
                    value={hit.level}
                    ariaLabel="{hit.operatorName} 识别等级"
                    onchange={(lv) => {
                      rosterHits[idx].level = lv;
                      rosterHits[idx].elite =
                        lv > 80 ? 4 : lv > 60 ? Math.max(hit.elite, 3) : lv > 40 ? Math.max(hit.elite, 2) : lv > 20 ? Math.max(hit.elite, 1) : hit.elite;
                    }}
                  />
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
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
        <button type="button" class="ef-btn ef-btn--primary" disabled={totalSelected === 0 || busy} onclick={handleConfirm}>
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
  .vis-dropzone:hover { border-color: var(--accent); background: var(--accent-bg); }
  .vis-dz-title { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .vis-dz-sub { font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-meta { display: flex; gap: 0.5rem; }
  .vis-err {
    padding: 0.5rem 0.75rem; border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
    background: var(--warn-bg); color: var(--warn); font-size: 0.75rem;
  }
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
  .vis-row-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; color: var(--ink-muted); }
  .vis-row-right { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .vis-crop { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); object-fit: cover; flex-shrink: 0; }
  .vis-info { min-width: 0; }
  .vis-name-row { display: flex; align-items: center; gap: 0.375rem; }
  .vis-name { font-weight: 600; color: var(--ink); }
  .vis-rarity { font-weight: 700; }
  .vis-score { font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-count { width: 5rem; text-align: right; font-weight: 600; }
  .vis-count.is-low { border-color: var(--warn); background: var(--warn-bg); }
  .vis-unit { width: 1.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .vis-elite-group {
    display: inline-flex; height: 1.75rem; padding: 2px; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface);
  }
  .vis-elite-btn {
    height: 100%; padding: 0 0.375rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600;
  }
  .vis-elite-btn.is-active { background: var(--ink); color: var(--surface); }
  .vis-footer {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding-top: 0.75rem; margin-top: 0.25rem;
    border-top: 1px solid var(--border);
  }
  .vis-footer-btns { display: flex; align-items: center; gap: 0.5rem; }
</style>
