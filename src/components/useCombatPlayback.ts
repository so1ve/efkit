import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type Dispatch,
  type RefObject,
  type SetStateAction,
} from "react";
import {
  interpolatePlaybackFrame,
  resolvePlaybackWindow,
  type AxisFilter,
  type OperatorCombatLoadout,
  type PlaybackFrameSnapshot,
  type PlaybackSpeed,
  type PlaybackWindow,
  type SimulatedTimelineStep,
  type SingleModeSimulationResult,
  type StartMode,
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
  handleSyncStagePostStep: (st: SimulatedTimelineStep) => void;
  handlePlayFromStep: (st: SimulatedTimelineStep) => void;
  handleOrbClick: (st: SimulatedTimelineStep, isSelected: boolean) => void;
}

export function useCombatPlayback({
  simResult,
  axisFilter,
  squad,
  startMode,
  mainControlOp,
  selectedStepIndex,
  onSelectStep,
  trackContainerRef,
  onClearInlineInsert,
}: {
  simResult: SingleModeSimulationResult;
  axisFilter: AxisFilter;
  squad: readonly OperatorCombatLoadout[];
  startMode: StartMode;
  mainControlOp: string;
  selectedStepIndex: number | null;
  onSelectStep: (stepIndex: number | null) => void;
  trackContainerRef: RefObject<HTMLDivElement | null>;
  onClearInlineInsert: () => void;
}): CombatPlaybackController {
  const [isPlayerOpen, setIsPlayerOpen] = useState(false);
  const [isPlaying, setIsPlaying] = useState(false);
  const [playTimeSec, setPlayTimeSec] = useState(0);
  const [playSpeed, setPlaySpeed] = useState<PlaybackSpeed>(1);
  const [playLoop, setPlayLoop] = useState(false);
  const [followInspect, setFollowInspect] = useState(true);
  const playTimeRef = useRef(0);
  playTimeRef.current = playTimeSec;

  const playbackWindow = useMemo(
    () => resolvePlaybackWindow(simResult, axisFilter),
    [simResult, axisFilter]
  );

  const playbackFrame = useMemo(
    () =>
      interpolatePlaybackFrame(
        simResult,
        playbackWindow,
        squad,
        startMode,
        mainControlOp,
        playTimeSec
      ),
    [simResult, playbackWindow, squad, startMode, mainControlOp, playTimeSec]
  );

  const postStepPlaybackTime = (st: SimulatedTimelineStep): number => {
    const targetT = Math.max(st.timeStart, st.timeEnd - 0.01);
    return Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec, targetT)
    );
  };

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
      prevSelectedStepRef.current = matched.index;
      onSelectStep(matched.index);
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
    if (!isPlaying || playbackWindow.steps.length === 0) return;
    let rafId = 0;
    let lastTs: number | null = null;
    const tick = (ts: number) => {
      if (lastTs == null) {
        lastTs = ts;
      }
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
    ? (playbackFrame.activeStep?.index ?? null)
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
    onSelectStep(activePlayStepIndex);
  }, [
    isPlayerOpen,
    isPlaying,
    followInspect,
    activePlayStepIndex,
    onSelectStep,
  ]);

  const prevSelectedStepRef = useRef<number | null>(selectedStepIndex);
  useEffect(() => {
    if (prevSelectedStepRef.current === selectedStepIndex) return;
    prevSelectedStepRef.current = selectedStepIndex;
    if (!isPlayerOpen || isPlaying || selectedStepIndex == null) return;
    const inWindow = playbackWindow.steps.find(
      (s) => s.index === selectedStepIndex
    );
    if (!inWindow) return;
    const targetT = Math.max(
      playbackWindow.startSec,
      Math.min(
        playbackWindow.endSec,
        Math.max(inWindow.timeStart, inWindow.timeEnd - 0.01)
      )
    );
    playTimeRef.current = targetT;
    setPlayTimeSec(targetT);
  }, [
    isPlayerOpen,
    isPlaying,
    selectedStepIndex,
    playbackWindow.steps,
    playbackWindow.startSec,
    playbackWindow.endSec,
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

  useEffect(() => {
    if (!isPlayerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.altKey || e.ctrlKey || e.metaKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        tag === "BUTTON"
      ) {
        return;
      }
      e.preventDefault();
      if (isPlaying) {
        setIsPlaying(false);
      } else {
        if (playTimeRef.current >= playbackWindow.endSec - 0.02) {
          playTimeRef.current = playbackWindow.startSec;
          setPlayTimeSec(playbackWindow.startSec);
        }
        setIsPlaying(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isPlayerOpen, isPlaying, playbackWindow.startSec, playbackWindow.endSec]);

  const handleTogglePlay = () => {
    if (playbackWindow.steps.length === 0) return;
    onClearInlineInsert();
    if (!isPlayerOpen) {
      const startFrom =
        selectedStepIndex != null && simResult.steps[selectedStepIndex]
          ? Math.max(
              playbackWindow.startSec,
              Math.min(
                playbackWindow.endSec - 0.05,
                simResult.steps[selectedStepIndex].timeStart
              )
            )
          : playbackWindow.startSec;
      if (selectedStepIndex != null) {
        setFollowInspect(true);
      }
      playTimeRef.current = startFrom;
      setPlayTimeSec(startFrom);
      setIsPlayerOpen(true);
      setIsPlaying(true);
      return;
    }
    if (isPlaying) {
      setIsPlaying(false);
      if (followInspect && playbackFrame.activeStep) {
        onSelectStep(playbackFrame.activeStep.index);
      }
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
    const curGlobalIdx =
      selectedStepIndex ?? playbackFrame.activeStep?.index ?? 0;
    const localPos = playbackWindow.steps.findIndex(
      (s) => s.index === curGlobalIdx
    );
    const basePos = localPos >= 0 ? localPos : 0;
    const targetStep =
      playbackWindow.steps[
        Math.max(0, Math.min(playbackWindow.steps.length - 1, basePos + delta))
      ];
    if (targetStep) {
      const postT = postStepPlaybackTime(targetStep);
      playTimeRef.current = postT;
      setPlayTimeSec(postT);
      onSelectStep(targetStep.index);
    }
  };

  const syncStepSelection = (nextStepIndex: number | null) => {
    onClearInlineInsert();
    onSelectStep(nextStepIndex);
    if (nextStepIndex != null && isPlayerOpen && !isPlaying) {
      const st = simResult.steps[nextStepIndex];
      if (st) {
        const postT = postStepPlaybackTime(st);
        playTimeRef.current = postT;
        setPlayTimeSec(postT);
      }
    }
  };

  const handleSyncStagePostStep = (st: SimulatedTimelineStep) => {
    onClearInlineInsert();
    setIsPlaying(false);
    const postT = postStepPlaybackTime(st);
    playTimeRef.current = postT;
    setPlayTimeSec(postT);
    setIsPlayerOpen(true);
    onSelectStep(st.index);
  };

  const handlePlayFromStep = (st: SimulatedTimelineStep) => {
    onClearInlineInsert();
    const startT = Math.max(
      playbackWindow.startSec,
      Math.min(playbackWindow.endSec - 0.05, st.timeStart)
    );
    playTimeRef.current = startT;
    setPlayTimeSec(startT);
    setFollowInspect(true);
    setIsPlayerOpen(true);
    setIsPlaying(true);
  };

  const handleOrbClick = (st: SimulatedTimelineStep, isSelected: boolean) => {
    onClearInlineInsert();
    if (isPlaying) {
      playTimeRef.current = st.timeStart;
      setPlayTimeSec(st.timeStart);
      onSelectStep(st.index);
      return;
    }
    if (isPlayerOpen) {
      const postT = postStepPlaybackTime(st);
      playTimeRef.current = postT;
      setPlayTimeSec(postT);
      onSelectStep(st.index);
      return;
    }
    onSelectStep(isSelected ? null : st.index);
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
    handleSyncStagePostStep,
    handlePlayFromStep,
    handleOrbClick,
  };
}
