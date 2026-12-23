<script lang="ts">
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { BuffCategory, BuffCoverageSpan, CueInstructionReport } from "#lib/domains/combat/api.gen";
  import { formatBuffKey, formatCueActionLabel } from "#lib/i18n/combat-keys";
  import { formatPhaseTitle } from "#lib/i18n/combat-reports";
  import { resolveOperatorName } from "#lib/domains/operators/operators.gen";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";
  import MultiLaneTrackBody, { type PhaseBand } from "./MultiLaneTrackBody.svelte";

  type TimelineZoom = 1 | 2 | 3;
  const ZOOM_OPTIONS: readonly { value: TimelineZoom; label: string }[] = [
    { value: 1, label: "全景" },
    { value: 2, label: "2x" },
    { value: 3, label: "3x" },
  ];

  const ui = useCombatUi();
  const store = ui.store;

  let zoom = $state<TimelineZoom>(1);
  let hoveredIdx = $state<number | null>(null);

  const solution = $derived(store.activeSolution);
  const ml = $derived(solution?.multiLane ?? null);
  const totalSec = $derived(Math.max(1, (ml?.totalElapsedMs ?? 1000) / 1000));
  const trackMinPx = $derived(zoom === 1 ? 940 : zoom === 2 ? 1760 : 2580);

  const cueByIdx = $derived.by(() => {
    const map = new Map<number, CueInstructionReport>();
    if (solution) for (const c of solution.cues) map.set(c.programIndex, c);
    return map;
  });

  const phaseBands = $derived.by((): PhaseBand[] => {
    if (!solution) return [];
    const totalBursts = solution.sections.filter((s) => s.kind === "burst_payoff").length;
    const totalChargeRounds = solution.sections
      .filter((s) => s.kind === "charge_loop")
      .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);
    let chargeNo = 0;
    let burstNo = 0;
    const out: PhaseBand[] = [];
    for (const sec of solution.sections) {
      if (sec.kind === "charge_loop" && sec.roundProgramIndices.length > 0) {
        sec.roundProgramIndices.forEach((rIndices, rIdx) => {
          chargeNo += 1;
          const first = rIndices.length > 0 ? cueByIdx.get(rIndices[0]!) : undefined;
          const last = rIndices.length > 0 ? cueByIdx.get(rIndices[rIndices.length - 1]!) : undefined;
          const nextRound = sec.roundProgramIndices[rIdx + 1];
          const nextFirst =
            nextRound && nextRound.length > 0 ? cueByIdx.get(nextRound[0]!) : undefined;
          const startMs = first?.pressElapsedMs ?? sec.startElapsedMs;
          const upperBoundMs = nextFirst?.pressElapsedMs ?? sec.endElapsedMs;
          out.push({
            key: `${sec.key}-b-${rIdx}`,
            title: totalChargeRounds <= 1 ? "充能铺垫" : `充能第 ${chargeNo} 轮`,
            isBurst: false,
            startMs,
            endMs: Math.max(startMs, Math.min(last?.releaseElapsedMs ?? upperBoundMs, upperBoundMs)),
          });
        });
      } else {
        const isBurst = sec.kind === "burst_payoff";
        if (isBurst) burstNo += 1;
        out.push({
          key: sec.key,
          title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : formatPhaseTitle(sec),
          isBurst,
          startMs: sec.startElapsedMs,
          endMs: sec.endElapsedMs,
        });
      }
    }
    for (let i = 0; i + 1 < out.length; i++) {
      out[i]!.endMs = Math.max(out[i]!.startMs, out[i + 1]!.startMs);
    }
    return out;
  });

  const tickMarks = $derived.by(() => {
    const baseStep = totalSec <= 20 ? 2 : totalSec <= 50 ? 5 : 10;
    const stepSec = zoom >= 2 ? Math.max(1, Math.floor(baseStep / 2)) : baseStep;
    const list: number[] = [];
    for (let s = 0; s <= totalSec + 0.01; s += stepSec) list.push(s);
    return list;
  });

  function buffScore(cat: BuffCategory | undefined) {
    if (cat === "pool") return 100;
    if (cat === "vuln" || cat === "shred") return 85;
    if (cat === "amp" || cat === "field") return 70;
    return 45;
  }

  const groupedBuffLanes = $derived.by((): Array<[string, BuffCoverageSpan[]]> => {
    if (!ml) return [];
    const byLabel = new Map<string, BuffCoverageSpan[]>();
    for (const sp of ml.buffSpans) {
      if (sp.endElapsedMs <= sp.startElapsedMs + 80) continue;
      const label = formatBuffKey(sp.buffKey);
      const arr = byLabel.get(label);
      if (arr) arr.push(sp);
      else byLabel.set(label, [sp]);
    }
    return [...byLabel.entries()]
      .sort((a, b) => buffScore(b[1][0]?.category) - buffScore(a[1][0]?.category))
      .slice(0, 8);
  });

  const inspectedCue = $derived(
    (hoveredIdx ?? ui.selectedStepIndex) != null
      ? cueByIdx.get((hoveredIdx ?? ui.selectedStepIndex)!)
      : undefined,
  );
  const selectedCue = $derived(
    ui.selectedStepIndex != null ? cueByIdx.get(ui.selectedStepIndex) : undefined,
  );
  const cursorSec = $derived(selectedCue ? selectedCue.pressElapsedMs / 1000 : null);

  function handleSeekRatio(ratio: number) {
    if (!solution || solution.cues.length === 0) return;
    const targetMs = ratio * Math.max(1000, solution.multiLane.totalElapsedMs);
    let best = solution.cues[0]!;
    for (const cue of solution.cues) {
      if (cue.pressElapsedMs <= targetMs + 25) best = cue;
      else break;
    }
    ui.selectedStepIndex = best.programIndex;
  }
