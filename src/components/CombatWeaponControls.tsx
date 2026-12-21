import { useRef, useState } from "react";
import { ChevronDown, Minus, Plus } from "lucide-react";
import {
  COMBAT_CATALOG,
  decomposeWeaponRanks,
  formatWeaponPotentialLabel,
  weaponRanksForEssencePreset,
  weaponRanksForPotential,
} from "../lib/combat";
import {
  rarityColorVar,
  ResponsivePopover,
  usePopoverDismiss,
} from "./OperatorControls";

const WEAPON_POTENTIAL_STEPS = [0, 1, 2, 3, 4, 5] as const;

const ESSENCE_PRESETS = [
  { key: "flawless", label: "毕业基质", hint: "+5/+5/+3" },
  { key: "transitional", label: "过渡", hint: "+2/+2/+1" },
  { key: "none", label: "无基质", hint: "白板" },
] as const;

const TERM_KIND_LABELS = ["基础", "附加", "特性"] as const;

/**
 * Unified Endfield Weapon Potential (`0潜..满潜`) & Essence Term Ranks (`1..9`) popover control.
 * Replaces legacy Genshin-style `精1..精6` flat dropdowns on Squad Cards and Fine-Tune drawers.
 */
export function WeaponPotentialControl({
  operatorName,
  weaponId,
  weaponRanks,
  align = "right",
  onChangeRanks,
}: {
  operatorName: string;
  weaponId: string;
  weaponRanks: readonly [number, number, number];
  align?: "left" | "right";
  onChangeRanks: (nextRanks: [number, number, number]) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const wpn = COMBAT_CATALOG.weapons[weaponId];
  const { potential, essencePreset, ranks } = decomposeWeaponRanks(weaponRanks);
  const potShort = formatWeaponPotentialLabel(potential);
  const hasNonDefaultEssence = essencePreset !== "flawless";

  const triggerText =
    essencePreset === "flawless"
      ? potShort
      : essencePreset === "none"
        ? `${potShort} 白板`
        : `${potShort} ${ranks.join("/")}`;

  const skillEntries = wpn?.skills ?? [];

  return (
    <div ref={wrapRef} className="relative inline-flex h-full min-h-7 shrink-0">
      <button
        type="button"
        aria-label={`${operatorName} 武器潜能与基质`}
        aria-expanded={open}
        title={`武器潜能：${potShort} / 词条等级 ${ranks.join("/")}（点击调整潜能 0-5 与基质词条）`}
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full cursor-pointer items-center gap-1 rounded border px-1.5 text-xs font-semibold tabular-nums whitespace-nowrap transition-colors ${
          open
            ? "border-[var(--ink)] bg-[var(--surface)] text-[var(--ink)] shadow-2xs"
            : potential > 0 || hasNonDefaultEssence
              ? "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink)] hover:border-[var(--ink)]"
              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink)] hover:border-[var(--border-strong)]"
        }`}
      >
        <span>{triggerText}</span>
        <ChevronDown className="h-3 w-3 shrink-0 text-[var(--ink-muted)]" />
      </button>

      <ResponsivePopover
        open={open}
        title={`${operatorName} 武器潜能与基质`}
        onClose={() => setOpen(false)}
        desktopClassName={`absolute ${
          align === "right" ? "right-0" : "left-0"
        } top-[calc(100%+4px)] z-50 w-72 max-w-[calc(100vw-1.5rem)] rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2.5 shadow-xl`}
      >
          {/* Header: Weapon Identity + Live Ranks Summary */}
          <div className="mb-2 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-1.5">
            <div className="flex min-w-0 items-center gap-1.5">
              {wpn?.icon && (
                <img
                  src={wpn.icon}
                  alt={wpn.name}
                  loading="lazy"
                  draggable={false}
                  className="h-5 w-5 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain"
                />
              )}
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                {wpn ? wpn.name.replace(/\u00b7/g, " ") : "当前武器"}
              </span>
              {wpn && (
                <span
                  className="shrink-0 text-[11px] font-semibold tabular-nums"
                  style={{ color: rarityColorVar(wpn.rarity) }}
                >
                  {wpn.rarity}★
                </span>
              )}
            </div>
            <span className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.2 font-display-num text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
              词条 {ranks.join(" / ")}
            </span>
          </div>

          {/* Section 1: Weapon Potential 0..5 + Direct Numeric Input */}
          <div className="space-y-1">
            <div className="flex items-center justify-between gap-2 text-[11px]">
              <span className="font-semibold text-[var(--ink-secondary)]">
                武器潜能
              </span>
              <label className="inline-flex items-center gap-1 text-[10.5px] text-[var(--ink-muted)]">
                <span>输入</span>
                <input
                  type="number"
                  min={0}
                  max={5}
                  aria-label={`${operatorName} 武器潜能数值`}
                  value={potential}
                  onChange={(e) => {
                    const nextPot = Math.max(
                      0,
                      Math.min(5, Math.round(Number(e.target.value) || 0))
                    );
                    onChangeRanks(weaponRanksForPotential(nextPot, ranks));
                  }}
                  className="h-5 w-8 rounded border border-[var(--border)] bg-[var(--surface-subtle)] text-center text-[11px] font-bold tabular-nums text-[var(--ink)] focus:border-[var(--ink)] focus:outline-none"
                />
                <span>潜</span>
              </label>
            </div>

            <div className="grid grid-cols-6 gap-1">
              {WEAPON_POTENTIAL_STEPS.map((pot) => {
                const active = potential === pot;
                return (
                  <button
                    key={pot}
                    type="button"
                    onClick={() =>
                      onChangeRanks(weaponRanksForPotential(pot, ranks))
                    }
                    className={`h-8 rounded border text-xs tabular-nums transition-colors sm:h-6.5 sm:text-[11px] ${
                      active
                        ? "border-[var(--ink)] bg-[var(--ink)] font-bold text-[var(--surface)]"
                        : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {pot === 5 ? "满潜" : `${pot}潜`}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Section 2: Essence Quality Presets + Named 3-Skill Rank Steppers */}
          <div className="mt-2.5 space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
            <div className="flex items-center justify-between gap-1">
              <span className="text-[11px] font-semibold text-[var(--ink-secondary)]">
                基质与词条
              </span>
              <div className="inline-flex items-center gap-1">
                {ESSENCE_PRESETS.map((preset) => {
                  const active = essencePreset === preset.key;
                  return (
                    <button
                      key={preset.key}
                      type="button"
                      title={`${preset.label} (${preset.hint})`}
                      onClick={() =>
                        onChangeRanks(
                          weaponRanksForEssencePreset(preset.key, potential)
                        )
                      }
                      className={`h-7 rounded border px-2 text-[11px] transition-colors sm:h-5.5 sm:px-1.5 sm:text-[10.5px] ${
                        active
                          ? "border-[var(--ink)] bg-[var(--surface-subtle)] font-bold text-[var(--ink)]"
                          : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 font-medium text-[var(--ink-muted)] hover:border-[var(--border)] hover:text-[var(--ink)]"
                      }`}
                    >
                      {preset.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="space-y-1">
              {[0, 1, 2].map((idx) => {
                const sk = skillEntries[idx];
                if (!sk && idx >= Math.max(2, skillEntries.length)) {
                  return null;
                }
                const curLv = ranks[idx] ?? 4;
                const skLabel = sk
                  ? sk.name.replace(/\u00b7/g, " ")
                  : `词条 ${idx + 1}`;
                const kindTag =
                  idx + 1 === skillEntries.length
                    ? "特性"
                    : (TERM_KIND_LABELS[idx] ?? "属性");

                const setTermLv = (nextLv: number) => {
                  const clamped = Math.max(1, Math.min(9, nextLv));
                  const next: [number, number, number] = [...ranks];
                  next[idx] = clamped;
                  onChangeRanks(next);
                };

                return (
                  <div
                    key={idx}
                    className="flex h-8.5 items-center justify-between gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/50 px-2 text-xs sm:h-6.5 sm:px-1.5 sm:text-[11px]"
                  >
                    <div className="flex min-w-0 items-center gap-1">
                      <span className="shrink-0 rounded-xs bg-[var(--surface)] px-1 py-0.2 text-[10px] font-medium text-[var(--ink-muted)] sm:text-[9.5px]">
                        {kindTag}
                      </span>
                      <span className="truncate font-medium text-[var(--ink)]">
                        {skLabel}
                      </span>
                    </div>

                    <div className="inline-flex shrink-0 items-center gap-1 tabular-nums sm:gap-0.5">
                      <button
                        type="button"
                        disabled={curLv <= 1}
                        aria-label={`${skLabel} 降一级`}
                        onClick={() => setTermLv(curLv - 1)}
                        className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-30 sm:h-5 sm:w-5"
                      >
                        <Minus className="h-3 w-3 sm:h-2.5 sm:w-2.5" />
                      </button>
                      <span className="w-8 text-center font-bold text-[var(--ink)]">
                        Lv.{curLv}
                      </span>
                      <button
                        type="button"
                        disabled={curLv >= 9}
                        aria-label={`${skLabel} 升一级`}
                        onClick={() => setTermLv(curLv + 1)}
                        className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)] disabled:opacity-30 sm:h-5 sm:w-5"
                      >
                        <Plus className="h-3 w-3 sm:h-2.5 sm:w-2.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
      </ResponsivePopover>
    </div>
  );
}

/**
 * Compact inline weapon potential stepper + quick-pick popover (`0潜..满潜`)
 * for per-row weapon comparison inside `WeaponSpreadsheetSheet`.
 */
export function WeaponPotentialInlineControl({
  weaponName,
  value,
  isOverridden = false,
  onChange,
}: {
  weaponName: string;
  value: number;
  isOverridden?: boolean;
  onChange: (nextPotential: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const clamped = Math.max(0, Math.min(5, Math.round(value)));

  return (
    <div
      ref={wrapRef}
      className="relative inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] tabular-nums sm:h-6"
    >
      <button
        type="button"
        disabled={clamped <= 0}
        aria-label={`${weaponName} 降低潜能`}
        onClick={() => onChange(Math.max(0, clamped - 1))}
        className="inline-flex h-full w-6 items-center justify-center border-r border-[var(--border-subtle)] text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-30 sm:w-5"
      >
        <Minus className="h-2.5 w-2.5" />
      </button>

      <button
        type="button"
        aria-label={`${weaponName} 选择对比潜能`}
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full min-w-11 cursor-pointer items-center justify-center px-1.5 text-[11px] transition-colors ${
          isOverridden
            ? "bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
            : "font-semibold text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
        }`}
      >
        {formatWeaponPotentialLabel(clamped)}
      </button>

      <button
        type="button"
        disabled={clamped >= 5}
        aria-label={`${weaponName} 提升潜能`}
        onClick={() => onChange(Math.min(5, clamped + 1))}
        className="inline-flex h-full w-6 items-center justify-center border-l border-[var(--border-subtle)] text-[var(--ink-secondary)] transition-colors hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)] disabled:opacity-30 sm:w-5"
      >
        <Plus className="h-2.5 w-2.5" />
      </button>

      <ResponsivePopover
        open={open}
        title={`${weaponName} 对比潜能`}
        onClose={() => setOpen(false)}
        desktopClassName="absolute left-1/2 top-[calc(100%+4px)] z-40 flex -translate-x-1/2 items-center gap-0.5 rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-1 shadow-lg"
      >
        <div className="grid grid-cols-6 gap-1 sm:contents">
          {WEAPON_POTENTIAL_STEPS.map((pot) => {
            const active = clamped === pot;
            return (
              <button
                key={pot}
                type="button"
                onClick={() => {
                  onChange(pot);
                  setOpen(false);
                }}
                className={`h-8 rounded border border-[var(--border-subtle)] px-1.5 text-xs whitespace-nowrap transition-colors sm:h-6 sm:border-0 sm:text-[11px] ${
                  active
                    ? "bg-[var(--ink)] font-bold text-[var(--surface)]"
                    : "font-medium text-[var(--ink-secondary)] hover:bg-[var(--surface-subtle)] hover:text-[var(--ink)]"
                }`}
              >
                {formatWeaponPotentialLabel(pot)}
              </button>
            );
          })}
        </div>
      </ResponsivePopover>
    </div>
  );
}
