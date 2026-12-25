<script lang="ts">
  import { ElementSize } from "runed";
  import { resolveEnemyAvatar } from "#lib/components/game/enemy-avatar";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import type { LitComboPrompt } from "#lib/domains/combat/playback/cue-guide";
  import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
  import {
    DEFAULT_STAGE_THEME,
    ELEM_PALETTES,
    type StageEnemyInfo,
  } from "#lib/domains/combat/stage/primitives";
  import { configureStageCanvas, renderCombatStageFrame } from "#lib/domains/combat/stage/renderer";
  import type { OperatorCombatLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getOperatorPicture } from "#lib/utils/assets/operators";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { getEnemyImageUrl } from "#lib/utils/assets/urls";
  import CombatStageBossHud from "./CombatStageBossHud.svelte";
  import StageControlsOverlay from "./StageControlsOverlay.svelte";

  let {
    squad,
    enemyId,
    enemyName,
    enemyLevel,
    frame,
    onClickComboPrompt,
  }: {
    squad: readonly OperatorCombatLoadout[];
    enemyId: string;
    enemyName: string;
    enemyLevel: number;
    frame: PlaybackFrameSnapshot;
    onClickComboPrompt: (prompt: LitComboPrompt) => void;
  } = $props();

  let wrapEl: HTMLElement | undefined = $state();
  let canvasEl: HTMLCanvasElement | undefined = $state();
  const imgCache = new Map<string, HTMLImageElement>();
  let redrawRaf = 0;

  const wrapSize = new ElementSize(() => wrapEl);
  const canvasW = $derived(Math.max(280, Math.round(wrapSize.width || 760)));
  const canvasH = $derived(canvasW < 600 ? 264 : 256);

  const enemyInfo = $derived<StageEnemyInfo>({
    id: enemyId,
    name: enemyName,
    avatarUrl: getEnemyImageUrl(resolveEnemyAvatar(enemyId)) || resolveEnemyAvatar(enemyId),
  });

  function drawStage() {
    if (!canvasEl) return;
    const ctx = configureStageCanvas(canvasEl, canvasW, canvasH);
    if (!ctx) return;
    renderCombatStageFrame(ctx, canvasW, canvasH, frame, squad, enemyInfo, DEFAULT_STAGE_THEME, {
      imageCache: imgCache,
      onImageLoad: scheduleRedraw,
    });
  }

  function scheduleRedraw() {
    if (redrawRaf || typeof window === "undefined") return;
    redrawRaf = window.requestAnimationFrame(() => {
      redrawRaf = 0;
      drawStage();
    });
  }

  $effect(() => {
    drawStage();
    return () => {
      if (redrawRaf && typeof window !== "undefined") {
        window.cancelAnimationFrame(redrawRaf);
        redrawRaf = 0;
      }
    };
  });

  const activeStep = $derived(frame.activeStep);
  const showCutInBanner = $derived(
    activeStep != null && !activeStep.blockedReason &&
      (activeStep.action === "combo" || activeStep.action === "ultimate" || activeStep.action === "ultimate_p2") &&
      frame.stepProgress <= 0.78,
  );
  const cutInAccent = $derived(
    ELEM_PALETTES[activeStep ? (getCombatOperator(activeStep.operatorId)?.element ?? "Physical") : "Physical"].mid,
  );
  const cutInPicture = $derived(
    activeStep ? getOperatorPicture(OPERATOR_META[activeStep.operatorId].portrait) : undefined,
  );
</script>

