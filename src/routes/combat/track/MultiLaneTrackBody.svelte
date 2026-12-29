<script lang="ts">
  import { ArrowLeftRight, Package } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import type {
    BuffCategory,
    BuffCoverageSpan,
    CueInstructionReport,
    InstructionActionKind,
    MultiLaneReport,
    TacticalItemTriggerReport,
    TierSolutionReport,
  } from "#lib/domains/combat/api.gen";
  import {
    ELEMENT_COLORS,
    getTacticalItemById,
    resolveCueSkillIcon,
  } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { formatCueActionLabel } from "#lib/i18n/combat-action-keys";
  import { formatBadgeLabel, formatBuffKey } from "#lib/i18n/combat-buff-keys";
  import { formatTacticalItemTriggerTitle } from "#lib/i18n/combat-consumables";
  import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
  import { formatHitKey } from "#lib/i18n/combat-hit-keys";
  import { formatBuffCoverageValue } from "#lib/i18n/combat-reports";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { formatWan } from "#lib/utils/format";
  import { clamp } from "#lib/utils/math";
  import type { TrackRow } from "./track-rows";

  interface SlotTrackBucket {
    actorSpans: MultiLaneReport["actorSpans"];
    chains: MultiLaneReport["controllerChains"];
    ctrlSpans: NonNullable<MultiLaneReport["controllerSpans"]>;
    stanceSpans: NonNullable<MultiLaneReport["stanceSpans"]>;
    hits: MultiLaneReport["hits"];
    items: TacticalItemTriggerReport[];
  }

  let {
    solution,
    squad,
    cueByIdx,
    phaseBands,
    tickMarks,
    groupedBuffLanes,
    trackMinPx,
    selectedStepIndex,
    selectedStepSec,
    onHoverIdx,
    onSelectStep,
    onSelectAtRatio,
  }: {
    solution: TierSolutionReport;
    squad: readonly ResolvedSlotLoadout[];
    cueByIdx: ReadonlyMap<number, CueInstructionReport>;
    phaseBands: readonly TrackRow[];
    tickMarks: readonly number[];
    groupedBuffLanes: ReadonlyArray<[string, BuffCoverageSpan[]]>;
    trackMinPx: number;
    selectedStepIndex: number | null;
    selectedStepSec: number | null;
    onHoverIdx: (idx: number | null) => void;
    onSelectStep: (idx: number) => void;
    onSelectAtRatio: (ratio: number) => void;
  } = $props();

  let rulerTrackEl: HTMLElement | undefined = $state();
  const ml = $derived(solution.multiLane);
  const totalMs = $derived(Math.max(1000, ml.totalElapsedMs));
  const totalSec = $derived(totalMs / 1000);
  const pctOfMs = (ms: number) => clamp((ms / totalMs) * 100, 0, 100);
  const markerLeftPct = $derived(
    selectedStepSec != null ? Math.min(100, (selectedStepSec / totalSec) * 100) : null,
  );
  const liveControllerSlot = $derived.by(() => {
    const spans = ml.controllerSpans ?? [];
    if (selectedStepSec != null && spans.length > 0) {
      const curMs = selectedStepSec * 1000;
      const found = spans.find((s) => curMs >= s.startElapsedMs && curMs <= s.endElapsedMs);
      if (found) return found.slot;
    }
    return solution.mainControlSlot;
  });

  // Pre-bucket all timeline spans once per solution instead of re-filtering inside each lane.
  const slotBuckets = $derived.by((): readonly SlotTrackBucket[] => {
    const buckets: SlotTrackBucket[] = Array.from({ length: squad.length }, () => ({
      actorSpans: [],
      chains: [],
      ctrlSpans: [],
      stanceSpans: [],
      hits: [],
      items: [],
    }));
    for (const span of ml.actorSpans) buckets[span.slot]?.actorSpans.push(span);
    for (const b of buckets) {
      b.actorSpans.sort((a, c) => a.startElapsedMs - c.startElapsedMs);
    }
    for (const ch of ml.controllerChains) buckets[ch.slot]?.chains.push(ch);
    for (const cs of ml.controllerSpans ?? []) buckets[cs.slot]?.ctrlSpans.push(cs);
    for (const st of ml.stanceSpans ?? []) buckets[st.slot]?.stanceSpans.push(st);
    for (const h of ml.hits) {
      if ((h.isAnchorHit || h.isReaction) && h.damage > 0) {
        buckets[h.slot]?.hits.push(h);
      }
    }
    for (const event of solution.tacticalItemEvents ?? []) {
      buckets[event.slot]?.items.push(event);
    }
    return buckets;
  });

  function buffAccent(cat: BuffCategory | undefined, elem?: string | null) {
    if (cat === "pool") {
      return { stroke: "var(--chart-1)", fill: "color-mix(in srgb, var(--chart-1) 18%, transparent)" };
    }
    if (cat === "vuln" || cat === "shred") {
      return { stroke: "var(--warn)", fill: "var(--warn-bg)" };
    }
    if (elem && elem !== "Physical" && elem in ELEMENT_COLORS) {
      const hex = ELEMENT_COLORS[elem as keyof typeof ELEMENT_COLORS];
      return { stroke: hex, fill: `color-mix(in srgb, ${hex} 18%, transparent)` };
    }
    return { stroke: "var(--ok)", fill: "var(--ok-bg)" };
  }

  function actionColor(action: InstructionActionKind): string {
    if (action === "ultimate") return "is-ult";
    if (action === "combo") return "is-combo";
    if (action === "switch_controller") return "is-switch";
    if (action === "plunge" || action === "pickup") return "is-spec";
    return "is-bat";
  }

  function handleTrackClick(clientX: number) {
    if (!rulerTrackEl) return;
    const rect = rulerTrackEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    onSelectAtRatio(clamp((clientX - rect.left) / rect.width, 0, 1));
  }
