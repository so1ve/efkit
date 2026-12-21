import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ChevronDown,
  Loader2,
  Lock,
  RotateCcw,
  Sliders,
  Sparkles,
} from "lucide-react";
import {
  COMBAT_CATALOG,
  GEAR_SCOPE_LABELS,
  PROGRESSION_SOURCE_LABELS,
  SCENARIO_MODE_LABELS,
  type CombatOverrideSummary,
  type CombatPlannerState,
  type GearScope,
  type ProgressionSource,
  type ScenarioMode,
  type TierSolutionReport,
} from "../lib/combat";
import type { OperatorProfileEntry } from "../lib/profile";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import { PopoverMenuItem, ResponsivePopover } from "./FloatingOverlay";
import {
  formatWan,
  SegmentedControl,
  SelectMenu,
} from "./OperatorControls";
import { FeaturedPresetBar, SquadPresetBrowser } from "./SquadPresetBrowser";

const PROGRESSION_OPTIONS: readonly {
  value: ProgressionSource;
  label: string;
  title: string;
}[] = [
  {
    value: "roster",
    label: PROGRESSION_SOURCE_LABELS.roster,
    title: "读取干员名册中已录入的个人等级、专精与武器",
  },
  {
    value: "benchmark_01",
    label: PROGRESSION_SOURCE_LABELS.benchmark_01,
    title: "固定前提：全员 0潜 + 武器0潜 (毕业基质) + 精四 Lv.90 全专三 + 精锻+3",
  },
  {
    value: "benchmark_56",
    label: PROGRESSION_SOURCE_LABELS.benchmark_56,
    title: "固定前提：全员满潜 + 武器满潜 (毕业基质) + 精四 Lv.90 全专三 + 精锻+3",
  },
  {
    value: "custom",
    label: PROGRESSION_SOURCE_LABELS.custom,
    title: "按各干员卡片手动输入的干员潜能、武器潜能/基质与技能等级计算",
  },
];

const GEAR_SCOPE_OPTIONS: readonly {
  value: GearScope;
  label: string;
  title: string;
}[] = [
  {
    value: "keep_weapons",
    label: GEAR_SCOPE_LABELS.keep_weapons,
    title: "武器作为固定输入保持不变，仅由求解器自动寻优 4 件金装与充能散件",
  },
  {
    value: "weapons_and_equips",
    label: GEAR_SCOPE_LABELS.weapons_and_equips,
    title: "武器与 4 件金装均由求解器自动联合寻优（手动点锁项除外）",
  },
  {
    value: "locked_only",
    label: GEAR_SCOPE_LABELS.locked_only,
    title: "武器与金装全部作为固定输入不自动替换，仅推导排轴",
  },
];

const SCENARIO_OPTIONS: readonly {
  value: ScenarioMode;
  label: string;
}[] = [
  { value: "sustained", label: SCENARIO_MODE_LABELS.sustained },
  { value: "hot_burst", label: SCENARIO_MODE_LABELS.hot_burst },
  { value: "timed", label: SCENARIO_MODE_LABELS.timed },
];