<div bind:this={wrapEl} data-testid="combat-action-stage" class="cscv-wrap" style:height="{canvasH}px">
  <canvas bind:this={canvasEl} class="cscv-canvas" style:height="{canvasH}px"></canvas>

  <div class="cscv-hud">
    <CombatStageBossHud {enemyId} {enemyName} {enemyLevel} {squad} {frame} />

    <div class="cscv-mid">
      {#if activeStep?.blockedReason}
        <span class="ef-badge ef-badge--danger cscv-blocked">
          {OPERATOR_META[activeStep.operatorId].name} {activeStep.actionLabel}受阻，{activeStep.blockedReason}
        </span>
      {:else if showCutInBanner && activeStep}
        <div class="cscv-cutin" aria-hidden="true">
          <div class="cscv-cutin-inner" style:border-color={cutInAccent}>
            <EnhancedImg picture={cutInPicture} alt="" class="cscv-cutin-img" />
          </div>
        </div>
      {/if}

      {#if frame.litComboPrompts.length > 0}
        <div data-testid="lit-combo-qte-overlay" class="cscv-qte-row">
          {#each frame.litComboPrompts as prompt (`qte-${prompt.stepIndex ?? "unscheduled"}-${prompt.slot}-${prompt.operatorId}`)}
            {const opLabel = $derived(OPERATOR_META[prompt.operatorId].name)}
            {const isFiring = $derived(prompt.state === "firing")}
            {const canJump = $derived(prompt.stepIndex !== null)}
            {const elemAccent = $derived(ELEM_PALETTES[prompt.element].mid)}
            {const ringR = $derived(27)}
            {const ringCirc = $derived(2 * Math.PI * ringR)}
            {const arcOffset = $derived(isFiring ? ringCirc * Math.max(0, prompt.progress - 0.25) * 0.75 : ringCirc * (1 - Math.max(0.18, prompt.progress)))}
            {const firingScale = $derived(isFiring ? (prompt.progress < 0.3 ? 0.9 : 1 + Math.min(0.14, (prompt.progress - 0.3) * 0.28)) : 1)}
            {const firingOpacity = $derived(isFiring ? (prompt.progress <= 0.68 ? 1 : Math.max(0.2, 1 - ((prompt.progress - 0.68) / 0.32) * 0.8)) : 1)}
            {const opPic = $derived(getOperatorPicture(OPERATOR_META[prompt.operatorId].portrait))}
            <button
              type="button"
              class="cscv-qte-btn"
              disabled={!canJump}
              aria-label={canJump ? `${opLabel} 连携技 ${prompt.skillName}` : `${opLabel} 连携技 ${prompt.skillName}（未编入排轴）`}
              title={canJump ? `${opLabel}：${prompt.skillName}（${prompt.triggerSource}）` : `${opLabel}：${prompt.skillName}（${prompt.triggerSource}，未编入当前排轴）`}
              style:opacity={firingOpacity}
              style:transform="scale({firingScale.toFixed(3)})"
              onclick={() => { if (prompt.stepIndex !== null) onClickComboPrompt(prompt); }}
            >
              <svg viewBox="0 0 60 60" class="cscv-qte-svg" aria-hidden="true">
                <circle cx="30" cy="30" r={ringR} fill="rgba(18,22,28,0.82)" stroke={isFiring ? "rgba(235,224,40,0.85)" : "rgba(255,255,255,0.28)"} stroke-width={isFiring ? 3 : 2.4} />
                <circle cx="30" cy="30" r={ringR} fill="none" stroke={isFiring ? "#4ade80" : elemAccent} stroke-width={isFiring ? 3.6 : 2.6} stroke-linecap="round"
                  stroke-dasharray={ringCirc} stroke-dashoffset={arcOffset} />
              </svg>
              <span class={["cscv-qte-pic", isFiring && "is-firing"]}>
                <EnhancedImg picture={opPic} alt={opLabel} class="cscv-qte-img" />
              </span>
              <span class="cscv-qte-sk">
                <EnhancedImg picture={getSkillPicture(prompt.skillIcon)} fallbackSrc={prompt.skillIcon} alt="" class="cscv-qte-sk-ic" />
              </span>
              <span class={["cscv-qte-e font-display-num", isFiring && "is-firing", !isFiring && prompt.isPrimaryNextE && "is-next"]}>
                {isFiring ? "E 连携" : "E"}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <StageControlsOverlay {squad} {frame} />
  </div>
</div>

<style>
  .cscv-wrap { position: relative; width: 100%; overflow: hidden; border-radius: 4px; border: 1px solid var(--border-strong); background: #16181e; user-select: none; isolation: isolate; }
  .cscv-canvas { display: block; width: 100%; }
  .cscv-hud { pointer-events: none; position: absolute; inset-block: 0; left: 50%; z-index: 2; display: flex; width: 100%; max-width: 660px; transform: translateX(-50%); flex-direction: column; justify-content: space-between; padding: 0.375rem; }
  @media (min-width: 640px) { .cscv-hud { padding: 0.375rem 0.625rem; } }
  .cscv-mid { position: relative; flex: 1; }
  .cscv-blocked { max-width: 100%; white-space: normal; }
  .cscv-cutin { position: absolute; top: 0.375rem; left: 0.25rem; display: none; }
  @media (min-width: 640px) { .cscv-cutin { display: block; } }
  .cscv-cutin-inner { display: flex; height: 2.75rem; width: 7rem; transform: skewX(-12deg); align-items: center; overflow: hidden; border-left: 4px solid; background: linear-gradient(90deg, rgba(17,21,28,0.96), rgba(27,34,45,0.85), transparent); padding-left: 4px; }
  .cscv-cutin-inner :global(.cscv-cutin-img) { height: 3.5rem; width: 6rem; flex-shrink: 0; transform: skewX(12deg); object-fit: cover; object-position: 50% 22%; pointer-events: none; }
  .cscv-qte-row { pointer-events: auto; position: absolute; top: 46%; right: 0.375rem; display: flex; transform: translateY(-50%); align-items: center; gap: 0.5rem; }
  @media (min-width: 640px) { .cscv-qte-row { top: 50%; right: 0.75rem; gap: 0.625rem; } }
  .cscv-qte-btn { position: relative; display: inline-flex; width: 3rem; height: 3rem; align-items: center; justify-content: center; border: 0; border-radius: 999px; background: transparent; padding: 0; transition: transform 75ms linear; }
  .cscv-qte-btn:disabled { cursor: default; }
  @media (min-width: 640px) { .cscv-qte-btn { width: 3.5rem; height: 3.5rem; } }
  .cscv-qte-svg { pointer-events: none; position: absolute; inset: -2px; width: calc(100% + 4px); height: calc(100% + 4px); transform: rotate(-90deg); overflow: visible; }
  .cscv-qte-pic { display: inline-flex; width: 2.625rem; height: 2.625rem; overflow: hidden; border-radius: 999px; border: 1px solid rgba(255,255,255,0.45); background: #1b2028; }
  .cscv-qte-pic.is-firing { border-color: #ebe028; box-shadow: 0 0 0 2px #4ade80; }
  .cscv-qte-pic :global(.cscv-qte-img) { width: 100%; height: 100%; object-fit: cover; object-position: top; pointer-events: none; }
  @media (min-width: 640px) { .cscv-qte-pic { width: 3rem; height: 3rem; } }
  .cscv-qte-sk { position: absolute; right: -4px; bottom: -4px; display: inline-flex; width: 1.375rem; height: 1.375rem; align-items: center; justify-content: center; border-radius: 999px; border: 1px solid rgba(255,255,255,0.75); background: #171b22; }
  .cscv-qte-sk :global(.cscv-qte-sk-ic) { width: 14px; height: 14px; object-fit: contain; pointer-events: none; }
  .cscv-qte-e { position: absolute; top: 50%; left: -10px; transform: translateY(-50%); border-radius: 3px; border: 1px solid rgba(255,255,255,0.55); background: #14171d; padding: 1px 4px; font-size: 10px; font-weight: 800; color: #fff; white-space: nowrap; }
  .cscv-qte-e.is-next { border-color: #fff; background: #ebe028; color: #141413; }
  .cscv-qte-e.is-firing { border-color: #fff; background: #ebe028; color: #141413; transform: translateY(-50%) scale(1.15); }
</style>
