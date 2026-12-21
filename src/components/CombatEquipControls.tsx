import { useMemo, useRef, useState } from "react";
import { ChevronDown, Lock, Sparkles, X } from "lucide-react";
import {
  ACTIVE_T4_SUITS,
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  resolveEquipIcon,
  resolveEquipPartIcon,
  resolveSuitIcon,
  type CombatT4Equip,
} from "../lib/combat";
import {
  clearEfkitDrag,
  startEfkitDrag,
  type CombatEquipPieceDragPayload,
} from "../lib/dnd";
import { useDraggable, useDropZone } from "./dnd";
import { ResponsivePopover } from "./FloatingOverlay";
import { HorizontalScrollStrip, SearchInput } from "./OperatorControls";

export interface EquipStatChip {
  label: string;
  value: string;
  tone: "attr" | "special" | "charge";
}

export function getEquipStatChips(
  eq: CombatT4Equip | undefined,
  forge: number,
  mainLabel: string,
  subLabel: string
): EquipStatChip[] {
  if (!eq) return [];
  const fIdx = Math.max(0, Math.min(3, forge));
  const chips: EquipStatChip[] = [];

  for (const m of eq.mods) {
    const val = m.values[fIdx] ?? m.values[0] ?? 0;
    if (!val) continue;
    const pct = `+${(val * 100).toFixed(1).replace(/\.0$/, "")}%`;
    const flat = `+${Math.round(val)}`;

    switch (m.attr) {
      case "Str":
        chips.push({ label: "力量", value: flat, tone: "attr" });
        break;
      case "Agi":
        chips.push({ label: "敏捷", value: flat, tone: "attr" });
        break;
      case "Wisd":
        chips.push({ label: "智识", value: flat, tone: "attr" });
        break;
      case "Will":
        chips.push({ label: "意志", value: flat, tone: "attr" });
        break;
      case "Main":
        chips.push({
          label: mainLabel,
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "Sub":
        chips.push({
          label: subLabel,
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "Atk":
        chips.push({
          label: "攻击",
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "MaxHp":
        chips.push({
          label: "生命",
          value: val < 5 ? pct : flat,
          tone: "attr",
        });
        break;
      case "CriticalRate":
        chips.push({ label: "暴击", value: pct, tone: "special" });
        break;
      case "UltimateSpGainScalar":
        chips.push({ label: "充能", value: pct, tone: "charge" });
        break;
      case "PhysicalAndSpellInflictionEnhance":
        chips.push({ label: "技艺", value: flat, tone: "special" });
        break;
      case "NormalAttackDamageIncrease":
        chips.push({ label: "普攻", value: pct, tone: "special" });
        break;
      case "NormalSkillDamageIncrease":
        chips.push({ label: "战技", value: pct, tone: "special" });
        break;
      case "ComboSkillDamageIncrease":
        chips.push({ label: "连携", value: pct, tone: "special" });
        break;
      case "UltimateSkillDamageIncrease":
        chips.push({ label: "终结", value: pct, tone: "special" });
        break;
      case "AllSkillDamageIncrease":
        chips.push({ label: "全技", value: pct, tone: "special" });
        break;
      case "SpellDamageIncrease":
        chips.push({ label: "法术", value: pct, tone: "special" });
        break;
      case "PhysicalDamageIncrease":
        chips.push({ label: "物理", value: pct, tone: "special" });
        break;
      case "FireAndNaturalDamageIncrease":
        chips.push({ label: "灼热/自然", value: pct, tone: "special" });
        break;
      case "CrystAndPulseDamageIncrease":
        chips.push({ label: "寒冷/电磁", value: pct, tone: "special" });
        break;
      case "DamageToBrokenUnitIncrease":
        chips.push({ label: "破防伤", value: pct, tone: "special" });
        break;
      case "HealOutputIncrease":
        chips.push({ label: "治疗", value: pct, tone: "special" });
        break;
      case "AllDamageTakenScalar": {
        const red = Math.max(0, 1 - val);
        if (red > 0) {
          chips.push({
            label: "减伤",
            value: `+${(red * 100).toFixed(1).replace(/\.0$/, "")}%`,
            tone: "special",
          });
        }
        break;
      }
    }
  }

  return chips;
}

function statChipClasses(tone: EquipStatChip["tone"]): string {
  if (tone === "charge") {
    return "border-[#4b83bd]/35 bg-[#4b83bd]/12 font-semibold text-[var(--ink)]";
  }
  if (tone === "special") {
    return "border-[var(--accent)]/55 bg-[var(--accent-bg)] font-semibold text-[var(--ink)]";
  }
  return "border-[var(--border-subtle)] bg-[var(--surface)] text-[var(--ink-secondary)]";
}

export function EquipThumb({
  equipOrId,
  part = 0,
  size = "md",
  inActiveSuit = false,
  className = "",
}: {
  equipOrId?: CombatT4Equip | string | null;
  part?: number;
  size?: "xs" | "sm" | "md" | "lg";
  inActiveSuit?: boolean;
  className?: string;
}) {
  const eq =
    typeof equipOrId === "string"
      ? EQUIP_BY_ID.get(equipOrId)
      : equipOrId ?? undefined;
  const src = resolveEquipIcon(eq, part);
  const dimCls =
    size === "xs"
      ? "h-[18px] w-[18px] rounded-[3px] p-0"
      : size === "sm"
        ? "h-6 w-6 rounded-xs p-0.5"
        : size === "lg"
          ? "h-10 w-10 rounded p-0.5"
          : "h-8 w-8 rounded p-0.5";

  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center overflow-hidden border bg-[var(--surface-subtle)] ${
        inActiveSuit
          ? "border-[var(--accent)]/75 border-b-[#d99b16]"
          : "border-[var(--border)] border-b-[#d99b16]/75"
      } ${dimCls} ${className}`}
    >
      <img
        src={src}
        alt={eq?.name ?? ""}
        loading="lazy"
        draggable={false}
        onError={(e) => {
          const fallback = resolveEquipPartIcon(eq?.part ?? part);
          if (!e.currentTarget.src.endsWith(fallback)) {
            e.currentTarget.src = fallback;
          }
        }}
        className="h-full w-full select-none object-contain"
      />
    </span>
  );
}

/**
 * Compact 4-icon strip showing [护甲, 护手, 配件1, 配件2] with full stat tooltips.
 * Used on Squad Cards and Theorycraft Charge/Suit comparison rows.
 */
export function EquipMiniStrip({
  equipIds,
  equipLocked,
  isAutoScope = false,
  activeSuitId,
  forge = 3,
  mainLabel = "主能力",
  subLabel = "副能力",
  size = "xs",
  showNames = false,
}: {
  equipIds: readonly string[];
  equipLocked?: readonly boolean[];
  isAutoScope?: boolean;
  activeSuitId?: string | null;
  forge?: number;
  mainLabel?: string;
  subLabel?: string;
  size?: "xs" | "sm";
  showNames?: boolean;
}) {
  const partMap = [0, 1, 2, 2] as const;

  return (
    <span
      className={`inline-flex items-center gap-1 ${
        showNames ? "flex-wrap" : "shrink-0 flex-nowrap"
      }`}
    >
      {equipIds.slice(0, 4).map((eid, idx) => {
        const eq = EQUIP_BY_ID.get(eid);
        const part = partMap[idx] ?? 2;
        const chips = getEquipStatChips(eq, forge, mainLabel, subLabel);
        const statText = chips.map((c) => `${c.label}${c.value}`).join(" ");
        const inSuit = Boolean(
          activeSuitId && eq?.suitId && eq.suitId === activeSuitId
        );
        const isPieceLocked = Boolean(equipLocked?.[idx]);
        const modeNote = isAutoScope
          ? isPieceLocked
            ? " [手动锁定]"
            : " [自动寻优]"
          : "";
        return (
          <span
            key={`${eid}-${idx}`}
            title={
              eq
                ? `${eq.name}${statText ? ` (${statText})` : ""}${modeNote}`
                : "未装备"
            }
            className="relative inline-flex items-center gap-1"
          >
            <EquipThumb
              equipOrId={eq}
              part={part}
              size={size}
              inActiveSuit={inSuit}
              className={
                isAutoScope && isPieceLocked
                  ? "!border-[var(--accent)] ring-1 ring-[var(--accent)]"
                  : ""
              }
            />
            {isAutoScope && isPieceLocked && (
              <span
                aria-hidden="true"
                className="pointer-events-none absolute -top-0.5 -right-0.5 h-1.5 w-1.5 rounded-full bg-[var(--accent)] ring-1 ring-[var(--surface)]"
              />
            )}
            {showNames && eq && (
              <span className="text-[11px] text-[var(--ink-secondary)]">
                {eq.name}
              </span>
            )}
          </span>
        );
      })}
    </span>
  );
}

/**
 * Visual 3-piece suit & 4-piece mini-icon bar for CombatSquadCard Row 4.
 * Mirrors WeaponPicker's visual polish right above it.
 */
export function SuitLoadoutPicker({
  operatorName,
  currentSuitId,
  lockedSuitId,
  equipIds,
  equipLocked,
  isAutoScope = false,
  forge,
  mainLabel,
  subLabel,
  onSelectSuit,
  onUnlockSuit,
}: {
  operatorName: string;
  currentSuitId: string;
  lockedSuitId?: string | null;
  equipIds: readonly [string, string, string, string];
  equipLocked?: readonly [boolean, boolean, boolean, boolean];
  isAutoScope?: boolean;
  forge: number;
  mainLabel: string;
  subLabel: string;
  onSelectSuit: (suitId: string) => void;
  onUnlockSuit?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const triggerRef = useRef<HTMLButtonElement>(null);

  const activeSuit =
    currentSuitId !== "__custom__"
      ? COMBAT_CATALOG.suits[currentSuitId]
      : undefined;

  const filteredSuits = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return ACTIVE_T4_SUITS;
    return ACTIVE_T4_SUITS.filter(
      (s) =>
        s.name.toLowerCase().includes(q) || s.desc.toLowerCase().includes(q)
    );
  }, [query]);

  return (
    <div className="h-full min-w-0 flex-1">
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        aria-label={`${operatorName} 装备套装`}
        className="flex h-full min-h-7 w-full items-center justify-between gap-1 px-1.5 text-left text-xs text-[var(--ink)]"
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <EquipMiniStrip
            equipIds={equipIds}
            equipLocked={equipLocked}
            isAutoScope={isAutoScope}
            activeSuitId={activeSuit?.id}
            forge={forge}
            mainLabel={mainLabel}
            subLabel={subLabel}
            size="xs"
          />
          <span className="truncate font-semibold">
            {activeSuit ? `${activeSuit.name} 3件` : "散件混搭"}
          </span>
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)] transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      <ResponsivePopover
        open={open}
        title={`${operatorName} 选择 3 件套`}
        anchorRef={triggerRef}
        role="listbox"
        scrollable={false}
        maxDesktopHeight={340}
        onClose={() => setOpen(false)}
        panelClassName="w-80 p-2"
      >
        <SearchInput
          value={query}
          onChange={setQuery}
          allowClear
          placeholder="搜索 3 件套名称或效果..."
          className="mb-2 shrink-0 sm:mb-1.5"
        />
        <div className="min-h-0 flex-1 space-y-1 overflow-y-auto overscroll-contain sm:pr-0.5">
          {isAutoScope && onUnlockSuit && (
            <button
              type="button"
              onClick={() => {
                onUnlockSuit();
                setOpen(false);
                setQuery("");
              }}
              className={`flex min-h-10 w-full items-center justify-between gap-2 rounded border px-2.5 py-2 text-left text-xs transition-colors sm:min-h-0 sm:px-2 sm:py-1.5 ${
                !lockedSuitId && !(equipLocked?.some(Boolean))
                  ? "border-[var(--auto-border)] bg-[var(--auto-bg)] font-bold text-[var(--ink)]"
                  : "border-transparent text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
              }`}
            >
              <span className="inline-flex items-center gap-1.5">
                <Sparkles className="h-3.5 w-3.5 text-[var(--auto)]" />
                <span>自动匹配 3 件套与第 4 件散件</span>
              </span>
              {!lockedSuitId && !(equipLocked?.some(Boolean)) && (
                <span className="rounded bg-[var(--auto)] px-1 py-0.2 text-[9.5px] font-bold text-white">
                  自动
                </span>
              )}
            </button>
          )}
          {filteredSuits.map((suit) => {
            const isCurrent = suit.id === currentSuitId;
            const isSuitLocked = lockedSuitId === suit.id;
            const iconUrl = resolveSuitIcon(suit.id);
            return (
              <button
                key={suit.id}
                type="button"
                draggable
                onDragStart={(e) =>
                  startEfkitDrag(
                    e,
                    {
                      channel: "combat-suit",
                      suitId: suit.id,
                      suitName: `${suit.name} 3件套`,
                    },
                    {
                      kind: "pill",
                      badge: "3件套",
                      label: suit.name,
                      iconUrl,
                    }
                  )
                }
                onDragEnd={clearEfkitDrag}
                onClick={() => {
                  onSelectSuit(suit.id);
                  setOpen(false);
                  setQuery("");
                }}
                className={`flex w-full cursor-grab items-start gap-2.5 rounded border px-2.5 py-2 text-left transition-colors active:cursor-grabbing sm:gap-2 sm:px-2 sm:py-1.5 ${
                  isCurrent
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-transparent text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <img
                  src={iconUrl}
                  alt={suit.name}
                  loading="lazy"
                  draggable={false}
                  className="mt-0.5 h-8 w-8 shrink-0 rounded-xs border border-[var(--border)] bg-[var(--surface-subtle)] object-contain p-0.5 sm:h-7 sm:w-7"
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center justify-between gap-1">
                    <span className="text-xs font-bold">{suit.name} 3件套</span>
                    {isSuitLocked ? (
                      <span className="inline-flex items-center gap-0.5 rounded bg-[var(--accent-bright)] px-1 py-0.2 text-[9.5px] font-bold text-[var(--accent-ink)]">
                        <Lock className="h-2.5 w-2.5" />
                        <span>已锁套装</span>
                      </span>
                    ) : isCurrent ? (
                      <span className="rounded bg-[var(--ink)] px-1 py-0.2 text-[9.5px] font-bold text-[var(--surface)]">
                        当前
                      </span>
                    ) : null}
                  </div>
                  <p className="mt-0.5 line-clamp-2 text-[11px] leading-snug text-[var(--ink-muted)] sm:text-[10.5px]">
                    {suit.desc}
                  </p>
                </div>
              </button>
            );
          })}
        </div>
      </ResponsivePopover>
    </div>
  );
}

const SLOT_METAS: readonly {
  equipSlotIndex: 0 | 1 | 2 | 3;
  part: 0 | 1 | 2;
  label: string;
}[] = [
  { equipSlotIndex: 0, part: 0, label: "护甲" },
  { equipSlotIndex: 1, part: 1, label: "护手" },
  { equipSlotIndex: 2, part: 2, label: "配件1" },
  { equipSlotIndex: 3, part: 2, label: "配件2" },
];

function EquipSlotCard({
  operatorSlotIndex,
  operatorName,
  equipSlotIndex,
  part,
  slotLabel,
  currentEquipId,
  activeSuitId,
  isAutoScope,
  isLocked,
  isPicking,
  forge,
  mainLabel,
  subLabel,
  onTogglePick,
  onToggleLock,
  onDropPiece,
}: {
  operatorSlotIndex: number;
  operatorName: string;
  equipSlotIndex: 0 | 1 | 2 | 3;
  part: 0 | 1 | 2;
  slotLabel: string;
  currentEquipId: string;
  activeSuitId?: string | null;
  isAutoScope: boolean;
  isLocked: boolean;
  isPicking: boolean;
  forge: number;
  mainLabel: string;
  subLabel: string;
  onTogglePick: () => void;
  onToggleLock: () => void;
  onDropPiece: (payload: CombatEquipPieceDragPayload) => void;
}) {
  const eq = EQUIP_BY_ID.get(currentEquipId);
  const suitName =
    eq?.suitId && COMBAT_CATALOG.suits[eq.suitId]
      ? COMBAT_CATALOG.suits[eq.suitId].name
      : null;
  const inActiveSuit = Boolean(
    activeSuitId && eq?.suitId && eq.suitId === activeSuitId
  );
  const chips = useMemo(
    () => getEquipStatChips(eq, forge, mainLabel, subLabel),
    [eq, forge, mainLabel, subLabel]
  );

  const { dragProps } = useDraggable({
    disabled: !eq,
    payload: {
      channel: "combat-equip-piece",
      equipId: currentEquipId,
      equipName: eq?.name ?? currentEquipId,
      part,
      fromSlotIndex: operatorSlotIndex,
      fromEquipSlot: equipSlotIndex,
    },
    ghost: {
      kind: "pill",
      badge: slotLabel,
      label: eq?.name ?? slotLabel,
      iconUrl: resolveEquipIcon(eq, part),
    },
  });

  const { isOver, canAccept, dropProps } =
    useDropZone<CombatEquipPieceDragPayload>({
      accept: (p): p is CombatEquipPieceDragPayload =>
        p.channel === "combat-equip-piece" &&
        p.part === part &&
        !(
          p.fromSlotIndex === operatorSlotIndex &&
          p.fromEquipSlot === equipSlotIndex
        ),
      onDrop: (p) => onDropPiece(p),
    });

  const cardStateCls = isOver
    ? "border-[var(--accent)] bg-[var(--accent-bg)] ring-1 ring-[var(--accent-bright)]"
    : canAccept
      ? "border-dashed border-[var(--accent)] bg-[var(--surface-subtle)]/40"
      : isPicking
        ? "border-[var(--ink)] bg-[var(--surface-subtle)]/85 shadow-2xs"
        : !isAutoScope
          ? "border-[var(--border)] bg-[var(--surface-subtle)]/45 hover:border-[var(--border-strong)]"
          : isLocked
            ? "border-[var(--accent)] bg-[var(--accent-bg)]/35 hover:border-[var(--accent)]"
            : "border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] hover:border-[var(--auto)]";

  return (
    <div
      data-testid={`fine-tune-equip-slot-${equipSlotIndex}`}
      {...dropProps}
      className={`group relative flex items-start gap-2 rounded-md border p-1.5 transition-colors ${cardStateCls}`}
    >
      {/* Clickable Main Body (Icon + Name + Structured Stat Chips) */}
      <button
        type="button"
        {...dragProps}
        onClick={onTogglePick}
        aria-expanded={isPicking}
        aria-label={`更换 ${operatorName} ${slotLabel} (${eq?.name ?? "未装备"})`}
        title="点击展开选装列表（手动选择即锁定），或按住直接拖给队友互换同部位散件"
        className={`flex min-w-0 flex-1 cursor-pointer items-start gap-2 text-left ${
          isAutoScope ? "pr-11" : "pr-1"
        }`}
      >
        <EquipThumb
          equipOrId={eq}
          part={part}
          size="lg"
          inActiveSuit={inActiveSuit}
          className="mt-0.5"
        />

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1 text-[10px] leading-none">
            <span className="font-semibold text-[var(--ink-muted)]">
              {slotLabel}
            </span>
            {suitName && (
              <span
                className={`truncate rounded-xs px-1 py-0.5 font-semibold ${
                  inActiveSuit
                    ? "bg-[var(--surface)]/85 text-[var(--ink)]"
                    : "bg-[var(--surface)]/65 text-[var(--ink-muted)]"
                }`}
              >
                {suitName}
              </span>
            )}
          </div>

          <div
            title={eq?.name}
            className="mt-0.5 truncate text-xs font-bold text-[var(--ink)]"
          >
            {eq?.name ?? "点击选择装备"}
          </div>

          <div className="mt-1 flex flex-wrap items-center gap-1">
            {chips.map((chip, cIdx) => (
              <span
                key={`${chip.label}-${cIdx}`}
                className={`inline-flex items-center gap-0.5 rounded-xs border px-1 py-0.2 font-display-num text-[10px] leading-tight tabular-nums ${statChipClasses(
                  chip.tone
                )}`}
              >
                <span>{chip.label}</span>
                <span>{chip.value}</span>
              </span>
            ))}
          </div>
        </div>
      </button>

      {/* Explicit Auto vs Manual Lock Badge Button in Top-Right Corner */}
      {isAutoScope && (
        <button
          type="button"
          onClick={onToggleLock}
          aria-pressed={isLocked}
          title={
            isLocked
              ? `${slotLabel}已手动锁定（点击恢复为求解器自动寻优）`
              : `${slotLabel}由求解器自动寻优中（点击手动固定当前散件）`
          }
          className={`absolute top-1.5 right-1.5 inline-flex h-6 items-center gap-0.5 rounded px-1.5 text-[10px] font-bold transition-colors sm:h-5 sm:px-1 sm:text-[9.5px] ${
            isLocked
              ? "border border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)] hover:brightness-95"
              : "border border-dashed border-[var(--auto-border)] bg-[var(--surface)]/85 text-[var(--auto)] hover:border-[var(--auto)]"
          }`}
        >
          {isLocked ? (
            <>
              <Lock className="h-2.5 w-2.5" />
              <span>已锁</span>
            </>
          ) : (
            <>
              <Sparkles className="h-2.5 w-2.5" />
              <span>自动</span>
            </>
          )}
        </button>
      )}
    </div>
  );
}

/**
 * 2x2 Visual Equipment Slot Grid + Integrated Icon/Suit-Filtered Picker.
 * Clearly distinguishes Auto-Inferred slots (`✦ 自动`, dashed blue) from User-Locked overrides (`🔒 已锁`, solid amber).
 */
export function CombatEquipLoadoutGrid({
  operatorSlotIndex,
  operatorName,
  effectiveEquipIds,
  equipLocked,
  isAutoScope = true,
  activeSuitId,
  forge,
  mainLabel,
  subLabel,
  onSelectEquip,
  onToggleLock,
  onDropPiece,
}: {
  operatorSlotIndex: number;
  operatorName: string;
  effectiveEquipIds: readonly [string, string, string, string];
  equipLocked: readonly [boolean, boolean, boolean, boolean];
  isAutoScope?: boolean;
  activeSuitId?: string | null;
  forge: number;
  mainLabel: string;
  subLabel: string;
  onSelectEquip: (equipSlotIndex: 0 | 1 | 2 | 3, nextEquipId: string) => void;
  onToggleLock: (equipSlotIndex: 0 | 1 | 2 | 3) => void;
  onDropPiece: (
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot: 0 | 1 | 2 | 3
  ) => void;
}) {
  const [pickingSlot, setPickingSlot] = useState<0 | 1 | 2 | 3 | null>(null);
  const [filterKey, setFilterKey] = useState<string>("ALL");
  const [query, setQuery] = useState("");

  const activeMeta =
    pickingSlot != null ? SLOT_METAS[pickingSlot] : undefined;

  const filterSuits = useMemo(() => {
    const list = [...ACTIVE_T4_SUITS];
    if (activeSuitId) {
      list.sort(
        (a, b) => Number(b.id === activeSuitId) - Number(a.id === activeSuitId)
      );
    }
    return list;
  }, [activeSuitId]);

  const pickerCandidates = useMemo(() => {
    if (!activeMeta) return [];
    const curId = effectiveEquipIds[activeMeta.equipSlotIndex];
    const q = query.trim().toLowerCase();

    return EQUIPS_BY_PART[activeMeta.part]
      .map((eq) => {
        const chips = getEquipStatChips(eq, forge, mainLabel, subLabel);
        const suitName =
          eq.suitId && COMBAT_CATALOG.suits[eq.suitId]
            ? COMBAT_CATALOG.suits[eq.suitId].name
            : "";
        const hasCharge = chips.some((c) => c.tone === "charge");
        return { eq, chips, suitName, hasCharge };
      })
      .filter(({ eq, chips, suitName, hasCharge }) => {
        if (filterKey === "CHARGE" && !hasCharge) return false;
        if (
          filterKey !== "ALL" &&
          filterKey !== "CHARGE" &&
          eq.suitId !== filterKey
        ) {
          return false;
        }
        if (q) {
          const statSearch = chips
            .map((c) => `${c.label}${c.value}`)
            .join(" ")
            .toLowerCase();
          if (
            !eq.name.toLowerCase().includes(q) &&
            !suitName.toLowerCase().includes(q) &&
            !statSearch.includes(q)
          ) {
            return false;
          }
        }
        return true;
      })
      .sort((a, b) => {
        const aCur = Number(a.eq.id === curId);
        const bCur = Number(b.eq.id === curId);
        if (aCur !== bCur) return bCur - aCur;
        const aSuit = Number(Boolean(activeSuitId && a.eq.suitId === activeSuitId));
        const bSuit = Number(Boolean(activeSuitId && b.eq.suitId === activeSuitId));
        if (aSuit !== bSuit) return bSuit - aSuit;
        return 0;
      });
  }, [
    activeMeta,
    effectiveEquipIds,
    forge,
    mainLabel,
    subLabel,
    filterKey,
    query,
    activeSuitId,
  ]);

  return (
    <div className="space-y-2">
      {/* 2x2 Visual Equipment Cards */}
      <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
        {SLOT_METAS.map((meta) => (
          <EquipSlotCard
            key={meta.label}
            operatorSlotIndex={operatorSlotIndex}
            operatorName={operatorName}
            equipSlotIndex={meta.equipSlotIndex}
            part={meta.part}
            slotLabel={meta.label}
            currentEquipId={effectiveEquipIds[meta.equipSlotIndex]}
            activeSuitId={activeSuitId}
            isAutoScope={isAutoScope}
            isLocked={equipLocked[meta.equipSlotIndex]}
            isPicking={pickingSlot === meta.equipSlotIndex}
            forge={forge}
            mainLabel={mainLabel}
            subLabel={subLabel}
            onTogglePick={() => {
              setPickingSlot((prev) =>
                prev === meta.equipSlotIndex ? null : meta.equipSlotIndex
              );
            }}
            onToggleLock={() => onToggleLock(meta.equipSlotIndex)}
            onDropPiece={(payload) =>
              onDropPiece(payload, meta.equipSlotIndex)
            }
          />
        ))}
      </div>

      {/* Inline Visual Equipment Picker Drawer for the Active Slot */}
      {activeMeta && (
        <div className="space-y-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--surface-subtle)]/55 p-2">
          <div className="flex items-center justify-between gap-1.5">
            <span className="shrink-0 text-xs font-bold text-[var(--ink)]">
              更换{activeMeta.label}
            </span>
            <SearchInput
              value={query}
              onChange={setQuery}
              allowClear
              size="sm"
              surface="raised"
              placeholder={`搜索${activeMeta.label}或词条 (如 充能 / 智识)...`}
              className="min-w-0 flex-1"
            />
            <button
              type="button"
              onClick={() => setPickingSlot(null)}
              aria-label="收起选装列表"
              className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Horizontal Quick Suit & Charge Filter Chips */}
          <HorizontalScrollStrip
            fadeFrom="subtle"
            contentClassName="flex items-center gap-1 pb-0.5"
            ariaLabel="套装与充能筛选"
          >
            <button
              type="button"
              onClick={() => setFilterKey("ALL")}
              className={`shrink-0 rounded border px-1.5 py-0.5 text-[10.5px] font-semibold transition-colors ${
                filterKey === "ALL"
                  ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                  : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              }`}
            >
              全部
            </button>
            <button
              type="button"
              onClick={() =>
                setFilterKey((k) => (k === "CHARGE" ? "ALL" : "CHARGE"))
              }
              className={`shrink-0 rounded border px-1.5 py-0.5 text-[10.5px] font-semibold transition-colors ${
                filterKey === "CHARGE"
                  ? "border-[#4b83bd] bg-[#4b83bd]/18 text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
              }`}
            >
              充能散件
            </button>
            {filterSuits.map((suit) => {
              const active = filterKey === suit.id;
              return (
                <button
                  key={suit.id}
                  type="button"
                  onClick={() =>
                    setFilterKey((k) => (k === suit.id ? "ALL" : suit.id))
                  }
                  className={`inline-flex shrink-0 items-center gap-1 rounded border px-1.5 py-0.5 text-[10.5px] font-semibold transition-colors ${
                    active
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                  }`}
                >
                  <img
                    src={resolveSuitIcon(suit.id)}
                    alt=""
                    loading="lazy"
                    draggable={false}
                    className="h-3.5 w-3.5 object-contain"
                  />
                  <span>{suit.name}</span>
                </button>
              );
            })}
          </HorizontalScrollStrip>

          {/* Scrollable Visual Equipment Cards */}
          <div className="max-h-52 space-y-1 overflow-y-auto pr-0.5">
            {pickerCandidates.length === 0 ? (
              <div className="py-4 text-center text-xs text-[var(--ink-muted)]">
                无匹配散件
              </div>
            ) : (
              pickerCandidates.map(({ eq, chips, suitName }) => {
                const isCurrent =
                  effectiveEquipIds[activeMeta.equipSlotIndex] === eq.id;
                const inSuit = Boolean(
                  activeSuitId && eq.suitId === activeSuitId
                );
                return (
                  <button
                    key={eq.id}
                    type="button"
                    draggable
                    onDragStart={(e) =>
                      startEfkitDrag(
                        e,
                        {
                          channel: "combat-equip-piece",
                          equipId: eq.id,
                          equipName: eq.name,
                          part: activeMeta.part,
                        },
                        {
                          kind: "pill",
                          badge: activeMeta.label,
                          label: eq.name,
                          iconUrl: resolveEquipIcon(eq, activeMeta.part),
                        }
                      )
                    }
                    onDragEnd={clearEfkitDrag}
                    onClick={() => {
                      onSelectEquip(activeMeta.equipSlotIndex, eq.id);
                      setPickingSlot(null);
                    }}
                    className={`flex w-full cursor-pointer flex-col items-start gap-1.5 rounded border px-2.5 py-2 text-left transition-colors sm:flex-row sm:items-center sm:justify-between sm:gap-2 sm:px-2 sm:py-1.5 ${
                      isCurrent
                        ? "border-[var(--accent)] bg-[var(--accent-bg)]/60"
                        : "border-[var(--border-subtle)] bg-[var(--surface)] hover:border-[var(--border-strong)]"
                    }`}
                  >
                    <div className="flex w-full min-w-0 items-center gap-2 sm:w-auto">
                      <EquipThumb
                        equipOrId={eq}
                        part={activeMeta.part}
                        size="md"
                        inActiveSuit={inSuit}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1">
                          <span className="truncate text-xs font-bold text-[var(--ink)]">
                            {eq.name}
                          </span>
                          {isCurrent && (
                            <span className="shrink-0 rounded bg-[var(--ink)] px-1 py-0.2 text-[9px] font-bold text-[var(--surface)]">
                              已穿
                            </span>
                          )}
                        </div>
                        {suitName && (
                          <span className="text-[10px] font-medium text-[var(--ink-muted)]">
                            {suitName} 套装部件
                          </span>
                        )}
                      </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-1 pl-10 sm:shrink-0 sm:justify-end sm:pl-0">
                      {chips.map((chip, cIdx) => (
                        <span
                          key={`${eq.id}-${cIdx}`}
                          className={`inline-flex items-center gap-0.5 rounded-xs border px-1 py-0.5 font-display-num text-[10px] leading-none tabular-nums ${statChipClasses(
                            chip.tone
                          )}`}
                        >
                          <span>{chip.label}</span>
                          <span>{chip.value}</span>
                        </span>
                      ))}
                    </div>
                  </button>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
}
