import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
import type { OperatorCombatLoadout } from "#lib/domains/combat/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import {
  interpolatePlaybackFrame,
  type PlaybackFrameSnapshot,
} from "#lib/domains/combat/playback/interpolator";
import {
  buildPlaybackWindow,
  PLAYBACK_SPEED_OPTIONS,
  type PlaybackSpeed,
  type PlaybackWindow,
} from "#lib/domains/combat/playback/window";
import { AnimationFrames } from "runed";
import { clamp } from "#lib/utils/math";

export { PLAYBACK_SPEED_OPTIONS };

export interface CombatPlaybackController {
  readonly isPlaying: boolean;
  readonly playTimeSec: number;
  readonly playSpeed: PlaybackSpeed;
  readonly playLoop: boolean;
  readonly followInspect: boolean;
  readonly playbackWindow: PlaybackWindow;
  readonly playbackFrame: PlaybackFrameSnapshot;
  readonly isAtEnd: boolean;
  readonly activePlayStepIndex: number | null;
  setPlaySpeed: (speed: PlaybackSpeed) => void;
  setPlayLoop: (loop: boolean) => void;
  setFollowInspect: (follow: boolean) => void;
  openFromStep: (stepIndex: number | null) => void;
  stop: () => void;
  seekTime: (nextTimeSec: number) => void;
  restart: () => void;
  togglePlay: () => void;
  stepJump: (delta: -1 | 1) => void;
}

