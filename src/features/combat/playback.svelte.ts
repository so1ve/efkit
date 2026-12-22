import {
  COMBAT_CATALOG,
  interpolatePlaybackFrame,
  resolvePlaybackWindow,
  type OperatorCombatLoadout,
  type PlaybackFrameSnapshot,
  type PlaybackSpeed,
  type PlaybackWindow,
  type SimulatedTimelineStep,
  type TierSolutionReport,
} from "#lib/combat";

export interface CombatPlaybackController {
  readonly isPlayerOpen: boolean;
  setIsPlayerOpen: (open: boolean) => void;
  readonly isPlaying: boolean;
  setIsPlaying: (playing: boolean) => void;
  readonly playTimeSec: number;
  readonly playSpeed: PlaybackSpeed;
  setPlaySpeed: (speed: PlaybackSpeed) => void;
  readonly playLoop: boolean;
  setPlayLoop: (loop: boolean) => void;
  readonly followInspect: boolean;
  setFollowInspect: (follow: boolean) => void;
  readonly playbackWindow: PlaybackWindow;
  readonly playbackFrame: PlaybackFrameSnapshot;
  readonly isAtPlaybackEnd: boolean;
  readonly activePlayStepIndex: number | null;
  handleSeekTime: (nextTimeSec: number) => void;
  handleRestart: () => void;
  handleTogglePlay: () => void;
  handleStepJump: (delta: -1 | 1) => void;
  syncStepSelection: (nextStepIndex: number | null) => void;
  handleOrbClick: (st: SimulatedTimelineStep, isSelected: boolean) => void;
  syncFromExternalSelection: (selectedProgramIndex: number | null) => void;
}

