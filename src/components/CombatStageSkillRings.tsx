import {
  getCombatOperator,
  OPERATOR_ID,
  resolveOperatorId,
  ELEM_PALETTES,
  resolveStepSkillIcon,
  type JueP2HudState,
  type OperatorCombatLoadout,
  type PlaybackFrameSnapshot,
  type StepHudSnapshot,
} from "../lib/combat";
import { describeArcPath } from "./CombatStageBossHud";

const OVERRIDE_MIN_SP: Record<string, number> = {
  姿态中止: 0,
  头槌反击: 0,
  收笔: 0,
  起墨: 14.5,
  追形: 49.5,
  开天: 49.5,
  区域肃清: 49.5,
};

function resolveMinSpRequired(
  operatorName: string,
  overrideLabel: string | undefined
): number {
  if (overrideLabel !== undefined && overrideLabel in OVERRIDE_MIN_SP) {
    return OVERRIDE_MIN_SP[overrideLabel];
  }
  return resolveOperatorId(operatorName) === OPERATOR_ID.liino && !overrideLabel ? 24.5 : 99.5;
}

const MINI_ULT_R = 8;
const MINI_ULT_CIRC = 2 * Math.PI * MINI_ULT_R;

type ActiveUltDuration = StepHudSnapshot["activeUltDurations"][string];
type BattleSkillOverride = StepHudSnapshot["battleSkillOverride"][string];