function MainControlSelector({
  squad,
  pinnedMainControl,
  resolvedMainControl,
  fullWidth = false,
  onChange,
}: {
  squad: CombatPlannerState["squad"];
  pinnedMainControl: string | null;
  resolvedMainControl: string;
  fullWidth?: boolean;
  onChange: (next: string | null) => void;
}) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);

  const isPinned = pinnedMainControl !== null;

  return (
    <div className={`inline-flex ${fullWidth ? "h-8.5 w-full" : "h-7"}`}>
      <button
        ref={triggerRef}
        type="button"
        aria-label="驻场主控干员"
        aria-haspopup="listbox"
        aria-expanded={open}
        title={
          isPinned
            ? `已手动锁定驻场主控：${pinnedMainControl}（可切换回自动寻优）`
            : `求解器自动寻优驻场主控（当前推荐：${resolvedMainControl}）`
        }
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full items-center gap-1 rounded px-2 text-xs font-semibold whitespace-nowrap transition-colors ${
          fullWidth ? "w-full justify-between" : ""
        } ${
          isPinned
            ? "border border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
            : "border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] text-[var(--ink)]"
        }`}
      >
        <span className="inline-flex min-w-0 items-center gap-1">
          {isPinned ? (
            <Lock className="h-3 w-3 shrink-0 text-[var(--ink)]" />
          ) : (
            <Sparkles className="h-3 w-3 shrink-0 text-[var(--auto)]" />
          )}
          <span className="truncate">
            {isPinned
              ? `锁定 ${pinnedMainControl}`
              : `自动 (${resolvedMainControl})`}
          </span>
        </span>
        <ChevronDown
          className={`h-3 w-3 shrink-0 text-[var(--ink-muted)] transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      <ResponsivePopover
        open={open}
        title="驻场主控干员"
        anchorRef={triggerRef}
        role="listbox"
        onClose={() => setOpen(false)}
        panelClassName="w-56 p-1"
      >
        <PopoverMenuItem
          role="option"
          selected={!isPinned}
          tone="auto"
          onClick={() => {
            onChange(null);
            setOpen(false);
          }}
        >
          <span className="inline-flex items-center gap-1.5">
            <Sparkles className="h-3.5 w-3.5 text-[var(--auto)]" />
            <span>自动寻优主控</span>
          </span>
          <span className="text-[10.5px] text-[var(--ink-muted)]">
            当前 {resolvedMainControl}
          </span>
        </PopoverMenuItem>

        <div className="my-1 border-t border-[var(--border-subtle)]" />

        {squad.map((s, idx) => {
          if (!s.operatorName) return null;
          const active = pinnedMainControl === s.operatorName;
          return (
            <PopoverMenuItem
              key={`${idx}-${s.operatorName}`}
              role="option"
              selected={active}
              onClick={() => {
                onChange(s.operatorName);
                setOpen(false);
              }}
              className={active ? "font-bold" : ""}
            >
              <span className="inline-flex items-center gap-1.5">
                <OperatorAvatar name={s.operatorName} size="xs" />
                <span>
                  锁定 0{idx + 1} {s.operatorName}
                </span>
              </span>
              {active && <Lock className="h-3 w-3 text-[var(--ink)]" />}
            </PopoverMenuItem>
          );
        })}
      </ResponsivePopover>
    </div>
  );
}

