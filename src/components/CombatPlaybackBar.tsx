import { useEffect, useRef } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Eye,
  Pause,
  Play,
  Repeat,
  RotateCcw,
  X,
} from "lucide-react";
import {
  PLAYBACK_SPEED_OPTIONS,
  type KeyTokenCategory,
  type OperatorCombatLoadout,
  type PlaybackFrameSnapshot,
  type PlaybackSpeed,
  type PlaybackWindow,
} from "../lib/combat";
import { CombatStageCanvas } from "./CombatStageCanvas";
import { OperatorAvatar } from "./OperatorAvatar";

function keycapClass(cat: KeyTokenCategory, isLatest: boolean): string {
  const latestRing = isLatest
    ? "scale-108 ring-2 ring-[var(--accent-bright)] font-extrabold"
    : "opacity-88";
  switch (cat) {
    case "combo":
      return `border-[#15533b] bg-[#1e7151] text-white ${latestRing}`;
    case "ult":
      return `border-[var(--accent)] bg-[#23201b] text-[var(--accent-bright)] ${latestRing}`;
    case "skill":
      return `border-[#1d436b] bg-[#29598a] text-white ${latestRing}`;
    case "heavy":
      return `border-[var(--ink)] bg-[var(--accent-bright)] text-[var(--accent-ink)] ${latestRing}`;
    case "attack":
      return `border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink)] ${latestRing}`;
    case "move":
      return `border-[#743613] bg-[#9b4b1d] text-white ${latestRing}`;
    case "wait":
      return `border-dashed border-[var(--border-strong)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] ${latestRing}`;
  }
}

