import { LoaderCircle, Lock, RotateCcw, Target } from "lucide-react";
import type { CluePolicy, ClueSnipeMode, SolveOutput } from "../lib/types";
import { HelpTip } from "./HelpPopover";

interface QuickTweakBarProps {
  policy: CluePolicy;
  keepOtherRooms: boolean;
  baseline: SolveOutput | null;
  current: SolveOutput | null;
  solving: boolean;
  onToggleSnipeClue: (clueNum: number) => void;
  onClearSnipe: () => void;
  onChangeSnipeMode: (mode: ClueSnipeMode) => void;
  onToggleKeepOtherRooms: (keep: boolean) => void;
}

export function countScheduleChanges(
  baseline: SolveOutput | null,
  current: SolveOutput | null
): { changedRooms: number; changedSlots: number } {
  if (!baseline?.center || !current?.center) return { changedRooms: 0, changedSlots: 0 };
  let changedRooms = 0;
  let changedSlots = 0;

  const diffPair = (a1: string[], b1: string[], h1: number, a2: string[], b2: string[], h2: number) => {
    const setA1 = new Set(a1);
    const setB1 = new Set(b1);
    let slots = 0;
    for (const n of a2) if (!setA1.has(n)) slots += 1;
    for (const n of b2) if (!setB1.has(n)) slots += 1;
    const hourDiff = h1 !== h2;
    if (slots > 0 || hourDiff) {
      changedRooms += 1;
      changedSlots += slots;
    }
  };

  diffPair(
    baseline.center.a,
    baseline.center.b,
    baseline.center.hour,
    current.center.a,
    current.center.b,
    current.center.hour
  );

  for (const r of current.rooms) {
    const br = baseline.rooms.find((x) => x.room_key === r.room_key);
    if (!br) continue;
    diffPair(br.a, br.b, br.hour, r.a, r.b, r.hour);
  }
  return { changedRooms, changedSlots };
}

