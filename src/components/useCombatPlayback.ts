import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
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
} from "../lib/combat";

export interface CombatPlaybackController {
  isPlayerOpen: boolean;
  setIsPlayerOpen: (open: boolean) => void;
  isPlaying: boolean;
  setIsPlaying: (playing: boolean) => void;
  playTimeSec: number;
  playSpeed: PlaybackSpeed;
  setPlaySpeed: (speed: PlaybackSpeed) => void;
  playLoop: boolean;
  setPlayLoop: Dispatch<SetStateAction<boolean>>;
  followInspect: boolean;
  setFollowInspect: Dispatch<SetStateAction<boolean>>;
  playbackWindow: PlaybackWindow;
  playbackFrame: PlaybackFrameSnapshot;
  isAtPlaybackEnd: boolean;
  activePlayStepIndex: number | null;
  handleSeekTime: (nextTimeSec: number) => void;
  handleRestart: () => void;
  handleTogglePlay: () => void;
  handleStepJump: (delta: -1 | 1) => void;
  syncStepSelection: (nextStepIndex: number | null) => void;
  handleOrbClick: (st: SimulatedTimelineStep, isSelected: boolean) => void;
}

export function useCombatPlayback({
  solution,
  squad,
  mainControlOp,
  enemyId,
  enemyLevel,
  selectedProgramIndex,
  onSelectProgramIndex,
  trackContainerRef,
}: {
  solution: TierSolutionReport | null;
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  enemyId: string;
  enemyLevel: number;
  selectedProgramIndex: number | null;
  onSelectProgramIndex: (idx: number | null) => void;
  trackContainerRef: RefObject<HTMLDivElement | null>;
}): CombatPlaybackController {
  const [isPlayerOpen, setIsPlayerOpen] = useState(false);
  const [isPlaying, setIsPlaying] = useState(false);
  const [playTimeSec, setPlayTimeSec] = useState(0);
  const [playSpeed, setPlaySpeed] = useState<PlaybackSpeed>(1);
  const [playLoop, setPlayLoop] = useState(false);
  const [followInspect, setFollowInspect] = useState(true);
  const playTimeRef = useRef(0);
  playTimeRef.current = playTimeSec;

  const targetMaxHp = useMemo(() => {
    const en =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    const lvIdx = Math.max(
      0,
      Math.min((en?.hpByLevel.length ?? 1) - 1, Math.round(enemyLevel) - 1)
    );
    return en?.hpByLevel[lvIdx] ?? 1_500_000;
  }, [enemyId, enemyLevel]);

  const playbackWindow = useMemo(
    () => resolvePlaybackWindow(solution),
    [solution]
  );

  const playbackFrame = useMemo(
    () =>
      interpolatePlaybackFrame(
        solution,
        playbackWindow,
        squad,
        mainControlOp,
        playTimeSec,
        targetMaxHp
      ),
    [solution, playbackWindow, squad, mainControlOp, playTimeSec, targetMaxHp]
  );

  const postStepPlaybackTime = useCallback(
    (st: SimulatedTimelineStep): number => {
      const targetT = Math.max(st.timeStart, st.timeEnd - 0.02);
      return Math.max(
        playbackWindow.startSec,
        Math.min(playbackWindow.endSec, targetT)
      );
    },
    [playbackWindow.startSec, playbackWindow.endSec]
  );

  const handleRestart = () => {
    playTimeRef.current = playbackWindow.startSec;
    setPlayTimeSec(playbackWindow.startSec);
  };

  const handleSeekTime = (nextTimeSec: number) => {
    const clamped = Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec, nextTimeSec)
    );
    playTimeRef.current = clamped;
    setPlayTimeSec(clamped);
    if (followInspect && playbackWindow.steps.length > 0) {
      let matched = playbackWindow.steps[0];
      for (const st of playbackWindow.steps) {
        if (st.timeStart <= clamped + 1e-5) {
          matched = st;
        } else {
          break;
        }
      }
      prevSelectedRef.current = matched.index;
      onSelectProgramIndex(matched.index);
    }
  };

  const isAtPlaybackEnd =
    playbackWindow.steps.length > 0 &&
    playTimeSec >= playbackWindow.endSec - 0.02;

  useEffect(() => {
    if (playbackWindow.steps.length === 0) {
      setIsPlaying(false);
      setPlayTimeSec(0);
      return;
    }
    setPlayTimeSec((prev) =>
      Math.max(playbackWindow.startSec, Math.min(playbackWindow.endSec, prev))
    );
  }, [
    playbackWindow.steps.length,
    playbackWindow.startSec,
    playbackWindow.endSec,
  ]);

  useEffect(() => {
    if (!isPlaying || playbackWindow.durationSec <= 0.1) return;
    let rafId = 0;
    let lastTs: number | null = null;
    const tick = (ts: number) => {
      if (lastTs == null) lastTs = ts;
      const dtSec = Math.min(0.1, Math.max(0, (ts - lastTs) / 1000));
      lastTs = ts;
      const next = playTimeRef.current + dtSec * playSpeed;
      if (next >= playbackWindow.endSec) {
        if (playLoop) {
          const wrapped =
            playbackWindow.startSec +
            ((next - playbackWindow.startSec) %
              Math.max(0.05, playbackWindow.durationSec));
          playTimeRef.current = wrapped;
          setPlayTimeSec(wrapped);
          rafId = window.requestAnimationFrame(tick);
        } else {
          playTimeRef.current = playbackWindow.endSec;
          setPlayTimeSec(playbackWindow.endSec);
          setIsPlaying(false);
        }
        return;
      }
      playTimeRef.current = next;
      setPlayTimeSec(next);
      rafId = window.requestAnimationFrame(tick);
    };
    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [isPlaying, playSpeed, playLoop, playbackWindow]);

  const activePlayStepIndex = isPlayerOpen
    ? (playbackFrame.activeStep?.programIndex ?? null)
    : null;

  const prevPlayStepRef = useRef<number | null>(activePlayStepIndex);
  useEffect(() => {
    if (prevPlayStepRef.current === activePlayStepIndex) return;
    prevPlayStepRef.current = activePlayStepIndex;
    if (
      !isPlayerOpen ||
      !isPlaying ||
      !followInspect ||
      activePlayStepIndex == null
    ) {
      return;
    }
    onSelectProgramIndex(activePlayStepIndex);
  }, [
    isPlayerOpen,
    isPlaying,
    followInspect,
    activePlayStepIndex,
    onSelectProgramIndex,
  ]);

  const prevSelectedRef = useRef<number | null>(selectedProgramIndex);
  useEffect(() => {
    if (prevSelectedRef.current === selectedProgramIndex) return;
    prevSelectedRef.current = selectedProgramIndex;
    if (!isPlayerOpen || isPlaying || selectedProgramIndex == null) return;
    const inWindow = playbackWindow.steps.find(
      (s) => s.index === selectedProgramIndex
    );
    if (!inWindow) return;
    const targetT = postStepPlaybackTime(inWindow);
    playTimeRef.current = targetT;
    setPlayTimeSec(targetT);
  }, [
    isPlayerOpen,
    isPlaying,
    selectedProgramIndex,
    playbackWindow.steps,
    postStepPlaybackTime,
  ]);

  useEffect(() => {
    if (!isPlayerOpen || activePlayStepIndex == null) return;
    const root = trackContainerRef.current;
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
        left:
          scroller.scrollLeft + (orbRect.right - scrollerRect.right) + pad * 2,
        behavior: "smooth",
      });
    } else if (orbRect.left < scrollerRect.left + pad) {
      scroller.scrollTo({
        left: Math.max(
          0,
          scroller.scrollLeft - (scrollerRect.left - orbRect.left) - pad * 2
        ),
        behavior: "smooth",
      });
    }
  }, [isPlayerOpen, activePlayStepIndex, trackContainerRef]);

  const handleTogglePlay = () => {
    if (!solution) return;
    if (!isPlayerOpen) {
      const selStep =
        selectedProgramIndex != null
          ? playbackWindow.steps.find((s) => s.index === selectedProgramIndex)
          : undefined;
      const startFrom = selStep
        ? Math.max(
            playbackWindow.startSec,
            Math.min(playbackWindow.endSec - 0.05, selStep.timeStart)
          )
        : playbackWindow.startSec;
      playTimeRef.current = startFrom;
      setPlayTimeSec(startFrom);
      setIsPlayerOpen(true);
      setIsPlaying(true);
      return;
    }
    if (isPlaying) {
      setIsPlaying(false);
      return;
    }
    if (isAtPlaybackEnd) {
      playTimeRef.current = playbackWindow.startSec;
      setPlayTimeSec(playbackWindow.startSec);
    }
    setIsPlaying(true);
  };

  const handleStepJump = (delta: -1 | 1) => {
    if (playbackWindow.steps.length === 0) return;
    setIsPlaying(false);
    const curIdx = selectedProgramIndex ?? activePlayStepIndex ?? 0;
    const pos = playbackWindow.steps.findIndex((s) => s.index === curIdx);
    const basePos = pos >= 0 ? pos : 0;
    const targetStep =
      playbackWindow.steps[
        Math.max(0, Math.min(playbackWindow.steps.length - 1, basePos + delta))
      ];
    if (targetStep) {
      const postT = postStepPlaybackTime(targetStep);
      playTimeRef.current = postT;
      setPlayTimeSec(postT);
      onSelectProgramIndex(targetStep.index);
    }
  };

  const syncStepSelection = (nextIdx: number | null) => {
    onSelectProgramIndex(nextIdx);
    if (nextIdx != null && isPlayerOpen && !isPlaying) {
      const st = playbackWindow.steps.find((s) => s.index === nextIdx);
      if (st) {
        const postT = postStepPlaybackTime(st);
        playTimeRef.current = postT;
        setPlayTimeSec(postT);
      }
    }
  };

  const handleOrbClick = (st: SimulatedTimelineStep, isSelected: boolean) => {
    if (isPlaying) {
      playTimeRef.current = st.timeStart;
      setPlayTimeSec(st.timeStart);
      onSelectProgramIndex(st.index);
      return;
    }
    if (isPlayerOpen) {
      const postT = postStepPlaybackTime(st);
      playTimeRef.current = postT;
      setPlayTimeSec(postT);
      onSelectProgramIndex(st.index);
      return;
    }
    onSelectProgramIndex(isSelected ? null : st.index);
  };

  return {
    isPlayerOpen,
    setIsPlayerOpen,
    isPlaying,
    setIsPlaying,
    playTimeSec,
    playSpeed,
    setPlaySpeed,
    playLoop,
    setPlayLoop,
    followInspect,
    setFollowInspect,
    playbackWindow,
    playbackFrame,
    isAtPlaybackEnd,
    activePlayStepIndex,
    handleSeekTime,
    handleRestart,
    handleTogglePlay,
    handleStepJump,
    syncStepSelection,
    handleOrbClick,
  };
}
