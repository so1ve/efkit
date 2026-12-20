import { useEffect, useMemo, useState } from "react";
import { Calculator, Minus, Plus, RotateCcw } from "lucide-react";
import {
  OPERATOR_ID,
  resolveOperatorId,
  SP_TO_ULT_BASE_PER_BAR,
  type OperatorPanelReport,
  type SlotChargeReport,
  type SlotLoadoutState,
} from "../lib/combat";
import { SwitchToggle } from "./OperatorControls";

const CHARGE_EPS = 1e-4;

interface CustomChargeInput {
  ultCost: number;
  netSpBars: number;
  battleBase: number;
  comboBase: number;
  flatEnergy: number;
  ignoresTeamSp: boolean;
}

function seedFromChargeReport(
  slot: SlotLoadoutState,
  charge?: SlotChargeReport,
  panel?: OperatorPanelReport | null
): CustomChargeInput {
  const ignores =
    charge?.acceptsSpConvert === false ||
    (slot.operatorId || resolveOperatorId(slot.operatorName)) ===
      OPERATOR_ID.last_rite;
  return {
    ultCost: charge?.ultCost ?? panel?.effectiveUltCost ?? 100,
    netSpBars: charge
      ? Math.round((charge.baseFromSpConvert / SP_TO_ULT_BASE_PER_BAR) * 10) / 10
      : 4,
    battleBase: charge ? Math.round(charge.baseFromBattle * 10) / 10 : 0,
    comboBase: charge ? Math.round(charge.baseFromCombo * 10) / 10 : 20,
    flatEnergy: charge ? Math.round(charge.flatEnergy * 10) / 10 : 0,
    ignoresTeamSp: ignores,
  };
}

