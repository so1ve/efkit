<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import {
    formatSpBars,
    getCombatOperator,
    resolveCueSkillIcon,
  } from "#lib/domains/combat/catalog";
  import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
  import { ELEM_PALETTES } from "#lib/domains/combat/stage/primitives";
  import type { OperatorCombatLoadout, OperatorMechanismBadge } from "#lib/domains/combat/types";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { describeArcPath } from "./arc";
  import CombatStageSkillRings from "./CombatStageSkillRings.svelte";

  let {
    squad,
    frame,
  }: {
    squad: readonly OperatorCombatLoadout[];
    frame: PlaybackFrameSnapshot;
  } = $props();

  const activeStep = $derived(frame.activeStep?.blockedReason ? null : frame.activeStep);
  const effectiveMainId = $derived(frame.liveMainControlOperatorId);
  const actingOperatorId = $derived(
    activeStep == null || activeStep.action === "hold"
      ? null
      : activeStep.action === "pickup"
        ? (activeStep.controllerOperatorId ?? effectiveMainId)
        : activeStep.operatorId,
  );

  const spFlankMechanisms = $derived.by(() => {
    const list = [...frame.liveHud.mechanisms];
    list.sort(
      (a, b) =>
        Number(b.operatorId === effectiveMainId) - Number(a.operatorId === effectiveMainId),
    );
    return list.slice(0, 3);
  });
  const leftGauges = $derived(spFlankMechanisms.slice(0, 2));
  const rightGauges = $derived(spFlankMechanisms.slice(2, 3));

  const mechByOp = $derived.by(() => {
    const map = new Map<OperatorId, OperatorMechanismBadge>();
    for (const m of frame.liveHud.mechanisms) {
      if (!map.has(m.operatorId)) map.set(m.operatorId, m);
    }
    return map;
  });

  const isAnyBattleCasting = $derived(
    activeStep != null && activeStep.action === "battle" && frame.stepProgress < 0.45,
  );
</script>

