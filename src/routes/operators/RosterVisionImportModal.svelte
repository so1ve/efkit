<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import VisionImportModal from "#lib/components/game/VisionImportModal.svelte";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { mergeRosterHits } from "#lib/domains/vision/scanner";
  import {
    scanRosterInWorker,
    type RecognizedRosterHit,
  } from "#lib/domains/vision/vision-client";
  import { ELITE_LABELS } from "#lib/utils/format";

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
  title="干员名册截图识别"
  emptyError="未在截图中匹配到干员头像。请截取游戏干员列表网格（或包含干员头像的截图）再试。"
  mergeLabel="合并更新"
  mergeTitle="合并更新（保留未拍到干员）"
  replaceLabel="仅保留本次"
  replaceTitle="仅将本次识别设为已持有"
  reviewHint="黄框数字建议顺手核对"
  unrecognizedBanner={(count) =>
    `有 ${count} 名干员未识别到等级，默认未勾选；核对精阶与等级后再勾选写入。`}
  scan={scanRosterInWorker}
  merge={mergeRosterHits}
  getKey={(hit) => hit.operatorId}
  isUnrecognized={(hit) => !hit.levelRecognized}
  getRowMeta={(hit) => ({
    name: OPERATOR_META[hit.operatorId].name,
    cropDataUrl: hit.cropDataUrl,
    matchScore: hit.matchScore,
    rarity: hit.rarity,
  })}
  onConfirm={handleConfirm}
>
  {#snippet rowThumb({ hit })}
    <OperatorAvatar name={hit.operatorId} size="md" />
  {/snippet}

  {#snippet rowControl({ hit, update })}
    {const opLabel = $derived(OPERATOR_META[hit.operatorId].name)}
    <StageLevelControl
      stageLabels={ELITE_LABELS}
      stage={hit.elite}
      level={hit.level}
      showMilestones={false}
      inline
      warning={hit.levelConfidence === "low"}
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
  {/snippet}
</VisionImportModal>
