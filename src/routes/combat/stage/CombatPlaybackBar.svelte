<script lang="ts">
  import { ACTION_KIND_SHORT_LABELS } from "#lib/i18n/combat-core";
  import { clamp } from "#lib/utils/math";
  import { ChevronLeft, ChevronRight, Eye, Pause, Play, Repeat, RotateCcw } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { KeyTokenCategory } from "#lib/domains/combat/playback/cue-guide";
  import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
  import {
    PLAYBACK_SPEED_OPTIONS,
    type PlaybackSpeed,
    type PlaybackWindow,
  } from "#lib/domains/combat/playback/window";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { EMPTY_CELL } from "#lib/utils/format";

  let {
    playbackWindow,
    frame,
    isPlaying,
    isAtEnd,
    speed,
    loop,
    followInspect,
    selectedStepIndex,
    onTogglePlay,
    onRestart,
    onStepPrev,
    onStepNext,
    onSeekTime,
    onChangeSpeed,
    onToggleLoop,
    onToggleFollowInspect,
    onInspectActiveStep,
  }: {
    playbackWindow: PlaybackWindow;
    frame: PlaybackFrameSnapshot;
    isPlaying: boolean;
    isAtEnd: boolean;
    speed: PlaybackSpeed;
    loop: boolean;
    followInspect: boolean;
    selectedStepIndex: number | null;
    onTogglePlay: () => void;
    onRestart: () => void;
    onStepPrev: () => void;
    onStepNext: () => void;
    onSeekTime: (nextTimeSec: number) => void;
    onChangeSpeed: (next: PlaybackSpeed) => void;
    onToggleLoop: () => void;
    onToggleFollowInspect: () => void;
    onInspectActiveStep: () => void;
  } = $props();

  let scrubEl: HTMLElement | undefined = $state();
  let keyStripEl: HTMLElement | undefined = $state();
  let dragging = false;

  const compactRecentKeys = $derived(frame.recentKeys.slice(-11));
  const activeStep = $derived(frame.activeStep);
  const isInspectingActiveStep = $derived(
    activeStep != null && selectedStepIndex === activeStep.programIndex,
  );
  const liveCtrlName = $derived(OPERATOR_META[frame.liveMainControlOperatorId]?.name ?? "");
  const liveCtrlUltWin = $derived(frame.liveHud.activeUltDurations[frame.liveMainControlOperatorId]);
  const liveStatusText = $derived.by(() => {
    if (activeStep) {
      const op = OPERATOR_META[activeStep.operatorId]?.name ?? "";
      const num = activeStep.pressNumber != null ? `#${activeStep.pressNumber} ` : "";
      return `${num}${op}${activeStep.shortLabel}`;
    }
    if (frame.activeBeat) {
      return `${liveCtrlName} ${frame.activeBeat.label}`;
    }
    if (liveCtrlUltWin) {
      return `${liveCtrlName} ${liveCtrlUltWin.label} (${liveCtrlUltWin.remainSec.toFixed(1)}s)`;
    }
    return `${liveCtrlName} 驻场待机`;
  });
  const nextStepText = $derived.by(() => {
    const nx = frame.nextStep;
    if (!nx) return "";
    const op = OPERATOR_META[nx.operatorId]?.name ?? "";
    const num = nx.pressNumber != null ? `#${nx.pressNumber} ` : "";
    const dt = Math.max(0, nx.timeStart - frame.timeSec);
    return `${num}${op}${nx.shortLabel} (+${dt.toFixed(1)}s)`;
  });

  $effect(() => {
    const latest = compactRecentKeys[compactRecentKeys.length - 1];
    if (keyStripEl && latest && latest.timeSec >= 0) {
      keyStripEl.scrollLeft = keyStripEl.scrollWidth;
    }
  });

  function seekFromClientX(clientX: number) {
    if (!scrubEl || playbackWindow.durationSec <= 0) return;
    const rect = scrubEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = clamp((clientX - rect.left) / rect.width, 0, 1);
    onSeekTime(playbackWindow.startSec + ratio * playbackWindow.durationSec);
  }

  function keyCatClass(cat: KeyTokenCategory): string {
    return `is-${cat}`;
  }
</script>

