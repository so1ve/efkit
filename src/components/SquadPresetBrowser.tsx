import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import {
  Check,
  ChevronDown,
  ChevronUp,
  LayoutGrid,
  Lock,
  Plus,
  X,
} from "lucide-react";
import {
  COMBAT_SQUAD_PRESETS,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  FEATURED_SQUAD_PRESETS,
  ROLE_INTENT_LABELS,
  SQUAD_PRESET_GROUP_BY_KEY,
  SQUAD_PRESET_GROUPS,
  type CombatSquadPreset,
  type SquadMemberPreview,
  type SquadPresetGroup,
} from "../lib/combat";
import type { OperatorProfileEntry } from "../lib/profile";
import {
  rarityColorVar,
  SearchInput,
  useIsMobileViewport,
} from "./OperatorControls";

type PresetFilterKey =
  | "all"
  | "featured"
  | "wheelchair"
  | "budget"
  | SquadPresetGroup;

export interface SquadOperatorTileProps {
  member: SquadMemberPreview;
  size?: "sm" | "md";
  showWeapon?: boolean;
  owned?: boolean;
  queued?: boolean;
}

export function SquadOperatorTile({
  member,
  size = "md",
  showWeapon = true,
  owned,
  queued,
}: SquadOperatorTileProps) {
  const elemColor = ELEMENT_COLORS[member.element];
  const rarityColor = rarityColorVar(member.rarity);
  const portraitDim = size === "sm" ? "h-10 w-10" : "h-12 w-12";
  const weaponDim = size === "sm" ? "h-4 w-4" : "h-5 w-5";

  return (
    <div
      className={`group/tile flex min-w-0 flex-col items-center rounded border px-1 py-1 transition-colors ${
        member.isHighlightedNew
          ? "border-[var(--accent)] bg-[var(--accent-bg)]/45"
          : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65"
      }`}
      title={`${member.name} (${member.rarity}★ ${ELEMENT_LABELS[member.element]})${
        member.isMainControl ? " [驻场主控]" : ""
      }${member.weaponName ? ` / 推荐武器: ${member.weaponName}` : ""}`}
    >
      <div
        className={`relative shrink-0 overflow-hidden rounded-sm border border-[var(--border)] bg-[var(--surface)] ${portraitDim}`}
      >
        {member.portrait ? (
          <img
            src={member.portrait}
            alt={member.name}
            className="h-full w-full object-cover object-top"
            decoding="async"
          />
        ) : (
          <span className="flex h-full w-full items-center justify-center text-xs font-bold text-[var(--ink-muted)]">
            {member.name.slice(0, 1)}
          </span>
        )}

        {/* Element top-right corner dot */}
        <span
          aria-hidden="true"
          className="absolute top-0.5 right-0.5 h-1.5 w-1.5 rounded-full ring-1 ring-[var(--surface)]"
          style={{ backgroundColor: elemColor }}
        />

        {/* Main-control badge */}
        {member.isMainControl && (
          <span className="absolute top-0 left-0 rounded-br-sm bg-[var(--accent-bright)] px-1 text-[9px] font-extrabold leading-[13px] text-[var(--accent-ink)]">
            主控
          </span>
        )}

        {/* Highlighted new operator (import preview) or queue check */}
        {member.isHighlightedNew && !member.isMainControl && (
          <span className="absolute top-0 left-0 rounded-br-sm bg-[var(--ink)] px-1 text-[9px] font-bold leading-[13px] text-[var(--surface)]">
            换入
          </span>
        )}
        {queued && (
          <span
            title="已在养成队列"
            className="absolute bottom-1 left-0.5 inline-flex h-3.5 w-3.5 items-center justify-center rounded-sm bg-[var(--ok)] text-white shadow-xs"
          >
            <Check className="h-2.5 w-2.5 stroke-[2.8]" />
          </span>
        )}
        {!queued && owned && (
          <span
            title="名册已持有"
            className="absolute bottom-1 left-0.5 h-1.5 w-1.5 rounded-full bg-[var(--ok)] ring-1 ring-[var(--surface)]"
          />
        )}

        {/* Weapon mini-icon overlay */}
        {showWeapon && member.weaponIcon && (
          <span
            title={
              member.isLockedWeapon
                ? `核心绑定武器: ${member.weaponName}`
                : `基准武器: ${member.weaponName}`
            }
            className={`absolute right-0 bottom-0.5 inline-flex items-center justify-center overflow-hidden rounded-tl-sm border-t border-l bg-[var(--surface)]/95 ${weaponDim} ${
              member.isLockedWeapon
                ? "border-[var(--accent)] ring-1 ring-[var(--accent)]"
                : "border-[var(--border)]"
            }`}
          >
            <img
              src={member.weaponIcon}
              alt={member.weaponName}
              className="h-full w-full object-contain p-[1px]"
              decoding="async"
            />
          </span>
        )}

        {/* Rarity bottom bar */}
        <span
          aria-hidden="true"
          className="absolute inset-x-0 bottom-0 h-[2px]"
          style={{ backgroundColor: rarityColor }}
        />
      </div>

      <div className="mt-1 flex w-full min-w-0 items-center justify-center gap-0.5">
        <span className="truncate text-[11px] font-bold leading-tight text-[var(--ink)]">
          {member.name}
        </span>
      </div>

      <div className="flex w-full min-w-0 items-center justify-center gap-1 text-[9.5px] leading-tight text-[var(--ink-muted)]">
        {member.isLockedWeapon && member.weaponName ? (
          <span className="inline-flex max-w-full items-center gap-0.5 truncate font-semibold text-[var(--warn)]">
            <Lock className="h-2 w-2 shrink-0" />
            <span className="truncate">{member.weaponName}</span>
          </span>
        ) : member.roleIntent !== "auto" ? (
          <span className="truncate font-medium text-[var(--ink-secondary)]">
            {ROLE_INTENT_LABELS[member.roleIntent]}
          </span>
        ) : (
          <span className="truncate" style={{ color: elemColor }}>
            {ELEMENT_LABELS[member.element]}
          </span>
        )}
      </div>
    </div>
  );
}

