import { useEffect, useMemo, useState } from "react";
import { AlertCircle, ChevronDown, Loader2, Lock, Sliders } from "lucide-react";
import {
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  GEAR_SCOPE_LABELS,
  PROGRESSION_SOURCE_LABELS,
  SCENARIO_MODE_LABELS,
  type CombatPlannerState,
  type GearScope,
  type ProgressionSource,
  type ScenarioMode,
  type TierSolutionReport,
} from "../lib/combat";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  SegmentedControl,
  SelectMenu,
  SlashDivider,
} from "./OperatorControls";

const PROGRESSION_OPTIONS: readonly {
  value: ProgressionSource;
  label: string;
}[] = [
  { value: "roster", label: PROGRESSION_SOURCE_LABELS.roster },
  { value: "benchmark_01", label: PROGRESSION_SOURCE_LABELS.benchmark_01 },
  { value: "benchmark_56", label: PROGRESSION_SOURCE_LABELS.benchmark_56 },
  { value: "custom", label: PROGRESSION_SOURCE_LABELS.custom },
];

const GEAR_SCOPE_OPTIONS: readonly {
  value: GearScope;
  label: string;
}[] = [
  { value: "keep_weapons", label: GEAR_SCOPE_LABELS.keep_weapons },
  { value: "weapons_and_equips", label: GEAR_SCOPE_LABELS.weapons_and_equips },
  { value: "locked_only", label: GEAR_SCOPE_LABELS.locked_only },
];

const SCENARIO_OPTIONS: readonly {
  value: ScenarioMode;
  label: string;
}[] = [
  { value: "sustained", label: SCENARIO_MODE_LABELS.sustained },
  { value: "hot_burst", label: SCENARIO_MODE_LABELS.hot_burst },
  { value: "timed", label: SCENARIO_MODE_LABELS.timed },
];

