<script lang="ts">
  import {
    ELEM_PALETTES,
    formatSpBars,
    getCombatOperator,
    renderCombatStageFrame,
    resolveStepSkillIcon,
    type LitComboPrompt,
    type OperatorCombatLoadout,
    type OperatorMechanismBadge,
    type PlaybackFrameSnapshot,
  } from "#lib/combat";
  import { resolveOperatorPortraitUrl } from "#lib/game-data";
  import { OperatorAvatar, resolveEnemyAvatar } from "#ui/index";
  import CombatStageBossHud from "./CombatStageBossHud.svelte";
  import CombatStageSkillRings from "./CombatStageSkillRings.svelte";
  import { describeArcPath } from "./svg-helpers";

  let {
    squad,
    mainControlOp,
    enemyId,
    enemyName,
    enemyLevel,
    frame,
    onClickComboPrompt,
  }: {
    squad: readonly OperatorCombatLoadout[];
    mainControlOp: string;
    enemyId: string;
    enemyName: string;
    enemyLevel: number;
    frame: PlaybackFrameSnapshot;
    onClickComboPrompt: (prompt: LitComboPrompt) => void;
  } = $props();

  let wrapEl: HTMLElement | undefined = $state();
  let canvasEl: HTMLCanvasElement | undefined = $state();
  const imgCache = new Map<string, HTMLImageElement>();
  let imgTick = $state(0);
  let canvasW = $state(760);
  let canvasH = $state(254);

  $effect(() => {
    const urls = new Set<string>();
    for (const s of squad) {
      const p = resolveOperatorPortraitUrl(s.operatorName);
      if (p) urls.add(p);
    }
    urls.add(resolveEnemyAvatar(enemyId));
    if (frame.activeStep && frame.activeStep.kind !== "wait_sp") {
      const sk = resolveStepSkillIcon(
        frame.activeStep.operatorName,
        frame.activeStep.kind,
        frame.activeStep.actionLabel
      );
      if (sk) urls.add(sk);
    }
    for (const ov of Object.values(frame.liveHud.battleSkillOverride)) {
      if (ov?.icon) urls.add(ov.icon);
    }
    for (const url of urls) {
      if (!imgCache.has(url)) {
        const img = new Image();
        img.decoding = "async";
        img.onload = () => (imgTick += 1);
        img.src = url;
        imgCache.set(url, img);
      }
    }
  });

  $effect(() => {
    const el = wrapEl;
    if (!el || typeof ResizeObserver === "undefined") return;
    let rafId = 0;
    const ro = new ResizeObserver((entries) => {
      const cr = entries[0]?.contentRect;
      if (!cr) return;
      const w = Math.max(280, Math.round(cr.width));
      const h = w < 600 ? 264 : 256;
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        if (canvasW !== w) canvasW = w;
        if (canvasH !== h) canvasH = h;
      });
    });
    ro.observe(el);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  });

  $effect(() => {
    void imgTick;
    if (!canvasEl) return;
    renderCombatStageFrame({
      canvas: canvasEl,
      width: canvasW,
      height: canvasH,
      squad,
      mainControlOp,
      enemyAvatarUrl: resolveEnemyAvatar(enemyId),
      enemyName,
      frame,
      imageCache: imgCache,
    });
  });

  const activeStep = $derived(frame.activeStep);
  const effectiveMainControlOp = $derived(frame.liveMainControlOp || mainControlOp);

  const spFlankMechanisms = $derived.by(() => {
    const list = [...frame.liveHud.mechanisms];
    list.sort(
      (a, b) =>
        Number(b.operatorName === effectiveMainControlOp) - Number(a.operatorName === effectiveMainControlOp) ||
        Number(Boolean(b.isPrimaryGauge)) - Number(Boolean(a.isPrimaryGauge))
    );
    return list.slice(0, 3);
  });
  const leftGauges = $derived(spFlankMechanisms.slice(0, 2));
  const rightGauges = $derived(spFlankMechanisms.slice(2, 3));

  const mechByOp = $derived.by(() => {
    const map = new Map<string, OperatorMechanismBadge>();
    for (const m of frame.liveHud.mechanisms) {
      if (!map.has(m.operatorName)) map.set(m.operatorName, m);
    }
    return map;
  });

  const showCutInBanner = $derived(
    activeStep != null &&
      (activeStep.kind === "combo_skill" || activeStep.kind === "ultimate_skill" || activeStep.kind === "ultimate_p2") &&
      frame.stepProgress <= 0.78
  );
  const cutInAccent = $derived(
    ELEM_PALETTES[activeStep ? (getCombatOperator(activeStep.operatorName)?.element ?? "Physical") : "Physical"].mid
  );
  const isAnyBattleCasting = $derived(
    activeStep != null &&
      (activeStep.kind === "battle_skill" || activeStep.kind === "liino_toggle" || activeStep.kind === "stance_cancel") &&
      frame.stepProgress < 0.45
  );
