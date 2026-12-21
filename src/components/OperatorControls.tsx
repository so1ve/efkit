import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, Search, X } from "lucide-react";
import {
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  formatSkillLevel,
  LEVEL_MILESTONES,
  minBreakForLevel,
  getPlannerOperator,
  PLANNER_CATALOG,
  weaponsForOperator,
  type CatalogWeapon,
} from "../lib/planner-data";
import { clearEfkitDrag, startEfkitDrag } from "../lib/dnd";
import { ESSENCE_CATALOG, shortPrimName, termName } from "../lib/essence-data";

export const WEAPON_TYPE_LABEL: Record<number, string> = {
  1: "单手剑",
  2: "施术单元",
  3: "双手剑",
  5: "长柄武器",
  6: "手铳",
};

export const ELITE_LABELS = ["E0", "E1", "E2", "E3", "E4"] as const;
export const BREAK_LABELS = ["突0", "突1", "突2", "突3", "突4"] as const;

export function rarityColorVar(rarity: number): string {
  if (rarity >= 6) return "var(--rarity-6)";
  if (rarity === 5) return "var(--rarity-5)";
  if (rarity === 4) return "var(--rarity-4)";
  return "var(--cat-op)";
}

export function formatWan(val: number): string {
  if (val <= 0) return "0";
  if (val < 10_000) return `${(val / 1000).toFixed(1)}千`;
  return `${(val / 10_000).toFixed(1)}万`;
}

/**
 * SSR-safe mobile viewport hook (`< 640px` by default).
 */
export function useIsMobileViewport(query = "(max-width: 639px)"): boolean {
  const [matches, setMatches] = useState<boolean>(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return false;
    }
    return window.matchMedia(query).matches;
  });

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      typeof window.matchMedia !== "function"
    ) {
      return;
    }
    const mql = window.matchMedia(query);
    const update = () => setMatches(mql.matches);
    update();
    mql.addEventListener("change", update);
    return () => mql.removeEventListener("change", update);
  }, [query]);

  return matches;
}

/**
 * Dismisses an open popover/dropdown when pressing outside all `refs` or pressing Escape.
 */
export function usePopoverDismiss(
  open: boolean,
  onClose: () => void,
  refs: ReadonlyArray<RefObject<HTMLElement | null>>
): void {
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const refsRef = useRef(refs);
  refsRef.current = refs;

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (
        target instanceof Element &&
        target.closest("[data-ef-sheet-content]")
      ) {
        return;
      }
      const inside = refsRef.current.some(
        (r) => r.current && r.current.contains(target)
      );
      if (!inside) {
        onCloseRef.current();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onCloseRef.current();
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);
}

/**
 * Renders an anchored absolute dropdown on `sm:` and up, and portals a viewport-safe,
 * thumb-friendly bottom sheet on mobile (`< 640px`) so menus never clip off narrow cards.
 */
