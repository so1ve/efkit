import { useEffect, useMemo, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronUp,
  Crosshair,
  GripVertical,
  Plus,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import {
  clearEfkitDrag,
  computeLinearDropPosition,
  reorderArrayByDrop,
  startEfkitDrag,
  type EssenceWeaponDragPayload,
} from "../lib/dnd";
import {
  ALL_ESSENCE_WEAPONS,
  ESSENCE_CATALOG,
  ESSENCE_TERMS_BY_TYPE,
  lookupWeaponsByTerms,
  prioritizeSpotCoverage,
  recommendEssenceSpots,
  termName,
  type EssencePlannerState,
  type EssenceWeapon,
} from "../lib/essence-data";
import type { OperatorProfileEntry } from "../lib/profile";
import { useDraggable, useDropZone } from "./dnd";
import { HelpTip } from "./HelpPopover";
import { resolveOperatorName } from "../lib/operators.gen";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ItemIconBox,
  rarityColorVar,
  SearchInput,
  SegmentedControl,
  SlashDivider,
  WEAPON_TYPE_LABEL,
} from "./OperatorControls";

import type { MutationMeta } from "../lib/history";
import { EssenceTermPills } from "./WeaponEssenceBar";

interface EssenceSelectedWeaponRowProps {
  w: EssenceWeapon;
  index: number;
  graduated: boolean;
  isFocused: boolean;
  canFocus: boolean;
  sigOp?: string;
  equippedOwner?: { name: string; weaponLevel: number };
  ownerInPlanner: boolean;
  onTogglePlanOperator: (operatorName: string, preferredWeaponId?: string) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
  onToggleFocus: () => void;
  onToggleGraduated: () => void;
  onRemove: () => void;
  onDropWeapon: (
    payload: EssenceWeaponDragPayload,
    position: "before" | "after"
  ) => void;
}

function EssenceSelectedWeaponRow({
  w,
  index,
  graduated,
  isFocused,
  canFocus,
  sigOp,
  equippedOwner,
  ownerInPlanner,
  onTogglePlanOperator,
  onInspectOperator,
  onToggleFocus,
  onToggleGraduated,
  onRemove,
  onDropWeapon,
}: EssenceSelectedWeaponRowProps) {
  const { isDragging, dragProps } = useDraggable({
    payload: {
      channel: "essence-weapon",
      mode: "reorder",
      weaponId: w.id,
      fromIndex: index,
      weaponName: w.name,
    },
    ghost: {
      kind: "pill",
      badge: `#${index + 1}`,
      label: w.name,
      iconUrl: w.icon,
    },
  });

  const { isOver, position, dropProps } = useDropZone<
    EssenceWeaponDragPayload,
    "before" | "after"
  >({
    accept: (p): p is EssenceWeaponDragPayload =>
      p.channel === "essence-weapon" &&
      !(p.mode === "reorder" && p.weaponId === w.id),
    computePosition: (e) => computeLinearDropPosition(e, "y"),
    onDrop: (p, pos) => onDropWeapon(p, pos),
  });

  return (
    <div
      data-testid={`essence-weapon-row-${w.id}`}
      {...dropProps}
      className={`relative flex flex-col gap-2 px-2.5 py-2.5 transition-colors sm:flex-row sm:items-center sm:justify-between ${
        isDragging ? "opacity-50" : graduated ? "opacity-55" : ""
      } ${isFocused && !graduated ? "bg-[var(--accent-bg)]/55" : ""}`}
    >
      {isOver && position === "before" && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 top-0 z-10 h-0.5 bg-[var(--accent-bright)]"
        />
      )}
      {isOver && position === "after" && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-0 z-10 h-0.5 bg-[var(--accent-bright)]"
        />
      )}

      <div className="flex min-w-0 items-center gap-2">
        <span
          {...dragProps}
          title="按住拖动调整武器优先级"
          className="inline-flex h-7 w-4 shrink-0 cursor-grab items-center justify-center rounded text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing"
        >
          <GripVertical className="h-3.5 w-3.5" />
        </span>
        <ItemIconBox icon={w.icon} name={w.name} rarity={w.rarity} />
        <div className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="truncate text-xs font-semibold text-[var(--ink)]">
              {w.name}
            </span>
            <span
              className="text-[11px] font-bold tabular-nums"
              style={{ color: rarityColorVar(w.rarity) }}
            >
              {w.rarity}★
            </span>
            {sigOp && (
              onInspectOperator ? (
                <button
                  type="button"
                  onClick={() => onInspectOperator(sigOp)}
                  title={`查看 ${sigOp} 技能与能力详情`}
                  className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:underline"
                >
                  <OperatorAvatar name={sigOp} size="xs" />
                  <span>{sigOp}</span>
                  {equippedOwner && (
                    <span className="tabular-nums text-[var(--ink-muted)]">
                      Lv.{equippedOwner.weaponLevel}
                    </span>
                  )}
                </button>
              ) : (
                <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]">
                  <OperatorAvatar name={sigOp} size="xs" />
                  <span>{sigOp}</span>
                  {equippedOwner && (
                    <span className="tabular-nums text-[var(--ink-muted)]">
                      Lv.{equippedOwner.weaponLevel}
                    </span>
                  )}
                </span>
              )
            )}
            {sigOp && (
              <button
                type="button"
                onClick={() => onTogglePlanOperator(sigOp, w.id)}
                title={
                  ownerInPlanner
                    ? `「${sigOp}」已在养成规划中，点击移出（可撤销）`
                    : `将「${sigOp}」与该武器并入养成规划（不跳转页面）`
                }
                className={`inline-flex h-5 items-center gap-0.5 rounded border px-1.5 text-[10px] font-semibold leading-none transition-colors ${
                  ownerInPlanner
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                {ownerInPlanner ? (
                  <>
                    <Check className="h-2.5 w-2.5" />
                    <span>养成中</span>
                  </>
                ) : (
                  <>
                    <Plus className="h-2.5 w-2.5" />
                    <span>养成</span>
                  </>
                )}
              </button>
            )}
          </div>

          <div>
            <EssenceTermPills terms={w.terms} />
          </div>
        </div>
      </div>

      <div className="flex shrink-0 items-center justify-end gap-1">
        {!graduated && canFocus && (
          <button
            type="button"
            aria-pressed={isFocused}
            onClick={onToggleFocus}
            title={
              isFocused
                ? "点击返回全部武器联刷方案"
                : `单独聚焦「${w.name}」的刷取与预刻写方案`
            }
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
              isFocused
                ? "border-[var(--accent)] bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            }`}
          >
            <Crosshair className="h-3 w-3" />
            <span>聚焦</span>
          </button>
        )}
        <button
          type="button"
          onClick={onToggleGraduated}
          title={
            graduated
              ? "点击恢复计入联刷推荐"
              : "标为基质已毕业（不计入联刷计算）"
          }
          className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
            graduated
              ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          <Check className="h-3 w-3" />
          <span>{graduated ? "已毕业" : "毕业"}</span>
        </button>
        <button
          type="button"
          aria-label={`移除 ${w.name}`}
          onClick={onRemove}
          className="flex h-7 w-7 items-center justify-center rounded text-[var(--ink-muted)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}