</script>

{#snippet medallion(badge: OperatorMechanismBadge)}
  {const accent = $derived(ELEM_PALETTES[badge.element].mid)}
  {const r = $derived(13.5)}
  {const circ = $derived(2 * Math.PI * r)}
  {const hasStacks = $derived(badge.maxStacks != null && badge.maxStacks > 0 && badge.stacks != null)}
  {const hasTimer = $derived(badge.remainSec != null && badge.totalSec != null && badge.totalSec > 0)}
  {const progressRatio = $derived(hasStacks ? Math.max(0, Math.min(1, (badge.stacks ?? 0) / badge.maxStacks!)) : hasTimer ? Math.max(0, Math.min(1, badge.remainSec! / badge.totalSec!)) : null)}
  <div class="cscv-med" title="{badge.operatorName} {badge.label}：{badge.valueText}{hasTimer ? ` (${badge.remainSec?.toFixed(1)}s)` : ""}">
    <div class="cscv-med-ring">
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
      <img src={badge.icon} alt="" draggable="false" />
      <span class="font-display-num">{badge.valueText}</span>
    </div>
    <small style:color={accent}>{badge.label.slice(0, 4)}</small>
  </div>
{/snippet}

{#snippet spSegments(hPx: number)}
  {#each [0, 1, 2] as barIdx (barIdx)}
    {const fill = $derived(Math.max(0, Math.min(100, frame.liveSp - barIdx * 100)))}
    <div class="cscv-sp-cell" style:height="{hPx}px">
      <div class={["cscv-sp-fill", fill >= 99.5 && "is-full"]} style:width="{fill}%"></div>
    </div>
  {/each}
{/snippet}

<div bind:this={wrapEl} data-testid="combat-action-stage" class="cscv-wrap" style:height="{canvasH}px">
  <canvas bind:this={canvasEl} class="cscv-canvas" style:height="{canvasH}px"></canvas>

  <div class="cscv-hud">
    <CombatStageBossHud {enemyId} {enemyName} {enemyLevel} {frame} />

    <div class="cscv-mid">
      {#if showCutInBanner && activeStep}
        <div class="cscv-cutin" aria-hidden="true">
          <div class="cscv-cutin-inner" style:border-color={cutInAccent}>
            <img src={resolveOperatorPortraitUrl(activeStep.operatorName)} alt="" draggable="false" />
          </div>
        </div>
      {/if}

      {#if frame.litComboPrompts.length > 0}
        <div data-testid="lit-combo-qte-overlay" class="cscv-qte-row">
          {#each frame.litComboPrompts as prompt (`qte-${prompt.stepIndex}-${prompt.operatorName}`)}
            {const isFiring = $derived(prompt.state === "firing")}
            {const elemAccent = $derived(ELEM_PALETTES[prompt.element].mid)}
            {const ringR = $derived(27)}
            {const ringCirc = $derived(2 * Math.PI * ringR)}
            {const arcOffset = $derived(isFiring ? ringCirc * Math.max(0, prompt.progress - 0.25) * 0.75 : ringCirc * (1 - Math.max(0.18, prompt.progress)))}
            {const firingScale = $derived(isFiring ? (prompt.progress < 0.3 ? 0.9 : 1 + Math.min(0.14, (prompt.progress - 0.3) * 0.28)) : 1)}
            {const firingOpacity = $derived(isFiring ? (prompt.progress <= 0.68 ? 1 : Math.max(0.2, 1 - ((prompt.progress - 0.68) / 0.32) * 0.8)) : 1)}
            <button
              type="button"
              class="cscv-qte-btn"
              aria-label="{prompt.operatorName} 连携技 {prompt.skillName}"
              title="{prompt.operatorName}：{prompt.skillName}（{prompt.triggerSource}）"
              style:opacity={firingOpacity}
              style:transform="scale({firingScale.toFixed(3)})"
              onclick={() => onClickComboPrompt(prompt)}
            >
              <svg viewBox="0 0 60 60" class="cscv-qte-svg" aria-hidden="true">
                <circle cx="30" cy="30" r={ringR} fill="rgba(18,22,28,0.82)" stroke={isFiring ? "rgba(235,224,40,0.85)" : "rgba(255,255,255,0.28)"} stroke-width={isFiring ? 3 : 2.4} />
                <circle cx="30" cy="30" r={ringR} fill="none" stroke={isFiring ? "#4ade80" : elemAccent} stroke-width={isFiring ? 3.6 : 2.6} stroke-linecap="round"
                  stroke-dasharray={ringCirc} stroke-dashoffset={arcOffset} />
              </svg>
              <span class={["cscv-qte-pic", isFiring && "is-firing"]}>
                <img src={resolveOperatorPortraitUrl(prompt.operatorName)} alt={prompt.operatorName} draggable="false" />
              </span>
              <span class="cscv-qte-sk"><img src={prompt.skillIcon} alt="" draggable="false" /></span>
              <span class={["cscv-qte-e font-display-num", isFiring && "is-firing", !isFiring && prompt.isPrimaryNextE && "is-next"]}>
                {isFiring ? "E 连携" : "E"}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="cscv-bottom">
      <div class="cscv-mob-sp">
        {#each leftGauges.slice(0, 1) as g (`m-g-${g.operatorName}-${g.label}`)}
          <span class="cscv-mob-mech font-display-num" style:border-color={ELEM_PALETTES[g.element].mid}>{g.label.slice(0, 2)} {g.valueText}</span>
        {/each}
        <div class={["cscv-mob-bars", isAnyBattleCasting && "is-lit"]}>
          <div class="cscv-sp-grid">{@render spSegments(5.5)}</div>
          <div class="cscv-hp-thin"></div>
        </div>
        <span class="cscv-sp-val font-display-num">{formatSpBars(frame.liveSp)}</span>
      </div>

      <div class="cscv-console-row">
        <div data-testid="official-squad-hud" class="cscv-squad">
          {#each squad as slot, idx (`sq-hud-${slot.operatorName}-${idx}`)}
            {const nm = $derived(slot.operatorName)}
            {const elemCol = $derived(ELEM_PALETTES[getCombatOperator(slot.operatorId || nm)?.element ?? "Physical"].mid)}
            {const isMain = $derived(nm === effectiveMainControlOp)}
            {const isActing = $derived(activeStep != null && activeStep.kind !== "wait_sp" && activeStep.operatorName === nm)}
            {const personalMech = $derived(mechByOp.get(nm))}
            <div class="cscv-sq-item">
              <div class={["cscv-sq-av", isActing && "is-acting", !isActing && isMain && "is-main"]}>
                <OperatorAvatar name={nm} size="sm" class="cscv-av-fill" />
                <span class="cscv-elem-dot" style:background={elemCol}></span>
                {#if personalMech}
                  <span class="cscv-sq-mech font-display-num" style:border-color={elemCol}>{personalMech.valueText}</span>
                {/if}
              </div>
              <span class="cscv-sq-hp"></span>
            </div>
          {/each}
        </div>

        <div data-testid="official-sp-hud" class="cscv-sp-desk">
          {#if leftGauges.length > 0}
            <div data-testid="official-mechanism-gauges" class="cscv-gauges">
              {#each leftGauges as g (`g-l-${g.operatorName}-${g.label}`)}{@render medallion(g)}{/each}
            </div>
          {/if}
          <div class="cscv-sp-center">
            <div class="cscv-sp-lbl">
              <span>技力 / 生命</span>
              <span class="font-display-num tabular-nums">{formatSpBars(frame.liveSp)} / 3格</span>
            </div>
            <div data-testid="aligned-sp-track" class={["cscv-sp-grid", isAnyBattleCasting && "is-lit"]}>
              {@render spSegments(6.5)}
            </div>
            <div data-testid="aligned-hp-track" class="cscv-hp-bar"><div></div></div>
            <div data-testid="official-hud-buff-chips" class="cscv-buffs">
              {#each frame.liveHud.hudBuffChips.slice(0, 7) as chip (chip.id)}
                <span class="cscv-buff" title="{chip.label} ({chip.remainSec.toFixed(1)}s)">
                  <img src={chip.icon} alt={chip.label} draggable="false" />
                  <span class="cscv-buff-dur" style:width="{Math.max(0, Math.min(100, (chip.remainSec / Math.max(0.5, chip.totalSec)) * 100))}%" style:background={chip.accent}></span>
                  {#if chip.stackText}<span class="cscv-buff-n font-display-num">{chip.stackText}</span>{/if}
                </span>
              {/each}
            </div>
          </div>
          {#if rightGauges.length > 0}
            <div class="cscv-gauges">
              {#each rightGauges as g (`g-r-${g.operatorName}-${g.label}`)}{@render medallion(g)}{/each}
            </div>
          {/if}
        </div>

        <CombatStageSkillRings {squad} {frame} />
      </div>
    </div>
  </div>
</div>

<style>
  .cscv-wrap { position: relative; width: 100%; overflow: hidden; border-radius: 4px; border: 1px solid var(--border-strong); background: #16181e; user-select: none; }
  .cscv-canvas { display: block; width: 100%; }
  .cscv-hud {
    pointer-events: none; position: absolute; inset-block: 0; left: 50%; z-index: 10;
    display: flex; width: 100%; max-width: 660px; transform: translateX(-50%);
    flex-direction: column; justify-content: space-between; padding: 0.375rem;
  }
  @media (min-width: 640px) { .cscv-hud { padding: 0.375rem 0.625rem; } }
  .cscv-mid { position: relative; flex: 1; }
  .cscv-cutin { position: absolute; top: 0.375rem; left: 0.25rem; display: none; }
  @media (min-width: 640px) { .cscv-cutin { display: block; } }
  .cscv-cutin-inner {
    display: flex; height: 2.75rem; width: 7rem; transform: skewX(-12deg); align-items: center;
    overflow: hidden; border-left: 4px solid; background: linear-gradient(90deg, rgba(17,21,28,0.96), rgba(27,34,45,0.85), transparent); padding-left: 4px;
  }
  .cscv-cutin-inner img { height: 3.5rem; width: 6rem; flex-shrink: 0; transform: skewX(12deg); object-fit: cover; object-position: 50% 22%; }
  .cscv-qte-row { pointer-events: auto; position: absolute; top: 46%; right: 0.375rem; display: flex; transform: translateY(-50%); align-items: center; gap: 0.5rem; }
  @media (min-width: 640px) { .cscv-qte-row { top: 50%; right: 0.75rem; gap: 0.625rem; } }
  .cscv-qte-btn { position: relative; display: inline-flex; width: 3rem; height: 3rem; align-items: center; justify-content: center; border: 0; border-radius: 999px; background: transparent; padding: 0; transition: transform 75ms linear; }
  @media (min-width: 640px) { .cscv-qte-btn { width: 3.5rem; height: 3.5rem; } }
  .cscv-qte-svg { pointer-events: none; position: absolute; inset: -2px; width: calc(100% + 4px); height: calc(100% + 4px); transform: rotate(-90deg); overflow: visible; }
  .cscv-qte-pic { display: inline-flex; width: 2.625rem; height: 2.625rem; overflow: hidden; border-radius: 999px; border: 1px solid rgba(255,255,255,0.45); background: #1b2028; }
  .cscv-qte-pic.is-firing { border-color: #ebe028; box-shadow: 0 0 0 2px #4ade80; }
  .cscv-qte-pic img { width: 100%; height: 100%; object-fit: cover; }
  @media (min-width: 640px) { .cscv-qte-pic { width: 3rem; height: 3rem; } }
  .cscv-qte-sk { position: absolute; right: -4px; bottom: -4px; display: inline-flex; width: 1.375rem; height: 1.375rem; align-items: center; justify-content: center; border-radius: 999px; border: 1px solid rgba(255,255,255,0.75); background: #171b22; }
  .cscv-qte-sk img { width: 14px; height: 14px; object-fit: contain; }
  .cscv-qte-e {
    position: absolute; top: 50%; left: -10px; transform: translateY(-50%);
    border-radius: 3px; border: 1px solid rgba(255,255,255,0.55); background: #14171d;
    padding: 1px 4px; font-size: 10px; font-weight: 800; color: #fff; white-space: nowrap;
  }
  .cscv-qte-e.is-next { border-color: #fff; background: #ebe028; color: #141413; }
  .cscv-qte-e.is-firing { border-color: #fff; background: #ebe028; color: #141413; transform: translateY(-50%) scale(1.15); }
  .cscv-bottom { display: flex; flex-direction: column; align-items: center; gap: 4px; }
  @media (min-width: 640px) { .cscv-bottom { flex-direction: row; align-items: flex-end; justify-content: space-between; gap: 0.75rem; } }
  .cscv-mob-sp { display: flex; align-items: center; gap: 0.375rem; border-radius: 4px; background: rgba(16,19,25,0.75); padding: 2px 0.5rem; }
  @media (min-width: 640px) { .cscv-mob-sp { display: none; } }
  .cscv-mob-mech { border-radius: 3px; border: 1px solid; background: #141820; padding: 1px 4px; font-size: 9px; font-weight: 800; color: #fff; }
  .cscv-mob-bars { width: 112px; display: flex; flex-direction: column; border-radius: 2px; }
  .cscv-mob-bars.is-lit, .cscv-sp-grid.is-lit { box-shadow: 0 0 8px rgba(235,224,40,0.65); }
  .cscv-sp-val { font-size: 10px; font-weight: 800; color: #ebe028; }
  .cscv-hp-thin { height: 3.5px; margin-top: 2px; border-radius: 1px; background: #36d8ea; }
  .cscv-console-row { display: flex; width: 100%; align-items: flex-end; justify-content: space-between; gap: 0.375rem; }
  @media (min-width: 640px) { .cscv-console-row { display: contents; } }
  .cscv-squad { display: flex; flex-shrink: 0; align-items: flex-end; gap: 0.25rem; }
  @media (min-width: 640px) { .cscv-squad { gap: 0.375rem; } }
  .cscv-sq-item { display: flex; flex-direction: column; align-items: center; gap: 2px; }
  .cscv-sq-av { position: relative; display: inline-flex; width: 1.625rem; height: 1.625rem; border-radius: 999px; border: 1px solid rgba(255,255,255,0.35); background: #1a1e25; }
  .cscv-sq-av.is-main { border-color: #ebe028; box-shadow: 0 0 0 1px rgba(235,224,40,0.7); }
  .cscv-sq-av.is-acting { transform: translateY(-2px); border-color: #fff; box-shadow: 0 0 0 2px rgba(255,255,255,0.8); }
  @media (min-width: 640px) { .cscv-sq-av { width: 2.125rem; height: 2.125rem; } }
  :global(.cscv-av-fill) { width: 100% !important; height: 100% !important; border-radius: 999px !important; }
  .cscv-elem-dot { position: absolute; right: 0; bottom: 0; width: 8px; height: 8px; border-radius: 999px; box-shadow: 0 0 0 1px #111318; }
  .cscv-sq-mech { position: absolute; bottom: -2px; left: -4px; border-radius: 3px; border: 1px solid; background: #11141b; padding: 0 2px; font-size: 7.5px; font-weight: 800; color: #fff; white-space: nowrap; }
  .cscv-sq-hp { height: 2.5px; width: 1.5rem; border-radius: 999px; background: #36d8ea; }
  @media (min-width: 640px) { .cscv-sq-hp { width: 2rem; } }
  .cscv-sp-desk { display: none; align-items: flex-end; gap: 0.5rem; }
  @media (min-width: 640px) { .cscv-sp-desk { display: flex; } }
  .cscv-gauges { display: flex; align-items: flex-end; gap: 0.375rem; padding-bottom: 2px; }
  .cscv-med { display: flex; flex-shrink: 0; flex-direction: column; align-items: center; }
  .cscv-med-ring { position: relative; display: inline-flex; width: 31px; height: 31px; align-items: center; justify-content: center; }
  .cscv-med-ring svg { pointer-events: none; position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .cscv-med-ring img { position: absolute; width: 16px; height: 16px; object-fit: contain; opacity: 0.32; }
  .cscv-med-ring span { position: relative; z-index: 1; font-size: 9.5px; font-weight: 800; color: #fff; text-shadow: 0 1px 2px #000; }
  .cscv-med small { margin-top: 2px; max-width: 38px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 8.5px; font-weight: 700; }
  .cscv-sp-center { display: flex; width: 156px; flex-direction: column; }
  .cscv-sp-lbl { display: flex; align-items: center; justify-content: space-between; margin-bottom: 2px; font-size: 9px; line-height: 1; color: rgba(255,255,255,0.6); font-weight: 700; }
  .cscv-sp-lbl span:last-child { color: #ebe028; }
  .cscv-sp-grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3px; width: 100%; border-radius: 2px; }
  .cscv-sp-cell { overflow: hidden; border-radius: 1.5px; border: 1px solid rgba(255,255,255,0.25); background: rgba(20,23,29,0.9); }
  .cscv-sp-fill { height: 100%; background: rgba(235,224,40,0.72); }
  .cscv-sp-fill.is-full { background: #ebe028; }
  .cscv-hp-bar { height: 5px; margin-top: 3px; overflow: hidden; border-radius: 1px; border: 1px solid rgba(255,255,255,0.2); background: rgba(19,34,43,0.9); }
  .cscv-hp-bar div { width: 100%; height: 100%; background: #36d8ea; }
  .cscv-buffs { pointer-events: auto; display: flex; min-height: 16px; align-items: center; gap: 4px; margin-top: 4px; overflow: hidden; }
  .cscv-buff { position: relative; display: inline-flex; width: 16px; height: 16px; flex-shrink: 0; align-items: center; justify-content: center; overflow: hidden; border-radius: 2px; border: 1px solid rgba(255,255,255,0.3); background: #151920; }
  .cscv-buff img { width: 12px; height: 12px; object-fit: contain; }
  .cscv-buff-dur { position: absolute; bottom: 0; left: 0; height: 1.5px; }
  .cscv-buff-n { position: absolute; right: -1px; bottom: -1px; border-radius: 1px; background: #0c0e12; padding: 0 1px; font-size: 7px; font-weight: 800; color: #fff; }
</style>