<div data-testid="combat-playback-hud" class="cpb-root">
  <div class="cpb-controls">
    <div class="cpb-scrubber-row">
      <div
        bind:this={scrubEl}
        role="slider"
        tabindex="0"
        aria-label="排轴播放时间进度"
        aria-valuemin={Number(playbackWindow.startSec.toFixed(1))}
        aria-valuemax={Number(playbackWindow.endSec.toFixed(1))}
        aria-valuenow={Number(frame.timeSec.toFixed(1))}
        class="cpb-scrub"
        onpointerdown={(e) => {
          dragging = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          seekFromClientX(e.clientX);
        }}
        onpointermove={(e) => { if (dragging) seekFromClientX(e.clientX); }}
        onpointerup={(e) => {
          dragging = false;
          if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
        }}
        onkeydown={(e) => {
          if (e.key === "ArrowLeft") { e.preventDefault(); e.stopPropagation(); onSeekTime(Math.max(playbackWindow.startSec, frame.timeSec - 1)); }
          else if (e.key === "ArrowRight") { e.preventDefault(); e.stopPropagation(); onSeekTime(Math.min(playbackWindow.endSec, frame.timeSec + 1)); }
          else if (e.key === " ") { e.preventDefault(); e.stopPropagation(); onTogglePlay(); }
        }}
      >
        <div class="cpb-track">
          {#each playbackWindow.rounds as r (r.roundKey)}
            {const l = $derived(((Math.max(playbackWindow.startSec, r.startTime) - playbackWindow.startSec) / playbackWindow.durationSec) * 100)}
            {const w = $derived(((Math.min(playbackWindow.endSec, r.endTime) - Math.max(playbackWindow.startSec, r.startTime)) / playbackWindow.durationSec) * 100)}
            <span class={["cpb-zone", r.axis === "burst" && "is-burst"]} style:left="{Math.max(0, l)}%" style:width="{Math.max(0, w)}%"></span>
          {/each}
          <span class="cpb-fill" style:width="{frame.progressPct}%"></span>
        </div>
        <span class="cpb-thumb" style:left="{frame.progressPct}%"></span>
      </div>

      <span class="cpb-time font-display-num tabular-nums">
        {frame.timeSec.toFixed(1)}s<small>/{playbackWindow.endSec.toFixed(1)}s</small>
      </span>
    </div>

    <div class="cpb-transport">
      <button type="button" class="ef-btn ef-btn--sm ef-btn--primary" onclick={onTogglePlay}>
        {#if isPlaying}<Pause size={12} />暂停{:else if isAtEnd}<RotateCcw size={12} />重播{:else}<Play size={12} />播放{/if}
      </button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="回到排轴起点" onclick={onRestart}><RotateCcw size={12} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={!frame.prevStep} aria-label="跳到上一步" onclick={onStepPrev}><ChevronLeft size={14} /></button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" disabled={!frame.nextStep} aria-label="跳到下一步" onclick={onStepNext}><ChevronRight size={14} /></button>
    </div>

    <div class="cpb-opts">
      <div class="cpb-speeds" role="group" aria-label="播放倍速">
        {#each PLAYBACK_SPEED_OPTIONS as spOpt (spOpt)}
          <button
            type="button"
            aria-pressed={speed === spOpt}
            aria-label="播放倍速 {spOpt}x"
            class={["font-display-num", speed === spOpt && "is-active"]}
            onclick={() => onChangeSpeed(spOpt)}
          >{spOpt}x</button>
        {/each}
      </div>
      <button type="button" aria-pressed={loop} aria-label="循环播放" title="循环播放" class={["ef-btn ef-btn--sm", loop && "is-on"]} onclick={onToggleLoop}><Repeat size={12} /><span class="hide-sm">循环</span></button>
      <button type="button" aria-pressed={followInspect} aria-label="跟随检视当前步骤" title="跟随检视当前步骤" class={["ef-btn ef-btn--sm", followInspect && "is-on"]} onclick={onToggleFollowInspect}><Eye size={12} /><span>跟随</span></button>
      {#if activeStep && !followInspect}
        <button type="button" class={["ef-btn ef-btn--sm", isInspectingActiveStep && "is-on"]} onclick={onInspectActiveStep}>{activeStep.pressNumber != null ? `#${activeStep.pressNumber}` : ACTION_KIND_SHORT_LABELS[activeStep.action]}</button>
      {/if}
    </div>
  </div>

  <div data-testid="recent-key-history" class="cpb-keys">
    <div class="cpb-live-strip tabular-nums">
      <span class="cpb-live-ctrl">
        <OperatorAvatar name={frame.liveMainControlOperatorId} shape="circle" size={15} />
        <strong>主控 {liveCtrlName}</strong>
      </span>
      <span class="ef-trunc cpb-live-now">{liveStatusText}</span>
      {#if nextStepText}
        <span class="ef-trunc cpb-live-next">下一步 {nextStepText}</span>
      {/if}
    </div>
    <div bind:this={keyStripEl} class="cpb-keys-scroll">
      <span class="cpb-keys-lbl">键位</span>
      {#if compactRecentKeys.length === 0}
        <span class="cpb-keys-empty">{EMPTY_CELL}</span>
      {:else}
        {#each compactRecentKeys as tok, tIdx (`${tok.timeSec}-${tok.slotNumber}-${tok.key}-${tIdx}`)}
          {const opLabel = $derived(OPERATOR_META[tok.operatorId].name)}
          <span class={["cpb-key", keyCatClass(tok.category), tok.isLatest && "is-latest", "font-display-num"]} title="{opLabel} {tok.actionTag ?? ""} ({tok.timeSec.toFixed(1)}s)">
            {#if tok.isLatest && tok.category !== "wait"}
              <OperatorAvatar name={tok.operatorId} shape="circle" size={16} />
            {/if}
            <span>{tok.key}</span>
            {#if tok.isLatest && tok.actionTag}
              <em class="cpb-key-tag">{tok.category === "wait" ? tok.actionTag : `${opLabel}${tok.actionTag}`}</em>
            {/if}
          </span>
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .cpb-root { display: flex; flex-direction: column; gap: 0.45rem; }
  .cpb-controls { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem 0.5rem; }
  .cpb-scrubber-row { order: 1; display: flex; width: 100%; align-items: center; gap: 0.5rem; }
  @media (min-width: 640px) { .cpb-scrubber-row { order: 2; width: auto; min-width: 160px; flex: 1; } }
  .cpb-transport { order: 2; display: flex; align-items: center; gap: 0.25rem; }
  @media (min-width: 640px) { .cpb-transport { order: 1; } }
  .cpb-opts { order: 3; display: flex; align-items: center; gap: 0.25rem; }
  .cpb-scrub { position: relative; height: 1.5rem; flex: 1; cursor: pointer; touch-action: none; display: flex; align-items: center; }
  .cpb-track { position: relative; height: 0.55rem; width: 100%; overflow: hidden; border-radius: 999px; border: 1px solid var(--border-strong); background: var(--surface); }
  .cpb-zone { position: absolute; inset-block: 0; border-right: 1px solid color-mix(in srgb, var(--border-strong) 50%, transparent); background: color-mix(in srgb, var(--cat-op) 10%, transparent); }
  .cpb-zone.is-burst { background: color-mix(in srgb, var(--accent) 24%, transparent); }
  .cpb-fill { position: absolute; inset-block: 0; left: 0; background: var(--accent-bright); }
  .cpb-thumb { position: absolute; top: 50%; width: 0.6rem; height: 0.95rem; transform: translate(-50%, -50%); border-radius: 2px; border: 1px solid var(--ink); background: var(--surface); box-shadow: var(--shadow-xs); }
  .cpb-time { flex-shrink: 0; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .cpb-time small { font-weight: 400; color: var(--ink-muted); }
  .hide-sm { display: none; }
  @media (min-width: 640px) { .hide-sm { display: inline; } }
  .cpb-speeds { display: inline-flex; height: 1.75rem; align-items: center; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 2px; }
  .cpb-speeds button { height: 100%; border: 0; border-radius: 2px; background: transparent; padding: 0 0.375rem; font-size: 0.6875rem; font-weight: 700; color: var(--ink-secondary); }
  .cpb-speeds button.is-active { background: var(--ink); color: var(--surface); }
  .is-on { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .cpb-keys { display: flex; flex-direction: column; overflow: hidden; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 3px 0.5rem; gap: 2px; }
  .cpb-live-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem 0.625rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 2px;
    font-size: 0.6875rem;
    color: var(--ink-secondary);
  }
  .cpb-live-ctrl {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 0.25rem;
    color: var(--ink);
  }
  .cpb-live-now {
    font-weight: 600;
    color: var(--ink);
  }
  .cpb-live-next {
    margin-left: auto;
    color: var(--ink-muted);
  }
  .cpb-keys-scroll { display: flex; min-width: 0; width: 100%; align-items: center; gap: 0.25rem; overflow-x: auto; padding: 2px 0; }
  .cpb-keys-lbl { flex-shrink: 0; font-size: 0.6875rem; font-weight: 700; color: var(--ink-muted); }
  .cpb-keys-empty { font-size: 0.6875rem; color: var(--ink-muted); }
  .cpb-key { display: inline-flex; height: 1.35rem; min-width: 1.35rem; flex-shrink: 0; align-items: center; justify-content: center; gap: 0.25rem; border-radius: 3px; border: 1px solid var(--border-strong); border-bottom-width: 2px; padding: 0 0.35rem; font-size: 0.6875rem; font-weight: 700; white-space: nowrap; opacity: 0.88; }
  .cpb-key.is-latest { opacity: 1; transform: scale(1.04); box-shadow: 0 0 0 1.5px var(--accent-bright); font-weight: 800; }
  .cpb-key.is-combo { border-color: #15533b; background: #1e7151; color: #fff; }
  .cpb-key.is-ult { border-color: var(--accent); background: #23201b; color: var(--accent-bright); }
  .cpb-key.is-skill { border-color: #1d436b; background: #29598a; color: #fff; }
  .cpb-key.is-heavy { border-color: var(--ink); background: var(--accent-bright); color: var(--accent-ink); }
  .cpb-key.is-attack { background: var(--surface); color: var(--ink); }
  .cpb-key.is-move { border-color: #743613; background: #9b4b1d; color: #fff; }
  .cpb-key.is-wait { border-style: dashed; background: var(--surface-subtle); color: var(--ink-secondary); }
  .cpb-key-tag { font-style: normal; font-family: var(--font-sans); font-size: 0.656rem; font-weight: 800; }
</style>