export function ResponsivePopover({
  open,
  title,
  onClose,
  desktopClassName,
  role,
  ariaLabel,
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  desktopClassName: string;
  role?: string;
  ariaLabel?: string;
  children: ReactNode;
}) {
  const isMobile = useIsMobileViewport();

  if (!open) return null;

  if (!isMobile || typeof document === "undefined") {
    return (
      <div role={role} aria-label={ariaLabel} className={desktopClassName}>
        {children}
      </div>
    );
  }

  return createPortal(
    <div
      data-ef-sheet-content="true"
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/50 backdrop-blur-[1.5px]"
      onClick={onClose}
    >
      <div
        role={role ?? "dialog"}
        aria-modal="true"
        aria-label={ariaLabel ?? title}
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[80dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl"
      >
        <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5">
          <span
            aria-hidden="true"
            className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
          />
        </div>
        <header className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2">
          <span className="truncate text-xs font-bold text-[var(--ink)]">
            {title}
          </span>
          <button
            type="button"
            onClick={onClose}
            aria-label="关闭弹窗"
            className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </header>
        <div className="flex-1 overflow-y-auto overscroll-contain p-3 pb-[max(0.85rem,env(safe-area-inset-bottom))]">
          {children}
        </div>
      </div>
    </div>,
    document.body
  );
}

export function SlashDivider() {
  return (
    <span aria-hidden="true" className="mx-1.5 text-[var(--border-strong)]">
      /
    </span>
  );
}

export function ItemIconBox({
  icon,
  name,
  rarity,
  size = "md",
}: {
  icon: string;
  name: string;
  rarity: number;
  size?: "sm" | "md";
}) {
  const dim = size === "sm" ? "h-7 w-7 p-0.5" : "h-9 w-9 p-1";
  return (
    <div
      className={`relative flex shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] ${dim}`}
      style={{
        borderBottomWidth: "2px",
        borderBottomColor: rarityColorVar(rarity),
      }}
    >
      <img src={icon} alt={name} className="h-full w-full object-contain" />
    </div>
  );
}

export function SearchInput({
  value,
  onChange,
  placeholder,
  size = "sm",
  surface = "subtle",
  allowClear = false,
  inputRef,
  className = "",
  ariaLabel,
}: {
  value: string;
  onChange: (next: string) => void;
  placeholder: string;
  size?: "sm" | "md";
  surface?: "raised" | "subtle";
  allowClear?: boolean;
  inputRef?: RefObject<HTMLInputElement | null>;
  className?: string;
  ariaLabel?: string;
}) {
  const hCls = size === "md" ? "h-9 sm:h-8" : "h-8.5 sm:h-7";
  const bgCls =
    surface === "subtle" ? "bg-[var(--surface-subtle)]" : "bg-[var(--surface)]";
  const prCls = allowClear && value ? "pr-8 sm:pr-7" : "pr-2.5";

  return (
    <div className={`relative ${className}`}>
      <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ink-muted)]" />
      <input
        ref={inputRef}
        type="text"
        value={value}
        aria-label={ariaLabel}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        className={`${hCls} w-full rounded border border-[var(--border)] ${bgCls} pl-8 ${prCls} text-base sm:text-xs text-[var(--ink)] placeholder:text-[var(--ink-muted)] focus:border-[var(--border-strong)] focus:outline-none`}
      />
      {allowClear && value && (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label="清空搜索"
          className="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--ink-muted)] hover:text-[var(--ink)]"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      )}
    </div>
  );
}