function OperatorUltimateRing({
  operatorName,
  slotNum,
  elemCol,
  ultIcon,
  ultPct,
  isUltReady,
  isCastingUlt,
  isHoldingUltKey,
  isReleasingUlt,
  ultHoldProgress,
  stepProgress,
  jueP2State,
  activeUltDur,
}: {
  operatorName: string;
  slotNum: number;
  elemCol: string;
  ultIcon: string;
  ultPct: number;
  isUltReady: boolean;
  isCastingUlt: boolean;
  isHoldingUltKey: boolean;
  isReleasingUlt: boolean;
  ultHoldProgress: number;
  stepProgress: number;
  jueP2State: JueP2HudState | undefined;
  activeUltDur: ActiveUltDuration | undefined;
}) {
  if (jueP2State) {
    if (jueP2State.p2Ready) {
      /* 诀 二段大招 100% 绿色满能 + 外层白色圈转动提示窗口期 */
      return (
        <div
          data-testid="jue-p2-ready-ring"
          title={`诀 破晦诀明已解锁 (${jueP2State.windowRemainSec.toFixed(1)}s 窗口)`}
          className="relative inline-flex h-8.5 w-8.5 items-center justify-center"
        >
          <svg
            viewBox="0 0 38 38"
            className="pointer-events-none absolute -inset-0.5 h-[38px] w-[38px] overflow-visible"
            aria-hidden="true"
          >
            <circle
              cx="19"
              cy="19"
              r="13.5"
              fill="rgba(26, 48, 16, 0.94)"
              stroke="#8ce029"
              strokeWidth="2.6"
              style={{ filter: "drop-shadow(0 0 6px #8ce029)" }}
            />
            <circle
              cx="19"
              cy="19"
              r="17"
              fill="none"
              stroke="rgba(255, 255, 255, 0.28)"
              strokeWidth="1.6"
            />
            <circle
              cx="19"
              cy="19"
              r="17"
              fill="none"
              stroke="#ffffff"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeDasharray={2 * Math.PI * 17}
              strokeDashoffset={
                2 *
                Math.PI *
                17 *
                (1 -
                  Math.max(
                    0.08,
                    jueP2State.windowRemainSec / jueP2State.windowTotalSec
                  ))
              }
              transform="rotate(-90 19 19)"
            />
          </svg>
          <svg
            viewBox="0 0 38 38"
            className="pointer-events-none absolute -inset-0.5 h-[38px] w-[38px] animate-spin overflow-visible [animation-duration:2.1s] motion-reduce:animate-none"
            aria-hidden="true"
          >
            <path
              d={describeArcPath(19, 19, 17, 0, 96)}
              fill="none"
              stroke="#ffffff"
              strokeWidth="2.8"
              strokeLinecap="round"
              style={{ filter: "drop-shadow(0 0 4px #ffffff)" }}
            />
          </svg>

          <img
            src={ultIcon}
            alt="破晦诀明"
            className="relative z-[1] h-5 w-5 object-contain"
            draggable={false}
          />
          <span className="absolute -top-2 z-[2] inline-flex h-3 min-w-3 items-center justify-center rounded-[2px] border border-white/60 bg-[#14171d]/95 px-0.5 font-display-num text-[8px] leading-none font-extrabold text-white">
            {slotNum}
          </span>
        </div>
      );
    }

    /* 诀 一段破晦阵期间：0/2 (0%) -> 第1套重击命中直接跳 50% 半圈鲜绿充能 */
    return (
      <div
        data-testid="jue-p2-half-ring"
        title={`诀 破晦阵集束打击 ${jueP2State.clusterHits}/2 (${jueP2State.clusterHits * 50}%)`}
        className="relative inline-flex h-7 w-7 items-center justify-center"
      >
        <svg
          viewBox="0 0 30 30"
          className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
          aria-hidden="true"
        >
          <circle
            cx="15"
            cy="15"
            r="11"
            fill="rgba(18, 24, 19, 0.9)"
            stroke="rgba(140, 224, 41, 0.25)"
            strokeWidth="2.4"
          />
          {jueP2State.clusterHits >= 1 && (
            <path
              d={describeArcPath(15, 15, 11, 0, 180)}
              fill="none"
              stroke="#8ce029"
              strokeWidth="2.8"
              strokeLinecap="round"
              style={{ filter: "drop-shadow(0 0 4px #8ce029)" }}
            />
          )}
          <circle
            cx="15"
            cy="15"
            r="13.8"
            fill="none"
            stroke="rgba(255, 255, 255, 0.5)"
            strokeWidth="1.3"
            strokeDasharray={2 * Math.PI * 13.8}
            strokeDashoffset={
              2 *
              Math.PI *
              13.8 *
              (1 - jueP2State.windowRemainSec / jueP2State.windowTotalSec)
            }
            transform="rotate(-90 15 15)"
          />
        </svg>
        <img
          src={ultIcon}
          alt=""
          className="h-4 w-4 object-contain opacity-45"
          draggable={false}
        />
        {jueP2State.clusterHits === 1 && (
          <span className="relative z-[1] font-display-num text-[8px] font-extrabold text-[#a3e635] drop-shadow-[0_1px_1px_rgba(0,0,0,0.95)]">
            50%
          </span>
        )}
      </div>
    );
  }

  if (isUltReady) {
    /* Normal 100% Ready OR Long-Press Holding / Unleashing Ultimate */
    return (
      <div
        title={`${operatorName} 终结技 (长按${slotNum})`}
        style={{
          borderColor: isHoldingUltKey ? "#ebe028" : elemCol,
          boxShadow: isCastingUlt
            ? `0 0 12px ${isHoldingUltKey ? "#ebe028" : elemCol}`
            : `0 0 8px ${elemCol}88`,
          background: `radial-gradient(circle at 50% 65%, ${elemCol}b5 0%, rgba(22,26,33,0.95) 78%)`,
        }}
        className={`relative inline-flex h-7.5 w-7.5 items-center justify-center rounded-full border-2 transition-transform ${
          isHoldingUltKey
            ? "scale-112"
            : isReleasingUlt
              ? "scale-115 ring-2 ring-white"
              : ""
        }`}
      >
        {isHoldingUltKey && (
          <svg
            viewBox="0 0 36 36"
            className="pointer-events-none absolute -inset-1 h-[36px] w-[36px] -rotate-90 overflow-visible"
            aria-hidden="true"
          >
            <circle
              cx="18"
              cy="18"
              r="16.2"
              fill="none"
              stroke="#ffffff"
              strokeWidth="2.8"
              strokeLinecap="round"
              strokeDasharray={2 * Math.PI * 16.2}
              strokeDashoffset={2 * Math.PI * 16.2 * (1 - ultHoldProgress)}
            />
          </svg>
        )}

        {isReleasingUlt && stepProgress < 0.65 && (
          <span
            aria-hidden="true"
            style={{ borderColor: elemCol }}
            className="pointer-events-none absolute -inset-1 animate-ping rounded-full border-2 opacity-80"
          />
        )}

        <img
          src={ultIcon}
          alt=""
          className="h-4.5 w-4.5 object-contain"
          draggable={false}
        />

        <span
          className={`absolute -top-2.5 inline-flex h-3.5 min-w-3.5 items-center justify-center rounded-[2px] border px-0.5 font-display-num text-[8px] leading-none font-extrabold whitespace-nowrap ${
            isHoldingUltKey
              ? "border-white bg-[#ebe028] text-[#141413]"
              : "border-white/45 bg-[#14171d]/95 text-white"
          }`}
        >
          {isHoldingUltKey ? `长按${slotNum}` : slotNum}
        </span>
      </div>
    );
  }

  if (activeUltDur) {
    /* Active Ultimate Duration Countdown Ring */
    return (
      <div
        title={`${operatorName} ${activeUltDur.label} 持续剩余 ${activeUltDur.remainSec.toFixed(1)}s`}
        className="relative inline-flex h-7 w-7 items-center justify-center"
      >
        <svg
          viewBox="0 0 28 28"
          className="pointer-events-none absolute inset-0 h-full w-full -rotate-90 overflow-visible"
          aria-hidden="true"
        >
          <circle
            cx="14"
            cy="14"
            r="11.5"
            fill="rgba(20, 24, 31, 0.9)"
            stroke="rgba(255, 255, 255, 0.2)"
            strokeWidth="2"
          />
          <circle
            cx="14"
            cy="14"
            r="11.5"
            fill="none"
            stroke={elemCol}
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeDasharray={2 * Math.PI * 11.5}
            strokeDashoffset={
              2 *
              Math.PI *
              11.5 *
              (1 -
                Math.max(
                  0,
                  Math.min(1, activeUltDur.remainSec / activeUltDur.totalSec)
                ))
            }
            style={{ filter: `drop-shadow(0 0 4px ${elemCol})` }}
          />
        </svg>
        <img
          src={ultIcon}
          alt=""
          className="h-4 w-4 object-contain opacity-80"
          draggable={false}
        />
        <span className="absolute -bottom-1 rounded-[2px] bg-[#0e1015]/95 px-0.5 font-display-num text-[7.5px] leading-none font-extrabold tabular-nums text-white ring-1 ring-white/25">
          {Math.ceil(activeUltDur.remainSec)}s
        </span>
      </div>
    );
  }

  /* Standard <100% Ultimate Charge Arc */
  return (
    <div
      title={`${operatorName} 终结技能量 ${Math.round(ultPct)}%`}
      className="relative inline-flex h-5 w-5 items-center justify-center"
    >
      <svg
        viewBox="0 0 20 20"
        className="h-full w-full -rotate-90"
        aria-hidden="true"
      >
        <circle
          cx="10"
          cy="10"
          r={MINI_ULT_R}
          fill="rgba(18, 21, 27, 0.85)"
          stroke="rgba(255, 255, 255, 0.2)"
          strokeWidth="2.1"
        />
        {ultPct > 0.5 && (
          <circle
            cx="10"
            cy="10"
            r={MINI_ULT_R}
            fill="none"
            stroke={elemCol}
            strokeWidth="2.3"
            strokeLinecap="round"
            strokeDasharray={MINI_ULT_CIRC}
            strokeDashoffset={MINI_ULT_CIRC * (1 - ultPct / 100)}
          />
        )}
      </svg>
    </div>
  );
}