export function CombatPlaybackHud({
  squad,
  mainControlOp,
  enemyId,
  enemyName,
  enemyLevel,
  playbackWindow,
  frame,
  isPlaying,
  isAtEnd,
  speed,
  loop,
  followInspect,
  isInspectingActiveStep,
  onTogglePlay,
  onRestart,
  onStepPrev,
  onStepNext,
  onSeekTime,
  onChangeSpeed,
  onToggleLoop,
  onToggleFollowInspect,
  onInspectActiveStep,
  onClose,
}: {
  squad: readonly OperatorCombatLoadout[];
  mainControlOp: string;
  enemyId: string;
  enemyName: string;
  enemyLevel: number;
  playbackWindow: PlaybackWindow;
  frame: PlaybackFrameSnapshot;
  isPlaying: boolean;
  isAtEnd: boolean;
  speed: PlaybackSpeed;
  loop: boolean;
  followInspect: boolean;
  isInspectingActiveStep: boolean;
  onTogglePlay: () => void;
  onRestart: () => void;
  onStepPrev: () => void;
  onStepNext: () => void;
  onSeekTime: (nextTimeSec: number) => void;
  onChangeSpeed: (next: PlaybackSpeed) => void;
  onToggleLoop: () => void;
  onToggleFollowInspect: () => void;
  onInspectActiveStep: () => void;
  onClose: () => void;
}) {
  const scrubRef = useRef<HTMLDivElement>(null);
  const keyStripRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);

  const latestKeyId =
    frame.recentKeys.length > 0
      ? frame.recentKeys[frame.recentKeys.length - 1].id
      : "";
  useEffect(() => {
    const el = keyStripRef.current;
    if (el) {
      el.scrollLeft = el.scrollWidth;
    }
  }, [latestKeyId]);

  const seekFromClientX = (clientX: number) => {
    const el = scrubRef.current;
    if (!el || playbackWindow.durationSec <= 0) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    onSeekTime(playbackWindow.startSec + ratio * playbackWindow.durationSec);
  };

  const activeStep = frame.activeStep;
  const compactRecentKeys = frame.recentKeys.slice(-11);

  return (
    <div
      data-testid="combat-playback-hud"
      className="mx-auto mt-2 w-full max-w-[804px] space-y-1.5 rounded-md border border-[var(--accent)]/65 bg-[var(--surface-subtle)]/80 p-2"
    >
      {/* Compact Centered Transport + Inline Recent Keys Bar (max-w-[780px] mx-auto so eyes never scan across 1300px) */}
      <div className="mx-auto flex w-full max-w-[780px] flex-col gap-1.5">
        <div className="flex flex-wrap items-center justify-between gap-1.5 sm:gap-2">
          {/* Interactive Scrubber Track (Full-Width Top Row on Mobile; Center Flex-1 on Desktop) */}
          <div className="order-1 flex w-full items-center gap-2 sm:order-2 sm:w-auto sm:min-w-[160px] sm:flex-1">
            <div
              ref={scrubRef}
              role="slider"
              tabIndex={0}
              aria-label="排轴播放时间进度"
              aria-valuemin={Number(playbackWindow.startSec.toFixed(1))}
              aria-valuemax={Number(playbackWindow.endSec.toFixed(1))}
              aria-valuenow={Number(frame.timeSec.toFixed(1))}
              onPointerDown={(e) => {
                draggingRef.current = true;
                e.currentTarget.setPointerCapture(e.pointerId);
                seekFromClientX(e.clientX);
              }}
              onPointerMove={(e) => {
                if (!draggingRef.current) return;
                seekFromClientX(e.clientX);
              }}
              onPointerUp={(e) => {
                if (!draggingRef.current) return;
                draggingRef.current = false;
                if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                  e.currentTarget.releasePointerCapture(e.pointerId);
                }
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  onSeekTime(
                    Math.max(playbackWindow.startSec, frame.timeSec - 1.0)
                  );
                } else if (e.key === "ArrowRight") {
                  e.preventDefault();
                  onSeekTime(
                    Math.min(playbackWindow.endSec, frame.timeSec + 1.0)
                  );
                } else if (e.key === " ") {
                  e.preventDefault();
                  onTogglePlay();
                }
              }}
              className="relative h-7 flex-1 cursor-pointer select-none touch-none py-2 sm:h-5 sm:py-1.5"
            >
              <div className="relative h-2.5 w-full overflow-hidden rounded-full border border-[var(--border-strong)]/60 bg-[var(--surface)] sm:h-2">
                {playbackWindow.rounds.map((r) => {
                  const leftPct =
                    ((Math.max(playbackWindow.startSec, r.startTime) -
                      playbackWindow.startSec) /
                      playbackWindow.durationSec) *
                    100;
                  const widthPct =
                    ((Math.min(playbackWindow.endSec, r.endTime) -
                      Math.max(playbackWindow.startSec, r.startTime)) /
                      playbackWindow.durationSec) *
                    100;
                  return (
                    <span
                      key={`zone-${r.roundKey}`}
                      style={{
                        left: `${Math.max(0, leftPct)}%`,
                        width: `${Math.max(0, widthPct)}%`,
                      }}
                      className={`pointer-events-none absolute inset-y-0 border-r border-[var(--border-strong)]/50 last:border-r-0 ${
                        r.axis === "burst"
                          ? "bg-[var(--accent)]/24"
                          : "bg-[var(--cat-op)]/10"
                      }`}
                    />
                  );
                })}

                <span
                  style={{ width: `${frame.progressPct}%` }}
                  className="pointer-events-none absolute inset-y-0 left-0 bg-[var(--accent-bright)]"
                />
              </div>

              <span
                style={{ left: `${frame.progressPct}%` }}
                className="pointer-events-none absolute top-1/2 h-4 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-xs border border-[var(--ink)] bg-[var(--surface)] shadow-xs sm:h-3.5 sm:w-2"
              />
            </div>

            <span className="shrink-0 font-display-num text-xs font-bold tabular-nums text-[var(--ink)]">
              {frame.timeSec.toFixed(1)}s
              <span className="font-normal text-[var(--ink-muted)]">
                /{playbackWindow.endSec.toFixed(1)}s
              </span>
            </span>

            <button
              type="button"
              onClick={onClose}
              title="关闭播放器"
              aria-label="关闭排轴播放器"
              className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)] sm:hidden"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>

          <div className="order-2 flex items-center gap-1 sm:order-1">
            <button
              type="button"
              onClick={onTogglePlay}
              aria-label={
                isPlaying ? "暂停播放" : isAtEnd ? "重新播放" : "继续播放"
              }
              className="inline-flex h-7.5 items-center gap-1 rounded border border-transparent bg-[var(--accent-bright)] px-2.5 text-xs font-bold text-[var(--accent-ink)] transition-all hover:brightness-95 sm:h-6.5 sm:px-2"
            >
              {isPlaying ? (
                <>
                  <Pause className="h-3 w-3 fill-current" />
                  <span>暂停</span>
                </>
              ) : isAtEnd ? (
                <>
                  <RotateCcw className="h-3 w-3" />
                  <span>重播</span>
                </>
              ) : (
                <>
                  <Play className="h-3 w-3 fill-current" />
                  <span>播放</span>
                </>
              )}
            </button>

            <button
              type="button"
              onClick={onRestart}
              title="回到起点"
              aria-label="回到排轴起点"
              className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:h-6.5 sm:w-6.5"
            >
              <RotateCcw className="h-3 w-3" />
            </button>

            <button
              type="button"
              onClick={onStepPrev}
              disabled={
                !activeStep ||
                activeStep.index <= (playbackWindow.steps[0]?.index ?? 0)
              }
              title="上一步"
              aria-label="跳到上一步"
              className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-6.5 sm:w-6.5"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>

            <button
              type="button"
              onClick={onStepNext}
              disabled={
                !activeStep ||
                activeStep.index >=
                  (playbackWindow.steps[playbackWindow.steps.length - 1]
                    ?.index ?? 0)
              }
              title="下一步"
              aria-label="跳到下一步"
              className="inline-flex h-7.5 w-7.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:opacity-35 sm:h-6.5 sm:w-6.5"
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>
          </div>

          <div className="order-3 flex items-center gap-1">
            <div
              role="group"
              aria-label="播放倍速"
              className="inline-flex h-7.5 items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5 sm:h-6.5"
            >
              {PLAYBACK_SPEED_OPTIONS.map((spOpt) => {
                const active = speed === spOpt;
                return (
                  <button
                    key={spOpt}
                    type="button"
                    onClick={() => onChangeSpeed(spOpt)}
                    className={`h-6 rounded-xs px-1.5 font-display-num text-[11px] font-bold tabular-nums transition-colors sm:h-5 ${
                      active
                        ? "bg-[var(--ink)] text-[var(--surface)]"
                        : "text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {spOpt}x
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              onClick={onToggleLoop}
              aria-pressed={loop}
              title="循环播放"
              aria-label="循环播放"
              className={`inline-flex h-7.5 items-center gap-1 rounded border px-1.5 text-[11px] font-semibold transition-colors sm:h-6.5 ${
                loop
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              }`}
            >
              <Repeat className="h-3 w-3" />
              <span className="hidden sm:inline">循环</span>
            </button>

            <button
              type="button"
              onClick={onToggleFollowInspect}
              aria-pressed={followInspect}
              title="播放或拖动进度条时，下方状态面板实时同步检视当前步骤操作后状态"
              className={`inline-flex h-7.5 items-center gap-1 rounded border px-1.5 text-[11px] font-semibold transition-colors sm:h-6.5 ${
                followInspect
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              }`}
            >
              <Eye className="h-3 w-3" />
              <span className="sm:hidden">跟随</span>
              <span className="hidden sm:inline">跟随检视</span>
            </button>

            {activeStep && !followInspect && (
              <button
                type="button"
                onClick={onInspectActiveStep}
                aria-pressed={isInspectingActiveStep}
                className={`inline-flex h-7.5 items-center gap-1 rounded border px-1.5 text-[11px] font-medium transition-colors sm:h-6.5 ${
                  isInspectingActiveStep
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                <span>#{activeStep.index + 1}</span>
              </button>
            )}

            <button
              type="button"
              onClick={onClose}
              title="关闭播放器"
              aria-label="关闭排轴播放器"
              className="hidden h-6.5 w-6.5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] sm:inline-flex"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        {/* Centered Compact Recent Key Strip Right Above Boss Bar */}
        <div
          data-testid="recent-key-history"
          className="flex min-h-7 items-center justify-between gap-1.5 overflow-hidden rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5"
        >
          <div
            ref={keyStripRef}
            className="no-scrollbar flex min-w-0 flex-1 items-center gap-1 overflow-x-auto py-0.5 pr-1"
          >
            <span className="shrink-0 text-[11px] font-bold text-[var(--ink-muted)]">
              键位
            </span>
            {compactRecentKeys.length === 0 ? (
              <span className="text-[11px] text-[var(--ink-muted)]">—</span>
            ) : (
              compactRecentKeys.map((tok) => (
                <span
                  key={tok.id}
                  title={`${tok.operatorName} ${tok.actionTag ?? ""} (${tok.timeSec.toFixed(1)}s)`}
                  className={`inline-flex h-5 min-w-5 shrink-0 items-center justify-center gap-1 rounded border border-b-2 px-1.5 font-display-num text-[11px] font-bold whitespace-nowrap transition-transform ${keycapClass(
                    tok.category,
                    tok.isLatest
                  )}`}
                >
                  {tok.isLatest && tok.category !== "wait" && (
                    <OperatorAvatar
                      name={tok.operatorName}
                      size="xs"
                      className="!h-3.5 !w-3.5 !rounded-full ring-1 ring-white/75"
                    />
                  )}
                  <span>{tok.key}</span>
                  {tok.isLatest && tok.actionTag && (
                    <span className="font-sans text-[10.5px] font-extrabold">
                      {tok.category === "wait"
                        ? tok.actionTag
                        : `${tok.operatorName}${tok.actionTag}`}
                    </span>
                  )}
                </span>
              ))
            )}
          </div>
        </div>
      </div>

      {/* Centered Compact Widescreen Stage (max-w-[780px] mx-auto so Stage & HUD sit in one effortless visual cluster!) */}
      <div className="mx-auto w-full max-w-[780px]">
        <CombatStageCanvas
          squad={squad}
          mainControlOp={mainControlOp}
          enemyId={enemyId}
          enemyName={enemyName}
          enemyLevel={enemyLevel}
          frame={frame}
          onClickComboPrompt={(prompt) => {
            const target = playbackWindow.steps.find(
              (s) => s.index === prompt.stepIndex
            );
            if (target) {
              onSeekTime(target.timeStart);
            }
          }}
        />
      </div>
    </div>
  );
}
