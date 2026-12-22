<script lang="ts">
  import { Package } from "@lucide/svelte";
  import {
    ELEMENT_COLORS,
    resolveCueSkillIcon,
    type CueInstructionReport,
    type InstructionActionKind,
    type SlotLoadoutState,
    type TierSolutionReport,
  } from "#lib/combat";
  import { formatWan, OperatorAvatar, SegmentedControl } from "#ui/index";

  type TimelineZoom = 1 | 2 | 3;
  const ZOOM_OPTIONS: readonly { value: TimelineZoom; label: string }[] = [
    { value: 1, label: "全景" },
    { value: 2, label: "2x" },
    { value: 3, label: "3x" },
  ];

  let {
    solution,
    squad,
    selectedProgramIndex,
    playTimeSec,
    isPlayerOpen,
    onSelectProgramIndex,
    onSeekTime,
  }: {
    solution: TierSolutionReport;
    squad: readonly SlotLoadoutState[];
    selectedProgramIndex: number | null;
    playTimeSec: number;
    isPlayerOpen: boolean;
    onSelectProgramIndex: (idx: number) => void;
    onSeekTime: (timeSec: number) => void;
  } = $props();

  let zoom = $state<TimelineZoom>(1);
  let hoveredIdx = $state<number | null>(null);
  let trackEl: HTMLElement | undefined = $state();

  const ml = $derived(solution.multiLane);
  const totalMs = $derived(Math.max(1000, ml.totalElapsedMs));
  const totalSec = $derived(totalMs / 1000);
  const trackMinPx = $derived(zoom === 1 ? 940 : zoom === 2 ? 1760 : 2580);
  const pctOfMs = (ms: number) => Math.max(0, Math.min(100, (ms / totalMs) * 100));

  const cueByIdx = $derived.by(() => {
    const map = new Map<number, CueInstructionReport>();
    for (const c of solution.cues) map.set(c.programIndex, c);
    return map;
  });

  const phaseBands = $derived.by(() => {
    const totalBursts = solution.sections.filter((s) => s.kind === "burst_payoff").length;
    const totalChargeRounds = solution.sections
      .filter((s) => s.kind === "charge_loop")
      .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);
    let chargeNo = 0;
    let burstNo = 0;
    const out: { key: string; title: string; isBurst: boolean; startMs: number; endMs: number }[] = [];
    for (const sec of solution.sections) {
      if (sec.kind === "charge_loop" && sec.roundProgramIndices.length > 0) {
        sec.roundProgramIndices.forEach((rIndices, rIdx) => {
          chargeNo += 1;
          const first = rIndices.length > 0 ? cueByIdx.get(rIndices[0]!) : undefined;
          const last = rIndices.length > 0 ? cueByIdx.get(rIndices[rIndices.length - 1]!) : undefined;
          out.push({
            key: `${sec.key}-b-${rIdx}`,
            title: totalChargeRounds <= 1 ? "充能铺垫" : `充能第 ${chargeNo} 轮`,
            isBurst: false,
            startMs: first?.pressElapsedMs ?? sec.startElapsedMs,
            endMs: last?.releaseElapsedMs ?? sec.endElapsedMs,
          });
        });
      } else {
        const isBurst = sec.kind === "burst_payoff";
        if (isBurst) burstNo += 1;
        out.push({
          key: sec.key,
          title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : sec.title,
          isBurst,
          startMs: sec.startElapsedMs,
          endMs: sec.endElapsedMs,
        });
      }
    }
    for (let i = 0; i + 1 < out.length; i++) {
      if (out[i + 1]!.startMs > out[i]!.endMs) out[i]!.endMs = out[i + 1]!.startMs;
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

  const inspectedCue = $derived((hoveredIdx ?? selectedProgramIndex) != null ? cueByIdx.get((hoveredIdx ?? selectedProgramIndex)!) : undefined);
  const selectedCue = $derived(selectedProgramIndex != null ? cueByIdx.get(selectedProgramIndex) : undefined);
  const cursorSec = $derived(isPlayerOpen ? playTimeSec : selectedCue ? selectedCue.pressElapsedMs / 1000 : null);

  function buffScore(label: string, cat: string) {
    if (/笔意|记录|真伤/.test(label)) return 100;
    if (/脆弱|减抗|无视|破防|碎甲|失衡|导电|腐蚀/.test(label)) return 85;
    if (/增幅|铁誓|连击|全队/.test(label) || cat === "amp") return 70;
    return 45;
  }

  function buffAccent(label: string, elem?: string | null) {
    if (/笔意|记录|真伤/.test(label)) return { stroke: "#0284c7", fill: "rgba(2,132,199,0.16)" };
    if (/脆弱|减抗|破防|失衡|导电|腐蚀/.test(label)) return { stroke: "#d97706", fill: "rgba(217,119,6,0.16)" };
    if (elem && elem !== "Physical" && elem in ELEMENT_COLORS) {
      const hex = ELEMENT_COLORS[elem as keyof typeof ELEMENT_COLORS];
      return { stroke: hex, fill: `color-mix(in srgb, ${hex} 18%, transparent)` };
    }
    return { stroke: "#2f855a", fill: "rgba(47,133,90,0.15)" };
  }

  const groupedBuffLanes = $derived.by(() => {
    const byLabel = new Map<string, Array<(typeof ml.buffSpans)[number]>>();
    for (const sp of ml.buffSpans) {
      if (sp.endElapsedMs <= sp.startElapsedMs + 80) continue;
      const arr = byLabel.get(sp.label);
      if (arr) arr.push(sp);
      else byLabel.set(sp.label, [sp]);
    }
    return [...byLabel.entries()]
      .sort((a, b) => buffScore(b[0], b[1][0]?.category ?? "") - buffScore(a[0], a[1][0]?.category ?? ""))
      .slice(0, 8);
  });

  function actionColor(action: InstructionActionKind): string {
    if (action === "ultimate" || action === "ultimate_p2") return "is-ult";
    if (action === "combo") return "is-combo";
    if (action === "plunge" || action === "pickup") return "is-spec";
    return "is-bat";
  }

  function handleRulerClick(clientX: number) {
    if (!trackEl) return;
    const rect = trackEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    onSeekTime(Math.max(0, Math.min(1, (clientX - rect.left) / rect.width)) * totalSec);
  }
</script>

<div data-testid="combat-multilane-timeline" class="cml-root">
  <div class="cml-head">
    <div class="cml-head-l">
      <strong>多轨并发真实时间刻度图</strong>
      <span class="tabular-nums cml-muted">实机 {(ml.totalElapsedMs / 1000).toFixed(1)}s / 停表 {(ml.totalCombatMs / 1000).toFixed(1)}s</span>
      {#if inspectedCue}
        <span class="cml-insp tabular-nums">
          <strong class="font-display-num">{inspectedCue.pressNumber != null ? `#${inspectedCue.pressNumber}` : "停手"}</strong>
          <span>{inspectedCue.operatorName} {inspectedCue.actionLabel}</span>
          <small>{(inspectedCue.pressElapsedMs / 1000).toFixed(2)}s{inspectedCue.totalDamage > 0 ? ` / ${formatWan(inspectedCue.totalDamage)}` : ""}</small>
        </span>
      {/if}
    </div>
    <SegmentedControl value={zoom} options={ZOOM_OPTIONS} ariaLabel="时间轴缩放" onchange={(v) => (zoom = v)} />
  </div>

  <div class="cml-scroll">
    <div style:min-width="{trackMinPx + 100}px">
      {#if phaseBands.length > 0}
        <div class="cml-row cml-row--phase">
          <div class="cml-lbl">轮次与阶段</div>
          <div class="cml-track cml-track--h6" role="presentation" onclick={(e) => handleRulerClick(e.clientX)}>
            {#each phaseBands as b (b.key)}
              <span
                class={["cml-band", b.isBurst && "is-burst"]}
                style:left="{pctOfMs(b.startMs)}%"
                style:width="{Math.max(1.2, pctOfMs(b.endMs) - pctOfMs(b.startMs))}%"
              >{b.title}</span>
            {/each}
          </div>
        </div>
      {/if}

      <div class="cml-row cml-row--ruler">
        <div class="cml-lbl">实机时间轴</div>
        <div bind:this={trackEl} class="cml-track cml-track--h5" role="presentation" onclick={(e) => handleRulerClick(e.clientX)}>
          {#each tickMarks as s (s)}
            <span class="cml-tick font-display-num" style:left="{Math.min(100, (s / totalSec) * 100)}%">{s.toFixed(0)}s</span>
          {/each}
        </div>
      </div>

      <div class="cml-lanes">
        {#each squad as slot, slotIdx (`lane-op-${slotIdx}`)}
          {#if slot.operatorName}
            {const opSpans = $derived(ml.actorSpans.filter((a) => a.slot === slotIdx).slice().sort((a, b) => a.startElapsedMs - b.startElapsedMs))}
            {const slotChains = $derived(ml.controllerChains.filter((ch) => ch.slot === slotIdx))}
            {const isController = $derived(slotIdx === solution.mainControlSlot)}
            {const hasRail = $derived(isController || slotChains.length > 0)}
            <div class={["cml-row", isController && "is-ctrl"]}>
              <div class={["cml-lbl", hasRail && "is-tall"]}>
                <div class="cml-lbl-op">
                  <OperatorAvatar name={slot.operatorName} size="xs" />
                  <span class="ef-trunc">{slot.operatorName}</span>
                  {#if isController}<em class="ef-badge ef-badge--accent">主控</em>{/if}
                </div>
              </div>
              <div class={["cml-track", hasRail && "is-tall"]} role="presentation" onclick={(e) => handleRulerClick(e.clientX)}>
                {#each ml.cinematicSpans as cin, cIdx (`cin-${slotIdx}-${cIdx}`)}
                  <span class="cml-cin" style:left="{pctOfMs(cin.startElapsedMs)}%" style:width="{Math.max(0.35, pctOfMs(cin.endElapsedMs) - pctOfMs(cin.startElapsedMs))}%"></span>
                {/each}
                {#each slotChains as ch, cIdx (`ch-${slotIdx}-${cIdx}`)}
                  {#if ch.isFinalStrike}
                    <span class="cml-heavy" style:left="{pctOfMs(ch.startElapsedMs)}%" title="{ch.operatorName} 重击回技">重</span>
                  {/if}
                {/each}
                {#each opSpans as sp, aIdx (`sp-${slotIdx}-${aIdx}`)}
                  {const cue = $derived(sp.programIndex != null ? cueByIdx.get(sp.programIndex) : undefined)}
                  {const l = $derived(pctOfMs(sp.startElapsedMs))}
                  {const w = $derived(Math.max(0.8, pctOfMs(sp.endElapsedMs) - l))}
                  {const isBar = $derived(sp.action === "ultimate" || sp.action === "ultimate_p2" || (!sp.isOffField && sp.endCombatMs - sp.startCombatMs >= 1450))}
                  {const iconSrc = $derived(resolveCueSkillIcon(sp.operatorName, sp.action, cue?.formId, sp.label))}
                  <button
                    type="button"
                    class={["cml-act", actionColor(sp.action), isBar && "is-bar", sp.programIndex === selectedProgramIndex && "is-sel"]}
                    style:left="{l}%"
                    style:width={isBar ? `${Math.max(w, 2.2)}%` : undefined}
                    title="{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{sp.operatorName} {sp.label} @ {(sp.startElapsedMs / 1000).toFixed(2)}s"
                    onmouseenter={() => { if (sp.programIndex != null) hoveredIdx = sp.programIndex; }}
                    onmouseleave={() => (hoveredIdx = null)}
                    onclick={(e) => { e.stopPropagation(); if (sp.programIndex != null) onSelectProgramIndex(sp.programIndex); }}
                  >
                    {#if sp.action === "pickup"}<Package size={11} />{:else}<img src={iconSrc} alt="" draggable="false" />{/if}
                    {#if isBar && w > 4}<span class="ef-trunc">{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{cue?.shortLabel ?? sp.label}</span>{/if}
                  </button>
                {/each}
                {#if cursorSec != null}
                  <span class="cml-cursor" style:left="{Math.min(100, (cursorSec / totalSec) * 100)}%"></span>
                {/if}
              </div>
            </div>
          {/if}
        {/each}

        {#if groupedBuffLanes.length > 0}
          <div class="cml-buffs">
            {#each groupedBuffLanes as [label, spans] (label)}
              {const accent = $derived(buffAccent(label, spans[0]?.element))}
              <div class="cml-row cml-row--buff">
                <div class="cml-lbl cml-lbl--sm">
                  <span class="cml-dot" style:background={accent.stroke}></span>
                  <span class="ef-trunc">{label}</span>
                </div>
                <div class="cml-track cml-track--h5" role="presentation" onclick={(e) => handleRulerClick(e.clientX)}>
                  {#each spans as sp, sIdx (`bf-${label}-${sIdx}`)}
                    <span
                      class="cml-bf-span"
                      style:left="{pctOfMs(sp.startElapsedMs)}%"
                      style:width="{Math.max(1, pctOfMs(sp.endElapsedMs) - pctOfMs(sp.startElapsedMs))}%"
                      style:border-color={accent.stroke}
                      style:background={accent.fill}
                      title="{sp.label} {sp.valueLabel}"
                    >{sp.valueLabel}</span>
                  {/each}
                  {#if cursorSec != null}
                    <span class="cml-cursor" style:left="{Math.min(100, (cursorSec / totalSec) * 100)}%"></span>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .cml-root { margin-top: 0.625rem; border-radius: 6px; border: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 55%, transparent); padding: 0.625rem; }
  .cml-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.5rem; font-size: 0.72rem; }
  .cml-head-l { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .cml-muted { color: var(--ink-muted); }
  .cml-insp { display: inline-flex; align-items: center; gap: 0.3rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 1px 6px; font-size: 0.656rem; }
  .cml-scroll { overflow-x: auto; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); }
  .cml-row { display: flex; align-items: stretch; border-bottom: 1px solid var(--border-subtle); }
  .cml-row--phase { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .cml-row.is-ctrl { background: color-mix(in srgb, var(--accent-bg) 12%, transparent); }
  .cml-lbl {
    position: sticky; left: 0; z-index: 10; display: flex; width: 6rem; flex-shrink: 0;
    align-items: center; gap: 0.25rem; border-right: 1px solid var(--border);
    background: var(--surface); padding: 0 0.45rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-muted);
  }
  @media (min-width: 640px) { .cml-lbl { width: 8rem; } }
  .cml-lbl.is-tall { height: 2.85rem; }
  .cml-lbl--sm { height: 1.35rem; font-size: 0.625rem; font-weight: 500; color: var(--ink-secondary); }
  .cml-lbl-op { display: flex; align-items: center; gap: 0.3rem; min-width: 0; color: var(--ink); font-weight: 700; }
  .cml-lbl-op em { font-style: normal; font-size: 0.5625rem; padding: 1px 3px; }
  .cml-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .cml-track { position: relative; flex: 1; height: 2.125rem; cursor: pointer; overflow: hidden; }
  .cml-track.is-tall { height: 2.85rem; }
  .cml-track--h6 { height: 1.5rem; }
  .cml-track--h5 { height: 1.35rem; }
  .cml-band {
    position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center;
    overflow: hidden; border-radius: 2px; border: 1px solid var(--border);
    background: var(--surface); padding: 0 0.375rem; font-size: 0.625rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap;
  }
  .cml-band.is-burst { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .cml-tick { position: absolute; bottom: 2px; font-size: 0.625rem; color: var(--ink-muted); transform: translateX(-50%); }
  .cml-cin { position: absolute; inset-block: 0; border-inline: 1px solid rgba(230,190,32,0.35); background: rgba(230,190,32,0.16); pointer-events: none; }
  .cml-heavy {
    position: absolute; bottom: 3px; z-index: 5; display: inline-flex; height: 14px; min-width: 13px;
    align-items: center; justify-content: center; border-radius: 2px; border: 1px solid var(--accent);
    background: var(--accent-bg); padding: 0 2px; font-size: 8.5px; font-weight: 700; color: var(--ink);
  }
  .cml-act {
    position: absolute; top: 4px; z-index: 6; display: inline-flex; height: 1.25rem; min-width: 1.25rem;
    align-items: center; justify-content: center; gap: 3px; border-radius: 999px;
    border: 1px solid #3b6998; background: #1a2430; color: #93c5fd; padding: 0 3px; font-size: 0.625rem; font-weight: 700;
  }
  .cml-act.is-bar { border-radius: 4px; justify-content: flex-start; padding: 0 4px; }
  .cml-act.is-ult { border-color: #d8b11e; background: #211f19; color: #fae06b; }
  .cml-act.is-combo { border-color: #26966b; background: #172821; color: #86efac; }
  .cml-act.is-spec { border-color: #c2662d; background: #2a1d15; color: #fdba74; }
  .cml-act.is-sel { box-shadow: 0 0 0 2px var(--accent-bright); z-index: 8; }
  .cml-act img { width: 13px; height: 13px; object-fit: contain; flex-shrink: 0; }
  .cml-cursor { position: absolute; inset-block: 0; z-index: 12; width: 1.5px; background: var(--accent); pointer-events: none; }
  .cml-buffs { border-top: 1px solid var(--border); }
  .cml-bf-span {
    position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center;
    overflow: hidden; border-radius: 2px; border: 1px solid; border-left-width: 2.5px;
    padding: 0 4px; font-size: 0.59rem; font-weight: 700; color: var(--ink); white-space: nowrap;
  }
</style>