export function QuickTweakBar({
  policy,
  keepOtherRooms,
  baseline,
  current,
  solving,
  onToggleSnipeClue,
  onClearSnipe,
  onChangeSnipeMode,
  onToggleKeepOtherRooms,
}: QuickTweakBarProps) {
  const snipe = policy.snipe_clues;
  const active = snipe.length > 0;

  let baseTargetClues = 0;
  let curTargetClues = 0;
  if (active && baseline?.clue_distribution && current?.clue_distribution) {
    for (const c of snipe) {
      baseTargetClues += baseline.clue_distribution.per_clue[c - 1] ?? 0;
      curTargetClues += current.clue_distribution.per_clue[c - 1] ?? 0;
    }
  }
  const targetPct =
    baseTargetClues > 1e-6 ? ((curTargetClues - baseTargetClues) / baseTargetClues) * 100 : 0;
  const totalClueDelta =
    baseline && current ? current.production.clue_daily - baseline.production.clue_daily : 0;
  const sanityDelta =
    baseline && current
      ? current.production.total_exp_sanity - baseline.production.total_exp_sanity
      : 0;
  const { changedRooms, changedSlots } = active
    ? countScheduleChanges(baseline, current)
    : { changedRooms: 0, changedSlots: 0 };

  return (
    <section
      data-tour="quick-tweak"
      aria-label="临时缺口线索调班"
      className={`rounded-md border transition-colors ${
        active
          ? "border-[var(--accent)] bg-[var(--surface)] shadow-[inset_3px_0_0_var(--accent-bright)]"
          : "border-[var(--border)] bg-[var(--surface)]"
      }`}
    >
      <div className="flex flex-wrap items-center gap-2 px-3.5 py-2.5 sm:gap-2.5 sm:px-4">
        <div className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--ink)] shrink-0">
          <Target className="h-3.5 w-3.5 text-[var(--cat-clue)]" />
          <span>临时捞线索</span>
          <HelpTip title="临时缺线索怎么用？">
            <p>
              缺哪几条线索直接点选对应编号，系统会标出黄色「换入」角标方便照抄调人，补齐后点「恢复日常」一键切回。
            </p>
            <p>
              <strong className="text-[var(--ink)]">零损</strong>：不掉制造产出，优先释放中枢或空闲线索干员。
            </p>
            <p>
              <strong className="text-[var(--ink)]">轻倾 / 强捞</strong>：逐步提高目标线索概率，强捞优先拉满目标线索。
            </p>
            <p>
              <strong className="text-[var(--ink)]">只动会客室</strong>：锁定其它舱室完全不动，只改 1 个房间最省事。
            </p>
          </HelpTip>
        </div>

        <div className="no-scrollbar flex w-full sm:w-auto flex-nowrap sm:flex-wrap items-center gap-1.5 sm:gap-1 overflow-x-auto overflow-y-hidden pb-0.5 sm:pb-0">
          <button
            type="button"
            onClick={onClearSnipe}
            className={`h-8 sm:h-7 shrink-0 rounded px-2.5 text-xs font-medium transition-colors ${
              !active
                ? "bg-[var(--ink)] text-[var(--surface)]"
                : "bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
            }`}
          >
            日常均衡
          </button>
          {[1, 2, 3, 4, 5, 6, 7].map((num) => {
            const picked = snipe.includes(num);
            return (
              <button
                key={num}
                type="button"
                aria-pressed={picked}
                onClick={() => onToggleSnipeClue(num)}
                className={`h-8 sm:h-7 min-w-9 sm:min-w-8 shrink-0 rounded px-2 text-xs font-semibold tabular-nums transition-colors ${
                  picked
                    ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                    : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:bg-[var(--border-subtle)] hover:text-[var(--ink)]"
                }`}
              >
                缺{num}
              </button>
            );
          })}
        </div>

        {active && (
          <div className="w-full sm:w-auto sm:ml-auto flex flex-wrap items-center gap-1.5">
            {solving && (
              <span className="inline-flex items-center gap-1 text-[11px] text-[var(--ink-muted)]">
                <LoaderCircle className="h-3 w-3 animate-spin" />
                计算中
              </span>
            )}
            <div className="inline-flex rounded bg-[var(--surface-subtle)] p-0.5">
              {(
                [
                  ["zero_loss", "零损"],
                  ["light", "轻倾"],
                  ["strong", "强捞"],
                ] as [ClueSnipeMode, string][]
              ).map(([m, label]) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => onChangeSnipeMode(m)}
                  className={`rounded px-2.5 py-1.5 sm:py-1 text-xs font-medium transition-colors ${
                    policy.snipe_mode === m
                      ? "bg-[var(--surface)] text-[var(--ink)] shadow-xs"
                      : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <button
              type="button"
              aria-pressed={keepOtherRooms}
              onClick={() => onToggleKeepOtherRooms(!keepOtherRooms)}
              title="锁死中枢、制造舱与培养舱，只调整会客室干员与换班时刻"
              className={`inline-flex h-8 sm:h-7 items-center gap-1 rounded px-2.5 text-xs font-medium transition-colors ${
                keepOtherRooms
                  ? "bg-[var(--ink)] text-[var(--surface)]"
                  : "bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
              }`}
            >
              <Lock className="h-3 w-3" />
              只动会客室
            </button>

            <button
              type="button"
              onClick={onClearSnipe}
              className="inline-flex h-8 sm:h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs font-medium text-[var(--ink)] hover:border-[var(--border-strong)]"
            >
              <RotateCcw className="h-3 w-3" />
              恢复日常
            </button>
          </div>
        )}
      </div>

      {/* Live Trade-off Delta Strip */}
      {active && baseline && current && (
        <div className="flex flex-wrap items-center gap-x-5 gap-y-1 border-t border-[var(--border-subtle)] bg-[var(--surface-subtle)]/70 px-4 py-2 text-xs tabular-nums">
          <span className="font-semibold text-[var(--ink)]">
            目标线索 {snipe.join("+")}：{baseTargetClues.toFixed(3)} → {curTargetClues.toFixed(3)} 条/日
            <span
              className={`ml-1.5 ${
                targetPct > 0.5 ? "text-[var(--ok)]" : "text-[var(--ink-muted)]"
              }`}
            >
              ({targetPct >= 0 ? "+" : ""}
              {targetPct.toFixed(1)}%)
            </span>
          </span>
          <span className="text-[var(--ink-muted)]">
            总线索{" "}
            <strong
              className={
                totalClueDelta < -0.01 ? "text-[var(--warn)]" : "text-[var(--ink)]"
              }
            >
              {totalClueDelta >= 0 ? "+" : ""}
              {totalClueDelta.toFixed(3)}
            </strong>
          </span>
          <span className="text-[var(--ink-muted)]">
            制造理智{" "}
            <strong
              className={
                sanityDelta < -0.05 ? "text-[var(--warn)]" : "text-[var(--ok)]"
              }
            >
              {Math.abs(sanityDelta) < 0.05
                ? "0.00（零损）"
                : `${sanityDelta >= 0 ? "+" : ""}${sanityDelta.toFixed(2)}`}
            </strong>
          </span>
          <span className="ml-auto text-[var(--ink-muted)]">
            需调整{" "}
            <strong className="text-[var(--ink)]">
              {changedRooms} 舱 / {changedSlots} 人次
            </strong>
          </span>
        </div>
      )}
    </section>
  );
}