function OperatorBattleSkillButton({
  operatorName,
  elemCol,
  battleIcon,
  battleOverride,
  isCastingBattle,
  canCastBattle,
  stepProgress,
}: {
  operatorName: string;
  elemCol: string;
  battleIcon: string;
  battleOverride: BattleSkillOverride | undefined;
  isCastingBattle: boolean;
  canCastBattle: boolean;
  stepProgress: number;
}) {
  return (
    <div
      title={
        battleOverride
          ? `${operatorName} ${battleOverride.label}`
          : `${operatorName} 战技`
      }
      style={
        isCastingBattle
          ? {
              background:
                stepProgress < 0.25
                  ? `radial-gradient(circle, #ebe028 0%, ${elemCol} 90%)`
                  : `linear-gradient(180deg, rgba(37,54,82,0.96) 25%, ${elemCol}cc 100%)`,
              borderColor: "#ebe028",
            }
          : canCastBattle
            ? {
                background: `linear-gradient(180deg, rgba(31,36,45,0.92) 45%, ${elemCol}8a 100%)`,
                borderColor: battleOverride?.highlight ? elemCol : undefined,
              }
            : undefined
      }
      className={`relative inline-flex h-7 w-7 items-center justify-center rounded-full border transition-transform duration-75 sm:h-9 sm:w-9 ${
        isCastingBattle
          ? stepProgress < 0.25
            ? "translate-y-0.5 scale-90 border-2 ring-2 ring-white shadow-[0_0_14px_#ebe028]"
            : "scale-112 border-2 ring-2 ring-[#ebe028] shadow-[0_0_14px_rgba(235,224,40,0.85)]"
          : battleOverride?.highlight
            ? "border-2 shadow-[0_0_8px_rgba(255,255,255,0.22)]"
            : canCastBattle
              ? "border-white/55"
              : "border-white/25 bg-[#1b1f27]/85 opacity-70"
      }`}
    >
      {isCastingBattle && (
        <>
          <span
            aria-hidden="true"
            className="pointer-events-none absolute -top-3.5 left-1/2 z-20 -translate-x-1/2 rounded-[2px] border border-white bg-[#ebe028] px-1 py-[0.5px] text-[8px] leading-none font-black whitespace-nowrap text-[#141413] shadow-sm"
          >
            战技
          </span>
          {stepProgress < 0.65 && (
            <span
              aria-hidden="true"
              style={{ borderColor: "#ebe028" }}
              className="pointer-events-none absolute -inset-1.5 animate-ping rounded-full border-2 opacity-85"
            />
          )}
          <svg
            viewBox="0 0 38 38"
            className="pointer-events-none absolute -inset-0.5 h-full w-full -rotate-90 overflow-visible"
            aria-hidden="true"
          >
            <circle
              cx="19"
              cy="19"
              r="17.5"
              fill="none"
              stroke="#ebe028"
              strokeWidth="2.8"
              strokeLinecap="round"
              strokeDasharray={2 * Math.PI * 17.5}
              strokeDashoffset={2 * Math.PI * 17.5 * (1 - stepProgress)}
            />
          </svg>
        </>
      )}

      <img
        src={battleIcon}
        alt=""
        className={`h-4 w-4 object-contain sm:h-5 sm:w-5 ${
          isCastingBattle && stepProgress < 0.25 ? "brightness-125" : ""
        }`}
        draggable={false}
      />
    </div>
  );
}