export interface SquadLineupStripProps {
  members: readonly SquadMemberPreview[];
  size?: "sm" | "md";
  showWeapons?: boolean;
  roster?: Record<string, OperatorProfileEntry>;
  queuedNames?: ReadonlySet<string>;
  className?: string;
}

/**
 * Reusable 1..4 operator visual lineup strip with portraits, element pips, rarity rules,
 * main-control marker, and weapon thumbnails. Reused across Combat Preset Browser,
 * Upgrade Planner Squad Importer, and Rotation Blueprint Import Preview.
 */
export function SquadLineupStrip({
  members,
  size = "md",
  showWeapons = true,
  roster,
  queuedNames,
  className = "",
}: SquadLineupStripProps) {
  return (
    <div className={`grid grid-cols-4 gap-1.5 ${className}`}>
      {members.map((m) => (
        <SquadOperatorTile
          key={`${m.slotIndex}-${m.operatorId}`}
          member={m}
          size={size}
          showWeapon={showWeapons}
          owned={Boolean(roster?.[m.name]?.owned)}
          queued={queuedNames?.has(m.name)}
        />
      ))}
    </div>
  );
}

/**
 * Compact 4-portrait featured archetype button for the primary toolbar.
 * Shows representative archetypes first while keeping same-archetype variants in "更多配队".
 */