export function createCombatPlayback(opts: {
  getSolution: () => TierSolutionReport | null;
  getSquad: () => readonly OperatorCombatLoadout[];
  getMainControlOperatorId: () => OperatorId;
  getEnemyId: () => string;
  getEnemyLevel: () => number;
  getSelectedStepIndex: () => number | null;
  onSelectStepIndex: (idx: number | null) => void;
}): CombatPlaybackController {
  let isPlaying = $state(false);
  let playTimeSec = $state(0);
  let playSpeed = $state<PlaybackSpeed>(1);
  let playLoop = $state(false);
  let followInspect = $state(true);

  let rawTime = 0;
  let prevActiveStep: number | null = null;

  const targetMaxHp = $derived.by(() => {
    if (!isCombatCatalogLoaded()) return 1_500_000;
    const enemies = getCombatCatalog().enemies;
    const en = enemies.find((e) => e.id === opts.getEnemyId()) ?? enemies[0];
    if (!en || en.hpByLevel.length === 0) return 1_500_000;
    const lvIdx = clamp(Math.round(opts.getEnemyLevel()) - 1, 0, en.hpByLevel.length - 1);
    return en.hpByLevel[lvIdx] ?? 1_500_000;
  });

  const playbackWindow = $derived(
    buildPlaybackWindow(opts.getSolution(), opts.getSquad()),
  );

  const playbackFrame = $derived(
    interpolatePlaybackFrame(
      opts.getSolution(),
      playbackWindow,
      opts.getSquad(),
      opts.getMainControlOperatorId(),
      playTimeSec,
      targetMaxHp,
    ),
  );

  const isAtEnd = $derived(
    playbackWindow.steps.length > 0 && playTimeSec >= playbackWindow.endSec - 0.02,
  );

  const activePlayStepIndex = $derived(playbackFrame.activeStep?.programIndex ?? null);

  function setTime(t: number) {
    const clamped = clamp(t, playbackWindow.startSec, playbackWindow.endSec);
    rawTime = clamped;
    playTimeSec = clamped;
  }

  $effect(() => {
    if (playbackWindow.steps.length === 0) {
      isPlaying = false;
      rawTime = 0;
      playTimeSec = 0;
      return;
    }
    const clamped = clamp(rawTime, playbackWindow.startSec, playbackWindow.endSec);
    if (Math.abs(clamped - rawTime) > 1e-6) {
      rawTime = clamped;
      playTimeSec = clamped;
    }
  });

  let lastFrameTs: number | null = null;

  const frames = new AnimationFrames(
    ({ timestamp }) => {
      const win = playbackWindow;
      if (win.durationSec <= 0.1) {
        isPlaying = false;
        return;
      }
      if (lastFrameTs == null) {
        lastFrameTs = timestamp;
        return;
      }
      const dtSec = clamp((timestamp - lastFrameTs) / 1000, 0, 0.1);
      lastFrameTs = timestamp;
      const next = rawTime + dtSec * playSpeed;
      if (next >= win.endSec) {
        if (playLoop) {
          const wrapped =
            win.startSec + ((next - win.startSec) % Math.max(0.05, win.durationSec));
          rawTime = wrapped;
          playTimeSec = wrapped;
        } else {
          rawTime = win.endSec;
          playTimeSec = win.endSec;
          isPlaying = false;
        }
        return;
      }
      rawTime = next;
      playTimeSec = next;
    },
    { immediate: false },
  );

  $effect(() => {
    if (isPlaying && playbackWindow.durationSec > 0.1) {
      lastFrameTs = null;
      frames.start();
      return () => {
        frames.stop();
        lastFrameTs = null;
      };
    }
    frames.stop();
    lastFrameTs = null;
  });

  $effect(() => {
    const cur = activePlayStepIndex;
    if (prevActiveStep === cur) return;
    prevActiveStep = cur;
    if (!isPlaying || !followInspect || cur == null) return;
    opts.onSelectStepIndex(cur);
  });

  function openFromStep(stepIndex: number | null) {
    if (!opts.getSolution()) return;
    const step =
      stepIndex != null
        ? playbackWindow.steps.find((s) => s.programIndex === stepIndex)
        : undefined;
    const startFrom = step
      ? clamp(step.timeStart, playbackWindow.startSec, Math.max(playbackWindow.startSec, playbackWindow.endSec - 0.05))
      : playbackWindow.startSec;
    setTime(startFrom);
    isPlaying = true;
  }

  function stop() {
    isPlaying = false;
  }

  function seekTime(nextTimeSec: number) {
    setTime(nextTimeSec);
    if (followInspect && playbackWindow.steps.length > 0) {
      let matched = playbackWindow.steps[0]!;
      for (const st of playbackWindow.steps) {
        if (st.timeStart <= rawTime + 1e-5) matched = st;
        else break;
      }
      prevActiveStep = matched.programIndex;
      opts.onSelectStepIndex(matched.programIndex);
    }
  }

  function restart() {
    setTime(playbackWindow.startSec);
  }

  function togglePlay() {
    if (!opts.getSolution()) return;
    if (isPlaying) {
      isPlaying = false;
      return;
    }
    if (isAtEnd) {
      setTime(playbackWindow.startSec);
    }
    isPlaying = true;
  }

  function stepJump(delta: -1 | 1) {
    if (playbackWindow.steps.length === 0) return;
    isPlaying = false;
    const curIdx = opts.getSelectedStepIndex() ?? activePlayStepIndex ?? 0;
    const pos = playbackWindow.steps.findIndex((s) => s.programIndex === curIdx);
    const basePos = pos >= 0 ? pos : 0;
    const targetStep =
      playbackWindow.steps[clamp(basePos + delta, 0, playbackWindow.steps.length - 1)];
    if (!targetStep) return;
    const targetT = Math.max(targetStep.timeStart, targetStep.timeEnd - 0.02);
    setTime(targetT);
    prevActiveStep = targetStep.programIndex;
    opts.onSelectStepIndex(targetStep.programIndex);
  }

  return {
    get isPlaying() { return isPlaying; },
    get playTimeSec() { return playTimeSec; },
    get playSpeed() { return playSpeed; },
    get playLoop() { return playLoop; },
    get followInspect() { return followInspect; },
    get playbackWindow() { return playbackWindow; },
    get playbackFrame() { return playbackFrame; },
    get isAtEnd() { return isAtEnd; },
    get activePlayStepIndex() { return activePlayStepIndex; },
    setPlaySpeed(speed) { playSpeed = speed; },
    setPlayLoop(loop) { playLoop = loop; },
    setFollowInspect(follow) { followInspect = follow; },
    openFromStep,
    stop,
    seekTime,
    restart,
    togglePlay,
    stepJump,
  };
}