export function CombatStageSkillRings({
  squad,
  frame,
}: {
  squad: readonly OperatorCombatLoadout[];
  frame: PlaybackFrameSnapshot;
}) {
  const activeStep = frame.activeStep;

  return (
    <div
      data-testid="official-skill-rings-hud"
      className="flex shrink-0 items-end gap-1 sm:gap-2"
    >
      {squad.map((slot, sIdx) => {
        const nm = slot.operatorName;
        const slotNum = sIdx + 1;
        const opMeta = getCombatOperator(slot.operatorId || nm);
        const elemCol = ELEM_PALETTES[opMeta?.element ?? "Physical"].mid;
        const ultPct = Math.max(
          0,
          Math.min(100, frame.liveUltPctByOp[nm] ?? 0)
        );
        const isActing =
          activeStep != null &&
          activeStep.kind !== "wait_sp" &&
          activeStep.operatorName === nm;
        const isCastingUlt =
          isActing &&
          (activeStep.kind === "ultimate_skill" ||
            activeStep.kind === "ultimate_p2");
        const isHoldingUltKey =
          isCastingUlt &&
          activeStep.kind === "ultimate_skill" &&
          frame.ultHoldProgress > 0;
        const isReleasingUlt = isCastingUlt && !isHoldingUltKey;
        const isCastingBattle =
          isActing &&
          (activeStep.kind === "battle_skill" ||
            activeStep.kind === "stance_cancel" ||
            activeStep.kind === "liino_toggle");

        const jueP2State =
          (slot.operatorId || resolveOperatorId(nm)) === OPERATOR_ID.arcane &&
          frame.liveHud.jueP2?.active &&
          !isCastingUlt
            ? frame.liveHud.jueP2
            : undefined;
        const activeUltDur = !isCastingUlt
          ? frame.liveHud.activeUltDurations[nm]
          : undefined;
        const battleOverride = frame.liveHud.battleSkillOverride[nm];

        const isUltReady = ultPct >= 99.9 || isCastingUlt;
        const canCastBattle =
          frame.liveSp >= resolveMinSpRequired(nm, battleOverride?.label);

        const battleIcon =
          battleOverride?.icon ??
          resolveStepSkillIcon(
            nm,
            isCastingBattle && activeStep ? activeStep.kind : "battle_skill",
            isCastingBattle ? activeStep?.actionLabel : undefined
          );
        const ultIcon = resolveStepSkillIcon(
          nm,
          (activeStep?.kind === "ultimate_p2" && isActing) || jueP2State
            ? "ultimate_p2"
            : "ultimate_skill"
        );

        return (
          <div
            key={`hud-btn-col-${nm}-${sIdx}`}
            className="flex flex-col items-center"
          >
            <div className="mb-0.5 flex h-7.5 items-end justify-center sm:h-9">
              <OperatorUltimateRing
                operatorName={nm}
                slotNum={slotNum}
                elemCol={elemCol}
                ultIcon={ultIcon}
                ultPct={ultPct}
                isUltReady={isUltReady}
                isCastingUlt={isCastingUlt}
                isHoldingUltKey={isHoldingUltKey}
                isReleasingUlt={isReleasingUlt}
                ultHoldProgress={frame.ultHoldProgress}
                stepProgress={frame.stepProgress}
                jueP2State={jueP2State}
                activeUltDur={activeUltDur}
              />
            </div>

            <OperatorBattleSkillButton
              operatorName={nm}
              elemCol={elemCol}
              battleIcon={battleIcon}
              battleOverride={battleOverride}
              isCastingBattle={isCastingBattle}
              canCastBattle={canCastBattle}
              stepProgress={frame.stepProgress}
            />

            <span
              className={`relative mt-0.5 inline-flex h-3.5 min-w-3.5 items-center justify-center overflow-hidden rounded-[2px] border px-1 font-display-num text-[8.5px] leading-none font-extrabold transition-transform ${
                isCastingBattle || isReleasingUlt
                  ? "scale-120 border-white bg-[#ebe028] text-[#141413] ring-1 ring-white"
                  : isHoldingUltKey
                    ? "border-[#ebe028] bg-[#1a1d24] text-white"
                    : "border-white/25 bg-[#12151b]/90 text-white/85"
              }`}
            >
              {isHoldingUltKey && (
                <span
                  aria-hidden="true"
                  style={{
                    height: `${Math.round(frame.ultHoldProgress * 100)}%`,
                  }}
                  className="pointer-events-none absolute inset-x-0 bottom-0 bg-[#ebe028]"
                />
              )}
              <span
                className={`relative z-[1] ${
                  isHoldingUltKey && frame.ultHoldProgress > 0.55
                    ? "text-[#141413]"
                    : ""
                }`}
              >
                {slotNum}
              </span>
            </span>
          </div>
        );
      })}
    </div>
  );
}
