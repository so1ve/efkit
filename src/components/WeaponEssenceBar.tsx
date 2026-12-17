import { Check, Plus } from "lucide-react";
import {
  ESSENCE_CATALOG,
  shortPrimName,
  termName,
  type EssenceRouteStop,
  type EssenceWeapon,
} from "../lib/essence-data";
import { SlashDivider } from "./OperatorControls";

export function EssenceTermPills({
  terms,
}: {
  terms: readonly [string, string, string];
}) {
  return (
    <span className="inline-flex flex-wrap items-center gap-1 text-[10px]">
      <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-medium text-[var(--ink-secondary)]">
        {termName(terms[0])}
      </span>
      <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-medium text-[var(--ink-secondary)]">
        {termName(terms[1])}
      </span>
      <span className="rounded border border-[var(--accent)]/50 bg-[var(--accent-bg)] px-1.5 py-0.5 font-semibold text-[var(--ink)]">
        {termName(terms[2])}
      </span>
    </span>
  );
}

/**
 * Shared non-destructive weapon essence status & farming recommendation strip.
 * Used across UpgradePlanner (`compact=false`) and RosterPage (`compact=true`).
 */
export function WeaponEssenceBar({
  weapon,
  stop,
  graduated,
  inEssenceList,
  compact = false,
  onToggleGraduated,
  onToggleInEssenceList,
}: {
  weapon: EssenceWeapon;
  stop: EssenceRouteStop | null;
  graduated: boolean;
  inEssenceList: boolean;
  compact?: boolean;
  onToggleGraduated: () => void;
  onToggleInEssenceList: () => void;
}) {
  const jointCount = stop?.plan.matchedTargets.length ?? 0;

  if (compact) {
    return (
      <div className="flex flex-wrap items-center justify-between gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2 py-1.5 text-[11px]">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-[10px] text-[var(--ink-secondary)]">
          <img
            src={ESSENCE_CATALOG.essenceIcon}
            alt="基质"
            className="h-3.5 w-3.5 shrink-0 object-contain"
          />
          <EssenceTermPills terms={weapon.terms} />
          {!graduated && stop && (
            <span className="text-[var(--ink-muted)]">
              ({stop.spot.shortName}{" "}
              {stop.plan.primThree.map(shortPrimName).join("/")}+锁
              {termName(stop.plan.lockTermId)})
            </span>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={onToggleGraduated}
            title={
              graduated
                ? "点击恢复为待刷基质"
                : "标记该武器已刷出完美三词条基质（全局同步）"
            }
            className={`inline-flex h-5 items-center gap-0.5 rounded border px-1.5 text-[10px] font-semibold leading-none transition-colors ${
              graduated
                ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
            }`}
          >
            <Check className="h-2.5 w-2.5" />
            <span>{graduated ? "珠子已毕业" : "珠子毕业"}</span>
          </button>
          <button
            type="button"
            onClick={onToggleInEssenceList}
            title={
              inEssenceList
                ? "已在「基质联刷」清单中，点击移出（不影响其他武器）"
                : "并入「基质联刷」清单（不清空原有武器、不跳转页面）"
            }
            className={`inline-flex h-5 items-center gap-0.5 rounded border px-1.5 text-[10px] font-medium leading-none transition-colors ${
              inEssenceList
                ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            }`}
          >
            {inEssenceList ? (
              <>
                <Check className="h-2.5 w-2.5" />
                <span>联刷中</span>
              </>
            ) : (
              <>
                <Plus className="h-2.5 w-2.5" />
                <span>刷珠子</span>
              </>
            )}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2.5 py-1.5 text-[11px]">
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        <span className="inline-flex items-center gap-1 font-semibold text-[var(--ink-secondary)]">
          <img
            src={ESSENCE_CATALOG.essenceIcon}
            alt="基质"
            className="h-3.5 w-3.5 shrink-0 object-contain"
          />
          <span>专武基质</span>
        </span>

        <EssenceTermPills terms={weapon.terms} />

        {graduated ? (
          <span className="font-medium text-[var(--ok)]">已刷齐毕业基质</span>
        ) : stop ? (
          <span className="inline-flex flex-wrap items-center gap-1 text-[var(--ink-secondary)]">
            <SlashDivider />
            <span>
              刷
              <strong className="font-semibold text-[var(--ink)]">
                「{stop.spot.shortName}」
              </strong>
              预刻写{" "}
              <strong className="font-semibold text-[var(--ink)]">
                {stop.plan.primThree.map(shortPrimName).join("/")}
              </strong>{" "}
              + 锁
              <strong className="mx-0.5 rounded-xs bg-[var(--accent-bright)] px-1 py-0.5 text-[10px] font-bold text-[var(--accent-ink)]">
                {termName(stop.plan.lockTermId)}
              </strong>
            </span>
            {jointCount > 1 && (
              <span className="rounded-xs bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-[var(--ok)]">
                队列联刷 {jointCount} 把{" "}
                {(stop.plan.hitProbPerDrop * 100).toFixed(1)}%
              </span>
            )}
          </span>
        ) : null}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <button
          type="button"
          onClick={onToggleGraduated}
          title={
            graduated
              ? "点击恢复为待刷基质"
              : "标记该武器已刷出完美三词条基质（全局同步）"
          }
          className={`inline-flex h-6 items-center gap-1 rounded border px-2 text-[11px] font-semibold leading-none transition-colors ${
            graduated
              ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <Check className="h-3 w-3" />
          <span>{graduated ? "珠子已毕业" : "珠子毕业"}</span>
        </button>

        <button
          type="button"
          onClick={onToggleInEssenceList}
          title={
            inEssenceList
              ? "已在「基质联刷」清单中，点击移出（不影响其他武器）"
              : "并入「基质联刷」清单（不清空原有武器、不跳转页面）"
          }
          className={`inline-flex h-6 items-center gap-1 rounded border px-2 text-[11px] font-medium leading-none transition-colors ${
            inEssenceList
              ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          {inEssenceList ? (
            <>
              <Check className="h-3 w-3" />
              <span>已在联刷</span>
            </>
          ) : (
            <>
              <Plus className="h-3 w-3" />
              <span>并入联刷</span>
            </>
          )}
        </button>
      </div>
    </div>
  );
}