export function createCombatPlayback(opts: {
  getSolution: () => TierSolutionReport | null;
  getSquad: () => readonly OperatorCombatLoadout[];
  getMainControlOp: () => string;
  getEnemyId: () => string;
  getEnemyLevel: () => number;
  getSelectedProgramIndex: () => number | null;
  onSelectProgramIndex: (idx: number | null) => void;
  getTrackContainerEl: () => HTMLElement | null;
}): CombatPlaybackController {
  let isPlayerOpen = $state(false);
  let isPlaying = $state(false);
  let playTimeSec = $state(0);
  let playSpeed = $state<PlaybackSpeed>(1);
  let playLoop = $state(false);
  let followInspect = $state(true);

  let rawTime = 0;
  let prevPlayStep: number | null = null;
  let prevSelected: number | null = opts.getSelectedProgramIndex();

  const targetMaxHp = $derived.by(() => {
    const en =
      COMBAT_CATALOG.enemies.find((e) => e.id === opts.getEnemyId()) ??
      COMBAT_CATALOG.enemies[0];
    const lvIdx = Math.max(
      0,
      Math.min((en?.hpByLevel.length ?? 1) - 1, Math.round(opts.getEnemyLevel()) - 1)
    );
    return en?.hpByLevel[lvIdx] ?? 1_500_000;
  });

  const playbackWindow = $derived(resolvePlaybackWindow(opts.getSolution()));

  const playbackFrame = $derived(
    interpolatePlaybackFrame(
      opts.getSolution(),
      playbackWindow,
      opts.getSquad(),
      opts.getMainControlOp(),
      playTimeSec,
      targetMaxHp
    )
  );

  const isAtPlaybackEnd = $derived(
    playbackWindow.steps.length > 0 && playTimeSec >= playbackWindow.endSec - 0.02
  );

  const activePlayStepIndex = $derived(
    isPlayerOpen ? (playbackFrame.activeStep?.programIndex ?? null) : null
  );

  function postStepPlaybackTime(st: SimulatedTimelineStep): number {
    const targetT = Math.max(st.timeStart, st.timeEnd - 0.02);
    return Math.max(playbackWindow.startSec, Math.min(playbackWindow.endSec, targetT));
  }

  $effect(() => {
    if (playbackWindow.steps.length === 0) {
      isPlaying = false;
      rawTime = 0;
      playTimeSec = 0;
      return;
    }
    const clamped = Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec, rawTime)
    );
    if (Math.abs(clamped - rawTime) > 1e-6) {
      rawTime = clamped;
      playTimeSec = clamped;
    }
  });

  $effect(() => {
    if (!isPlaying || playbackWindow.durationSec <= 0.1) return;
    let rafId = 0;
    let lastTs: number | null = null;
    const win = playbackWindow;
    const speed = playSpeed;
    const loop = playLoop;

    const tick = (ts: number) => {
      if (lastTs == null) lastTs = ts;
      const dtSec = Math.min(0.1, Math.max(0, (ts - lastTs) / 1000));
      lastTs = ts;
      const next = rawTime + dtSec * speed;
      if (next >= win.endSec) {
        if (loop) {
          const wrapped =
            win.startSec + ((next - win.startSec) % Math.max(0.05, win.durationSec));
          rawTime = wrapped;
          playTimeSec = wrapped;
          rafId = window.requestAnimationFrame(tick);
        } else {
          rawTime = win.endSec;
          playTimeSec = win.endSec;
          isPlaying = false;
        }
        return;
      }
      rawTime = next;
      playTimeSec = next;
      rafId = window.requestAnimationFrame(tick);
    };
    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  });

  $effect(() => {
    const cur = activePlayStepIndex;
    if (prevPlayStep === cur) return;
    prevPlayStep = cur;
    if (!isPlayerOpen || !isPlaying || !followInspect || cur == null) return;
    opts.onSelectProgramIndex(cur);
  });

  $effect(() => {
    if (!isPlayerOpen || activePlayStepIndex == null) return;
    const root = opts.getTrackContainerEl();
    if (!root) return;
    const orbEl = root.querySelector<HTMLElement>(
      `[data-playback-orb="${activePlayStepIndex}"]`
    );
    const scroller = orbEl?.closest<HTMLElement>("[data-round-scroller]");
    if (!orbEl || !scroller) return;
    const scrollerRect = scroller.getBoundingClientRect();
    const orbRect = orbEl.getBoundingClientRect();
    const pad = 28;
    if (orbRect.right > scrollerRect.right - pad) {
      scroller.scrollTo({
        left: scroller.scrollLeft + (orbRect.right - scrollerRect.right) + pad * 2,
        behavior: "smooth",
      });
    } else if (orbRect.left < scrollerRect.left + pad) {
      scroller.scrollTo({
        left: Math.max(0, scroller.scrollLeft - (scrollerRect.left - orbRect.left) - pad * 2),
        behavior: "smooth",
      });
    }
  });

  function syncFromExternalSelection(selectedIdx: number | null) {
    if (prevSelected === selectedIdx) return;
    prevSelected = selectedIdx;
    if (!isPlayerOpen || isPlaying || selectedIdx == null) return;
    const inWindow = playbackWindow.steps.find((s) => s.index === selectedIdx);
    if (!inWindow) return;
    const targetT = postStepPlaybackTime(inWindow);
    rawTime = targetT;
    playTimeSec = targetT;
  }

  function handleRestart() {
    rawTime = playbackWindow.startSec;
    playTimeSec = playbackWindow.startSec;
  }

  function handleSeekTime(nextTimeSec: number) {
    const clamped = Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec, nextTimeSec)
    );
    rawTime = clamped;
    playTimeSec = clamped;
    if (followInspect && playbackWindow.steps.length > 0) {
      let matched = playbackWindow.steps[0];
      for (const st of playbackWindow.steps) {
        if (st.timeStart <= clamped + 1e-5) matched = st;
        else break;
      }
      prevSelected = matched.index;
      opts.onSelectProgramIndex(matched.index);
    }
  }

  function handleTogglePlay() {
    if (!opts.getSolution()) return;
    if (!isPlayerOpen) {
      const selIdx = opts.getSelectedProgramIndex();
      const selStep =
        selIdx != null ? playbackWindow.steps.find((s) => s.index === selIdx) : undefined;
      const startFrom = selStep
        ? Math.max(
            playbackWindow.startSec,
            Math.min(playbackWindow.endSec - 0.05, selStep.timeStart)
          )
        : playbackWindow.startSec;
      rawTime = startFrom;
      playTimeSec = startFrom;
      isPlayerOpen = true;
      isPlaying = true;
      return;
    }
    if (isPlaying) {
      isPlaying = false;
      return;
    }
    if (isAtPlaybackEnd) {
      rawTime = playbackWindow.startSec;
      playTimeSec = playbackWindow.startSec;
    }
    isPlaying = true;
  }

  function handleStepJump(delta: -1 | 1) {
    if (playbackWindow.steps.length === 0) return;
    isPlaying = false;
    const curIdx = opts.getSelectedProgramIndex() ?? activePlayStepIndex ?? 0;
    const pos = playbackWindow.steps.findIndex((s) => s.index === curIdx);
    const basePos = pos >= 0 ? pos : 0;
    const targetStep =
      playbackWindow.steps[
        Math.max(0, Math.min(playbackWindow.steps.length - 1, basePos + delta))
      ];
    if (targetStep) {
      const postT = postStepPlaybackTime(targetStep);
      rawTime = postT;
      playTimeSec = postT;
      prevSelected = targetStep.index;
      opts.onSelectProgramIndex(targetStep.index);
    }
  }

  function syncStepSelection(nextIdx: number | null) {
    prevSelected = nextIdx;
    opts.onSelectProgramIndex(nextIdx);
    if (nextIdx != null && isPlayerOpen && !isPlaying) {
      const st = playbackWindow.steps.find((s) => s.index === nextIdx);
      if (st) {
        const postT = postStepPlaybackTime(st);
        rawTime = postT;
        playTimeSec = postT;
      }
    }
  }

  function handleOrbClick(st: SimulatedTimelineStep, isSelected: boolean) {
    if (isPlaying) {
      rawTime = st.timeStart;
      playTimeSec = st.timeStart;
      prevSelected = st.index;
      opts.onSelectProgramIndex(st.index);
      return;
    }
    if (isPlayerOpen) {
      const postT = postStepPlaybackTime(st);
      rawTime = postT;
      playTimeSec = postT;
      prevSelected = st.index;
      opts.onSelectProgramIndex(st.index);
      return;
    }
    opts.onSelectProgramIndex(isSelected ? null : st.index);
  }

  return {
    get isPlayerOpen() {
      return isPlayerOpen;
    },
    setIsPlayerOpen(open) {
      isPlayerOpen = open;
    },
    get isPlaying() {
      return isPlaying;
    },
    setIsPlaying(playing) {
      isPlaying = playing;
    },
    get playTimeSec() {
      return playTimeSec;
    },
    get playSpeed() {
      return playSpeed;
    },
    setPlaySpeed(speed) {
      playSpeed = speed;
    },
    get playLoop() {
      return playLoop;
    },
    setPlayLoop(loop) {
      playLoop = loop;
    },
    get followInspect() {
      return followInspect;
    },
    setFollowInspect(follow) {
      followInspect = follow;
    },
    get playbackWindow() {
      return playbackWindow;
    },
    get playbackFrame() {
      return playbackFrame;
    },
    get isAtPlaybackEnd() {
      return isAtPlaybackEnd;
    },
    get activePlayStepIndex() {
      return activePlayStepIndex;
    },
    handleSeekTime,
    handleRestart,
    handleTogglePlay,
    handleStepJump,
    syncStepSelection,
    handleOrbClick,
    syncFromExternalSelection,
  };
}