export function SwitchToggle({
  checked,
  onChange,
  ariaLabel,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  ariaLabel: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-label={ariaLabel}
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors ${
        checked ? "bg-[var(--accent-bright)]" : "bg-[var(--border-strong)]/60"
      }`}
    >
      <span
        className={`inline-block h-3.5 w-3.5 rounded-full bg-[var(--surface)] shadow-xs transition-transform ${
          checked ? "translate-x-[18px]" : "translate-x-[3px]"
        }`}
      />
    </button>
  );
}

export function CheckFillButton({
  filled,
  fillAmount,
  itemName,
  onToggle,
}: {
  filled: boolean;
  fillAmount: number;
  itemName: string;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      title={
        filled
          ? "清零此项库存"
          : `一键标为已齐（填入 ${Math.ceil(fillAmount)}）`
      }
      aria-label={
        filled ? `清零 ${itemName} 库存` : `将 ${itemName} 标为已齐`
      }
      onClick={onToggle}
      className={`flex h-7 w-7 items-center justify-center rounded border text-[11px] font-semibold transition-colors ${
        filled
          ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
          : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
      }`}
    >
      <Check className="h-3.5 w-3.5" />
    </button>
  );
}

export function SegmentedControl<T extends string | number>({
  value,
  options,
  onChange,
  size = "sm",
  fullWidth = false,
  ariaLabel,
}: {
  value: T;
  options: readonly { value: T; label: string; title?: string; disabled?: boolean }[];
  onChange: (next: T) => void;
  size?: "sm" | "md";
  fullWidth?: boolean;
  ariaLabel?: string;
}) {
  const heightCls = size === "md" ? "h-8" : "h-7";
  const wrapCls = fullWidth ? "flex w-full" : "inline-flex";
  const btnWidthCls = fullWidth ? "flex-1" : "";
  return (
    <div
      role="group"
      aria-label={ariaLabel}
      className={`${wrapCls} ${heightCls} no-scrollbar max-w-full items-center overflow-x-auto rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5`}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={String(opt.value)}
            type="button"
            title={opt.title}
            disabled={opt.disabled}
            onClick={() => onChange(opt.value)}
            className={`${btnWidthCls} h-full whitespace-nowrap rounded-xs px-2 text-xs tabular-nums transition-colors disabled:opacity-25 ${
              active
                ? "bg-[var(--surface)] font-semibold text-[var(--ink)] shadow-2xs"
                : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

/**
 * Unified h-7 (28px) integrated `[Lv. 80]` input box.
 * Eliminates floating label baseline drift and OS spinbutton padding offset.
 */
export function LevelInput({
  value,
  min = 1,
  max = 90,
  ariaLabel,
  onChange,
  surface = "raised",
  compact = false,
}: {
  value: number;
  min?: number;
  max?: number;
  ariaLabel: string;
  onChange: (nextLevel: number) => void;
  surface?: "raised" | "subtle";
  compact?: boolean;
}) {
  const bg =
    surface === "subtle" ? "bg-[var(--surface-subtle)]" : "bg-[var(--surface)]";
  const widthCls = compact ? "w-[58px] px-1.5" : "w-[68px] px-2";
  return (
    <label
      className={`inline-flex h-7 ${widthCls} shrink-0 items-center justify-between rounded border border-[var(--border)] ${bg} focus-within:border-[var(--border-strong)]`}
    >
      <span className="select-none text-[11px] font-medium text-[var(--ink-muted)]">
        Lv.
      </span>
      <input
        type="number"
        min={min}
        max={max}
        aria-label={ariaLabel}
        value={value}
        onChange={(e) => {
          const lv = Math.max(min, Math.min(max, Number(e.target.value) || min));
          onChange(lv);
        }}
        className="w-7 bg-transparent text-right text-xs font-semibold tabular-nums text-[var(--ink)] focus:outline-none"
      />
    </label>
  );
}

/**
 * Custom popover dropdown menu with consistent h-7 / h-8 height, single crisp chevron,
 * and zero OS-native `<select>` arrow or line-wrap artifacts.
 */
export function SelectMenu<T extends string | number>({
  value,
  options,
  ariaLabel,
  size = "sm",
  surface = "raised",
  highlighted = false,
  compact = false,
  borderless = false,
  align = "left",
  className = "",
  onChange,
}: {
  value: T;
  options: readonly {
    value: T;
    label: string;
    triggerLabel?: string;
    icon?: string;
  }[];
  ariaLabel: string;
  size?: "sm" | "md";
  surface?: "raised" | "subtle";
  highlighted?: boolean;
  compact?: boolean;
  borderless?: boolean;
  align?: "left" | "right";
  className?: string;
  onChange: (next: T) => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const current = options.find((o) => o.value === value) ?? options[0];
  const hCls = size === "md" ? "h-8" : "h-7";
  const padCls = compact ? "gap-1 px-1.5" : "gap-1.5 px-2";
  const bgCls = borderless
    ? "border-0 bg-transparent"
    : highlighted
      ? "border border-[var(--accent)] bg-[var(--accent-bg)] hover:border-[var(--border-strong)]"
      : surface === "subtle"
        ? "border border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]"
        : "border border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)]";

  return (
    <div ref={wrapRef} className={`relative inline-flex ${hCls} ${className}`}>
      <button
        type="button"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full w-full items-center justify-between rounded ${padCls} text-xs font-semibold tabular-nums whitespace-nowrap text-[var(--ink)] transition-colors ${bgCls}`}
      >
        <span className="inline-flex min-w-0 items-center gap-1.5">
          {current?.icon && (
            <img
              src={current.icon}
              alt=""
              className="h-4.5 w-4.5 shrink-0 rounded-xs border border-[var(--border-subtle)] bg-[#1e2026] object-cover"
            />
          )}
          <span className="truncate">
            {current?.triggerLabel ?? current?.label ?? String(value)}
          </span>
        </span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
      </button>

      <ResponsivePopover
        open={open}
        title={ariaLabel}
        role="listbox"
        ariaLabel={ariaLabel}
        onClose={() => setOpen(false)}
        desktopClassName={`absolute ${
          align === "right" ? "right-0" : "left-0"
        } z-30 mt-1 max-h-64 w-max min-w-full max-w-[min(360px,calc(100vw-2rem))] overflow-y-auto rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-1 shadow-lg`}
      >
        <div className="space-y-0.5">
          {options.map((opt) => {
            const active = opt.value === value;
            return (
              <button
                key={String(opt.value)}
                type="button"
                role="option"
                aria-selected={active}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
                className={`flex min-h-9 w-full items-center justify-between gap-2 rounded px-2.5 py-1.5 text-left text-xs tabular-nums transition-colors sm:min-h-0 sm:px-2 sm:py-1 ${
                  active
                    ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                    : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <span className="flex min-w-0 items-center gap-2">
                  {opt.icon && (
                    <img
                      src={opt.icon}
                      alt=""
                      className="h-5 w-5 shrink-0 rounded-xs border border-[var(--border-subtle)] bg-[#1e2026] object-cover"
                    />
                  )}
                  <span className="truncate">{opt.label}</span>
                </span>
                {active && (
                  <Check className="h-3.5 w-3.5 shrink-0 text-[var(--ink)] sm:hidden" />
                )}
              </button>
            );
          })}
        </div>
      </ResponsivePopover>
    </div>
  );
}

/**
 * Shared h-7 (28px) skill level selector (`Lv.1` .. `专三`) built on SelectMenu.
 */
export function SkillLevelSelect({
  value,
  minLevel = 1,
  maxLevel,
  ariaLabel,
  prefix,
  compact = false,
  highlightMastery = false,
  surface = "raised",
  className = "",
  onChange,
}: {
  value: number;
  minLevel?: number;
  maxLevel: number;
  ariaLabel: string;
  prefix?: string;
  compact?: boolean;
  highlightMastery?: boolean;
  surface?: "raised" | "subtle";
  className?: string;
  onChange: (nextLevel: number) => void;
}) {
  const hi = Math.max(minLevel, maxLevel);
  const options = useMemo(
    () =>
      Array.from({ length: hi - minLevel + 1 }, (_, i) => {
        const lv = minLevel + i;
        const formatted = formatSkillLevel(lv);
        const shortLv = lv <= 9 ? String(lv) : formatted;
        return {
          value: lv,
          label: prefix ? `${prefix} ${formatted}` : formatted,
          triggerLabel: prefix ? `${prefix} ${shortLv}` : formatted,
        };
      }),
    [minLevel, hi, prefix]
  );

  return (
    <SelectMenu
      value={value}
      options={options}
      ariaLabel={ariaLabel}
      surface={surface}
      compact={compact}
      highlighted={highlightMastery && value >= 10}
      className={className}
      onChange={onChange}
    />
  );
}

/**
 * Unified stage (`E0..E4` or `突0..突4`) + level (`[Lv. 80]` + optional milestone pills) control.
 * Reused across UpgradePlanner (operator & weapon current/target) and RosterPage.
 */
export function StageLevelControl({
  title,
  stageLabels,
  stage,
  minStage = 0,
  level,
  minLevel = 1,
  tone = "current",
  showMilestones = true,
  inline = false,
  ariaLabelPrefix,
  onChange,
}: {
  title?: string;
  stageLabels: readonly string[];
  stage: number;
  minStage?: number;
  level: number;
  minLevel?: number;
  tone?: "current" | "target";
  showMilestones?: boolean;
  inline?: boolean;
  ariaLabelPrefix: string;
  onChange: (nextStage: number, nextLevel: number) => void;
}) {
  const activeCls =
    tone === "target"
      ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
      : "bg-[var(--ink)] text-[var(--surface)]";

  const handleSelectStage = (s: number) => {
    const nextLv =
      tone === "current" && s === 0 && stage > 0
        ? Math.max(minLevel, 1)
        : Math.max(
            minLevel,
            ELITE_MIN_LEVEL[s],
            Math.min(ELITE_MAX_LEVEL[s], level)
          );
    onChange(s, nextLv);
  };

  const handleSelectLevel = (lv: number) => {
    const clamped = Math.max(minLevel, Math.min(90, lv));
    const nextStage =
      clamped > ELITE_MAX_LEVEL[stage] || clamped < ELITE_MIN_LEVEL[stage]
        ? Math.max(minStage, minBreakForLevel(clamped))
        : Math.max(minStage, stage);
    onChange(nextStage, clamped);
  };

  if (!showMilestones) {
    return (
      <div
        className={
          inline
            ? "inline-flex items-center gap-1.5"
            : "flex items-center justify-between gap-2"
        }
      >
        <div className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
          {stageLabels.map((label, s) => (
            <button
              key={label}
              type="button"
              disabled={s < minStage}
              onClick={() => handleSelectStage(s)}
              className={`h-full rounded-xs ${
                inline ? "px-1.5" : "px-2"
              } text-[11px] font-semibold tabular-nums transition-colors disabled:opacity-25 ${
                stage === s
                  ? activeCls
                  : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
        <LevelInput
          value={level}
          min={minLevel}
          max={90}
          compact={inline}
          surface="subtle"
          ariaLabel={`${ariaLabelPrefix}等级`}
          onChange={handleSelectLevel}
        />
      </div>
    );
  }

  return (
    <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 p-2.5 space-y-2">
      <div className="flex items-center justify-between gap-2 text-xs">
        <span className="font-semibold text-[var(--ink-secondary)]">{title}</span>
        <div className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5">
          {stageLabels.map((label, s) => (
            <button
              key={label}
              type="button"
              disabled={s < minStage}
              onClick={() => handleSelectStage(s)}
              className={`h-full rounded-xs px-1.5 text-[11px] font-semibold tabular-nums transition-colors disabled:opacity-25 ${
                stage === s
                  ? activeCls
                  : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2">
        <LevelInput
          value={level}
          min={minLevel}
          max={90}
          surface="raised"
          ariaLabel={`${ariaLabelPrefix}等级`}
          onChange={handleSelectLevel}
        />
        <div className="no-scrollbar inline-flex h-7 max-w-full items-center overflow-x-auto rounded border border-[var(--border)] bg-[var(--surface)] p-0.5">
          {LEVEL_MILESTONES.map((lv) => (
            <button
              key={lv}
              type="button"
              disabled={lv < minLevel}
              onClick={() => handleSelectLevel(lv)}
              className={`h-full min-w-[26px] rounded-xs px-1 text-[11px] font-semibold tabular-nums transition-colors disabled:opacity-25 ${
                level === lv
                  ? activeCls
                  : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
              }`}
            >
              {lv}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

/**
 * Shared visual weapon dropdown with real weapon icon, rarity star, and recommended tags.
 * Reused identically in both RosterPage and UpgradePlanner.
 */
export function WeaponPicker({
  operatorName,
  weaponId,
  fullWidth = false,
  surface = "raised",
  compactTrigger = false,
  borderless = false,
  onChange,
}: {
  operatorName: string;
  weaponId: string;
  fullWidth?: boolean;
  surface?: "raised" | "subtle";
  compactTrigger?: boolean;
  borderless?: boolean;
  onChange: (nextWeaponId: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const wrapRef = useRef<HTMLDivElement>(null);

  const op = getPlannerOperator(operatorName);
  const recIds = useMemo(() => new Set(op?.recommendedWeapons ?? []), [op]);
  const signatureId = op?.recommendedWeapons?.[0] ?? "";
  const options = useMemo(() => weaponsForOperator(operatorName), [operatorName]);
  const selected: CatalogWeapon | undefined =
    PLANNER_CATALOG.weapons[weaponId] ?? options[0];

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((w) => {
      const ew = ESSENCE_CATALOG.weapons[w.id];
      const termStr = ew
        ? `${ew.terms.map(termName).join(" ")} ${ew.specialtySkill}`
        : "";
      return `${w.name} ${termStr}`.toLowerCase().includes(q);
    });
  }, [options, query]);

  const bg = borderless
    ? "border-0 bg-transparent"
    : surface === "subtle"
      ? "border border-[var(--border)] bg-[var(--surface-subtle)] hover:border-[var(--border-strong)]"
      : "border border-[var(--border)] bg-[var(--surface-raised)] hover:border-[var(--border-strong)]";
  const triggerPadCls = compactTrigger ? "gap-1 px-1.5" : "gap-1.5 px-2";
  const innerGapCls = compactTrigger ? "gap-1" : "gap-1.5";

  return (
    <div ref={wrapRef} className={`relative ${fullWidth ? "min-w-0 flex-1" : ""}`}>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className={`inline-flex h-full min-h-7 items-center rounded ${bg} ${triggerPadCls} text-xs text-[var(--ink)] transition-colors ${
          fullWidth ? "w-full justify-between" : "max-w-full"
        }`}
      >
        <span className={`flex min-w-0 items-center ${innerGapCls}`}>
          {selected && (
            <img
              src={selected.icon}
              alt={selected.name}
              className="h-4.5 w-4.5 shrink-0 rounded-xs object-contain"
            />
          )}
          <span className="truncate font-semibold">
            {selected ? selected.name.replace(/\u00b7/g, " ") : "选择武器"}
          </span>
          {selected && (
            <span
              className="shrink-0 text-[11px] font-semibold tabular-nums"
              style={{ color: rarityColorVar(selected.rarity) }}
            >
              {selected.rarity}★
            </span>
          )}
          {!compactTrigger && selected && selected.id === signatureId ? (
            <span className="shrink-0 rounded-xs bg-[var(--accent-bg)] px-1 py-0.5 text-[10px] font-semibold leading-none text-[var(--ink)]">
              首推
            </span>
          ) : !compactTrigger && selected && recIds.has(selected.id) ? (
            <span className="shrink-0 rounded-xs bg-[var(--surface)] px-1 py-0.5 text-[10px] font-medium leading-none text-[var(--ink-secondary)]">
              适配
            </span>
          ) : null}
        </span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
      </button>

      <ResponsivePopover
        open={open}
        title={`${operatorName} 选择武器`}
        onClose={() => setOpen(false)}
        desktopClassName="absolute left-0 z-30 mt-1 w-80 max-w-[calc(100vw-2rem)] rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2 shadow-lg"
      >
        <SearchInput
          value={query}
          onChange={setQuery}
          allowClear
          placeholder={`搜索${WEAPON_TYPE_LABEL[op?.weaponType ?? 1] ?? "武器"}或词条（如 充能、夜幕）...`}
          className="mb-2 sm:mb-1.5"
        />
        <div className="space-y-1 sm:max-h-64 sm:space-y-0.5 sm:overflow-y-auto">
          {filtered.map((w) => {
            const active = w.id === selected?.id;
            const isSig = w.id === signatureId;
            const isRec = recIds.has(w.id);
            const ew = ESSENCE_CATALOG.weapons[w.id];
            const statLine = ew
              ? `${shortPrimName(ew.terms[0])} / ${shortPrimName(ew.terms[1])} / ${ew.specialtySkill.replace(/\u00b7/g, " ")}`
              : "";
            return (
              <button
                key={w.id}
                type="button"
                draggable
                onDragStart={(e) =>
                  startEfkitDrag(
                    e,
                    {
                      channel: "combat-weapon",
                      weaponId: w.id,
                      weaponName: w.name.replace(/\u00b7/g, " "),
                      weaponType: w.weaponType,
                    },
                    {
                      kind: "pill",
                      badge: "武器",
                      label: w.name.replace(/\u00b7/g, " "),
                      iconUrl: w.icon,
                    }
                  )
                }
                onDragEnd={clearEfkitDrag}
                onClick={() => {
                  onChange(w.id);
                  setOpen(false);
                  setQuery("");
                }}
                className={`flex min-h-11 w-full items-center gap-2.5 rounded px-2.5 py-2 text-left text-xs transition-colors sm:min-h-0 sm:gap-2 sm:px-2 sm:py-1.5 ${
                  active
                    ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                    : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <img
                  src={w.icon}
                  alt={w.name}
                  className="h-8 w-8 shrink-0 rounded-xs bg-[var(--surface-subtle)] object-contain sm:h-7 sm:w-7"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1">
                    <span className="truncate font-semibold">
                      {w.name.replace(/\u00b7/g, " ")}
                    </span>
                    {isSig ? (
                      <span className="shrink-0 rounded-xs bg-[var(--accent-bright)] px-1 py-0.5 text-[9.5px] font-bold leading-none text-[var(--accent-ink)]">
                        首推
                      </span>
                    ) : isRec ? (
                      <span className="shrink-0 rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] px-1 py-0.5 text-[9.5px] leading-none text-[var(--ink-secondary)]">
                        推荐
                      </span>
                    ) : null}
                  </div>
                  {statLine && (
                    <div className="mt-0.5 truncate text-[10.5px] font-normal text-[var(--ink-muted)]">
                      {statLine}
                    </div>
                  )}
                </div>
                <span
                  className="w-6 shrink-0 text-right text-[11px] font-semibold tabular-nums"
                  style={{ color: rarityColorVar(w.rarity) }}
                >
                  {w.rarity}★
                </span>
              </button>
            );
          })}
        </div>
      </ResponsivePopover>
    </div>
  );
}