function FeaturedPresetChip({
  preset,
  active,
  onSelect,
}: {
  preset: CombatSquadPreset;
  active: boolean;
  onSelect: () => void;
}) {
  const grp = SQUAD_PRESET_GROUP_BY_KEY[preset.group];

  return (
    <button
      type="button"
      onClick={onSelect}
      title={`${preset.name} (${preset.badge})：${preset.description}`}
      className={`group inline-flex h-8.5 shrink-0 items-center gap-1.5 rounded border px-2 text-left transition-colors ${
        active
          ? "border-[var(--ink)] bg-[var(--accent-bg)] ring-1 ring-[var(--ink)]/15"
          : "border-[var(--border)] bg-[var(--surface-subtle)]/75 hover:border-[var(--border-strong)] hover:bg-[var(--surface)]"
      }`}
    >
      {/* 4 side-by-side crisp portrait frames */}
      <span className="flex items-center gap-0.5">
        {preset.members.map((m) => (
          <span
            key={m.operatorId}
            className="relative h-5.5 w-5.5 shrink-0 overflow-hidden rounded-[3px] border border-[var(--border)] bg-[var(--surface)]"
          >
            <img
              src={m.portrait}
              alt={m.name}
              className="h-full w-full object-cover object-top"
              decoding="async"
            />
            {m.isMainControl && (
              <span
                aria-hidden="true"
                className="absolute top-0 left-0 h-1.5 w-1.5 rounded-br-[2px] bg-[var(--accent-bright)]"
              />
            )}
            <span
              aria-hidden="true"
              className="absolute inset-x-0 bottom-0 h-[1.5px]"
              style={{ backgroundColor: rarityColorVar(m.rarity) }}
            />
          </span>
        ))}
      </span>

      <span className="inline-flex items-center gap-1">
        <span
          aria-hidden="true"
          className="h-1.5 w-1.5 shrink-0 rounded-full"
          style={{ backgroundColor: grp.color }}
        />
        <span
          className={`text-xs whitespace-nowrap ${
            active
              ? "font-extrabold text-[var(--ink)]"
              : "font-semibold text-[var(--ink)]"
          }`}
        >
          {preset.shortName}
        </span>
      </span>
    </button>
  );
}

export function FeaturedPresetBar({
  activePresetId,
  browserOpen,
  onSelectPreset,
  onToggleBrowser,
}: {
  activePresetId: string;
  browserOpen: boolean;
  onSelectPreset: (presetId: string) => void;
  onToggleBrowser: () => void;
}) {
  const activeNonFeatured = useMemo(
    () =>
      COMBAT_SQUAD_PRESETS.find(
        (p) => p.id === activePresetId && !p.featured
      ) ?? null,
    [activePresetId]
  );

  const extraCount = COMBAT_SQUAD_PRESETS.length - FEATURED_SQUAD_PRESETS.length;

  return (
    <div className="no-scrollbar -mx-1 flex flex-nowrap items-center gap-1.5 overflow-x-auto px-1 pb-0.5 md:mx-0 md:flex-wrap md:overflow-visible md:px-0 md:pb-0">
      {FEATURED_SQUAD_PRESETS.map((preset) => (
        <FeaturedPresetChip
          key={preset.id}
          preset={preset}
          active={activePresetId === preset.id}
          onSelect={() => onSelectPreset(preset.id)}
        />
      ))}

      {activeNonFeatured && (
        <FeaturedPresetChip
          preset={activeNonFeatured}
          active
          onSelect={() => onSelectPreset(activeNonFeatured.id)}
        />
      )}

      <button
        type="button"
        aria-expanded={browserOpen}
        onClick={onToggleBrowser}
        className={`inline-flex h-8.5 shrink-0 items-center gap-1.5 rounded border px-2.5 text-xs font-bold whitespace-nowrap transition-colors ${
          browserOpen
            ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
            : "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink)] hover:border-[var(--ink)]"
        }`}
      >
        <LayoutGrid className="h-3.5 w-3.5 shrink-0" />
        <span>更多配队</span>
        <span
          className={`rounded px-1 py-0.5 font-display-num text-[11px] leading-none tabular-nums ${
            browserOpen
              ? "bg-[var(--surface)]/20 text-[var(--surface)]"
              : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
          }`}
        >
          +{extraCount}
        </span>
        {browserOpen ? (
          <ChevronUp className="h-3.5 w-3.5 shrink-0" />
        ) : (
          <ChevronDown className="h-3.5 w-3.5 shrink-0" />
        )}
      </button>
    </div>
  );
}