export function CombatPlannerToolbar({
  state,
  roster,
  activeSolution,
  resolvedMainControl,
  overrideSummary,
  isSolving,
  workerError,
  onSelectPreset,
  onChangeProgressionSource,
  onChangeGearScope,
  onChangeScenario,
  onChangeTimedSeconds,
  onChangePinnedMainControl,
  onSelectEnemy,
  onResetOverridesToAuto,
}: {
  state: CombatPlannerState;
  roster?: Record<string, OperatorProfileEntry>;
  activeSolution: TierSolutionReport | null;
  resolvedMainControl: string;
  overrideSummary: CombatOverrideSummary;
  isSolving: boolean;
  workerError: string | null;
  onSelectPreset: (presetId: string) => void;
  onChangeProgressionSource: (source: ProgressionSource) => void;
  onChangeGearScope: (scope: GearScope) => void;
  onChangeScenario: (scenario: ScenarioMode) => void;
  onChangeTimedSeconds: (seconds: number) => void;
  onChangePinnedMainControl: (pinned: string | null) => void;
  onSelectEnemy: (enemyId: string) => void;
  onResetOverridesToAuto: () => void;
}) {
  const [showPresetBrowser, setShowPresetBrowser] = useState(false);
  const [showMobileConfig, setShowMobileConfig] = useState(false);
  const presetTriggerRef = useRef<HTMLButtonElement>(null);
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

  return (
    <section
      data-tour="combat-presets"
      className="space-y-2 border-b border-[var(--border)] pb-2.5"
    >
      {/* Row 1: Single-Line Portrait Preset Strip + Floating Dropdown (Desktop) / Drawer (Mobile) */}
      <div className="relative flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
        <FeaturedPresetBar
          activePresetId={state.presetId}
          browserOpen={showPresetBrowser}
          triggerRef={presetTriggerRef}
          onSelectPreset={onSelectPreset}
          onToggleBrowser={() => setShowPresetBrowser((v) => !v)}
        />

        <SquadPresetBrowser
          open={showPresetBrowser}
          mode="combat"
          variant="dropdown"
          anchorRef={presetTriggerRef}
          activePresetId={state.presetId}
          roster={roster}
          onSelectPreset={(preset) => onSelectPreset(preset.id)}
          onClose={() => setShowPresetBrowser(false)}
        />

        {overrideSummary.count > 0 && (
          <div className="hidden shrink-0 items-center text-[11px] md:inline-flex">
            <span
              title={`当前已手动覆盖项：${overrideSummary.items.join(" / ")}`}
              className="inline-flex h-7 items-center overflow-hidden rounded border border-[var(--accent)]/80 bg-[var(--accent-bg)] text-[var(--ink)]"
            >
              <span className="inline-flex items-center gap-1 px-2 font-bold">
                <Lock className="h-2.5 w-2.5" />
                <span>已锁 {overrideSummary.count} 项</span>
              </span>
              <button
                type="button"
                onClick={onResetOverridesToAuto}
                title={`将已锁定的 ${overrideSummary.items.join("、")} 全部恢复为自动寻优`}
                className="inline-flex h-full items-center gap-1 border-l border-[var(--accent)]/50 bg-[var(--surface)]/80 px-2 font-semibold text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--ink)]"
              >
                <RotateCcw className="h-2.5 w-2.5" />
                <span>恢复自动</span>
              </button>
            </span>
          </div>
        )}

        {/* Mobile Compact Telemetry + Settings Disclosure */}
        <div className="flex items-center justify-between gap-1.5 border-t border-[var(--border-subtle)] pt-1.5 md:hidden">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-[11px] tabular-nums">
            <span className="inline-flex items-baseline gap-1">
              <span className="text-[10px] text-[var(--ink-muted)]">现实</span>
              {activeSolution ? (
                <strong className="font-display-num text-sm font-bold text-[var(--ink)]">
                  {formatWan(activeSolution.elapsedDps)}/s
                </strong>
              ) : (
                <span className="inline-block h-3.5 w-11 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
              )}
            </span>

            <span className="text-[var(--border-strong)]">/</span>

            <span className="inline-flex items-baseline gap-1">
              <span className="text-[10px] text-[var(--ink-muted)]">表内</span>
              {activeSolution ? (
                <strong className="font-display-num text-xs font-bold text-[var(--ok)]">
                  {formatWan(activeSolution.combatDps)}/s
                </strong>
              ) : (
                <span className="inline-block h-3.5 w-11 rounded bg-[var(--border)]/65 align-middle animate-pulse motion-reduce:animate-none" />
              )}
            </span>

            {overrideSummary.count > 0 && (
              <button
                type="button"
                onClick={onResetOverridesToAuto}
                className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-1.5 text-[10px] font-bold text-[var(--ink)]"
              >
                <Lock className="h-2.5 w-2.5" />
                <span>锁{overrideSummary.count}</span>
                <RotateCcw className="ml-0.5 h-2.5 w-2.5" />
              </button>
            )}
          </div>

          <button
            type="button"
            data-testid="mobile-combat-config-toggle"
            aria-label="展开战斗场景与配装设置"
            aria-expanded={showMobileConfig}
            onClick={() => setShowMobileConfig((v) => !v)}
            className={`inline-flex h-7.5 shrink-0 items-center gap-1 whitespace-nowrap rounded border px-2 text-[11px] font-semibold transition-colors ${
              showMobileConfig
                ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink)]"
            }`}
          >
            {isSolving ? (
              <Loader2 className="h-3 w-3 animate-spin text-[var(--auto)]" />
            ) : (
              <Sliders className="h-3 w-3" />
            )}
            <span>{SCENARIO_MODE_LABELS[state.scenario]}</span>
            <ChevronDown
              className={`h-3 w-3 transition-transform ${
                showMobileConfig ? "rotate-180" : ""
              }`}
            />
          </button>
        </div>
      </div>

      {/* Mobile Structured Configuration Panel (< md) */}
      {showMobileConfig && (
        <div className="space-y-2 rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5 md:hidden">
          <div className="space-y-1">
            <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
              练度基线
            </span>
            <SegmentedControl
              value={state.progressionSource}
              options={PROGRESSION_OPTIONS}
              size="md"
              fullWidth
              ariaLabel="固定练度基线"
              onChange={onChangeProgressionSource}
            />
          </div>

          <div className="space-y-1">
            <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
              战斗场景
            </span>
            <div className="flex items-center gap-1.5">
              <div className="min-w-0 flex-1">
                <SegmentedControl
                  value={state.scenario}
                  options={SCENARIO_OPTIONS}
                  size="md"
                  fullWidth
                  ariaLabel="战斗场景模式"
                  onChange={onChangeScenario}
                />
              </div>
              {state.scenario === "timed" && (
                <label className="inline-flex h-8 w-[68px] shrink-0 items-center justify-between rounded border border-[var(--border-strong)] bg-[var(--surface)] px-2">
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
                      const clamped =
                        Number.isFinite(parsed) && parsed > 0
                          ? Math.max(3, Math.min(300, parsed))
                          : state.timedSeconds;
                      setTimedDraft(String(clamped));
                      if (clamped !== state.timedSeconds) {
                        onChangeTimedSeconds(clamped);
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
          </div>

          <div className="space-y-1">
            <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--auto)]">
              <Sparkles className="h-3 w-3" />
              <span>自动配装寻优范围</span>
            </span>
            <SegmentedControl
              value={state.gearScope}
              options={GEAR_SCOPE_OPTIONS}
              size="md"
              fullWidth
              ariaLabel="自动配装范围"
              onChange={onChangeGearScope}
            />
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div className="min-w-0 space-y-1">
              <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
                靶场首领
              </span>
              <SelectMenu
                value={state.target.enemyId}
                options={quickEnemyOptions}
                ariaLabel="切换靶场首领"
                size="md"
                surface="subtle"
                className="w-full"
                onChange={onSelectEnemy}
              />
            </div>

            <div className="min-w-0 space-y-1">
              <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
                驻场主控
              </span>
              <MainControlSelector
                squad={state.squad}
                pinnedMainControl={state.pinnedMainControl}
                resolvedMainControl={resolvedMainControl}
                fullWidth
                onChange={onChangePinnedMainControl}
              />
            </div>
          </div>
        </div>
      )}

      {/* Row 2 (Desktop): Calm Single-Line Calculation Premises Bar */}
      <div className="hidden flex-wrap items-center gap-x-3 gap-y-1.5 md:flex">
        <div className="inline-flex items-center gap-1.5">
          <span className="shrink-0 text-[11px] font-medium text-[var(--ink-muted)]">
            练度
          </span>
          <SegmentedControl
            value={state.progressionSource}
            options={PROGRESSION_OPTIONS}
            ariaLabel="固定练度基线"
            onChange={onChangeProgressionSource}
          />
        </div>

        <span aria-hidden="true" className="h-3.5 w-px bg-[var(--border)]" />

        <div className="inline-flex items-center gap-1.5">
          <span className="shrink-0 text-[11px] font-medium text-[var(--ink-muted)]">
            场景
          </span>
          <SegmentedControl
            value={state.scenario}
            options={SCENARIO_OPTIONS}
            ariaLabel="战斗场景模式"
            onChange={onChangeScenario}
          />
          {state.scenario === "timed" && (
            <label className="inline-flex h-7 w-[64px] items-center justify-between rounded border border-[var(--border-strong)] bg-[var(--surface)] px-1.5">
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
                  const clamped =
                    Number.isFinite(parsed) && parsed > 0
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

        <span aria-hidden="true" className="h-3.5 w-px bg-[var(--border)]" />

        <div className="inline-flex items-center gap-1.5">
          <span className="shrink-0 text-[11px] font-medium text-[var(--ink-muted)]">
            靶场
          </span>
          <SelectMenu
            value={state.target.enemyId}
            options={quickEnemyOptions}
            ariaLabel="切换靶场首领"
            surface="raised"
            className="max-w-[168px]"
            onChange={onSelectEnemy}
          />
        </div>

        <span aria-hidden="true" className="h-3.5 w-px bg-[var(--border)]" />

        <div className="inline-flex items-center gap-1.5">
          <span className="inline-flex shrink-0 items-center gap-0.5 text-[11px] font-semibold text-[var(--auto)]">
            <Sparkles className="h-2.5 w-2.5" />
            <span>寻优</span>
          </span>
          <SegmentedControl
            value={state.gearScope}
            options={GEAR_SCOPE_OPTIONS}
            ariaLabel="自动配装范围"
            onChange={onChangeGearScope}
          />
        </div>
      </div>

      {workerError && (
        <div
          role="alert"
          className="flex items-center gap-1.5 rounded border border-[var(--danger)]/40 bg-[var(--danger-bg)] px-2.5 py-1.5 text-xs text-[var(--danger)]"
        >
          <AlertCircle className="h-3.5 w-3.5 shrink-0" />
          <span className="min-w-0 flex-1 break-words">{workerError}</span>
        </div>
      )}
    </section>
  );
}