</script>

{#if solution && ml}
  <div data-testid="combat-multilane-timeline" class="ef-panel cml-root">
    <div class="cml-head">
      <div class="cml-head-l">
        <strong>多轨并发真实时间刻度图</strong>
        <span class="tabular-nums cml-muted">
          实机 {(ml.totalElapsedMs / 1000).toFixed(1)}s / 停表 {(ml.totalCombatMs / 1000).toFixed(1)}s
        </span>
        {#if inspectedCue}
          <span class="cml-insp tabular-nums">
            <strong class="font-display-num">{inspectedCue.pressNumber != null ? `#${inspectedCue.pressNumber}` : "停手"}</strong>
            <span>{resolveOperatorName(inspectedCue.operatorId)} {formatCueActionLabel(inspectedCue.operatorId, inspectedCue.action, inspectedCue.actionKey, inspectedCue.variantKey).actionLabel}</span>
            <small>{(inspectedCue.pressElapsedMs / 1000).toFixed(2)}s{inspectedCue.totalDamage > 0 ? ` / ${formatWan(inspectedCue.totalDamage)}` : ""}</small>
          </span>
        {/if}
      </div>
      <SegmentedControl value={zoom} options={ZOOM_OPTIONS} ariaLabel="时间轴缩放" onchange={(v) => (zoom = v)} />
    </div>

    <MultiLaneTrackBody
      {solution}
      squad={store.resolvedSquad}
      {cueByIdx}
      {phaseBands}
      {tickMarks}
      {groupedBuffLanes}
      {trackMinPx}
      selectedStepIndex={ui.selectedStepIndex}
      {cursorSec}
      onHoverIdx={(idx) => (hoveredIdx = idx)}
      onSelectStep={(idx) => (ui.selectedStepIndex = idx)}
      onSeekRatio={handleSeekRatio}
    />
  </div>
{/if}

<style>
  .cml-root { padding: 0.625rem 0.75rem; }
  .cml-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.5rem; font-size: 0.72rem; }
  .cml-head-l { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .cml-muted { color: var(--ink-muted); }
  .cml-insp { display: inline-flex; align-items: center; gap: 0.3rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 1px 6px; font-size: 0.656rem; }
</style>