export function CombatChargeCalculator({
  focusSlot,
  focusPanel,
  chargeReport,
}: {
  focusSlot: SlotLoadoutState;
  focusPanel: OperatorPanelReport | null;
  chargeReport?: SlotChargeReport;
}) {
  const [input, setInput] = useState<CustomChargeInput>(() =>
    seedFromChargeReport(focusSlot, chargeReport, focusPanel)
  );

  useEffect(() => {
    setInput(seedFromChargeReport(focusSlot, chargeReport, focusPanel));
  }, [
    focusSlot.operatorName,
    chargeReport?.ultCost,
    chargeReport?.requiredEff,
    focusPanel?.effectiveUltCost,
  ]);

  const calc = useMemo(() => {
    const spBase = input.ignoresTeamSp
      ? 0
      : Math.max(0, input.netSpBars) * SP_TO_ULT_BASE_PER_BAR;
    const scalableBase =
      spBase + Math.max(0, input.battleBase) + Math.max(0, input.comboBase);
    const remainNeed = Math.max(0, input.ultCost - Math.max(0, input.flatEnergy));
    const requiredEff =
      remainNeed <= 1e-6
        ? 1.0
        : scalableBase <= 0.5
          ? 9.999
          : Math.max(1.0, remainNeed / scalableBase);
    return {
      spBase,
      scalableBase,
      requiredEff,
    };
  }, [input]);

  return (
    <div className="rounded border border-[var(--border)] bg-[var(--surface-subtle)]/55 p-3 lg:col-span-4">
      <div className="mb-2 flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-xs font-bold text-[var(--ink)]">
          <Calculator className="h-3.5 w-3.5 text-[var(--accent)]" />
          <span>自定义循环阈值速算</span>
        </span>
        <button
          type="button"
          onClick={() =>
            setInput(seedFromChargeReport(focusSlot, chargeReport, focusPanel))
          }
          className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
        >
          <RotateCcw className="h-3 w-3" />
          <span>同步当前轴</span>
        </button>
      </div>

      <div className="space-y-2 text-xs tabular-nums">
        <div className="grid grid-cols-2 gap-2">
          <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
            <span className="text-[11px] text-[var(--ink-muted)]">
              大招能量
            </span>
            <input
              type="number"
              min={10}
              max={300}
              step={5}
              value={input.ultCost}
              aria-label="速算大招能量"
              onChange={(e) =>
                setInput((p) => ({
                  ...p,
                  ultCost: Number(e.target.value) || 80,
                }))
              }
              className="w-14 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
            />
          </label>

          <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
            <span className="text-[11px] text-[var(--ink-muted)]">
              不吃耗技
            </span>
            <SwitchToggle
              checked={input.ignoresTeamSp}
              ariaLabel="不吃全队耗技转化"
              onChange={(ignoresTeamSp) =>
                setInput((p) => ({ ...p, ignoresTeamSp }))
              }
            />
          </label>
        </div>

        {!input.ignoresTeamSp && (
          <div className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
            <span className="text-[11px] text-[var(--ink-muted)]">
              全队净耗格数 (+{calc.spBase.toFixed(1)}能)
            </span>
            <div className="inline-flex items-center gap-1">
              <button
                type="button"
                aria-label="减少净耗格数"
                onClick={() =>
                  setInput((p) => ({
                    ...p,
                    netSpBars: Math.max(0, Math.round((p.netSpBars - 1) * 10) / 10),
                  }))
                }
                className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
              >
                <Minus className="h-3 w-3" />
              </button>
              <input
                type="number"
                min={0}
                max={25}
                step={0.5}
                value={input.netSpBars}
                aria-label="全队净耗技力格数"
                onChange={(e) =>
                  setInput((p) => ({
                    ...p,
                    netSpBars: Math.max(0, Number(e.target.value) || 0),
                  }))
                }
                className="w-11 bg-transparent text-center font-bold text-[var(--ink)] focus:outline-none"
              />
              <span className="text-[11px] text-[var(--ink-muted)]">格</span>
              <button
                type="button"
                aria-label="增加净耗格数"
                onClick={() =>
                  setInput((p) => ({
                    ...p,
                    netSpBars: Math.round((p.netSpBars + 1) * 10) / 10,
                  }))
                }
                className="inline-flex h-5 w-5 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]"
              >
                <Plus className="h-3 w-3" />
              </button>
            </div>
          </div>
        )}

        <div className="grid grid-cols-2 gap-2">
          <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
            <span className="text-[11px] text-[var(--ink-muted)]">
              战技基础能
            </span>
            <input
              type="number"
              min={0}
              max={300}
              step={5}
              value={input.battleBase}
              aria-label="战技基础回能"
              onChange={(e) =>
                setInput((p) => ({
                  ...p,
                  battleBase: Math.max(0, Number(e.target.value) || 0),
                }))
              }
              className="w-12 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
            />
          </label>

          <label className="flex h-8 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2">
            <span className="text-[11px] text-[var(--ink-muted)]">
              连携基础能
            </span>
            <input
              type="number"
              min={0}
              max={300}
              step={5}
              value={input.comboBase}
              aria-label="连携基础回能"
              onChange={(e) =>
                setInput((p) => ({
                  ...p,
                  comboBase: Math.max(0, Number(e.target.value) || 0),
                }))
              }
              className="w-12 bg-transparent text-right font-bold text-[var(--ink)] focus:outline-none"
            />
          </label>
        </div>

        <div className="rounded border border-[var(--accent)]/55 bg-[var(--surface)] p-2.5">
          <div className="flex items-baseline justify-between">
            <span className="text-[11px] text-[var(--ink-muted)]">
              总受充能基础能 {calc.scalableBase.toFixed(1)} → 所需充能
            </span>
            <span className="font-display-num text-lg font-bold text-[var(--ink)]">
              {(calc.requiredEff * 100).toFixed(1)}%
            </span>
          </div>

          {focusPanel && (
            <div className="mt-1 flex items-center justify-between border-t border-[var(--border-subtle)] pt-1 text-[11px]">
              <span className="text-[var(--ink-secondary)]">
                {focusSlot.operatorName}当前{" "}
                {(focusPanel.ultChargeEff * 100).toFixed(1)}%
              </span>
              {focusPanel.ultChargeEff + CHARGE_EPS >= calc.requiredEff ? (
                <span className="font-semibold text-[var(--ok)]">
                  已超出 +
                  {Math.max(
                    0,
                    (focusPanel.ultChargeEff - calc.requiredEff) * 100
                  ).toFixed(1)}
                  %
                </span>
              ) : (
                <span className="font-bold text-[var(--warn)]">
                  还差{" "}
                  {((calc.requiredEff - focusPanel.ultChargeEff) * 100).toFixed(
                    1
                  )}
                  %
                </span>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