</script>

<ScrollArea axis="x" class="mlt-scroll">
  <div style:min-width="{trackMinPx + 100}px">
    {#if phaseBands.length > 0}
      <div class="mlt-row mlt-row--phase">
        <div class="mlt-lbl">{COMBAT_TRACK_LABELS.phases}</div>
        <div class="mlt-track mlt-track--h6" role="presentation" onclick={(e) => handleTrackClick(e.clientX)}>
          {#each phaseBands as b (b.key)}
            <span
              class={["mlt-band", b.rowKind === "burst" && "is-burst"]}
              style:left="{pctOfMs(b.startElapsedMs)}%"
              style:width="{pctOfMs(b.endElapsedMs) - pctOfMs(b.startElapsedMs)}%"
              title="{b.title} {(b.startElapsedMs / 1000).toFixed(2)}s - {(b.endElapsedMs / 1000).toFixed(2)}s / {formatWan(b.totalDamage)}"
            >
              <span>{b.title}</span>
            </span>
          {/each}
        </div>
      </div>
    {/if}

    <div class="mlt-row">
      <div class="mlt-lbl">实机时间轴</div>
      <div bind:this={rulerTrackEl} class="mlt-track mlt-track--h5" role="presentation" onclick={(e) => handleTrackClick(e.clientX)}>
        {#each tickMarks as s (s)}
          {const tickPct = $derived(Math.min(100, (s / totalSec) * 100))}
          <span
            class={[
              "mlt-tick font-display-num",
              tickPct <= 1 && "is-start",
              tickPct >= 98 && "is-end",
            ]}
            style:left="{tickPct}%"
          >{s.toFixed(0)}s</span>
        {/each}
      </div>
    </div>

    {#each squad as slot, slotIdx (`lane-op-${slotIdx}`)}
      {const opLabel = $derived(OPERATOR_META[slot.operatorId].name)}
      {const bucket = $derived(slotBuckets[slotIdx]!)}
      {const isController = $derived(slotIdx === liveControllerSlot)}
      {const hasTakeoverSpan = $derived(!isController && bucket.ctrlSpans.some((cs) => cs.endElapsedMs > cs.startElapsedMs))}
      {const hasRail = $derived(isController || bucket.chains.length > 0 || bucket.ctrlSpans.length > 0 || bucket.stanceSpans.length > 0)}
      <div class={["mlt-row", isController && "is-ctrl", bucket.items.length > 0 && "has-items"]}>
        <div class={["mlt-lbl", hasRail && "is-tall"]}>
          <div class="mlt-lbl-op">
            <OperatorAvatar name={slot.operatorId} size="xs" />
            <span class="ef-trunc">{opLabel}</span>
            {#if isController}
              <em class="ef-badge ef-badge--accent">主控</em>
            {:else if hasTakeoverSpan}
              <em class="ef-badge">接管</em>
            {/if}
          </div>
        </div>
        <div class={["mlt-track", hasRail && "is-tall"]} role="presentation" onclick={(e) => handleTrackClick(e.clientX)}>
          {#each bucket.ctrlSpans as cs, csIdx (`cs-${slotIdx}-${csIdx}`)}
            {const cLeft = $derived(pctOfMs(cs.startElapsedMs))}
            {const cWidth = $derived(Math.max(0.4, pctOfMs(cs.endElapsedMs) - cLeft))}
            <span
              class={["mlt-ctrl-span", cs.kind !== "base" && "is-takeover"]}
              style:left="{cLeft}%"
              style:width="{cWidth}%"
              title="{opLabel} 驻场主控 ({(cs.startElapsedMs / 1000).toFixed(2)}s - {(cs.endElapsedMs / 1000).toFixed(2)}s)"
            ></span>
          {/each}
          {#each bucket.stanceSpans as st, stIdx (`st-${slotIdx}-${stIdx}`)}
            {const sLeft = $derived(pctOfMs(st.startElapsedMs))}
            {const sWidth = $derived(Math.max(1.0, pctOfMs(st.endElapsedMs) - sLeft))}
            {const stLabel = $derived(formatBadgeLabel(st.stanceKey))}
            <span
              class={["mlt-stance-bar", st.takesForcedControl && "is-forced"]}
              style:left="{sLeft}%"
              style:width="{sWidth}%"
              title="{opLabel} {stLabel} ({((st.endCombatMs - st.startCombatMs) / 1000).toFixed(1)}s){st.takesForcedControl ? ' [强切主控]' : ''}"
            >
              {#if sWidth > 4.5}<span class="ef-trunc">{stLabel}</span>{/if}
            </span>
          {/each}
          {#each ml.cinematicSpans as cin, cIdx (`cin-${slotIdx}-${cIdx}`)}
            <span class="mlt-cin" style:left="{pctOfMs(cin.startElapsedMs)}%" style:width="{Math.max(0.35, pctOfMs(cin.endElapsedMs) - pctOfMs(cin.startElapsedMs))}%"></span>
          {/each}
          {#each bucket.chains as ch, cIdx (`ch-${slotIdx}-${cIdx}`)}
            {#if ch.hitElapsedMs >= ch.startElapsedMs && ch.damage >= 0}
              {#if ch.isFinisher}
                <span class="mlt-heavy is-finisher" style:left="{pctOfMs(ch.hitElapsedMs)}%" title="{opLabel} 失衡处决 {formatWan(ch.damage)}">处</span>
              {:else if ch.isAerial}
                <span
                  class={["mlt-heavy is-aerial", ch.isFinalStrike && "is-aerial-heavy"]}
                  style:left="{pctOfMs(ch.hitElapsedMs)}%"
                  title="{opLabel} 浮空第{ch.stageIndex}矢{ch.isFinalStrike ? ' (重击)' : ''} {formatWan(ch.damage)}"
                >{ch.isFinalStrike ? "空重" : "空"}</span>
              {:else if ch.isFinalStrike}
                <span
                  class={["mlt-heavy", ch.isEnhancedForm && "is-enh"]}
                  style:left="{pctOfMs(ch.hitElapsedMs)}%"
                  title="{opLabel} {ch.isEnhancedForm ? '强化' : ''}重击 {formatWan(ch.damage)}"
                >重</span>
              {:else if ch.isEnhancedForm}
                <span
                  class="mlt-enh-tick"
                  style:left="{pctOfMs(ch.hitElapsedMs)}%"
                  title="{opLabel} 强化普攻第{ch.stageIndex}段 {formatWan(ch.damage)}"
                ></span>
              {/if}
            {/if}
          {/each}
          {#each bucket.hits as hit, hIdx (`hit-${slotIdx}-${hIdx}`)}
            <span class={["mlt-hit", hit.isReaction && "is-react"]} style:left="{pctOfMs(hit.elapsedMs)}%" title="{formatHitKey(hit.hitKey, hit.operatorId)} {formatWan(hit.damage)}"></span>
          {/each}
          {#each bucket.actorSpans as sp, aIdx (`sp-${slotIdx}-${aIdx}`)}
            {const cue = $derived(sp.programIndex != null ? cueByIdx.get(sp.programIndex) : undefined)}
            {const l = $derived(pctOfMs(sp.startElapsedMs))}
            {const w = $derived(Math.max(0.8, pctOfMs(sp.endElapsedMs) - l))}
            {const isBar = $derived(sp.action === "ultimate" || (!sp.isOffField && sp.endCombatMs - sp.startCombatMs >= 1450))}
            {const spLabels = $derived(formatCueActionLabel(slot.operatorId, sp.action, sp.actionKey, cue?.variantKey))}
            {const iconPic = $derived(getSkillPicture(resolveCueSkillIcon(slot.operatorId, sp.action, cue?.formId, cue?.iconKind)))}
            <button
              type="button"
              class={["mlt-act", actionColor(sp.action), isBar && "is-bar", sp.programIndex === selectedStepIndex && "is-sel"]}
              style:left="{l}%"
              style:width={isBar ? `${Math.max(w, 2.2)}%` : undefined}
              aria-pressed={sp.programIndex === selectedStepIndex}
              aria-label="{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{opLabel} {spLabels.actionLabel} ({(sp.startElapsedMs / 1000).toFixed(2)}s)"
              title="{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{opLabel} {spLabels.actionLabel} @ {(sp.startElapsedMs / 1000).toFixed(2)}s"
              onmouseenter={() => { if (sp.programIndex != null) onHoverIdx(sp.programIndex); }}
              onmouseleave={() => onHoverIdx(null)}
              onclick={(e) => { e.stopPropagation(); if (sp.programIndex != null) onSelectStep(sp.programIndex); }}
            >
              {#if sp.action === "pickup"}<Package size={11} />{:else if sp.action === "switch_controller"}<ArrowLeftRight size={11} />{:else}<EnhancedImg picture={iconPic} alt="" class="mlt-act-ic" />{/if}
              {#if isBar && w > 4}<span class="ef-trunc">{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{spLabels.shortLabel}</span>{/if}
            </button>
          {/each}
          {#each bucket.items as event, idx (event.landElapsedMs)}
            {const item = $derived(getTacticalItemById(event.itemId))}
            <span
              class="mlt-item-cast"
              style:left="{pctOfMs(event.triggerElapsedMs)}%"
              style:width="{pctOfMs(event.landElapsedMs) - pctOfMs(event.triggerElapsedMs)}%"
              aria-hidden="true"
            ></span>
            <span
              class="mlt-item-land"
              style:left="clamp(8px, {pctOfMs(event.landElapsedMs)}%, calc(100% - 8px))"
              title={formatTacticalItemTriggerTitle(item?.name ?? event.itemId, event, idx + 1)}
            >
              <EnhancedImg picture={getItemPicture(item?.icon)} alt={item?.name ?? event.itemId} class="mlt-item-img" />
            </span>
          {/each}
          {#if markerLeftPct != null}
            <span class="mlt-marker" style:left="{markerLeftPct}%"></span>
          {/if}
        </div>
      </div>
    {/each}

    {#if groupedBuffLanes.length > 0}
      <div class="mlt-buffs">
        {#each groupedBuffLanes as [label, spans] (label)}
          {const accent = $derived(buffAccent(spans[0]?.category, spans[0]?.element))}
          <div class="mlt-row">
            <div class="mlt-lbl mlt-lbl--sm">
              <span class="mlt-dot" style:background={accent.stroke}></span>
              <span class="ef-trunc">{label}</span>
            </div>
            <div class="mlt-track mlt-track--h5" role="presentation" onclick={(e) => handleTrackClick(e.clientX)}>
              {#each spans as sp, sIdx (`bf-${label}-${sIdx}`)}
                {const valText = $derived(formatBuffCoverageValue(sp))}
                <span class="mlt-bf-span" style:left="{pctOfMs(sp.startElapsedMs)}%" style:width="{Math.max(1, pctOfMs(sp.endElapsedMs) - pctOfMs(sp.startElapsedMs))}%" style:border-color={accent.stroke} style:background={accent.fill} title="{formatBuffKey(sp.buffKey)} {valText}">
                  {valText}
                </span>
              {/each}
              {#if markerLeftPct != null}
                <span class="mlt-marker" style:left="{markerLeftPct}%"></span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</ScrollArea>

<style>
  :global(.mlt-scroll) { border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface); isolation: isolate; }
  .mlt-row { display: flex; align-items: stretch; border-bottom: 1px solid var(--border-subtle); }
  .mlt-row--phase { background: color-mix(in srgb, var(--surface-subtle) 50%, transparent); }
  .mlt-row.is-ctrl { background: color-mix(in srgb, var(--accent-bg) 12%, transparent); }
  .mlt-lbl { position: sticky; left: 0; z-index: 6; display: flex; width: 6rem; flex-shrink: 0; align-items: center; gap: 0.25rem; border-right: 1px solid var(--border); background: var(--surface); padding: 0 0.45rem; font-size: 0.656rem; font-weight: 600; color: var(--ink-muted); }
  @media (min-width: 640px) { .mlt-lbl { width: 8rem; } }
  .mlt-lbl.is-tall { height: 2.85rem; }
  .mlt-lbl--sm { height: 1.35rem; font-size: 0.625rem; font-weight: 500; color: var(--ink-secondary); }
  .mlt-lbl-op { display: flex; align-items: center; gap: 0.3rem; min-width: 0; color: var(--ink); font-weight: 700; }
  .mlt-lbl-op em { font-style: normal; font-size: 0.5625rem; padding: 1px 3px; }
  .mlt-dot { width: 6px; height: 6px; border-radius: 999px; flex-shrink: 0; }
  .mlt-track { position: relative; flex: 1; height: 2.125rem; cursor: pointer; overflow: hidden; }
  .mlt-track.is-tall { height: 2.85rem; }
  .has-items .mlt-track, .has-items .mlt-lbl { height: 3.125rem; }
  .has-items .is-tall { height: 3.85rem; }
  .has-items .mlt-heavy, .has-items .mlt-hit { margin-bottom: 1rem; }
  .mlt-track--h6 { height: 1.5rem; }
  .mlt-track--h5 { height: 1.35rem; }
  .mlt-band { position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center; overflow: hidden; border-radius: var(--radius-xs); box-shadow: inset 0 0 0 1px var(--border); background: var(--surface); font-size: 0.625rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap; }
  .mlt-band > span { padding-inline: 0.375rem; }
  .mlt-band.is-burst { box-shadow: inset 0 0 0 1px var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .mlt-tick { position: absolute; bottom: 2px; font-size: 0.625rem; color: var(--ink-muted); transform: translateX(-50%); white-space: nowrap; }
  .mlt-tick.is-start { transform: translateX(0); padding-left: 2px; }
  .mlt-tick.is-end { transform: translateX(-100%); padding-right: 2px; }
  .mlt-cin { position: absolute; inset-block: 0; border-inline: 1px solid color-mix(in srgb, var(--accent) 40%, transparent); background: var(--accent-bg); pointer-events: none; }
  .mlt-ctrl-span {
    position: absolute;
    bottom: 0;
    z-index: 1;
    height: 2px;
    background: color-mix(in srgb, var(--accent) 55%, transparent);
    pointer-events: none;
  }
  .mlt-ctrl-span.is-takeover {
    height: 2.5px;
    background: var(--accent-bright);
  }
  .mlt-stance-bar {
    position: absolute;
    top: 3px;
    bottom: 3px;
    z-index: 1;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    border-radius: var(--radius-xs);
    border: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 28%, transparent);
    padding: 0 4px 2px;
    font-size: 0.5625rem;
    font-weight: 700;
    color: var(--ink-secondary);
    pointer-events: none;
  }
  .mlt-stance-bar.is-forced {
    border-style: solid;
    border-color: color-mix(in srgb, var(--accent) 75%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 42%, transparent);
    color: var(--ink);
  }
  .mlt-heavy { position: absolute; bottom: 3px; z-index: 2; display: inline-flex; height: 14px; min-width: 13px; align-items: center; justify-content: center; border-radius: var(--radius-xs); border: 1px solid var(--accent); background: var(--accent-bg); padding: 0 2px; font-size: 8.5px; font-weight: 700; color: var(--ink); }
  .mlt-heavy.is-enh { border-color: var(--accent-bright); background: var(--accent-bright); color: var(--accent-ink); }
  .mlt-heavy.is-finisher { border-color: var(--warn); background: var(--warn-bg); color: var(--warn); }
  .mlt-heavy.is-aerial { border-color: var(--ok); background: var(--ok-bg); color: var(--ok); }
  .mlt-heavy.is-aerial-heavy { border-color: var(--ok); background: var(--ok); color: var(--surface); }
  .mlt-enh-tick {
    position: absolute;
    bottom: 4px;
    z-index: 2;
    width: 3px;
    height: 9px;
    border-radius: var(--radius-xs);
    background: var(--accent);
    opacity: 0.85;
  }
  .mlt-hit { position: absolute; bottom: 2px; z-index: 1; width: 3px; height: 6px; border-radius: var(--radius-xs); background: var(--ink-muted); opacity: 0.55; pointer-events: none; }
  .mlt-hit.is-react { background: var(--accent); opacity: 0.85; height: 8px; }
  .mlt-act { position: absolute; top: 4px; z-index: 3; display: inline-flex; height: 1.25rem; min-width: 1.25rem; align-items: center; justify-content: center; gap: 3px; border-radius: 999px; border: 1px solid var(--skill-battle-border); background: var(--skill-battle-bg); color: var(--skill-battle-ink); padding: 0 3px; font-size: 0.625rem; font-weight: 700; }
  .mlt-act.is-bar { border-radius: var(--radius-sm); justify-content: flex-start; padding: 0 4px; }
  .mlt-act.is-ult { border-color: var(--skill-ult-border); background: var(--skill-ult-bg); color: var(--skill-ult-ink); }
  .mlt-act.is-combo { border-color: var(--skill-combo-border); background: var(--skill-combo-bg); color: var(--skill-combo-ink); }
  .mlt-act.is-switch { border-color: var(--accent); background: var(--skill-switch-bg); color: var(--accent-bright); }
  .mlt-act.is-spec { border-color: var(--skill-spec-border); background: var(--skill-spec-bg); color: var(--skill-spec-ink); }
  .mlt-act.is-sel { box-shadow: 0 0 0 2px var(--accent-bright); z-index: 5; }
  .mlt-act :global(.mlt-act-ic) { width: 13px; height: 13px; object-fit: contain; flex-shrink: 0; pointer-events: none; }
  .mlt-item-cast {
    position: absolute; bottom: 7px; height: 4px; border-radius: var(--radius-xs);
    background: color-mix(in srgb, var(--accent) 45%, transparent); pointer-events: none;
  }
  .mlt-item-land {
    position: absolute; bottom: 1px; z-index: 2; display: grid; width: 16px; height: 16px; place-items: center;
    transform: translateX(-50%); border: 1px solid var(--accent); border-radius: 50%; background: var(--surface);
  }
  .mlt-item-land :global(.mlt-item-img) { display: block; width: 13px; height: 13px; object-fit: contain; }
  .mlt-marker { position: absolute; inset-block: 0; z-index: 7; width: 1.5px; background: var(--accent); pointer-events: none; }
  .mlt-buffs { border-top: 1px solid var(--border); }
  .mlt-bf-span { position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center; overflow: hidden; border-radius: var(--radius-xs); border: 1px solid; border-left-width: 2.5px; padding: 0 4px; font-size: 0.59rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
</style>