{#snippet medallion(badge: OperatorMechanismBadge)}
  {const accent = $derived(ELEM_PALETTES[badge.element].mid)}
  {const r = $derived(13.5)}
  {const circ = $derived(2 * Math.PI * r)}
  {const hasStacks = $derived(badge.maxStacks != null && badge.maxStacks > 0 && badge.stacks != null)}
  {const hasTimer = $derived(badge.remainSec != null && badge.totalSec != null && badge.totalSec > 0)}
  {const progressRatio = $derived(
    hasStacks
      ? clamp((badge.stacks ?? 0) / badge.maxStacks!, 0, 1)
      : hasTimer
        ? clamp(badge.remainSec! / badge.totalSec!, 0, 1)
        : null,
  )}
  {const iconPic = $derived(getSkillPicture(resolveCueSkillIcon(badge.operatorId, "battle", undefined, badge.iconSlot)))}
  <div class="sco-med" title="{OPERATOR_META[badge.operatorId].name} {badge.label}：{badge.valueText}{hasTimer ? ` (${badge.remainSec?.toFixed(1)}s)` : ""}">
    <div class="sco-med-ring">
      <svg viewBox="0 0 32 32" aria-hidden="true">
        <circle cx="16" cy="16" r="12" fill="rgba(16,20,26,0.9)" stroke="rgba(255,255,255,0.18)" stroke-width="1" />
        {#if hasStacks && badge.maxStacks! <= 9}
          {#if badge.maxStacks === 1}
            <circle cx="16" cy="16" {r} fill="none" stroke={badge.stacks! >= 1 ? accent : "rgba(255,255,255,0.2)"} stroke-width="2.4" />
          {:else}
            {#each Array.from({ length: badge.maxStacks! }, (_, idx) => idx) as idx (idx)}
              {const stepDeg = $derived(360 / badge.maxStacks!)}
              {const gap = $derived(badge.maxStacks! >= 7 ? 7 : 11)}
              <path d={describeArcPath(16, 16, r, idx * stepDeg + gap * 0.5, (idx + 1) * stepDeg - gap * 0.5)}
                fill="none" stroke={idx < (badge.stacks ?? 0) ? accent : "rgba(255,255,255,0.18)"} stroke-width={idx < (badge.stacks ?? 0) ? 2.5 : 1.7} stroke-linecap="round" />
            {/each}
          {/if}
        {:else if progressRatio != null}
          <circle cx="16" cy="16" {r} fill="none" stroke="rgba(255,255,255,0.18)" stroke-width="2.2" />
          <circle cx="16" cy="16" {r} fill="none" stroke={accent} stroke-width="2.5" stroke-linecap="round"
            stroke-dasharray={circ} stroke-dashoffset={circ * (1 - progressRatio)} transform="rotate(-90 16 16)" />
        {:else}
          <circle cx="16" cy="16" {r} fill="none" stroke={accent} stroke-width="2.2" />
        {/if}
      </svg>
      <EnhancedImg picture={iconPic} alt="" class="sco-med-ic" />
      <span
        class={[
          "font-display-num",
          badge.valueText.length >= 4 && "is-compact",
          badge.valueText.length >= 6 && "is-xcompact",
        ]}
      >{badge.valueText}</span>
    </div>
    <small style:color={accent}>{badge.label.slice(0, 4)}</small>
  </div>
{/snippet}

{#snippet spSegments(hPx: number)}
  {#each [0, 1, 2] as barIdx (barIdx)}
    {const fill = $derived(clamp(frame.liveSp - barIdx * 100, 0, 100))}
    <div class="sco-sp-cell" style:height="{hPx}px">
      <div class={["sco-sp-fill", fill >= 99.5 && "is-full"]} style:width="{fill}%"></div>
    </div>
  {/each}
{/snippet}

<div class="sco-bottom">
  <div class="sco-mob-sp">
    {#each leftGauges.slice(0, 1) as g (`m-g-${g.operatorId}-${g.label}`)}
      <span class="sco-mob-mech font-display-num" style:border-color={ELEM_PALETTES[g.element].mid}>
        {g.label.slice(0, 2)} {g.valueText}
      </span>
    {/each}
    <div class={["sco-mob-bars", isAnyBattleCasting && "is-lit"]}>
      <div class="sco-sp-grid">{@render spSegments(5.5)}</div>
      <div class="sco-hp-thin"></div>
    </div>
    <span class="sco-sp-val font-display-num">{formatSpBars(frame.liveSp)}</span>
  </div>

  <div class="sco-console-row">
    <div data-testid="official-squad-hud" class="sco-squad">
      {#each squad as slot, idx (`sq-hud-${slot.operatorId}-${idx}`)}
        {const opId = $derived(slot.operatorId)}
        {const elemCol = $derived(ELEM_PALETTES[getCombatOperator(opId)?.element ?? "Physical"].mid)}
        {const isMain = $derived(opId === effectiveMainId)}
        {const isActing = $derived(actingOperatorId === opId)}
        {const personalMech = $derived(mechByOp.get(opId))}
        <div class="sco-sq-item">
          <div class={["sco-sq-av", isActing && "is-acting", !isActing && isMain && "is-main"]}>
            <OperatorAvatar name={opId} shape="circle" size={28} />
            <span class="sco-elem-dot" style:background={elemCol}></span>
            {#if personalMech}
              <span class="sco-sq-mech font-display-num" style:border-color={elemCol}>{personalMech.valueText}</span>
            {/if}
          </div>
          <span class="sco-sq-hp"></span>
        </div>
      {/each}
    </div>

    <div data-testid="official-sp-hud" class="sco-sp-desk">
      {#if leftGauges.length > 0}
        <div data-testid="official-mechanism-gauges" class="sco-gauges">
          {#each leftGauges as g (`g-l-${g.operatorId}-${g.label}`)}{@render medallion(g)}{/each}
        </div>
      {/if}

      <div class="sco-sp-center">
        <div class="sco-sp-lbl">
          <span>技力 / 生命</span>
          <span class="font-display-num tabular-nums">{formatSpBars(frame.liveSp)} / 3格</span>
        </div>
        <div data-testid="aligned-sp-track" class={["sco-sp-grid", isAnyBattleCasting && "is-lit"]}>
          {@render spSegments(6.5)}
        </div>
        <div data-testid="aligned-hp-track" class="sco-hp-bar"><div></div></div>
        <div data-testid="official-hud-buff-chips" class="sco-buffs">
          {#each frame.liveHud.hudBuffChips.slice(0, 4) as chip, cIdx (`bc-${cIdx}`)}
            <span class="sco-buff-chip" title={chip}>{chip}</span>
          {/each}
        </div>
      </div>

      {#if rightGauges.length > 0}
        <div class="sco-gauges">
          {#each rightGauges as g (`g-r-${g.operatorId}-${g.label}`)}{@render medallion(g)}{/each}
        </div>
      {/if}
    </div>

    <CombatStageSkillRings {squad} {frame} />
  </div>
</div>

<style>
  .sco-bottom { display: flex; flex-direction: column; align-items: center; gap: 4px; }
  @media (min-width: 640px) { .sco-bottom { flex-direction: row; align-items: flex-end; justify-content: space-between; gap: 0.75rem; } }
  .sco-mob-sp { display: flex; align-items: center; gap: 0.375rem; border-radius: 4px; background: rgba(16,19,25,0.75); padding: 2px 0.5rem; }
  @media (min-width: 640px) { .sco-mob-sp { display: none; } }
  .sco-mob-mech { border-radius: 3px; border: 1px solid; background: #141820; padding: 1px 4px; font-size: 9px; font-weight: 800; color: #fff; }
  .sco-mob-bars { width: 112px; display: flex; flex-direction: column; border-radius: 2px; }
  .sco-mob-bars.is-lit, .sco-sp-grid.is-lit { box-shadow: 0 0 8px rgba(235,224,40,0.65); }
  .sco-sp-val { font-size: 10px; font-weight: 800; color: #ebe028; }
  .sco-hp-thin { height: 3.5px; margin-top: 2px; border-radius: 1px; background: #36d8ea; }
  .sco-console-row { display: flex; width: 100%; align-items: flex-end; justify-content: space-between; gap: 0.375rem; }
  @media (min-width: 640px) { .sco-console-row { display: contents; } }
  .sco-squad { display: flex; flex-shrink: 0; align-items: flex-end; gap: 0.25rem; }
  @media (min-width: 640px) { .sco-squad { gap: 0.375rem; } }
  .sco-sq-item { display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .sco-sq-av { position: relative; display: inline-flex; padding: 1px; border-radius: 999px; border: 1px solid rgba(255,255,255,0.35); background: #1a1e25; }
  .sco-sq-av.is-main { border-color: #ebe028; box-shadow: 0 0 0 1px rgba(235,224,40,0.7); }
  .sco-sq-av.is-acting { transform: translateY(-2px); border-color: #fff; box-shadow: 0 0 0 2px rgba(255,255,255,0.8); }
  .sco-elem-dot { position: absolute; right: 0; bottom: 0; width: 8px; height: 8px; border-radius: 999px; box-shadow: 0 0 0 1px #111318; }
  .sco-sq-mech { position: absolute; bottom: -2px; left: -4px; border-radius: 3px; border: 1px solid; background: #11141b; padding: 0 2px; font-size: 7.5px; font-weight: 800; color: #fff; white-space: nowrap; }
  .sco-sq-hp { height: 2.5px; width: 1.75rem; border-radius: 999px; background: #36d8ea; }
  .sco-sp-desk { display: none; align-items: flex-end; gap: 0.5rem; }
  @media (min-width: 640px) { .sco-sp-desk { display: flex; } }
  .sco-gauges { display: flex; align-items: flex-end; gap: 0.375rem; padding-bottom: 2px; }
  .sco-med { display: flex; flex-shrink: 0; flex-direction: column; align-items: center; }
  .sco-med-ring { position: relative; display: inline-flex; width: 31px; height: 31px; align-items: center; justify-content: center; }
  .sco-med-ring svg { pointer-events: none; position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .sco-med-ring :global(.sco-med-ic) { position: absolute; width: 16px; height: 16px; object-fit: contain; opacity: 0.32; pointer-events: none; }
  .sco-med-ring span { position: relative; z-index: 1; white-space: nowrap; line-height: 1; letter-spacing: -0.02em; font-size: 9.5px; font-weight: 800; color: #fff; text-shadow: 0 1px 2px #000; }
  .sco-med-ring span.is-compact { font-size: 8px; letter-spacing: -0.04em; }
  .sco-med-ring span.is-xcompact { font-size: 7.5px; letter-spacing: -0.05em; }
  .sco-med small { margin-top: 2px; max-width: 38px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 8.5px; font-weight: 700; }
  .sco-sp-center { display: flex; width: 168px; flex-direction: column; }
  .sco-sp-lbl { display: flex; align-items: center; justify-content: space-between; margin-bottom: 2px; font-size: 9px; line-height: 1; color: rgba(255,255,255,0.6); font-weight: 700; }
  .sco-sp-lbl span:last-child { color: #ebe028; }
  .sco-sp-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3px; width: 100%; border-radius: 2px; }
  .sco-sp-cell { overflow: hidden; border-radius: 1.5px; border: 1px solid rgba(255,255,255,0.25); background: rgba(20,23,29,0.9); }
  .sco-sp-fill { height: 100%; background: rgba(235,224,40,0.72); }
  .sco-sp-fill.is-full { background: #ebe028; }
  .sco-hp-bar { height: 5px; margin-top: 3px; overflow: hidden; border-radius: 1px; border: 1px solid rgba(255,255,255,0.2); background: rgba(19,34,43,0.9); }
  .sco-hp-bar div { width: 100%; height: 100%; background: #36d8ea; }
  .sco-buffs { pointer-events: auto; display: flex; min-height: 16px; align-items: center; gap: 3px; margin-top: 4px; overflow: hidden; }
  .sco-buff-chip { max-width: 58px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; border-radius: 2px; border: 1px solid rgba(255,255,255,0.24); background: rgba(21,25,32,0.88); padding: 0 3px; font-size: 8px; line-height: 14px; font-weight: 600; color: rgba(255,255,255,0.88); }
</style>
