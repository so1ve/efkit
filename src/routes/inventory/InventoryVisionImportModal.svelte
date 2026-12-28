<script lang="ts">
  import { ArrowRight } from "@lucide/svelte";
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import VisionImportModal from "#lib/components/game/VisionImportModal.svelte";
  import { mergeInventoryHits } from "#lib/domains/vision/scanner";
  import {
    scanInventoryInWorker,
    type RecognizedInventoryHit,
  } from "#lib/domains/vision/vision-client";

  let {
    open = $bindable(false),
    onApply,
  }: {
    open: boolean;
    onApply: (updates: Record<string, number>, mergeMode: "merge" | "replace") => void;
  } = $props();

  function handleConfirm(
    selectedHits: RecognizedInventoryHit[],
    mergeMode: "merge" | "replace",
  ) {
    const map: Record<string, number> = {};
    for (const h of selectedHits) {
      if (Number.isFinite(h.count) && h.count >= 0) {
        map[h.itemId] = h.count;
      }
    }
    onApply(map, mergeMode);
  }
</script>

<VisionImportModal
  bind:open
  title="背包截图识别录入（纯本地运行）"
  emptyError="未在截图中匹配到养成材料图标。请截取游戏背包材料网格（或清晰局部截图）再试。"
  mergeLabel="合并更新（保留未拍到材料）"
  replaceLabel="仅保留本次识别材料"
  unrecognizedBanner={(count) =>
    `有 ${count} 项未识别到数量或折金票单位，默认未勾选；核对填写后再勾选写入。`}
  scan={scanInventoryInWorker}
  merge={mergeInventoryHits}
  getKey={(hit) => hit.itemId}
  isUnrecognized={(hit) => !hit.countRecognized}
  onConfirm={handleConfirm}
>
  {#snippet row({ hit, update })}
    <div class="ivm-left">
      <input
        type="checkbox"
        checked={hit.selected}
        onchange={(e) => update({ selected: e.currentTarget.checked, userEdited: true })}
      />
      <img src={hit.cropDataUrl} alt="截图切片" class="ivm-crop" />
      <ArrowRight size={12} />
      <ItemIconBox icon={hit.icon} name={hit.name} rarity={hit.rarity} />
      <div class="ivm-info">
        <div class="ef-trunc ivm-name">{hit.name}</div>
        <div class="ivm-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
      </div>
    </div>
    <div class="ivm-right">
      <input
        type="number"
        min={0}
        step={hit.itemId === "item_gold" ? 0.1 : 1}
        value={hit.count}
        aria-label="{hit.name} 识别数量"
        class={["ef-input ivm-count tabular-nums", hit.countConfidence === "low" && "is-low"]}
        oninput={(e) => {
          const v = Math.max(0, Number(e.currentTarget.value) || 0);
          update({
            count: v,
            countRecognized: true,
            countConfidence: "high",
            userEdited: true,
          });
        }}
      />
      <span class="ivm-unit">{hit.unit}</span>
    </div>
  {/snippet}
</VisionImportModal>

<style>
  .ivm-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; color: var(--ink-muted); }
  .ivm-right { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .ivm-crop { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); object-fit: cover; flex-shrink: 0; }
  .ivm-info { min-width: 0; }
  .ivm-name { font-weight: 600; color: var(--ink); }
  .ivm-score { font-size: 0.6875rem; color: var(--ink-muted); }
  .ivm-count { width: 5rem; text-align: right; font-weight: 600; }
  .ivm-count.is-low { border-color: var(--warn); background: var(--warn-bg); }
  .ivm-unit { width: 1.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
</style>
