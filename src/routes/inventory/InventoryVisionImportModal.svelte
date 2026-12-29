<script lang="ts">
  import ItemIconBox from "#lib/components/game/ItemIconBox.svelte";
  import VisionImportModal from "#lib/components/game/VisionImportModal.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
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
  title="背包截图识别录入"
  emptyError="未在截图中匹配到养成材料图标。请截取游戏背包材料网格（或清晰局部截图）再试。"
  mergeLabel="合并更新"
  mergeTitle="合并更新（保留未拍到材料）"
  replaceLabel="仅保留本次"
  replaceTitle="仅保留本次识别材料"
  reviewHint="黄框数字建议顺手核对"
  unrecognizedBanner={(count) =>
    `有 ${count} 项未识别到数量或折金票单位，默认未勾选；核对填写后再勾选写入。`}
  scan={scanInventoryInWorker}
  merge={mergeInventoryHits}
  getKey={(hit) => hit.itemId}
  isUnrecognized={(hit) => !hit.countRecognized}
  getRowMeta={(hit) => ({
    name: hit.name,
    cropDataUrl: hit.cropDataUrl,
    matchScore: hit.matchScore,
  })}
  onConfirm={handleConfirm}
>
  {#snippet rowThumb({ hit })}
    <ItemIconBox icon={hit.icon} name={hit.name} rarity={hit.rarity} />
  {/snippet}

  {#snippet rowControl({ hit, update })}
    <UnitNumberInput
      value={hit.count}
      min={0}
      step={hit.itemId === "item_gold" ? 0.1 : 1}
      integer={hit.itemId !== "item_gold"}
      suffix={hit.unit}
      surface="raised"
      commitMode="immediate"
      ariaLabel="{hit.name} 识别数量"
      class={hit.countConfidence === "low" ? "ivm-count is-low" : "ivm-count"}
      inputClass="ivm-count-in"
      onchange={(v) =>
        update({
          count: Math.max(0, v),
          countRecognized: true,
          countConfidence: "high",
          userEdited: true,
        })}
    />
  {/snippet}
</VisionImportModal>

<style>
  :global(.ivm-count) { width: 5.75rem; }
  :global(.ivm-count.is-low) { border-color: var(--warn); background: var(--warn-bg); }
  :global(.ivm-count-in) { width: 3.75rem; }
</style>