function originBadgeClass(preset: CombatSquadPreset): string {
  if (preset.origin === "wheelchair") {
    return "border-[#2b6cb0]/35 bg-[var(--auto-bg)] text-[var(--auto)]";
  }
  if (preset.origin === "offmeta") {
    return "border-[var(--warn)]/40 bg-[var(--warn-bg)] text-[var(--warn)]";
  }
  if (preset.origin === "budget") {
    return "border-[var(--ok)]/35 bg-[var(--ok-bg)] text-[var(--ok)]";
  }
  return "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)]";
}

export function SquadPresetCard({
  preset,
  mode,
  active = false,
  roster,
  queuedNames,
  onSelect,
}: {
  preset: CombatSquadPreset;
  mode: "combat" | "planner";
  active?: boolean;
  roster?: Record<string, OperatorProfileEntry>;
  queuedNames?: ReadonlySet<string>;
  onSelect: (preset: CombatSquadPreset) => void;
}) {
  const grp = SQUAD_PRESET_GROUP_BY_KEY[preset.group];

  const hasAnyOwnedInRoster = useMemo(
    () =>
      roster ? Object.values(roster).some((entry) => entry?.owned) : false,
    [roster]
  );

  const ownedCount = useMemo(
    () =>
      hasAnyOwnedInRoster && roster
        ? preset.members.filter((m) => roster[m.name]?.owned).length
        : null,
    [hasAnyOwnedInRoster, roster, preset.members]
  );

  const queuedCount = useMemo(
    () =>
      queuedNames
        ? preset.members.filter((m) => queuedNames.has(m.name)).length
        : null,
    [queuedNames, preset.members]
  );

  const allQueued = mode === "planner" && queuedCount === 4;

  return (
    <button
      type="button"
      onClick={() => onSelect(preset)}
      className={`group flex w-full flex-col justify-between rounded-md border p-2.5 text-left transition-colors ${
        active
          ? "border-[var(--ink)] bg-[var(--accent-bg)]/45 ring-1 ring-[var(--ink)]/20"
          : "border-[var(--border)] bg-[var(--surface)] hover:border-[var(--border-strong)] hover:bg-[var(--surface-raised)]"
      }`}
    >
      <div className="w-full space-y-2">
        {/* Card Header: Archetype Dot + Name + Origin Badge + Roster/Queue Counter */}
        <div className="flex items-start justify-between gap-1.5">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <span
              aria-hidden="true"
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: grp.color }}
            />
            <span className="truncate text-xs font-extrabold text-[var(--ink)]">
              {preset.name}
            </span>
            {preset.featured && (
              <span className="rounded bg-[var(--ink)] px-1 py-0.5 text-[9.5px] font-bold leading-none text-[var(--surface)]">
                代表
              </span>
            )}
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {mode === "planner" && queuedCount !== null && (
              <span
                className={`rounded px-1.5 py-0.5 text-[10px] font-bold leading-none tabular-nums ${
                  allQueued
                    ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                    : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                }`}
              >
                {allQueued ? "已全入队" : `已入队 ${queuedCount}/4`}
              </span>
            )}
            {mode === "combat" && ownedCount !== null && (
              <span
                title="名册已持有干员数"
                className={`rounded px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums ${
                  ownedCount === 4
                    ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                    : "bg-[var(--surface-subtle)] text-[var(--ink-muted)]"
                }`}
              >
                名册 {ownedCount}/4
              </span>
            )}
            <span
              className={`rounded border px-1.5 py-0.5 text-[10px] font-bold leading-none whitespace-nowrap ${originBadgeClass(
                preset
              )}`}
            >
              {preset.badge}
            </span>
          </div>
        </div>

        {/* 4-Operator Portrait & Weapon Lineup Strip */}
        <SquadLineupStrip
          members={preset.members}
          size="md"
          showWeapons
          roster={roster}
          queuedNames={queuedNames}
        />

        {/* Concise Factual Mechanism Note */}
        <p className="line-clamp-2 pt-0.5 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
          {preset.description}
        </p>
      </div>

      {mode === "planner" && (
        <div className="mt-2 flex w-full items-center justify-end border-t border-[var(--border-subtle)] pt-1.5 text-[11px] font-semibold">
          {allQueued ? (
            <span className="inline-flex items-center gap-1 text-[var(--ok)]">
              <Check className="h-3 w-3" />
              <span>整队已在养成队列</span>
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 text-[var(--ink-secondary)] group-hover:text-[var(--ink)]">
              <Plus className="h-3 w-3" />
              <span>将未入队干员及推荐武器并入规划</span>
            </span>
          )}
        </div>
      )}
    </button>
  );
}

