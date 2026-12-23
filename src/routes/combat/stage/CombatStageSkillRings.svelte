<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import { getCombatOperator, resolveCueSkillIcon } from "#lib/domains/combat/catalog";
  import type { PlaybackFrameSnapshot } from "#lib/domains/combat/playback/interpolator";
  import { ELEM_PALETTES } from "#lib/domains/combat/stage/primitives";
  import type { OperatorCombatLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { describeArcPath } from "./arc";

  const MINI_ULT_R = 8;
  const MINI_ULT_CIRC = 2 * Math.PI * MINI_ULT_R;

  let {
    squad,
    frame,
  }: {
    squad: readonly OperatorCombatLoadout[];
    frame: PlaybackFrameSnapshot;
  } = $props();

  const activeStep = $derived(frame.activeStep?.blockedReason ? null : frame.activeStep);
</script>

<div data-testid="official-skill-rings-hud" class="cssr-root">
  {#each squad as slot, sIdx (`hud-btn-col-${slot.operatorId}-${sIdx}`)}
    {const opId = $derived(slot.operatorId)}
    {const nm = $derived(OPERATOR_META[opId].name)}
    {const slotNum = $derived(sIdx + 1)}
    {const opMeta = $derived(getCombatOperator(opId))}
    {const elemCol = $derived(ELEM_PALETTES[opMeta?.element ?? "Physical"].mid)}
    {const ultPct = $derived(clamp(frame.liveUltPctByOp[opId] ?? 0, 0, 100))}
    {const isActing = $derived(activeStep != null && activeStep.action !== "hold" && activeStep.operatorId === opId)}
    {const isCastingUlt = $derived(isActing && (activeStep?.action === "ultimate" || activeStep?.action === "ultimate_p2"))}
    {const isHoldingUltKey = $derived(isCastingUlt && activeStep?.action === "ultimate" && frame.ultHoldProgress > 0)}
    {const isReleasingUlt = $derived(isCastingUlt && !isHoldingUltKey)}
    {const isCastingBattle = $derived(isActing && activeStep?.action === "battle")}
    {const p2State = $derived(!isCastingUlt && frame.liveHud.ultP2BySlot[sIdx]?.active ? frame.liveHud.ultP2BySlot[sIdx] : undefined)}
    {const activeUltDur = $derived(!isCastingUlt ? frame.liveHud.activeUltDurations[opId] : undefined)}
    {const battleOverrideLabel = $derived(frame.liveHud.battleSkillOverride[opId])}
    {const isUltReady = $derived(ultPct >= 99.9 || isCastingUlt)}
    {const canCastBattle = $derived(frame.liveHud.battleReadyByOp[opId] ?? frame.liveSp >= Math.max(0, (opMeta?.skills.battle.spCost ?? 100) - 0.5))}
    {const battleIconPic = $derived(
      getSkillPicture(
        resolveCueSkillIcon(
          opId,
          "battle",
          isCastingBattle ? activeStep?.formId : undefined,
          isCastingBattle ? activeStep?.iconKind : undefined,
        ),
      ),
    )}
    {const ultIconPic = $derived(
      getSkillPicture(
        resolveCueSkillIcon(
          opId,
          (activeStep?.action === "ultimate_p2" && isActing) || p2State ? "ultimate_p2" : "ultimate",
        ),
      ),
    )}

    <div class="cssr-col">
      <div class="cssr-ult-slot">
        {#if p2State}
          {#if p2State.ready}
            <div data-testid="ult-p2-ready-ring" class="cssr-p2-ready" title="{nm} {p2State.label || '二段终结技'} 已解锁 ({p2State.remainSec.toFixed(1)}s 窗口)">
              <svg viewBox="0 0 38 38" class="cssr-svg-abs" aria-hidden="true">
                <circle cx="19" cy="19" r="13.5" fill="rgba(22,32,26,0.94)" stroke={elemCol} stroke-width="2.6" style="filter: drop-shadow(0 0 6px {elemCol})" />
                <circle cx="19" cy="19" r="17" fill="none" stroke="rgba(255,255,255,0.28)" stroke-width="1.6" />
                <circle cx="19" cy="19" r="17" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round"
                  stroke-dasharray={2 * Math.PI * 17}
                  stroke-dashoffset={2 * Math.PI * 17 * (1 - clamp(p2State.remainSec / Math.max(1, p2State.totalSec), 0.08, 1))}
                  transform="rotate(-90 19 19)" />
              </svg>
              <svg viewBox="0 0 38 38" class="cssr-svg-abs cssr-spin" aria-hidden="true">
                <path d={describeArcPath(19, 19, 17, 0, 96)} fill="none" stroke="#fff" stroke-width="2.8" stroke-linecap="round" style="filter: drop-shadow(0 0 4px #fff)" />
              </svg>
              <EnhancedImg picture={ultIconPic} alt={p2State.label || "二段终结技"} class="cssr-p2-ic" />
              <span class="cssr-top-key font-display-num">{p2State.label ? p2State.label.slice(0, 2) : slotNum}</span>
            </div>
          {:else}
            <div data-testid="ult-p2-half-ring" class="cssr-p2-half" title="{nm} {p2State.label || '二段终结技'} 进度 {p2State.progressHits}/2 ({Math.min(100, p2State.progressHits * 50)}%)">
              <svg viewBox="0 0 30 30" class="cssr-svg-full" aria-hidden="true">
                <circle cx="15" cy="15" r="11" fill="rgba(18,24,19,0.9)" stroke="rgba(255,255,255,0.22)" stroke-width="2.4" />
                {#if p2State.progressHits >= 1}
                  <path d={describeArcPath(15, 15, 11, 0, Math.min(350, p2State.progressHits * 180))} fill="none" stroke={elemCol} stroke-width="2.8" stroke-linecap="round" style="filter: drop-shadow(0 0 4px {elemCol})" />
                {/if}
                <circle cx="15" cy="15" r="13.8" fill="none" stroke="rgba(255,255,255,0.5)" stroke-width="1.3"
                  stroke-dasharray={2 * Math.PI * 13.8}
                  stroke-dashoffset={2 * Math.PI * 13.8 * (1 - clamp(p2State.remainSec / Math.max(1, p2State.totalSec), 0, 1))}
                  transform="rotate(-90 15 15)" />
              </svg>
              <EnhancedImg picture={ultIconPic} alt="" class="cssr-dim-ic" />
              {#if p2State.progressHits >= 1}
                <span class="cssr-half-txt font-display-num" style:color={elemCol}>{Math.min(100, p2State.progressHits * 50)}%</span>
              {/if}
            </div>
          {/if}
        {:else if isUltReady}
          <div
            class={["cssr-ult-ready", isHoldingUltKey && "is-hold", isReleasingUlt && "is-rel"]}
            title="{nm} 终结技 (长按{slotNum})"
            style:border-color={isHoldingUltKey ? "#ebe028" : elemCol}
            style:box-shadow={isCastingUlt ? `0 0 12px ${isHoldingUltKey ? "#ebe028" : elemCol}` : `0 0 8px ${elemCol}88`}
            style:background="radial-gradient(circle at 50% 65%, {elemCol}b5 0%, rgba(22,26,33,0.95) 78%)"
          >
            {#if isHoldingUltKey}
              <svg viewBox="0 0 36 36" class="cssr-svg-abs cssr-rot90" aria-hidden="true">
                <circle cx="18" cy="18" r="16.2" fill="none" stroke="#fff" stroke-width="2.8" stroke-linecap="round"
                  stroke-dasharray={2 * Math.PI * 16.2}
                  stroke-dashoffset={2 * Math.PI * 16.2 * (1 - frame.ultHoldProgress)} />
              </svg>
            {/if}
            <EnhancedImg picture={ultIconPic} alt="" class="cssr-ult-ic" />
            <span class={["cssr-top-key font-display-num", isHoldingUltKey && "is-hold"]}>{isHoldingUltKey ? `长按${slotNum}` : slotNum}</span>
          </div>
        {:else if activeUltDur}
          <div class="cssr-p2-half" title="{nm} {activeUltDur.label} 持续剩余 {activeUltDur.remainSec.toFixed(1)}s">
            <svg viewBox="0 0 28 28" class="cssr-svg-full cssr-rot90" aria-hidden="true">
              <circle cx="14" cy="14" r="11.5" fill="rgba(20,24,31,0.9)" stroke="rgba(255,255,255,0.2)" stroke-width="2" />
              <circle cx="14" cy="14" r="11.5" fill="none" stroke={elemCol} stroke-width="2.5" stroke-linecap="round"
                stroke-dasharray={2 * Math.PI * 11.5}
                stroke-dashoffset={2 * Math.PI * 11.5 * (1 - clamp(activeUltDur.remainSec / Math.max(1, activeUltDur.totalSec), 0, 1))} />
            </svg>
            <EnhancedImg picture={ultIconPic} alt="" class="cssr-dur-ic" />
            <span class="cssr-dur-txt font-display-num">{Math.ceil(activeUltDur.remainSec)}s</span>
          </div>
        {:else}
          <div class="cssr-mini-ult" title="{nm} 终结技能量 {Math.round(ultPct)}%">
            <svg viewBox="0 0 20 20" class="cssr-svg-full cssr-rot90" aria-hidden="true">
              <circle cx="10" cy="10" r={MINI_ULT_R} fill="rgba(18,21,27,0.85)" stroke="rgba(255,255,255,0.2)" stroke-width="2.1" />
              {#if ultPct > 0.5}
                <circle cx="10" cy="10" r={MINI_ULT_R} fill="none" stroke={elemCol} stroke-width="2.3" stroke-linecap="round"
                  stroke-dasharray={MINI_ULT_CIRC}
                  stroke-dashoffset={MINI_ULT_CIRC * (1 - ultPct / 100)} />
              {/if}
            </svg>
          </div>
        {/if}
      </div>

      <div
        class={["cssr-bat", isCastingBattle && (frame.stepProgress < 0.25 ? "is-slam" : "is-cast"), !isCastingBattle && canCastBattle && "is-ready"]}
        title={battleOverrideLabel ? `${nm} ${battleOverrideLabel}` : `${nm} 战技`}
        style:background={isCastingBattle
          ? frame.stepProgress < 0.25
            ? `radial-gradient(circle, #ebe028 0%, ${elemCol} 90%)`
            : `linear-gradient(180deg, rgba(37,54,82,0.96) 25%, ${elemCol}cc 100%)`
          : canCastBattle
            ? `linear-gradient(180deg, rgba(31,36,45,0.92) 45%, ${elemCol}8a 100%)`
            : undefined}
        style:border-color={isCastingBattle ? "#ebe028" : battleOverrideLabel ? elemCol : undefined}
      >
        {#if isCastingBattle}
          <span class="cssr-bat-tag" aria-hidden="true">战技</span>
          <svg viewBox="0 0 38 38" class="cssr-svg-abs cssr-rot90" aria-hidden="true">
            <circle cx="19" cy="19" r="17.5" fill="none" stroke="#ebe028" stroke-width="2.8" stroke-linecap="round"
              stroke-dasharray={2 * Math.PI * 17.5}
              stroke-dashoffset={2 * Math.PI * 17.5 * (1 - frame.stepProgress)} />
          </svg>
        {/if}
        <EnhancedImg picture={battleIconPic} alt="" class="cssr-bat-ic" />
      </div>

      <span class={["cssr-key font-display-num", (isCastingBattle || isReleasingUlt) && "is-lit", isHoldingUltKey && "is-hold"]}>
        {#if isHoldingUltKey}
          <span class="cssr-key-fill" style:height="{Math.round(frame.ultHoldProgress * 100)}%"></span>
        {/if}
        <span class={["cssr-key-num", isHoldingUltKey && frame.ultHoldProgress > 0.55 && "is-dark"]}>{slotNum}</span>
      </span>
    </div>
  {/each}
</div>

<style>
  .cssr-root { display: flex; flex-shrink: 0; align-items: flex-end; gap: 0.25rem; }
  @media (min-width: 640px) { .cssr-root { gap: 0.5rem; } }
  .cssr-col { display: flex; flex-direction: column; align-items: center; }
  .cssr-ult-slot { display: flex; height: 1.875rem; align-items: flex-end; justify-content: center; margin-bottom: 2px; }
  @media (min-width: 640px) { .cssr-ult-slot { height: 2.25rem; } }
  .cssr-p2-ready { position: relative; display: inline-flex; width: 2.125rem; height: 2.125rem; align-items: center; justify-content: center; }
  .cssr-p2-half { position: relative; display: inline-flex; width: 1.75rem; height: 1.75rem; align-items: center; justify-content: center; }
  .cssr-mini-ult { position: relative; display: inline-flex; width: 1.25rem; height: 1.25rem; align-items: center; justify-content: center; }
  .cssr-svg-abs { pointer-events: none; position: absolute; inset: -2px; width: calc(100% + 4px); height: calc(100% + 4px); overflow: visible; }
  .cssr-svg-full { pointer-events: none; position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .cssr-rot90 { transform: rotate(-90deg); }
  @keyframes cssr-spin { to { transform: rotate(360deg); } }
  .cssr-spin { animation: cssr-spin 2.1s linear infinite; }
  .cssr-p2-ready :global(.cssr-p2-ic) { position: relative; z-index: 1; width: 1.25rem; height: 1.25rem; object-fit: contain; pointer-events: none; }
  .cssr-p2-half :global(.cssr-dim-ic) { width: 1rem; height: 1rem; object-fit: contain; opacity: 0.45; pointer-events: none; }
  .cssr-p2-half :global(.cssr-dur-ic) { width: 1rem; height: 1rem; object-fit: contain; opacity: 0.8; pointer-events: none; }
  .cssr-half-txt { position: relative; z-index: 1; font-size: 8px; font-weight: 800; }
  .cssr-dur-txt { position: absolute; bottom: -4px; border-radius: 2px; background: #0e1015; padding: 0 2px; font-size: 7.5px; line-height: 1.1; font-weight: 800; color: #fff; }
  .cssr-ult-ready { position: relative; display: inline-flex; width: 1.875rem; height: 1.875rem; align-items: center; justify-content: center; border-radius: 999px; border: 2px solid; transition: transform 0.1s ease; }
  .cssr-ult-ready.is-hold { transform: scale(1.12); }
  .cssr-ult-ready.is-rel { transform: scale(1.15); box-shadow: 0 0 0 2px #fff; }
  .cssr-ult-ready :global(.cssr-ult-ic) { width: 1.125rem; height: 1.125rem; object-fit: contain; pointer-events: none; }
  .cssr-top-key { position: absolute; top: -0.55rem; z-index: 2; border-radius: 2px; border: 1px solid rgba(255,255,255,0.5); background: #14171d; padding: 0 3px; font-size: 8px; line-height: 1.15; font-weight: 800; color: #fff; white-space: nowrap; }
  .cssr-top-key.is-hold { border-color: #fff; background: #ebe028; color: #141413; }
  .cssr-bat { position: relative; display: inline-flex; width: 1.75rem; height: 1.75rem; align-items: center; justify-content: center; border-radius: 999px; border: 1px solid rgba(255,255,255,0.25); background: rgba(27,31,39,0.85); opacity: 0.7; transition: transform 75ms ease; }
  .cssr-bat.is-ready { opacity: 1; border-color: rgba(255,255,255,0.55); }
  .cssr-bat.is-slam { opacity: 1; transform: translateY(2px) scale(0.9); border-width: 2px; box-shadow: 0 0 14px #ebe028; }
  .cssr-bat.is-cast { opacity: 1; transform: scale(1.12); border-width: 2px; box-shadow: 0 0 14px rgba(235,224,40,0.85); }
  .cssr-bat :global(.cssr-bat-ic) { width: 1rem; height: 1rem; object-fit: contain; pointer-events: none; }
  @media (min-width: 640px) { .cssr-bat { width: 2.25rem; height: 2.25rem; } .cssr-bat :global(.cssr-bat-ic) { width: 1.25rem; height: 1.25rem; } }
  .cssr-bat-tag { position: absolute; top: -0.85rem; left: 50%; transform: translateX(-50%); border-radius: 2px; border: 1px solid #fff; background: #ebe028; padding: 1px 4px; font-size: 8px; line-height: 1; font-weight: 900; color: #141413; white-space: nowrap; }
  .cssr-key { position: relative; display: inline-flex; height: 0.875rem; min-width: 0.875rem; align-items: center; justify-content: center; overflow: hidden; margin-top: 2px; border-radius: 2px; border: 1px solid rgba(255,255,255,0.25); background: rgba(18,21,27,0.9); padding: 0 3px; font-size: 8.5px; line-height: 1; font-weight: 800; color: rgba(255,255,255,0.85); }
  .cssr-key.is-lit { transform: scale(1.2); border-color: #fff; background: #ebe028; color: #141413; }
  .cssr-key.is-hold { border-color: #ebe028; background: #1a1d24; color: #fff; }
  .cssr-key-fill { position: absolute; inset-inline: 0; bottom: 0; background: #ebe028; }
  .cssr-key-num { position: relative; z-index: 1; }
  .cssr-key-num.is-dark { color: #141413; }
</style>
