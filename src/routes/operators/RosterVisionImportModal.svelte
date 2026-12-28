<script lang="ts">
  import { ArrowRight } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import VisionImportModal from "#lib/components/game/VisionImportModal.svelte";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { mergeRosterHits } from "#lib/domains/vision/scanner";
  import {
    scanRosterInWorker,
    type RecognizedRosterHit,
  } from "#lib/domains/vision/vision-client";
  import { ELITE_LABELS, rarityColorVar } from "#lib/utils/format";

  let {
    open = $bindable(false),
    onApply,
  }: {
    open: boolean;
    onApply: (
      updates: Array<{ id: OperatorId; elite: number; level: number }>,
      mergeMode: "merge" | "replace",
    ) => void;
  } = $props();

  function handleConfirm(
    selectedHits: RecognizedRosterHit[],
    mergeMode: "merge" | "replace",
  ) {
    onApply(
      selectedHits.map((h) => ({ id: h.operatorId, elite: h.elite, level: h.level })),
      mergeMode,
    );
  }
</script>

<VisionImportModal
  bind:open
  title="干员名册截图识别（纯本地运行）"
  emptyError="未在截图中匹配到干员头像。请截取游戏干员列表网格（或包含干员头像的截图）再试。"
  mergeLabel="合并更新（保留未拍到干员）"
  replaceLabel="仅将本次识别设为已持有"
  unrecognizedBanner={(count) =>
    `有 ${count} 名干员未识别到等级，默认未勾选；核对精阶与等级后再勾选写入。`}
  scan={scanRosterInWorker}
  merge={mergeRosterHits}
  getKey={(hit) => hit.operatorId}
  isUnrecognized={(hit) => !hit.levelRecognized}
  onConfirm={handleConfirm}
>
  {#snippet row({ hit, update })}
    {const opLabel = $derived(OPERATOR_META[hit.operatorId].name)}
    <div class="rvm-left">
      <input
        type="checkbox"
        checked={hit.selected}
        onchange={(e) => update({ selected: e.currentTarget.checked, userEdited: true })}
      />
      <img src={hit.cropDataUrl} alt="截图切片" class="rvm-crop" />
      <ArrowRight size={12} />
      <OperatorAvatar name={hit.operatorId} size="md" />
      <div class="rvm-info">
        <div class="rvm-name-row">
          <span class="ef-trunc rvm-name">{opLabel}</span>
          <span class="rvm-rarity tabular-nums" style:color={rarityColorVar(hit.rarity)}>
            {hit.rarity}★
          </span>
        </div>
        <div class="rvm-score tabular-nums">匹配度 {Math.round(hit.matchScore * 100)}%</div>
      </div>
    </div>
    <div class="rvm-right">
      <StageLevelControl
        stageLabels={ELITE_LABELS}
        stage={hit.elite}
        level={hit.level}
        showMilestones={false}
        inline
        ariaLabelPrefix="{opLabel} 识别"
        onchange={(nextElite, nextLv) =>
          update({
            elite: nextElite,
            level: nextLv,
            levelRecognized: true,
            levelConfidence: "high",
            userEdited: true,
          })}
      />
    </div>
  {/snippet}
</VisionImportModal>

<style>
  .rvm-left { display: flex; align-items: center; gap: 0.5rem; min-width: 0; color: var(--ink-muted); }
  .rvm-right { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .rvm-crop { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); object-fit: cover; flex-shrink: 0; }
  .rvm-info { min-width: 0; }
  .rvm-name-row { display: flex; align-items: center; gap: 0.375rem; }
  .rvm-name { font-weight: 600; color: var(--ink); }
  .rvm-rarity { font-weight: 700; }
  .rvm-score { font-size: 0.6875rem; color: var(--ink-muted); }
</style>