interface EssenceRecommenderPageProps {
  state: EssencePlannerState;
  onChangeState: (
    updater: (prev: EssencePlannerState) => EssencePlannerState,
    meta?: MutationMeta
  ) => void;
  /** Weapon IDs from active UpgradePlanner goals */
  plannerWeaponIds: string[];
  /** Weapon IDs currently equipped on owned operators in RosterPage */
  rosterWeaponIds: string[];
  roster: Record<string, OperatorProfileEntry>;
  plannedOperatorNames: Set<string>;
  onTogglePlanOperator: (operatorName: string, preferredWeaponId?: string) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
  initialFocusWeaponId?: string | null;
  onClearInitialFocusWeapon?: () => void;
}

export function EssenceRecommenderPage({
  state,
  onChangeState,
  plannerWeaponIds,
  rosterWeaponIds,
  roster,
  plannedOperatorNames,
  onTogglePlanOperator,
  onInspectOperator,
  initialFocusWeaponId,
  onClearInitialFocusWeapon,
}: EssenceRecommenderPageProps) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [weaponQuery, setWeaponQuery] = useState("");
  const [rarityFilter, setRarityFilter] = useState<number>(6);
  const [rightView, setRightView] = useState<"recommend" | "lookup">("recommend");
  const [regionFilter, setRegionFilter] = useState<"all" | "四号谷地" | "武陵">("all");
  const [focusWeaponId, setFocusWeaponId] = useState<string | null>(null);
  useEffect(() => {
    if (initialFocusWeaponId) {
      setRightView("recommend");
      setFocusWeaponId(initialFocusWeaponId);
      onClearInitialFocusWeapon?.();
    }
  }, [initialFocusWeaponId, onClearInitialFocusWeapon]);
  const [showZeroSpots, setShowZeroSpots] = useState(false);

  // Anti-dismantle quick checker state
  const [lookupPrim, setLookupPrim] = useState<string>("");
  const [lookupSec, setLookupSec] = useState<string>("");
  const [lookupSkill, setLookupSkill] = useState<string>("");

  useEffect(() => {
    if (!pickerOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPickerOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [pickerOpen]);

  const rosterWeaponSet = useMemo(
    () => new Set(rosterWeaponIds),
    [rosterWeaponIds]
  );

  const equippedOwnerByWeapon = useMemo(() => {
    const map = new Map<string, { name: string; weaponLevel: number }>();
    for (const entry of Object.values(roster)) {
      if (entry.owned && entry.weaponId && !map.has(entry.weaponId)) {
        map.set(entry.weaponId, {
          name: entry.name,
          weaponLevel: entry.weaponLevel,
        });
      }
    }
    return map;
  }, [roster]);

  const gradSet = useMemo(
    () => new Set(state.graduatedWeaponIds),
    [state.graduatedWeaponIds]
  );
  const selectedSet = useMemo(
    () => new Set(state.selectedWeaponIds),
    [state.selectedWeaponIds]
  );

  const activeTargetIds = useMemo(
    () => state.selectedWeaponIds.filter((id) => !gradSet.has(id)),
    [state.selectedWeaponIds, gradSet]
  );

  const effectiveFocusId = useMemo(
    () =>
      focusWeaponId && activeTargetIds.includes(focusWeaponId)
        ? focusWeaponId
        : null,
    [focusWeaponId, activeTargetIds]
  );

  const focusedWeapon = effectiveFocusId
    ? ESSENCE_CATALOG.weapons[effectiveFocusId]
    : undefined;

  const recommendations = useMemo(
    () => recommendEssenceSpots(activeTargetIds, state.mode, effectiveFocusId),
    [activeTargetIds, state.mode, effectiveFocusId]
  );

  const filteredRecommendations = useMemo(() => {
    const regional = recommendations.filter((r) => {
      if (regionFilter !== "all" && r.spot.region !== regionFilter) return false;
      return true;
    });
    return effectiveFocusId
      ? regional
      : prioritizeSpotCoverage(regional, state.mode);
  }, [recommendations, regionFilter, effectiveFocusId, state.mode]);

  const matchingSpots = filteredRecommendations.filter((r) =>
    state.mode === "engrave"
      ? r.bestEngrave.hitOutcomesOutOf24 > 0
      : r.rawOutcomesOutOf320 > 0
  );
  const nonMatchingSpots = filteredRecommendations.filter((r) =>
    state.mode === "engrave"
      ? r.bestEngrave.hitOutcomesOutOf24 === 0
      : r.rawOutcomesOutOf320 === 0
  );

  const filteredPickerWeapons = useMemo(() => {
    const q = weaponQuery.trim().toLowerCase();
    return ALL_ESSENCE_WEAPONS.filter((w) => {
      if (rarityFilter === -1 && !rosterWeaponSet.has(w.id)) return false;
      if (rarityFilter > 0 && w.rarity !== rarityFilter) return false;
      if (!q) return true;
      const hay = `${w.name} ${w.signatureFor.map(resolveOperatorName).join(" ")} ${w.recommendedFor
        .map(resolveOperatorName)
        .join(" ")} ${w.terms.map(termName).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [weaponQuery, rarityFilter, rosterWeaponSet]);

  const toggleWeaponInList = (wid: string, fromRemoveBtn = false) => {
    const wName = ESSENCE_CATALOG.weapons[wid]?.name ?? wid;
    const exists = state.selectedWeaponIds.includes(wid);
    onChangeState(
      (prev) => {
        const curExists = prev.selectedWeaponIds.includes(wid);
        const nextIds = curExists
          ? prev.selectedWeaponIds.filter((id) => id !== wid)
          : [wid, ...prev.selectedWeaponIds];
        return { ...prev, selectedWeaponIds: nextIds, initialized: true };
      },
      {
        label: exists ? `移除待刷武器「${wName}」` : `添加待刷武器「${wName}」`,
        ...(fromRemoveBtn && exists
          ? { undoNotice: `已从待刷列表移除「${wName}」` }
          : {}),
      }
    );
  };

  const toggleGraduated = (wid: string) => {
    const wName = ESSENCE_CATALOG.weapons[wid]?.name ?? wid;
    const isGrad = state.graduatedWeaponIds.includes(wid);
    onChangeState(
      (prev) => {
        const curGrad = prev.graduatedWeaponIds.includes(wid);
        return {
          ...prev,
          graduatedWeaponIds: curGrad
            ? prev.graduatedWeaponIds.filter((id) => id !== wid)
            : [...prev.graduatedWeaponIds, wid],
          initialized: true,
        };
      },
      {
        label: isGrad ? `取消「${wName}」毕业标记` : `将「${wName}」标为已毕业`,
      }
    );
  };

  const plannerSyncIds = useMemo(
    () =>
      [...new Set(plannerWeaponIds)].filter((id) => ESSENCE_CATALOG.weapons[id]),
    [plannerWeaponIds]
  );

  const missingPlannerIds = useMemo(
    () => plannerSyncIds.filter((id) => !selectedSet.has(id)),
    [plannerSyncIds, selectedSet]
  );

  const missingFilteredPickerIds = useMemo(
    () =>
      filteredPickerWeapons
        .map((w) => w.id)
        .filter((id) => !selectedSet.has(id)),
    [filteredPickerWeapons, selectedSet]
  );

  const mergeFromPlanner = () => {
    if (missingPlannerIds.length === 0) return;
    onChangeState(
      (prev) => ({
        ...prev,
        selectedWeaponIds: [
          ...new Set([...missingPlannerIds, ...prev.selectedWeaponIds]),
        ],
        initialized: true,
      }),
      {
        label: "并入养成队列专武",
        undoNotice: `已将养成队列中的 ${missingPlannerIds.length} 把武器并入待刷列表（保留原有选项）`,
      }
    );
  };

  const mergeFilteredPickerWeapons = () => {
    if (missingFilteredPickerIds.length === 0) return;
    onChangeState(
      (prev) => ({
        ...prev,
        selectedWeaponIds: [
          ...new Set([
            ...prev.selectedWeaponIds,
            ...missingFilteredPickerIds,
          ]),
        ],
        initialized: true,
      }),
      {
        label: "批量并入当前筛选武器",
        undoNotice: `已并入当前筛选下的 ${missingFilteredPickerIds.length} 把武器（保留原有选项）`,
      }
    );
  };

  const handleDropWeaponAt = (
    anchorIndex: number,
    payload: EssenceWeaponDragPayload,
    position: "before" | "after"
  ) => {
    if (payload.mode === "reorder") {
      const reordered = reorderArrayByDrop(
        state.selectedWeaponIds,
        payload.fromIndex,
        anchorIndex,
        position
      );
      if (!reordered) return;
      onChangeState(
        (prev) => ({
          ...prev,
          selectedWeaponIds: reordered.next,
          initialized: true,
        }),
        {
          label: `调整「${payload.weaponName}」待刷顺序`,
        }
      );
      return;
    }

    const existingIdx = state.selectedWeaponIds.indexOf(payload.weaponId);
    if (existingIdx >= 0) {
      if (anchorIndex < 0) return;
      const reordered = reorderArrayByDrop(
        state.selectedWeaponIds,
        existingIdx,
        anchorIndex,
        position
      );
      if (!reordered) return;
      onChangeState(
        (prev) => ({
          ...prev,
          selectedWeaponIds: reordered.next,
          initialized: true,
        }),
        {
          label: `调整「${payload.weaponName}」待刷顺序`,
        }
      );
      return;
    }

    onChangeState(
      (prev) => {
        const next = [...prev.selectedWeaponIds];
        const insertAt =
          anchorIndex < 0
            ? 0
            : position === "before"
              ? Math.max(0, anchorIndex)
              : Math.min(next.length, anchorIndex + 1);
        next.splice(insertAt, 0, payload.weaponId);
        return {
          ...prev,
          selectedWeaponIds: next,
          initialized: true,
        };
      },
      {
        label: `拖入待刷武器「${payload.weaponName}」`,
      }
    );
  };

  const { isOver: isEmptyEssenceDropOver, dropProps: emptyEssenceDropProps } =
    useDropZone<EssenceWeaponDragPayload>({
      accept: (p): p is EssenceWeaponDragPayload =>
        p.channel === "essence-weapon",
      onDrop: (p) => handleDropWeaponAt(-1, p, "before"),
    });

  const lookupMatches = useMemo(
    () => lookupWeaponsByTerms(lookupPrim, lookupSec, lookupSkill),
    [lookupPrim, lookupSec, lookupSkill]
  );

  return (
    <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-12 lg:gap-5">
      {/* Left Column: Step 1 — Target Weapons to Farm Essence For */}
      <div data-tour="essence-step1" className="space-y-3 lg:col-span-5">
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ink)] text-[11px] font-bold tabular-nums text-[var(--surface)]">
                1
              </span>
              <h1 className="text-sm font-semibold text-[var(--ink)]">
                待刷基质武器
              </h1>
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                {activeTargetIds.length} / {state.selectedWeaponIds.length}
              </span>
            </div>

            <button
              type="button"
              onClick={() => setPickerOpen((v) => !v)}
              className={`inline-flex h-7 items-center gap-1 rounded px-2.5 text-xs font-semibold transition-colors ${
                pickerOpen
                  ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                  : "bg-[var(--ink)] text-[var(--surface)] hover:opacity-90"
              }`}
            >
              {pickerOpen ? (
                <>
                  <Check className="h-3.5 w-3.5" />
                  完成点选
                </>
              ) : (
                <>
                  <Plus className="h-3.5 w-3.5" />
                  添加武器
                </>
              )}
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-1.5 text-xs">
            {plannerSyncIds.length > 0 && (
              <button
                type="button"
                disabled={missingPlannerIds.length === 0}
                onClick={mergeFromPlanner}
                className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:pointer-events-none disabled:opacity-45"
              >
                <Plus className="h-3 w-3" />
                {missingPlannerIds.length > 0
                  ? `并入养成专武 (+${missingPlannerIds.length})`
                  : `养成专武已在列 (${plannerSyncIds.length})`}
              </button>
            )}
            <button
              type="button"
              disabled={rosterWeaponSet.size === 0}
              onClick={() => {
                setRarityFilter(-1);
                setPickerOpen(true);
              }}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:pointer-events-none disabled:opacity-45"
            >
              从名册按需勾选
            </button>
            {state.selectedWeaponIds.length > 0 && (
              <button
                type="button"
                onClick={() =>
                  onChangeState(
                    (prev) => ({
                      ...prev,
                      selectedWeaponIds: [],
                      initialized: true,
                    }),
                    {
                      label: "清空待刷武器",
                      undoNotice: `已清空 ${state.selectedWeaponIds.length} 把待刷基质武器`,
                    }
                  )
                }
                className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs text-[var(--ink-muted)] hover:border-[var(--danger)]/40 hover:text-[var(--danger)]"
              >
                清空
              </button>
            )}
          </div>

          {/* Searchable Weapon Picker Drawer */}
          {pickerOpen && (
            <div className="space-y-2.5 rounded border border-[var(--accent)] bg-[var(--surface-raised)] p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <SegmentedControl
                  value={rarityFilter}
                  ariaLabel="按武器范围或星级筛选"
                  options={[
                    {
                      value: -1,
                      label: "名册已配",
                      disabled: rosterWeaponSet.size === 0,
                    },
                    { value: 6, label: "6★" },
                    { value: 5, label: "5★" },
                    { value: 4, label: "4★" },
                    { value: 0, label: "全部" },
                  ]}
                  onChange={setRarityFilter}
                />
                <div className="flex items-center gap-1.5">
                  {missingFilteredPickerIds.length > 0 && (
                    <button
                      type="button"
                      onClick={mergeFilteredPickerWeapons}
                      className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    >
                      <Plus className="h-3 w-3" />
                      并入筛选 (+{missingFilteredPickerIds.length})
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setPickerOpen(false)}
                    className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                  >
                    <ChevronUp className="h-3.5 w-3.5" />
                    收起
                  </button>
                </div>
              </div>

              <SearchInput
                value={weaponQuery}
                onChange={setWeaponQuery}
                surface="raised"
                allowClear
                placeholder="搜索武器名、适配干员或词条（支持连续点击批量加减）..."
              />

              <div className="max-h-64 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded border border-[var(--border)] bg-[var(--surface)]">
                {filteredPickerWeapons.map((w) => {
                  const picked = selectedSet.has(w.id);
                  return (
                    <button
                      key={w.id}
                      type="button"
                      draggable
                      onDragStart={(e) =>
                        startEfkitDrag(
                          e,
                          {
                            channel: "essence-weapon",
                            mode: "add",
                            weaponId: w.id,
                            weaponName: w.name,
                          },
                          {
                            kind: "pill",
                            badge: "+基质",
                            label: w.name,
                            iconUrl: w.icon,
                          }
                        )
                      }
                      onDragEnd={clearEfkitDrag}
                      onClick={() => toggleWeaponInList(w.id)}
                      className={`flex w-full cursor-grab items-center justify-between gap-2 px-2.5 py-2 text-left text-xs transition-colors active:cursor-grabbing ${
                        picked
                          ? "bg-[var(--accent-bg)]"
                          : "hover:bg-[var(--surface-subtle)]"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <GripVertical className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)] opacity-55" />
                        <ItemIconBox
                          icon={w.icon}
                          name={w.name}
                          rarity={w.rarity}
                          size="sm"
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate font-semibold text-[var(--ink)]">
                              {w.name}
                            </span>
                            <span
                              className="text-[11px] font-bold tabular-nums"
                              style={{ color: rarityColorVar(w.rarity) }}
                            >
                              {w.rarity}★
                            </span>
                            <span className="text-[10px] text-[var(--ink-muted)]">
                              {WEAPON_TYPE_LABEL[w.weaponType]}
                            </span>
                          </div>
                          <div className="text-[11px] text-[var(--ink-muted)]">
                            {w.terms.map(termName).join(" + ")}
                          </div>
                        </div>
                      </div>
                      <span
                        className={`inline-flex h-5 shrink-0 items-center rounded border px-1.5 text-[11px] font-semibold leading-none ${
                          picked
                            ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                            : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                        }`}
                      >
                        {picked ? "已选" : "加入"}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* Selected Target Weapon List */}
          {state.selectedWeaponIds.length === 0 ? (
            <div
              {...emptyEssenceDropProps}
              className={`rounded border border-dashed p-6 text-center text-xs transition-colors ${
                isEmptyEssenceDropOver
                  ? "border-[var(--accent)] bg-[var(--accent-bg)]/45 font-semibold text-[var(--ink)]"
                  : "border-[var(--border)] text-[var(--ink-muted)]"
              }`}
            >
              点击或拖入上方「添加武器」，自动计算同时覆盖最多专武的能量淤积点与预刻写方案。
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)] rounded border border-[var(--border)] bg-[var(--surface-raised)]">
              {state.selectedWeaponIds.map((wid, idx) => {
                const w: EssenceWeapon | undefined = ESSENCE_CATALOG.weapons[wid];
                if (!w) return null;
                const graduated = gradSet.has(w.id);
                const equippedOwner = equippedOwnerByWeapon.get(w.id);
                const rawSigId = w.signatureFor[0] ?? w.recommendedFor[0];
                const sigOp =
                  equippedOwner?.name ??
                  (rawSigId ? resolveOperatorName(rawSigId) : undefined);
                const ownerInPlanner = sigOp
                  ? plannedOperatorNames.has(sigOp)
                  : false;
                const isFocused = effectiveFocusId === w.id;

                return (
                  <EssenceSelectedWeaponRow
                    key={w.id}
                    w={w}
                    index={idx}
                    graduated={graduated}
                    isFocused={isFocused}
                    canFocus={activeTargetIds.length > 1}
                    sigOp={sigOp}
                    equippedOwner={equippedOwner}
                    ownerInPlanner={ownerInPlanner}
                    onTogglePlanOperator={onTogglePlanOperator}
                    onInspectOperator={onInspectOperator}
                    onToggleFocus={() => {
                      setFocusWeaponId(isFocused ? null : w.id);
                      setRightView("recommend");
                    }}
                    onToggleGraduated={() => toggleGraduated(w.id)}
                    onRemove={() => toggleWeaponInList(w.id, true)}
                    onDropWeapon={(payload, pos) =>
                      handleDropWeaponAt(idx, payload, pos)
                    }
                  />
                );
              })}
            </div>
          )}
        </section>
      </div>

      {/* Right Column: Step 2 — Optimal Spot & Pre-Engraving Blueprint + Anti-Dismantle Lookup */}
      <div data-tour="essence-step2" className="space-y-3 lg:col-span-7">
        <section className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)]">
          {/* Toolbar */}
          <header
            data-tour="essence-mode"
            className="flex flex-wrap items-center justify-between gap-2 px-4 py-3"
          >
            <div className="flex items-center gap-2">
              <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ink)] text-[11px] font-bold tabular-nums text-[var(--surface)]">
                2
              </span>
              <SegmentedControl
                value={rightView}
                ariaLabel="基质工具视图"
                options={[
                  { value: "recommend", label: "最优淤积点与预刻写" },
                  { value: "lookup", label: "掉落基质防误拆速查" },
                ]}
                onChange={setRightView}
              />
              <HelpTip title="基质预刻写联刷原理">
                <p>
                  每个重度能量淤积点包含 5 种基础属性、8 种附加属性与 8 种技能属性。裸刷单把武器三词条全中的概率仅为 1/320（0.31%）。
                </p>
                <p>
                  使用地区刻写券进行「预刻写」时，可限定 3 种基础属性 + 锁定 1 条附加或技能属性，可能组合从 320 种骤降至 24 种（单把 4.17%，提升 13.3 倍）。本求解器穷举全部 14 个淤积点 × 160 种刻写方案，找出能同时覆盖最多目标专武且顺带产出高星副产物的最优配置。
                </p>
              </HelpTip>
            </div>

            {rightView === "recommend" && (
              <div className="flex flex-wrap items-center gap-1.5">
                <SegmentedControl
                  value={state.mode}
                  ariaLabel="刻写券策略"
                  options={[
                    { value: "engrave", label: "预刻写联刷" },
                    { value: "raw", label: "无券裸刷" },
                  ]}
                  onChange={(m) =>
                    onChangeState(
                      (prev) => ({ ...prev, mode: m }),
                      { label: m === "engrave" ? "切换为预刻写联刷" : "切换为无券裸刷" }
                    )
                  }
                />
                <SegmentedControl
                  value={regionFilter}
                  ariaLabel="地区筛选"
                  options={[
                    { value: "all", label: "全地区" },
                    { value: "四号谷地", label: "谷地" },
                    { value: "武陵", label: "武陵" },
                  ]}
                  onChange={setRegionFilter}
                />
              </div>
            )}
          </header>

          {rightView === "recommend" && activeTargetIds.length > 1 && (
            <div
              role="group"
              aria-label="按目标武器筛选刷取方案"
              className="flex flex-wrap items-center gap-1.5 bg-[var(--surface-subtle)]/45 px-4 py-2.5"
            >
              <span className="mr-1 text-[11px] font-semibold text-[var(--ink-secondary)]">
                目标筛选
              </span>
              <button
                type="button"
                aria-pressed={effectiveFocusId === null}
                onClick={() => setFocusWeaponId(null)}
                className={`inline-flex h-7 items-center gap-1 rounded border px-2.5 text-xs font-semibold transition-colors ${
                  effectiveFocusId === null
                    ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                <span>全部联刷</span>
                <span className="tabular-nums opacity-80">
                  ({activeTargetIds.length})
                </span>
              </button>

              {activeTargetIds.map((wid) => {
                const w = ESSENCE_CATALOG.weapons[wid];
                if (!w) return null;
                const active = effectiveFocusId === w.id;
                return (
                  <button
                    key={w.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => setFocusWeaponId(active ? null : w.id)}
                    className={`inline-flex h-7 items-center gap-1.5 rounded border px-2 text-xs font-semibold transition-colors ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)] ring-1 ring-[var(--accent)]"
                        : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    }`}
                  >
                    <img
                      src={w.icon}
                      alt=""
                      className="h-4 w-4 shrink-0 object-contain"
                    />
                    <span>{w.name}</span>
                  </button>
                );
              })}
            </div>
          )}

          {rightView === "recommend" ? (
            <div className="p-3.5 space-y-3">
              {activeTargetIds.length === 0 ? (
                <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
                  左侧暂无未毕业的目标武器。请添加需要刷基质的武器，或取消某把武器的「已毕业」标记。
                </div>
              ) : matchingSpots.length === 0 ? (
                <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
                  {focusedWeapon
                    ? `当前地区筛选下没有可掉落「${focusedWeapon.name}」毕业基质的淤积点，请切换为「全地区」。`
                    : "当前地区筛选下没有可掉落目标武器毕业基质的淤积点，请切换为「全地区」。"}
                </div>
              ) : (
                <>
                  {matchingSpots.map((rec, idx) => {
                    const { spot, bestEngrave, rawCompatibleTargets } = rec;
                    const isTop = idx === 0;
                    const singleFocusPct =
                      state.mode === "engrave"
                        ? (1 / 24) * 100
                        : (1 / 320) * 100;
                    const hitPct = focusedWeapon
                      ? singleFocusPct
                      : state.mode === "engrave"
                        ? bestEngrave.hitProbPerDrop * 100
                        : rec.rawHitProbPerDrop * 100;
                    const coveredList =
                      state.mode === "engrave"
                        ? bestEngrave.matchedTargets
                        : rawCompatibleTargets;
                    const coveredIdSet = new Set(coveredList.map((w) => w.id));
                    const altSameSpotTargets = rawCompatibleTargets.filter(
                      (w) => !coveredIdSet.has(w.id)
                    );

                    return (
                      <article
                        key={spot.id}
                        className={`rounded-md border p-3.5 space-y-3 ${
                          isTop
                            ? "border-[var(--accent)] bg-[var(--surface-raised)]"
                            : "border-[var(--border)] bg-[var(--surface)]"
                        }`}
                      >
                        {/* Spot Title + Probability Readout */}
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="space-y-1">
                            <div className="flex flex-wrap items-center gap-2">
                              <span
                                className={`inline-flex h-5 items-center rounded px-1.5 text-[11px] font-bold tabular-nums ${
                                  isTop
                                    ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                                    : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                                }`}
                              >
                                #{idx + 1}
                              </span>
                              <h3 className="text-sm font-semibold text-[var(--ink)]">
                                {spot.fullName}
                              </h3>
                              <span className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] text-[var(--ink-secondary)]">
                                <img
                                  src={spot.ticketIcon}
                                  alt={spot.ticketName}
                                  className="h-3.5 w-3.5 object-contain"
                                />
                                <span>{spot.region}</span>
                              </span>
                            </div>

                            <div className="text-[11px] tabular-nums text-[var(--ink-muted)]">
                              单次消耗 {spot.stamina} 理智
                              <SlashDivider />
                              该点总池可出 {rawCompatibleTargets.length} 把目标武器
                            </div>
                          </div>

                          <div className="text-right">
                            <div className="flex items-baseline justify-end gap-1 leading-none">
                              <span className="font-display-num text-2xl font-semibold text-[var(--ink)]">
                                {hitPct.toFixed(2)}%
                              </span>
                              <span className="text-[11px] text-[var(--ink-muted)]">
                                / 金基质
                              </span>
                            </div>
                            <div className="mt-1 text-[11px] font-medium tabular-nums text-[var(--ok)]">
                              {focusedWeapon
                                ? state.mode === "engrave"
                                  ? coveredList.length > 1
                                    ? `1 / 24 命中该武器（顺带联刷 +${coveredList.length - 1} 把待刷，合刷 ${(bestEngrave.hitProbPerDrop * 100).toFixed(2)}%）`
                                    : "1 / 24 毕业组合（单武器聚焦）"
                                  : coveredList.length > 1
                                    ? `1 / 320 命中该武器（同池覆盖 ${coveredList.length} 把待刷）`
                                    : "1 / 320 毕业组合（单武器聚焦）"
                                : state.mode === "engrave"
                                  ? `${bestEngrave.hitOutcomesOutOf24} / 24 毕业组合（同时刷 ${coveredList.length} 把）`
                                  : `${rec.rawOutcomesOutOf320} / 320 毕业组合（覆盖 ${coveredList.length} 把）`}
                            </div>
                          </div>
                        </div>

                        {/* Pre-Engraving Exact Copy-Paste Blueprint */}
                        {state.mode === "engrave" && (
                          <div className="grid grid-cols-1 gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 p-2.5 text-xs sm:grid-cols-2">
                            <div className="space-y-1">
                              <div className="text-[11px] font-semibold text-[var(--ink-secondary)]">
                                预刻写基础属性（勾选这 3 项）
                              </div>
                              <div className="flex flex-wrap gap-1">
                                {bestEngrave.primThree.map((tid) => (
                                  <span
                                    key={tid}
                                    className="rounded border border-[var(--border-strong)] bg-[var(--surface)] px-2 py-0.5 text-xs font-semibold text-[var(--ink)]"
                                  >
                                    {termName(tid)}
                                  </span>
                                ))}
                              </div>
                            </div>

                            <div className="space-y-1">
                              <div className="text-[11px] font-semibold text-[var(--ink-secondary)]">
                                预刻写锁定项（锁定这 1 项
                                {bestEngrave.lockKind === "sec"
                                  ? "附加属性"
                                  : "技能属性"}
                                ）
                              </div>
                              <div>
                                <span className="inline-flex rounded bg-[var(--accent-bright)] px-2 py-0.5 text-xs font-bold text-[var(--accent-ink)]">
                                  {termName(bestEngrave.lockTermId)}
                                </span>
                              </div>
                            </div>
                          </div>
                        )}

                        {/* Matched Target Weapons */}
                        <div className="flex flex-wrap items-center gap-1.5 text-xs">
                          <span className="text-[11px] font-semibold text-[var(--ink-secondary)]">
                            {focusedWeapon ? "聚焦命中：" : "命中目标："}
                          </span>
                          {coveredList.map((w) => {
                            const isThisFocused = effectiveFocusId === w.id;
                            const canToggleFocus = activeTargetIds.length > 1;
                            return canToggleFocus ? (
                              <button
                                key={w.id}
                                type="button"
                                onClick={() =>
                                  setFocusWeaponId(isThisFocused ? null : w.id)
                                }
                                title={
                                  isThisFocused
                                    ? "点击返回全部武器联刷"
                                    : `点击单独聚焦「${w.name}」的刷取方案`
                                }
                                className={`inline-flex h-6 items-center gap-1 rounded border px-1.5 text-[11px] font-semibold transition-colors ${
                                  isThisFocused
                                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink)] hover:border-[var(--border-strong)]"
                                }`}
                              >
                                <img
                                  src={w.icon}
                                  alt=""
                                  className="h-4 w-4 object-contain"
                                />
                                <span>{w.name}</span>
                              </button>
                            ) : (
                              <span
                                key={w.id}
                                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[11px] font-semibold text-[var(--ink)]"
                              >
                                <img
                                  src={w.icon}
                                  alt=""
                                  className="h-4 w-4 object-contain"
                                />
                                <span>{w.name}</span>
                              </span>
                            );
                          })}

                          {state.mode === "engrave" &&
                            altSameSpotTargets.length > 0 && (
                              <>
                                <SlashDivider />
                                <span className="text-[11px] text-[var(--ink-muted)]">
                                  同点换刻写可刷：
                                </span>
                                {altSameSpotTargets.map((w) => (
                                  <button
                                    key={w.id}
                                    type="button"
                                    onClick={() => setFocusWeaponId(w.id)}
                                    title={`点击查看「${w.name}」在该淤积点的预刻写配置`}
                                    className="inline-flex h-6 items-center gap-1 rounded border border-dashed border-[var(--border-strong)] bg-[var(--surface-subtle)] px-1.5 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-bg)] hover:text-[var(--ink)]"
                                  >
                                    <img
                                      src={w.icon}
                                      alt=""
                                      className="h-3.5 w-3.5 object-contain"
                                    />
                                    <span>{w.name}</span>
                                  </button>
                                ))}
                              </>
                            )}
                        </div>

                        {/* Bonus Byproduct 6★ / 5★ Graduate Weapons (Anti-Dismantle Warning!) */}
                        {state.mode === "engrave" &&
                          bestEngrave.bonusWeapons.length > 0 && (
                            <div className="flex flex-wrap items-center gap-1.5 border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--ink-muted)]">
                              <span className="inline-flex items-center gap-1 font-medium text-[var(--ink-secondary)]">
                                <ShieldAlert className="h-3.5 w-3.5 text-[var(--warn)]" />
                                同方案顺带毕业（出货勿拆）：
                              </span>
                              {bestEngrave.bonusWeapons.slice(0, 6).map((bw) => (
                                <span
                                  key={bw.id}
                                  title={`${bw.name} (${bw.rarity}★)：${bw.terms
                                    .map(termName)
                                    .join(" + ")}`}
                                  className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] text-[var(--ink-secondary)]"
                                >
                                  <img
                                    src={bw.icon}
                                    alt={bw.name}
                                    className="h-3.5 w-3.5 object-contain"
                                  />
                                  <span>{bw.name}</span>
                                  <span
                                    className="font-bold tabular-nums"
                                    style={{ color: rarityColorVar(bw.rarity) }}
                                  >
                                    {bw.rarity}★
                                  </span>
                                </span>
                              ))}
                              {bestEngrave.bonusWeapons.length > 6 && (
                                <span>
                                  等 {bestEngrave.bonusWeapons.length} 把
                                </span>
                              )}
                            </div>
                          )}
                      </article>
                    );
                  })}

                  {nonMatchingSpots.length > 0 && (
                    <div className="pt-1">
                      <button
                        type="button"
                        onClick={() => setShowZeroSpots((v) => !v)}
                        className="inline-flex items-center gap-1 text-xs text-[var(--ink-muted)] hover:text-[var(--ink)]"
                      >
                        <span>
                          {showZeroSpots ? "收起" : "查看"}其余{" "}
                          {nonMatchingSpots.length} 个不掉落
                          {focusedWeapon ? `「${focusedWeapon.name}」` : "当前目标"}
                          的淤积点
                        </span>
                        {showZeroSpots ? (
                          <ChevronUp className="h-3.5 w-3.5" />
                        ) : (
                          <ChevronDown className="h-3.5 w-3.5" />
                        )}
                      </button>

                      {showZeroSpots && (
                        <div className="mt-2 grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                          {nonMatchingSpots.map((r) => (
                            <div
                              key={r.spot.id}
                              className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/50 px-3 py-2 text-xs text-[var(--ink-muted)]"
                            >
                              <span>{r.spot.fullName}</span>
                              <span>{r.spot.region}</span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </>
              )}
            </div>
          ) : (
            /* Tab 2: Dropped Flawless Essence Anti-Dismantle Quick Lookup */
            <div className="p-4 space-y-4 text-xs">
              <div className="flex items-center justify-between gap-2">
                <span className="font-medium text-[var(--ink-secondary)]">
                  点选无瑕基质上的 1–3 条属性，立即核对它是哪把武器的完美三词条毕业基质：
                </span>
                {(lookupPrim || lookupSec || lookupSkill) && (
                  <button
                    type="button"
                    onClick={() => {
                      setLookupPrim("");
                      setLookupSec("");
                      setLookupSkill("");
                    }}
                    className="shrink-0 text-xs text-[var(--ink-muted)] hover:text-[var(--ink)] hover:underline"
                  >
                    清空已选
                  </button>
                )}
              </div>

              <div className="space-y-2.5">
                <div>
                  <div className="mb-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                    基础属性
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {ESSENCE_TERMS_BY_TYPE.prim.map((t) => {
                      const active = lookupPrim === t.id;
                      return (
                        <button
                          key={t.id}
                          type="button"
                          onClick={() => setLookupPrim(active ? "" : t.id)}
                          className={`h-7 rounded border px-2.5 text-xs font-medium transition-colors ${
                            active
                              ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          {t.name}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div>
                  <div className="mb-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                    附加属性
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {ESSENCE_TERMS_BY_TYPE.sec.map((t) => {
                      const active = lookupSec === t.id;
                      return (
                        <button
                          key={t.id}
                          type="button"
                          onClick={() => setLookupSec(active ? "" : t.id)}
                          className={`h-7 rounded border px-2.5 text-xs font-medium transition-colors ${
                            active
                              ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          {t.name}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div>
                  <div className="mb-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                    技能属性
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {ESSENCE_TERMS_BY_TYPE.skill.map((t) => {
                      const active = lookupSkill === t.id;
                      return (
                        <button
                          key={t.id}
                          type="button"
                          onClick={() => setLookupSkill(active ? "" : t.id)}
                          className={`h-7 rounded border px-2.5 text-xs font-medium transition-colors ${
                            active
                              ? "border-[var(--accent)] bg-[var(--accent-bright)] font-bold text-[var(--accent-ink)]"
                              : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
                          }`}
                        >
                          {t.name}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>

              <div className="border-t border-[var(--border-subtle)] pt-3">
                {!lookupPrim && !lookupSec && !lookupSkill ? (
                  <div className="py-4 text-center text-[var(--ink-muted)]">
                    请在上方点选至少 1 条词条。
                  </div>
                ) : lookupMatches.length === 0 ? (
                  <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 py-5 text-center text-[var(--ink-muted)]">
                    当前版本没有任何武器同时需要这组三词条，可放心作为狗粮消耗。
                  </div>
                ) : (
                  <div className="space-y-2">
                    <div className="text-[11px] font-semibold text-[var(--ok)]">
                      匹配到 {lookupMatches.length} 把完美契合武器（建议上锁保留）：
                    </div>
                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                      {lookupMatches.map((w) => {
                        const isTarget = selectedSet.has(w.id);
                        const isGrad = gradSet.has(w.id);
                        const rawSigId = w.signatureFor[0] ?? w.recommendedFor[0];
                        const sigOp =
                          equippedOwnerByWeapon.get(w.id)?.name ??
                          (rawSigId ? resolveOperatorName(rawSigId) : undefined);
                        return (
                          <div
                            key={w.id}
                            className="flex items-center justify-between gap-2.5 rounded border border-[var(--border)] bg-[var(--surface-raised)] p-2.5"
                          >
                            <div className="flex min-w-0 items-center gap-2.5">
                              <ItemIconBox
                                icon={w.icon}
                                name={w.name}
                                rarity={w.rarity}
                              />
                              <div className="min-w-0">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="truncate font-semibold text-[var(--ink)]">
                                    {w.name}
                                  </span>
                                  <span
                                    className="font-bold tabular-nums"
                                    style={{ color: rarityColorVar(w.rarity) }}
                                  >
                                    {w.rarity}★
                                  </span>
                                  {sigOp && (
                                    onInspectOperator ? (
                                      <button
                                        type="button"
                                        onClick={() => onInspectOperator(sigOp)}
                                        title={`查看 ${sigOp} 技能与能力详情`}
                                        className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:underline"
                                      >
                                        <OperatorAvatar name={sigOp} size="xs" />
                                        <span>{sigOp}</span>
                                      </button>
                                    ) : (
                                      <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]">
                                        <OperatorAvatar name={sigOp} size="xs" />
                                        <span>{sigOp}</span>
                                      </span>
                                    )
                                  )}
                                  {isTarget && !isGrad && (
                                    <span className="rounded bg-[var(--accent-bg)] px-1 py-0.5 text-[10px] font-semibold text-[var(--ink)]">
                                      待刷目标
                                    </span>
                                  )}
                                </div>
                                <div className="mt-0.5 truncate text-[11px] text-[var(--ink-muted)]">
                                  {w.terms.map(termName).join(" + ")}
                                </div>
                              </div>
                            </div>

                            <div className="flex shrink-0 items-center justify-end gap-1">
                              <button
                                type="button"
                                onClick={() => toggleGraduated(w.id)}
                                title={
                                  isGrad
                                    ? "点击取消毕业标记"
                                    : "刚出货？一键标为基质已毕业（同步更新联刷与养成规划）"
                                }
                                className={`inline-flex h-6 items-center gap-1 rounded border px-2 text-[11px] font-semibold leading-none transition-colors ${
                                  isGrad
                                    ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
                                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--ok)] hover:text-[var(--ok)]"
                                }`}
                              >
                                <Check className="h-3 w-3" />
                                <span>{isGrad ? "已毕业" : "出货毕业"}</span>
                              </button>
                              {!isTarget && !isGrad && (
                                <button
                                  type="button"
                                  onClick={() => toggleWeaponInList(w.id)}
                                  title="并入待刷基质列表"
                                  className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[11px] font-medium leading-none text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                                >
                                  <Plus className="h-3 w-3" />
                                  <span>待刷</span>
                                </button>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