export function CombatPlannerToolbar({
  state,
  activeSolution,
  resolvedMainControl,
  isSolving,
  workerError,
  onSelectPreset,
  onChangeProgressionSource,
  onChangeGearScope,
  onChangeScenario,
  onChangeTimedSeconds,
  onChangePinnedMainControl,
  onSelectEnemy,
}: {
  state: CombatPlannerState;
  activeSolution: TierSolutionReport | null;
  resolvedMainControl: string;
  isSolving: boolean;
  workerError: string | null;
  onSelectPreset: (presetId: string) => void;
  onChangeProgressionSource: (source: ProgressionSource) => void;
  onChangeGearScope: (scope: GearScope) => void;
  onChangeScenario: (scenario: ScenarioMode) => void;
  onChangeTimedSeconds: (seconds: number) => void;
  onChangePinnedMainControl: (pinned: string | null) => void;
  onSelectEnemy: (enemyId: string) => void;
}) {
  const [showMobileConfig, setShowMobileConfig] = useState(false);
  const [timedDraft, setTimedDraft] = useState(() =>
    String(state.timedSeconds)
  );
  useEffect(() => {
    setTimedDraft(String(state.timedSeconds));
  }, [state.timedSeconds]);

  const quickEnemyOptions = useMemo(
    () =>
      COMBAT_CATALOG.enemies.map((e) => ({
        value: e.id,
        label: `${
          e.tier === "boss"
            ? "[首领] "
            : e.tier === "dummy"
              ? "[木桩] "
              : "[精英] "
        }${e.name}`,
        triggerLabel: e.name,
        icon: resolveEnemyAvatar(e.id),
      })),
    []
  );

  const mainControlOptions = useMemo(() => {
    const autoOption = {
      value: "__auto__",
      label: `自动寻优 (当前: ${resolvedMainControl})`,
      triggerLabel: `自动 (${resolvedMainControl})`,
    };
    const opOpts = state.squad
      .map((s, idx) => ({ s, idx }))
      .filter(({ s }) => Boolean(s.operatorName))
      .map(({ s, idx }) => ({
        value: s.operatorName,
        label: `锁定 0${idx + 1} ${s.operatorName} 驻场主控`,
        triggerLabel: `锁 ${s.operatorName}`,
      }));
    return [autoOption, ...opOpts];
  }, [state.squad, resolvedMainControl]);

  const elapsedSec = activeSolution ? activeSolution.elapsedMs / 1000 : 0;
  const combatSec = activeSolution ? activeSolution.combatMs / 1000 : 0;

  return (
    <section
      data-tour="combat-presets"
      className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 md:p-3"
    >
      {/* Row 1: Archetype Presets + Progression Source & Gear Scope */}
      <div className="flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center md:justify-between">
        <div className="no-scrollbar -mx-1 flex flex-nowrap items-center gap-1.5 overflow-x-auto px-1 pb-0.5 md:mx-0 md:flex-wrap md:overflow-visible md:px-0 md:pb-0">
          {COMBAT_SQUAD_PRESETS.map((preset) => {
            const active = state.presetId === preset.id;
            const previewOps = preset.buildSquad();
            return (
              <button
                key={preset.id}
                type="button"
                title={preset.description}
                onClick={() => onSelectPreset(preset.id)}
                className={`inline-flex h-7 shrink-0 items-center gap-1.5 whitespace-nowrap rounded border px-2 text-xs transition-colors ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                <span className="flex -space-x-1">
                  {previewOps.slice(0, 2).map((s) => (
                    <OperatorAvatar
                      key={s.operatorName}
                      name={s.operatorName}
                      size="xs"
                      className="ring-1 ring-[var(--surface)]"
                    />
                  ))}
                </span>
                <span>{preset.name}</span>
              </button>
            );
          })}
        </div>

        {/* Mobile Compact Telemetry + Disclosure */}
        <div className="flex items-center justify-between gap-1.5 border-t border-[var(--border-subtle)] pt-1.5 md:hidden">
          <div className="flex min-w-0 flex-wrap items-center gap-1 text-[11px] tabular-nums">
            <span className="inline-flex items-baseline gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5">
              <span className="text-[10px] text-[var(--ink-muted)]">
                现实秒伤
              </span>
              {activeSolution ? (
                <strong className="font-display-num text-xs font-bold text-[var(--ink)]">
                  {formatWan(activeSolution.elapsedDps)}/s
                </strong>
              ) : (
                <span className="inline-block h-3.5 w-12 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
              )}
            </span>
            <span className="inline-flex items-baseline gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5">
              <span className="text-[10px] text-[var(--ink-muted)]">
                战斗计时
              </span>
              {activeSolution ? (
                <strong className="font-display-num text-xs font-bold text-[var(--ink-secondary)]">
                  {formatWan(activeSolution.combatDps)}/s
                </strong>
              ) : (
                <span className="inline-block h-3.5 w-12 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
              )}
            </span>
          </div>

          <button
            type="button"
            data-testid="mobile-combat-config-toggle"
            aria-label="展开战斗场景与配装设置"
            aria-expanded={showMobileConfig}
            onClick={() => setShowMobileConfig((v) => !v)}
            className={`inline-flex h-7 shrink-0 items-center gap-1 whitespace-nowrap rounded border px-2 text-[11px] font-semibold transition-colors ${
              showMobileConfig
                ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink)]"
            }`}
          >
            <Sliders className="h-3 w-3" />
            <span>{SCENARIO_MODE_LABELS[state.scenario]}</span>
            <ChevronDown
              className={`h-3 w-3 transition-transform ${
                showMobileConfig ? "rotate-180" : ""
              }`}
            />
          </button>
        </div>

        {/* Decoupled Status 1 (Progression Source) & Status 2 (Gear Scope) */}
        <div
          className={`flex-wrap items-center gap-2 ${
            showMobileConfig ? "flex" : "hidden md:flex"
          }`}
        >
          <div className="inline-flex items-center gap-1">
            <span className="shrink-0 whitespace-nowrap text-[11px] font-medium text-[var(--ink-muted)]">
              练度
            </span>
            <SegmentedControl
              value={state.progressionSource}
              options={PROGRESSION_OPTIONS}
              ariaLabel="练度来源"
              onChange={onChangeProgressionSource}
            />
          </div>

          <div className="inline-flex items-center gap-1">
            <span className="shrink-0 whitespace-nowrap text-[11px] font-medium text-[var(--ink-muted)]">
              配装
            </span>
            <SegmentedControl
              value={state.gearScope}
              options={GEAR_SCOPE_OPTIONS}
              ariaLabel="自动配装范围"
              onChange={onChangeGearScope}
            />
          </div>
        </div>
      </div>

      {/* Row 2: Scenario Mode + Main Controller + Enemy Target + Dual-Clock DPS Telemetry */}
      <div
        className={`mt-2 flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2 ${
          showMobileConfig ? "flex" : "hidden md:flex"
        }`}
      >
        <div className="flex flex-wrap items-center gap-2">
          <div className="inline-flex items-center gap-1">
            <span className="shrink-0 whitespace-nowrap text-[11px] font-medium text-[var(--ink-muted)]">
              场景
            </span>
            <SegmentedControl
              value={state.scenario}
              options={SCENARIO_OPTIONS}
              ariaLabel="战斗场景模式"
              onChange={onChangeScenario}
            />
            {state.scenario === "timed" && (
              <label className="inline-flex h-7 w-[68px] items-center justify-between rounded border border-[var(--accent)] bg-[var(--accent-bg)]/60 px-1.5">
                <input
                  type="number"
                  min={3}
                  max={300}
                  step={1}
                  aria-label="自定义限时秒数"
                  value={timedDraft}
                  onChange={(e) => {
                    const raw = e.target.value;
                    setTimedDraft(raw);
                    const parsed = Number(raw);
                    if (
                      raw.trim() !== "" &&
                      Number.isFinite(parsed) &&
                      parsed >= 3 &&
                      parsed <= 300
                    ) {
                      onChangeTimedSeconds(parsed);
                    }
                  }}
                  onBlur={() => {
                    const parsed = Number(timedDraft);
                    const clamped = Number.isFinite(parsed) && parsed > 0
                      ? Math.max(3, Math.min(300, parsed))
                      : state.timedSeconds;
                    setTimedDraft(String(clamped));
                    if (clamped !== state.timedSeconds) {
                      onChangeTimedSeconds(clamped);
                    }
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      (e.currentTarget as HTMLInputElement).blur();
                    }
                  }}
                  className="w-9 bg-transparent text-right font-display-num text-xs font-bold tabular-nums text-[var(--ink)] focus:outline-none"
                />
                <span className="select-none text-[11px] text-[var(--ink-muted)]">
                  s
                </span>
              </label>
            )}
          </div>

          <div className="inline-flex items-center gap-1">
            <span className="inline-flex shrink-0 items-center gap-0.5 whitespace-nowrap text-[11px] font-medium text-[var(--ink-muted)]">
              {state.pinnedMainControl && <Lock className="h-2.5 w-2.5" />}
              <span>主控</span>
            </span>
            <SelectMenu
              value={state.pinnedMainControl ?? "__auto__"}
              options={mainControlOptions}
              ariaLabel="驻场主控干员"
              surface="subtle"
              highlighted={state.pinnedMainControl !== null}
              className="max-w-[164px]"
              onChange={(val) =>
                onChangePinnedMainControl(val === "__auto__" ? null : val)
              }
            />
          </div>

          <div className="inline-flex items-center gap-1">
            <span className="shrink-0 whitespace-nowrap text-[11px] font-medium text-[var(--ink-muted)]">
              靶场
            </span>
            <SelectMenu
              value={state.target.enemyId}
              options={quickEnemyOptions}
              ariaLabel="切换靶场首领"
              surface="subtle"
              className="max-w-[168px]"
              onChange={onSelectEnemy}
            />
          </div>

          {isSolving && (
            <span className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--ink-muted)]">
              <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
              <span>求解三档方案...</span>
            </span>
          )}
        </div>

        {/* Desktop Dual-Clock Telemetry Strip */}
        <div className="hidden flex-wrap items-center gap-1.5 text-xs tabular-nums md:flex">
          <div
            title="主排序口径：包含大招播片时停与出刀后摇的真实玩家总耗时秒伤"
            className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2.5 py-1"
          >
            <span className="text-[11px] text-[var(--ink-muted)]">
              现实秒伤
            </span>
            {activeSolution ? (
              <>
                <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                  {formatWan(activeSolution.elapsedDps)}/s
                </span>
                <SlashDivider />
                <span className="text-[11px] text-[var(--ink-secondary)]">
                  {formatWan(activeSolution.totalDamage)} ({elapsedSec.toFixed(1)}
                  s)
                </span>
              </>
            ) : (
              <span className="inline-block h-4 w-28 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
            )}
          </div>

          <div
            title="副标口径：大招特写播片期间暂停流逝的游戏内战斗计时器秒伤"
            className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2.5 py-1"
          >
            <span className="text-[11px] text-[var(--ink-muted)]">
              战斗计时
            </span>
            {activeSolution ? (
              <>
                <span className="font-display-num text-sm font-bold text-[var(--ok)]">
                  {formatWan(activeSolution.combatDps)}/s
                </span>
                <SlashDivider />
                <span className="text-[11px] text-[var(--ink-secondary)]">
                  表内 {combatSec.toFixed(1)}s
                </span>
              </>
            ) : (
              <span className="inline-block h-4 w-20 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
            )}
          </div>

          <div className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-1">
            <span className="text-[11px] text-[var(--ink-muted)]">
              Lv.{state.target.level}削血
            </span>
            {activeSolution ? (
              <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                {activeSolution.hpCutPct.toFixed(1)}%
              </span>
            ) : (
              <span className="inline-block h-4 w-10 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
            )}
          </div>
        </div>
      </div>

      {workerError && (
        <div
          role="alert"
          className="mt-2 flex items-center gap-1.5 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-2.5 py-1.5 text-xs text-[var(--danger)]"
        >
          <AlertCircle className="h-3.5 w-3.5 shrink-0" />
          <span className="min-w-0 flex-1 break-words">{workerError}</span>
        </div>
      )}
    </section>
  );
}