export function SquadPresetBrowser({
  open,
  mode = "combat",
  activePresetId,
  roster,
  queuedNames,
  onSelectPreset,
  onClose,
}: {
  open: boolean;
  mode?: "combat" | "planner";
  activePresetId?: string;
  roster?: Record<string, OperatorProfileEntry>;
  queuedNames?: ReadonlySet<string>;
  onSelectPreset: (preset: CombatSquadPreset) => void;
  onClose: () => void;
}) {
  const [filter, setFilter] = useState<PresetFilterKey>("all");
  const [search, setSearch] = useState("");

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const filterTabs = useMemo(() => {
    const counts = {
      all: COMBAT_SQUAD_PRESETS.length,
      featured: FEATURED_SQUAD_PRESETS.length,
      wheelchair: COMBAT_SQUAD_PRESETS.filter((p) => p.origin === "wheelchair")
        .length,
      budget: COMBAT_SQUAD_PRESETS.filter((p) => p.origin === "budget").length,
    };
    const tabs: Array<{
      key: PresetFilterKey;
      label: string;
      count: number;
      dotColor?: string;
    }> = [
      { key: "all", label: "全部", count: counts.all },
      { key: "featured", label: "代表玩法", count: counts.featured },
      { key: "wheelchair", label: "省心轮椅", count: counts.wheelchair },
      ...SQUAD_PRESET_GROUPS.map((g) => ({
        key: g.key as PresetFilterKey,
        label: g.shortLabel,
        count: COMBAT_SQUAD_PRESETS.filter((p) => p.group === g.key).length,
        dotColor: g.color,
      })),
      { key: "budget", label: "平民低配", count: counts.budget },
    ];
    return tabs;
  }, []);

  const filteredPresets = useMemo(() => {
    const q = search.trim().toLowerCase();
    return COMBAT_SQUAD_PRESETS.filter((p) => {
      if (filter === "featured" && !p.featured) return false;
      if (filter === "wheelchair" && p.origin !== "wheelchair") return false;
      if (filter === "budget" && p.origin !== "budget") return false;
      if (
        filter !== "all" &&
        filter !== "featured" &&
        filter !== "wheelchair" &&
        filter !== "budget" &&
        p.group !== filter
      ) {
        return false;
      }
      if (!q) return true;
      const haystack = [
        p.name,
        p.shortName,
        p.badge,
        p.description,
        ...p.members.map((m) => `${m.name} ${m.enName} ${m.weaponName}`),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [filter, search]);

  const isMobileSheet = useIsMobileViewport("(max-width: 767px)");

  if (!open) return null;

  const filterBar = (
    <div className="no-scrollbar -mx-1 flex items-center gap-1 overflow-x-auto px-1 pb-0.5 sm:mx-0 sm:flex-wrap sm:overflow-visible sm:px-0 sm:pb-0">
      {filterTabs.map((t) => {
        const isAct = filter === t.key;
        return (
          <button
            key={t.key}
            type="button"
            onClick={() => setFilter(t.key)}
            className={`inline-flex h-8 shrink-0 items-center gap-1 rounded border px-2.5 text-xs whitespace-nowrap transition-colors sm:h-7 sm:px-2 ${
              isAct
                ? "border-[var(--ink)] bg-[var(--ink)] font-bold text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            }`}
          >
            {t.dotColor && (
              <span
                aria-hidden="true"
                className="h-1.5 w-1.5 rounded-full"
                style={{ backgroundColor: t.dotColor }}
              />
            )}
            <span>{t.label}</span>
            <span
              className={`font-display-num text-[11px] tabular-nums ${
                isAct ? "opacity-85" : "text-[var(--ink-muted)]"
              }`}
            >
              {t.count}
            </span>
          </button>
        );
      })}
    </div>
  );

  const presetGrid =
    filteredPresets.length === 0 ? (
      <div className="flex flex-col items-center justify-center gap-1.5 rounded border border-dashed border-[var(--border)] bg-[var(--surface)] py-8 text-xs text-[var(--ink-muted)]">
        <span>未找到匹配「{search}」的配队预设</span>
        <button
          type="button"
          onClick={() => {
            setFilter("all");
            setSearch("");
          }}
          className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 py-1.5 font-semibold text-[var(--ink)] hover:border-[var(--border-strong)]"
        >
          重置筛选条件
        </button>
      </div>
    ) : (
      <div className="grid grid-cols-1 gap-2 md:max-h-[60vh] md:grid-cols-2 md:overflow-y-auto md:pr-0.5 xl:grid-cols-3">
        {filteredPresets.map((preset) => (
          <SquadPresetCard
            key={preset.id}
            preset={preset}
            mode={mode}
            active={mode === "combat" && activePresetId === preset.id}
            roster={roster}
            queuedNames={queuedNames}
            onSelect={(p) => {
              onSelectPreset(p);
              if (mode === "combat") {
                onClose();
              }
            }}
          />
        ))}
      </div>
    );

  if (isMobileSheet && typeof document !== "undefined") {
    return createPortal(
      <div
        data-ef-sheet-content="true"
        className="fixed inset-0 z-50 flex items-end justify-center bg-black/50 backdrop-blur-[1.5px] md:hidden"
        onClick={onClose}
      >
        <div
          role="dialog"
          aria-modal="true"
          aria-label={mode === "combat" ? "配队预设库" : "按配队导入养成目标"}
          onClick={(e) => e.stopPropagation()}
          className="flex max-h-[86dvh] w-full flex-col overflow-hidden rounded-t-2xl border-t border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl"
        >
          <div className="flex justify-center bg-[var(--surface-raised)] pt-2 pb-0.5">
            <span
              aria-hidden="true"
              className="h-1 w-10 rounded-full bg-[var(--border-strong)]"
            />
          </div>
          <header className="space-y-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-bold text-[var(--ink)]">
                {mode === "combat" ? "配队预设库" : "按配队导入养成目标"}
              </span>
              <button
                type="button"
                onClick={onClose}
                aria-label="收起配队库"
                className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
            <SearchInput
              value={search}
              onChange={setSearch}
              allowClear
              placeholder="搜干员、武器、机制（如 别礼 / 洛茜 / 碎甲）..."
              className="w-full"
            />
            {filterBar}
          </header>
          <div className="flex-1 overflow-y-auto overscroll-contain bg-[var(--surface-subtle)]/40 p-3 pb-[max(0.85rem,env(safe-area-inset-bottom))]">
            {presetGrid}
          </div>
        </div>
      </div>,
      document.body
    );
  }

  return (
    <div
      role="region"
      aria-label={mode === "combat" ? "配队预设库" : "按配队导入养成目标"}
      className="mt-2.5 space-y-2.5 rounded-md border border-[var(--border-strong)] bg-[var(--surface-subtle)]/55 p-2.5 sm:p-3"
    >
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        {filterBar}

        <div className="flex items-center gap-1.5">
          <SearchInput
            value={search}
            onChange={setSearch}
            allowClear
            placeholder="搜干员、武器、机制（如 别礼 / 洛茜 / J.E.T. / 碎甲）..."
            className="w-full sm:w-64"
          />
          <button
            type="button"
            onClick={onClose}
            aria-label="收起配队库"
            className="inline-flex h-7 shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <X className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">收起</span>
          </button>
        </div>
      </div>

      {presetGrid}
    </div>
  );
}
