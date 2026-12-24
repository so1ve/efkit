<script lang="ts">
  import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
  import { clamp } from "#lib/utils/math";
  import { Package } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import ScrollArea from "#lib/components/ui/ScrollArea.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { formatBuffKey, formatCueActionLabel, formatHitKey } from "#lib/i18n/combat-keys";
  import { formatTacticalItemTriggerTitle } from "#lib/i18n/combat-consumables";
  import { formatBuffCoverageValue } from "#lib/i18n/combat-reports";
  import type {
    BuffCategory,
    BuffCoverageSpan,
    CueInstructionReport,
    InstructionActionKind,
    TierSolutionReport,
  } from "#lib/domains/combat/api.gen";
  import { ELEMENT_COLORS, getTacticalItemById, resolveCueSkillIcon } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { formatWan } from "#lib/utils/format";

  import type { TrackRow } from "./track-rows";

  let {
    solution,
    squad,
    cueByIdx,
    phaseBands,
    tickMarks,
    groupedBuffLanes,
    trackMinPx,
    selectedStepIndex,
    cursorSec,
    onHoverIdx,
    onSelectStep,
    onSeekRatio,
  }: {
    solution: TierSolutionReport;
    squad: readonly ResolvedSlotLoadout[];
    cueByIdx: ReadonlyMap<number, CueInstructionReport>;
    phaseBands: readonly TrackRow[];
    tickMarks: readonly number[];
    groupedBuffLanes: ReadonlyArray<[string, BuffCoverageSpan[]]>;
    trackMinPx: number;
    selectedStepIndex: number | null;
    cursorSec: number | null;
    onHoverIdx: (idx: number | null) => void;
    onSelectStep: (idx: number) => void;
    onSeekRatio: (ratio: number) => void;
  } = $props();

  let rulerTrackEl: HTMLElement | undefined = $state();
  const ml = $derived(solution.multiLane);
  const totalMs = $derived(Math.max(1000, ml.totalElapsedMs));
  const totalSec = $derived(totalMs / 1000);
  const pctOfMs = (ms: number) => clamp((ms / totalMs) * 100, 0, 100);

  function buffAccent(cat: BuffCategory | undefined, elem?: string | null) {
    if (cat === "pool") return { stroke: "#0284c7", fill: "rgba(2,132,199,0.16)" };
    if (cat === "vuln" || cat === "shred") return { stroke: "#d97706", fill: "rgba(217,119,6,0.16)" };
    if (elem && elem !== "Physical" && elem in ELEMENT_COLORS) {
      const hex = ELEMENT_COLORS[elem as keyof typeof ELEMENT_COLORS];
      return { stroke: hex, fill: `color-mix(in srgb, ${hex} 18%, transparent)` };
    }
    return { stroke: "#2f855a", fill: "rgba(47,133,90,0.15)" };
  }

  function actionColor(action: InstructionActionKind): string {
    if (action === "ultimate" || action === "ultimate_p2") return "is-ult";
    if (action === "combo") return "is-combo";
    if (action === "plunge" || action === "pickup") return "is-spec";
    return "is-bat";
  }

  function handleTrackClick(clientX: number) {
    if (!rulerTrackEl) return;
    const rect = rulerTrackEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    onSeekRatio(clamp((clientX - rect.left) / rect.width, 0, 1));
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
          <span class="mlt-tick font-display-num" style:left="{Math.min(100, (s / totalSec) * 100)}%">{s.toFixed(0)}s</span>
        {/each}
      </div>
    </div>

    {#each squad as slot, slotIdx (`lane-op-${slotIdx}`)}
      {const opLabel = $derived(OPERATOR_META[slot.operatorId].name)}
      {const opSpans = $derived(ml.actorSpans.filter((a) => a.slot === slotIdx).slice().sort((a, b) => a.startElapsedMs - b.startElapsedMs))}
      {const slotChains = $derived(ml.controllerChains.filter((ch) => ch.slot === slotIdx))}
      {const slotHits = $derived(ml.hits.filter((h) => h.slot === slotIdx && (h.isAnchorHit || h.isReaction) && h.damage > 0))}
      {const slotItems = $derived((solution.tacticalItemEvents ?? []).filter((event) => event.slot === slotIdx))}
      {const isController = $derived(slotIdx === solution.mainControlSlot)}
      {const hasRail = $derived(isController || slotChains.length > 0)}
      <div class={["mlt-row", isController && "is-ctrl", slotItems.length > 0 && "has-items"]}>
        <div class={["mlt-lbl", hasRail && "is-tall"]}>
          <div class="mlt-lbl-op">
            <OperatorAvatar name={slot.operatorId} size="xs" />
            <span class="ef-trunc">{opLabel}</span>
            {#if isController}<em class="ef-badge ef-badge--accent">主控</em>{/if}
          </div>
        </div>
        <div class={["mlt-track", hasRail && "is-tall"]} role="presentation" onclick={(e) => handleTrackClick(e.clientX)}>
          {#each ml.cinematicSpans as cin, cIdx (`cin-${slotIdx}-${cIdx}`)}
            <span class="mlt-cin" style:left="{pctOfMs(cin.startElapsedMs)}%" style:width="{Math.max(0.35, pctOfMs(cin.endElapsedMs) - pctOfMs(cin.startElapsedMs))}%"></span>
          {/each}
          {#each slotChains as ch, cIdx (`ch-${slotIdx}-${cIdx}`)}
            {#if ch.isFinalStrike && ch.hitElapsedMs >= ch.startElapsedMs && ch.damage >= 0}
              <span class="mlt-heavy" style:left="{pctOfMs(ch.hitElapsedMs)}%" title="{opLabel} 重击回技">重</span>
            {/if}
          {/each}
          {#each slotHits as hit, hIdx (`hit-${slotIdx}-${hIdx}`)}
            <span class={["mlt-hit", hit.isReaction && "is-react"]} style:left="{pctOfMs(hit.elapsedMs)}%" title="{formatHitKey(hit.hitKey, hit.operatorId)} {formatWan(hit.damage)}"></span>
          {/each}
          {#each opSpans as sp, aIdx (`sp-${slotIdx}-${aIdx}`)}
            {const cue = $derived(sp.programIndex != null ? cueByIdx.get(sp.programIndex) : undefined)}
            {const l = $derived(pctOfMs(sp.startElapsedMs))}
            {const w = $derived(Math.max(0.8, pctOfMs(sp.endElapsedMs) - l))}
            {const isBar = $derived(sp.action === "ultimate" || sp.action === "ultimate_p2" || (!sp.isOffField && sp.endCombatMs - sp.startCombatMs >= 1450))}
            {const spLabels = $derived(formatCueActionLabel(slot.operatorId, sp.action, sp.actionKey, cue?.variantKey))}
            {const iconPic = $derived(getSkillPicture(resolveCueSkillIcon(slot.operatorId, sp.action, cue?.formId, cue?.iconKind, cue?.visualTag)))}
            <button
              type="button"
              class={["mlt-act", actionColor(sp.action), isBar && "is-bar", sp.programIndex === selectedStepIndex && "is-sel"]}
              style:left="{l}%"
              style:width={isBar ? `${Math.max(w, 2.2)}%` : undefined}
              title="{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{opLabel} {spLabels.actionLabel} @ {(sp.startElapsedMs / 1000).toFixed(2)}s"
              onmouseenter={() => { if (sp.programIndex != null) onHoverIdx(sp.programIndex); }}
              onmouseleave={() => onHoverIdx(null)}
              onclick={(e) => { e.stopPropagation(); if (sp.programIndex != null) onSelectStep(sp.programIndex); }}
            >
              {#if sp.action === "pickup"}<Package size={11} />{:else}<EnhancedImg picture={iconPic} alt="" class="mlt-act-ic" />{/if}
              {#if isBar && w > 4}<span class="ef-trunc">{sp.pressNumber ? `#${sp.pressNumber} ` : ""}{spLabels.shortLabel}</span>{/if}
            </button>
          {/each}
          {#each slotItems as event, idx (event.landElapsedMs)}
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
          {#if cursorSec != null}
            <span class="mlt-cursor" style:left="{Math.min(100, (cursorSec / totalSec) * 100)}%"></span>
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
              {#if cursorSec != null}
                <span class="mlt-cursor" style:left="{Math.min(100, (cursorSec / totalSec) * 100)}%"></span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</ScrollArea>

<style>
  :global(.mlt-scroll) { border-radius: 4px; border: 1px solid var(--border); background: var(--surface); isolation: isolate; }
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
  .mlt-band { position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center; overflow: hidden; border-radius: 2px; box-shadow: inset 0 0 0 1px var(--border); background: var(--surface); font-size: 0.625rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap; }
  .mlt-band > span { padding-inline: 0.375rem; }
  .mlt-band.is-burst { box-shadow: inset 0 0 0 1px var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .mlt-tick { position: absolute; bottom: 2px; font-size: 0.625rem; color: var(--ink-muted); transform: translateX(-50%); }
  .mlt-cin { position: absolute; inset-block: 0; border-inline: 1px solid rgba(230,190,32,0.35); background: rgba(230,190,32,0.16); pointer-events: none; }
  .mlt-heavy { position: absolute; bottom: 3px; z-index: 2; display: inline-flex; height: 14px; min-width: 13px; align-items: center; justify-content: center; border-radius: 2px; border: 1px solid var(--accent); background: var(--accent-bg); padding: 0 2px; font-size: 8.5px; font-weight: 700; color: var(--ink); }
  .mlt-hit { position: absolute; bottom: 2px; z-index: 1; width: 3px; height: 6px; border-radius: 1px; background: var(--ink-muted); opacity: 0.55; pointer-events: none; }
  .mlt-hit.is-react { background: var(--accent); opacity: 0.85; height: 8px; }
  .mlt-act { position: absolute; top: 4px; z-index: 3; display: inline-flex; height: 1.25rem; min-width: 1.25rem; align-items: center; justify-content: center; gap: 3px; border-radius: 999px; border: 1px solid #3b6998; background: #1a2430; color: #93c5fd; padding: 0 3px; font-size: 0.625rem; font-weight: 700; }
  .mlt-act.is-bar { border-radius: 4px; justify-content: flex-start; padding: 0 4px; }
  .mlt-act.is-ult { border-color: #d8b11e; background: #211f19; color: #fae06b; }
  .mlt-act.is-combo { border-color: #26966b; background: #172821; color: #86efac; }
  .mlt-act.is-spec { border-color: #c2662d; background: #2a1d15; color: #fdba74; }
  .mlt-act.is-sel { box-shadow: 0 0 0 2px var(--accent-bright); z-index: 5; }
  .mlt-act :global(.mlt-act-ic) { width: 13px; height: 13px; object-fit: contain; flex-shrink: 0; pointer-events: none; }
  .mlt-item-cast {
    position: absolute; bottom: 7px; height: 4px; border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 45%, transparent); pointer-events: none;
  }
  .mlt-item-land {
    position: absolute; bottom: 1px; z-index: 2; display: grid; width: 16px; height: 16px; place-items: center;
    transform: translateX(-50%); border: 1px solid var(--accent); border-radius: 50%; background: var(--surface);
  }
  .mlt-item-land :global(.mlt-item-img) { display: block; width: 13px; height: 13px; object-fit: contain; }
  .mlt-cursor { position: absolute; inset-block: 0; z-index: 7; width: 1.5px; background: var(--accent); pointer-events: none; }
  .mlt-buffs { border-top: 1px solid var(--border); }
  .mlt-bf-span { position: absolute; top: 2px; bottom: 2px; display: flex; align-items: center; overflow: hidden; border-radius: 2px; border: 1px solid; border-left-width: 2.5px; padding: 0 4px; font-size: 0.59rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
</style>
