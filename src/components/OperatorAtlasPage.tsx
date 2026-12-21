import { useMemo, useState } from "react";
import {
  ArrowRight,
  Building2,
  Check,
  ChevronDown,
  ChevronUp,
  Crosshair,
  Plus,
  Swords,
  Users,
  Zap,
} from "lucide-react";
import {
  ATTR_LABELS,
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  formatSpBars,
  resolveInterpolatedTriggerHint,
  stripTriggerSentenceFromDesc,
  type AttrKey,
  type CombatCatalogOperator,
  type CombatElement,
  type CombatSkillEntry,
} from "../lib/combat";
import type { EssencePlannerState } from "../lib/essence-data";
import {
  ALL_ATLAS_OPERATOR_IDS,
  computeAtlasBaseStats,
  getOperatorAtlasEntry,
} from "../lib/operator-atlas";
import type { OperatorId } from "../lib/operators.gen";
import {
  computeGoalCost,
  formatSkillLevel,
  type UpgradeGoal,
} from "../lib/planner-data";
import type { OperatorProfileEntry } from "../lib/profile";
import { BottomSheet } from "./FloatingOverlay";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  rarityColorVar,
  SearchInput,
  SegmentedControl,
  WEAPON_TYPE_LABEL,
} from "./OperatorControls";
import { SquadLineupStrip } from "./SquadPresetBrowser";
import { EssenceTermPills } from "./WeaponEssenceBar";

const ELEMENT_OPTIONS: readonly {
  value: "ALL" | CombatElement;
  label: string;
}[] = [
  { value: "ALL", label: "全部" },
  { value: "Physical", label: "物理" },
  { value: "Fire", label: "灼热" },
  { value: "Pulse", label: "电磁" },
  { value: "Cryst", label: "寒冷" },
  { value: "Natural", label: "自然" },
];

const RARITY_OPTIONS = [
  { value: 0, label: "全部" },
  { value: 6, label: "6★" },
  { value: 5, label: "5★" },
  { value: 4, label: "4★" },
] as const;

const OWNED_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "owned", label: "已持有" },
  { value: "unowned", label: "未持有" },
] as const;

const SKILL_LEVEL_OPTIONS = [
  { value: 1, label: "Lv.1" },
  { value: 6, label: "Lv.6" },
  { value: 9, label: "Lv.9" },
  { value: 10, label: "专一" },
  { value: 11, label: "专二" },
  { value: 12, label: "专三" },
] as const;

const SKILL_SLOTS = [
  {
    key: "attack",
    index: 0,
    label: "普通攻击",
    ringCls: "border-[#64748b] bg-[#1e242c]",
  },
  {
    key: "battle",
    index: 1,
    label: "战技",
    ringCls: "border-[#4d7bb0] bg-[#1c232d]",
  },
  {
    key: "combo",
    index: 2,
    label: "连携技",
    ringCls: "border-[#34d399] bg-[#182428]",
  },
  {
    key: "ultimate",
    index: 3,
    label: "终结技",
    ringCls: "border-[#f2ca27] bg-[#1e2129]",
  },
] as const;

type StatPresetMode = "lv90" | "lv80" | "roster";

function extractSubDescRows(
  skill: CombatSkillEntry,
  skillLevel: number
): Array<{
  id: string;
  label: string;
  current: string;
  lv1: string;
  lv9: string;
  lv12: string;
  hasScaling: boolean;
}> {
  const rows: Array<{
    id: string;
    label: string;
    current: string;
    lv1: string;
    lv9: string;
    lv12: string;
    hasScaling: boolean;
  }> = [];
  const lvIdx = Math.max(0, Math.min(11, skillLevel - 1));
  for (const sub of skill.subSkills) {
    for (const row of sub.subDescs ?? []) {
      const vals = row.values ?? [];
      if (vals.length === 0) continue;
      const lv1 = vals[0] ?? "";
      const lv9 = vals.length >= 9 ? (vals[8] ?? lv1) : lv1;
      const lv12 = vals[vals.length - 1] ?? lv1;
      const current = vals.length === 1 ? lv1 : (vals[lvIdx] ?? lv12);
      rows.push({
        id: `${sub.id}-${row.label}`,
        label: row.label,
        current,
        lv1,
        lv9,
        lv12,
        hasScaling: vals.length > 1 && (lv1 !== lv9 || lv9 !== lv12),
      });
    }
  }
  return rows;
}

function splitParagraphs(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

function SkillCard({
  op,
  slotKey,
  slotLabel,
  ringCls,
  skill,
  skillLevel,
  defaultTriggerRule,
}: {
  op: CombatCatalogOperator;
  slotKey: "attack" | "battle" | "combo" | "ultimate";
  slotLabel: string;
  ringCls: string;
  skill: CombatSkillEntry;
  skillLevel: number;
  defaultTriggerRule: string;
}) {
  const [formIdx, setFormIdx] = useState(0);
  const [showCompareTable, setShowCompareTable] = useState(false);

  const dualForms = skill.dualForms ?? [];
  const activeDual = dualForms.length > 0 ? dualForms[Math.min(formIdx, dualForms.length - 1)] : null;

  const activeRawDesc = activeDual?.desc ?? skill.desc;
  const activeTriggerRule = useMemo(() => {
    if (slotKey !== "combo") return null;
    if (activeDual) {
      const firstLine = splitParagraphs(activeDual.desc)[0] ?? "";
      if (firstLine.includes("发动")) {
        return firstLine;
      }
    }
    return resolveInterpolatedTriggerHint(op, defaultTriggerRule);
  }, [slotKey, activeDual, op, defaultTriggerRule]);

  const effectParagraphs = useMemo(() => {
    const body = activeTriggerRule
      ? stripTriggerSentenceFromDesc(activeRawDesc, activeTriggerRule)
      : activeRawDesc;
    return splitParagraphs(body);
  }, [activeRawDesc, activeTriggerRule]);

  const rows = useMemo(
    () => extractSubDescRows(skill, skillLevel),
    [skill, skillLevel]
  );
  const visibleSummaryRows = rows.slice(0, 6);
  const hasScalingRows = rows.some((r) => r.hasScaling);

  return (
    <article className="flex flex-col rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <span
            className={`inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full border-2 ${ringCls}`}
          >
            {skill.icon ? (
              <img
                src={skill.icon}
                alt={skill.name}
                className="h-6 w-6 object-contain"
                decoding="async"
              />
            ) : null}
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <h3 className="text-sm font-bold text-[var(--ink)]">
                {skill.name}
              </h3>
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ink-secondary)]">
                {slotLabel}
              </span>
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
              {skill.spCost > 0 && (
                <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.2 font-semibold text-[var(--ink-secondary)]">
                  消耗 {formatSpBars(skill.spCost)}技力
                </span>
              )}
              {skill.ultCost > 0 && (
                <span className="rounded border border-[var(--accent)]/45 bg-[var(--accent-bg)]/55 px-1.5 py-0.2 font-semibold text-[var(--ink)]">
                  能量 {skill.ultCost}
                </span>
              )}
              {skill.cd > 0 && (
                <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.2 font-medium text-[var(--ink-secondary)]">
                  冷却 {skill.cd}s
                </span>
              )}
              {slotKey === "attack" && (
                <span className="text-[10.5px] text-[var(--ink-muted)]">
                  主控普攻与重击
                </span>
              )}
            </div>
          </div>
        </div>

        {dualForms.length > 0 && (
          <div
            role="tablist"
            aria-label={`${skill.name} 形态切换`}
            className="inline-flex rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5"
          >
            {dualForms.map((df, idx) => {
              const active = idx === formIdx;
              return (
                <button
                  key={df.name}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => setFormIdx(idx)}
                  className={`rounded-xs px-2 py-1 text-[11px] font-semibold transition-colors ${
                    active
                      ? "bg-[var(--surface)] text-[var(--ink)] shadow-2xs ring-1 ring-[var(--border)]/70"
                      : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                  }`}
                >
                  {df.name}
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* Strictly Separated Trigger Rule Block */}
      {activeTriggerRule && (
        <div className="mt-2.5 flex items-start gap-2 rounded border border-[var(--ok)]/35 bg-[var(--ok-bg)]/70 px-2.5 py-2 text-xs">
          <span className="mt-0.5 inline-flex shrink-0 items-center gap-0.5 rounded bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ok)] ring-1 ring-[var(--ok)]/30">
            <Zap className="h-2.5 w-2.5" />
            <span>触发条件</span>
          </span>
          <p className="leading-relaxed font-medium text-[var(--ink)]">
            {activeTriggerRule}
          </p>
        </div>
      )}

      {/* Skill Effect Description */}
      <div className="mt-2.5 space-y-1.5 text-xs leading-relaxed text-[var(--ink-secondary)]">
        <div className="text-[10.5px] font-semibold text-[var(--ink-muted)]">
          技能效果
        </div>
        {effectParagraphs.map((line, i) => (
          <p key={`${slotKey}-p-${i}`}>{line}</p>
        ))}
      </div>

      {/* Current Level Multiplier Summary */}
      {rows.length > 0 && (
        <div className="mt-3 border-t border-[var(--border-subtle)] pt-2.5">
          <div className="mb-1.5 flex items-center justify-between gap-2">
            <span className="text-[11px] font-semibold text-[var(--ink-muted)]">
              当前数值（{formatSkillLevel(skillLevel)}）
            </span>
            {(hasScalingRows || rows.length > visibleSummaryRows.length) && (
              <button
                type="button"
                onClick={() => setShowCompareTable((v) => !v)}
                className="inline-flex items-center gap-0.5 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <span>
                  {showCompareTable ? "收起倍率表" : `查看全部倍率 (${rows.length})`}
                </span>
                {showCompareTable ? (
                  <ChevronUp className="h-3 w-3" />
                ) : (
                  <ChevronDown className="h-3 w-3" />
                )}
              </button>
            )}
          </div>

          {showCompareTable ? (
            <div className="overflow-x-auto rounded border border-[var(--border-subtle)]">
              <table className="w-full min-w-[320px] border-collapse text-[11px] tabular-nums">
                <thead>
                  <tr className="border-b border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 text-left text-[10.5px] font-semibold text-[var(--ink-muted)]">
                    <th className="px-2 py-1.5">项目</th>
                    <th className={`px-2 py-1.5 text-right ${skillLevel === 1 ? "text-[var(--ink)]" : ""}`}>Lv.1</th>
                    <th className={`px-2 py-1.5 text-right ${skillLevel === 9 ? "text-[var(--ink)]" : ""}`}>Lv.9</th>
                    <th className={`px-2 py-1.5 text-right ${skillLevel === 12 ? "text-[var(--ink)]" : ""}`}>专三</th>
                    {![1, 9, 12].includes(skillLevel) && (
                      <th className="px-2 py-1.5 text-right text-[var(--ink)]">
                        {formatSkillLevel(skillLevel)}
                      </th>
                    )}
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                  {rows.map((r) => (
                    <tr key={r.id}>
                      <td className="px-2 py-1 text-[var(--ink-secondary)]">
                        {r.label}
                      </td>
                      <td className={`px-2 py-1 text-right ${skillLevel === 1 ? "font-display-num font-bold text-[var(--ink)]" : "text-[var(--ink-muted)]"}`}>
                        {r.lv1}
                      </td>
                      <td className={`px-2 py-1 text-right ${skillLevel === 9 ? "font-display-num font-bold text-[var(--ink)]" : "text-[var(--ink-muted)]"}`}>
                        {r.lv9}
                      </td>
                      <td className={`px-2 py-1 text-right ${skillLevel === 12 ? "font-display-num font-bold text-[var(--ink)]" : "text-[var(--ink-muted)]"}`}>
                        {r.lv12}
                      </td>
                      {![1, 9, 12].includes(skillLevel) && (
                        <td className="px-2 py-1 text-right font-display-num font-bold text-[var(--ink)]">
                          {r.current}
                        </td>
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
              {visibleSummaryRows.map((r) => (
                <div
                  key={r.id}
                  className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 px-2 py-1 text-[11px] tabular-nums"
                >
                  <span className="truncate text-[var(--ink-muted)]" title={r.label}>
                    {r.label}
                  </span>
                  <strong className="shrink-0 font-display-num font-bold text-[var(--ink)]">
                    {r.current}
                  </strong>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </article>
  );
}

export interface OperatorAtlasPageProps {
  selectedOperatorId: OperatorId;
  roster: Record<string, OperatorProfileEntry>;
  essenceState: EssencePlannerState;
  plannedGoalsByOperator: Map<string, UpgradeGoal>;
  onSelectOperator: (id: OperatorId) => void;
  onTogglePlanOperator: (operatorName: string, preferredWeaponId?: string) => void;
  onToggleWeaponEssenceGraduated: (weaponId: string) => void;
  onToggleWeaponInEssenceList: (weaponId: string) => void;
  onOpenCombatWithPreset: (presetId: string) => void;
  onOpenCombatWithOperator: (operatorName: string) => void;
  onOpenRoster: (operatorName: string) => void;
  onOpenPlanner: (operatorName: string) => void;
  onOpenEssenceForWeapon: (weaponId: string) => void;
  onOpenDijiang: () => void;
}

export function OperatorAtlasPage({
  selectedOperatorId,
  roster,
  essenceState,
  plannedGoalsByOperator,
  onSelectOperator,
  onTogglePlanOperator,
  onToggleWeaponEssenceGraduated,
  onToggleWeaponInEssenceList,
  onOpenCombatWithPreset,
  onOpenCombatWithOperator,
  onOpenRoster,
  onOpenPlanner,
  onOpenEssenceForWeapon,
  onOpenDijiang,
}: OperatorAtlasPageProps) {
  const [query, setQuery] = useState("");
  const [elemFilter, setElemFilter] = useState<"ALL" | CombatElement>("ALL");
  const [rarityFilter, setRarityFilter] = useState<number>(0);
  const [ownedFilter, setOwnedFilter] = useState<"all" | "owned" | "unowned">("all");
  const [mobilePickerOpen, setMobilePickerOpen] = useState(false);

  const [statMode, setStatMode] = useState<StatPresetMode>("lv90");
  const [skillLevel, setSkillLevel] = useState<number>(12);
  const [talentTierIdx, setTalentTierIdx] = useState<0 | 1>(1);

  const entry = useMemo(
    () =>
      getOperatorAtlasEntry(selectedOperatorId) ??
      getOperatorAtlasEntry(ALL_ATLAS_OPERATOR_IDS[0]!),
    [selectedOperatorId]
  );

  const essenceGradSet = useMemo(
    () => new Set(essenceState.graduatedWeaponIds),
    [essenceState.graduatedWeaponIds]
  );
  const essenceSelectedSet = useMemo(
    () => new Set(essenceState.selectedWeaponIds),
    [essenceState.selectedWeaponIds]
  );

  const filteredIds = useMemo(() => {
    const q = query.trim().toLowerCase();
    return ALL_ATLAS_OPERATOR_IDS.filter((id) => {
      const op = COMBAT_CATALOG.operators[id];
      if (!op) return false;
      const isOwned = Boolean(roster[op.name]?.owned);
      if (elemFilter !== "ALL" && op.element !== elemFilter) return false;
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (!q) return true;
      const hay = `${op.name} ${op.enName} ${ELEMENT_LABELS[op.element]} ${
        WEAPON_TYPE_LABEL[op.weaponType] ?? ""
      }`.toLowerCase();
      return hay.includes(q);
    });
  }, [query, elemFilter, rarityFilter, ownedFilter, roster]);

  if (!entry) return null;

  const { combatOp, shipOp, professionLabel, comboTriggerRule } = entry;
  const rosterEntry = roster[combatOp.name];
  const isOwned = Boolean(rosterEntry?.owned);
  const plannedGoal = plannedGoalsByOperator.get(combatOp.name);
  const plannedCost = plannedGoal ? computeGoalCost(plannedGoal) : null;

  const effectiveStatMode: StatPresetMode =
    statMode === "roster" && !isOwned ? "lv90" : statMode;
  const previewLevel =
    effectiveStatMode === "roster" && rosterEntry
      ? rosterEntry.level
      : effectiveStatMode === "lv80"
        ? 80
        : 90;
  const previewElite =
    effectiveStatMode === "roster" && rosterEntry
      ? rosterEntry.elite
      : effectiveStatMode === "lv80"
        ? 3
        : 4;
  const baseStats = computeAtlasBaseStats(combatOp, previewLevel, previewElite);

  const attrItems: Array<{ key: AttrKey; val: number }> = [
    { key: "str", val: baseStats.str },
    { key: "agi", val: baseStats.agi },
    { key: "wisd", val: baseStats.wisd },
    { key: "will", val: baseStats.will },
  ];

  const directoryContent = (
    <div className="flex min-h-0 flex-1 flex-col gap-2.5">
      <SearchInput
        value={query}
        onChange={setQuery}
        allowClear
        placeholder="搜索干员、属性或武器..."
        className="w-full"
      />

      <div className="flex flex-wrap gap-1">
        {ELEMENT_OPTIONS.map((opt) => {
          const active = elemFilter === opt.value;
          return (
            <button
              key={opt.value}
              type="button"
              onClick={() => setElemFilter(opt.value)}
              className={`rounded px-2 py-1 text-[11px] font-semibold transition-colors ${
                active
                  ? "bg-[var(--ink)] text-[var(--surface)]"
                  : "bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
              }`}
            >
              {opt.label}
            </button>
          );
        })}
      </div>

      <div className="flex flex-wrap items-center gap-1.5">
        <SegmentedControl
          value={rarityFilter}
          options={RARITY_OPTIONS}
          ariaLabel="按星级筛选"
          onChange={setRarityFilter}
        />
        <SegmentedControl
          value={ownedFilter}
          options={OWNED_OPTIONS}
          ariaLabel="按持有状态筛选"
          onChange={setOwnedFilter}
        />
      </div>

      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto overscroll-contain pr-0.5 lg:max-h-[calc(100vh-250px)]">
        {filteredIds.length === 0 ? (
          <div className="rounded border border-dashed border-[var(--border)] py-8 text-center text-xs text-[var(--ink-muted)]">
            没有匹配的干员
          </div>
        ) : (
          filteredIds.map((id) => {
            const op = COMBAT_CATALOG.operators[id]!;
            const active = id === combatOp.id;
            const owned = Boolean(roster[op.name]?.owned);
            return (
              <button
                key={id}
                type="button"
                onClick={() => {
                  onSelectOperator(id);
                  setMobilePickerOpen(false);
                }}
                className={`flex w-full items-center gap-2 rounded-md border px-2 py-1.5 text-left transition-colors ${
                  active
                    ? "border-[var(--ink)] bg-[var(--accent-bg)]/55 font-bold text-[var(--ink)]"
                    : "border-transparent hover:border-[var(--border)] hover:bg-[var(--surface-subtle)]"
                }`}
              >
                <OperatorAvatar name={op.name} size="sm" />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1">
                    <span className="truncate text-xs font-bold text-[var(--ink)]">
                      {op.name}
                    </span>
                    <span
                      className="shrink-0 text-[10.5px] font-bold tabular-nums"
                      style={{ color: rarityColorVar(op.rarity) }}
                    >
                      {op.rarity}★
                    </span>
                  </div>
                  <div className="flex items-center gap-1.5 text-[10.5px] text-[var(--ink-muted)]">
                    <span style={{ color: ELEMENT_COLORS[op.element] }}>
                      {ELEMENT_LABELS[op.element]}
                    </span>
                    <span>{WEAPON_TYPE_LABEL[op.weaponType] ?? ""}</span>
                  </div>
                </div>
                {owned && (
                  <span
                    title="名册已持有"
                    className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--ok)]"
                  />
                )}
              </button>
            );
          })
        )}
      </div>
    </div>
  );

  return (
    <div className="flex flex-col gap-4 lg:flex-row lg:items-start">
      {/* Mobile Operator Switcher Bar */}
      <div
        data-tour="atlas-directory"
        className="sticky top-11 z-20 flex items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface)]/95 px-2.5 py-2 backdrop-blur-md lg:hidden"
      >
        <div className="flex min-w-0 items-center gap-2">
          <OperatorAvatar name={combatOp.name} size="sm" />
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <span className="truncate text-xs font-bold text-[var(--ink)]">
                {combatOp.name}
              </span>
              <span
                className="text-[11px] font-bold"
                style={{ color: rarityColorVar(combatOp.rarity) }}
              >
                {combatOp.rarity}★
              </span>
            </div>
            <span
              className="text-[10.5px] font-semibold"
              style={{ color: ELEMENT_COLORS[combatOp.element] }}
            >
              {ELEMENT_LABELS[combatOp.element]}
              {professionLabel ? ` / ${professionLabel}` : ""}
            </span>
          </div>
        </div>
        <button
          type="button"
          onClick={() => setMobilePickerOpen(true)}
          className="inline-flex h-8 shrink-0 items-center gap-1 rounded border border-[var(--border-strong)] bg-[var(--surface-subtle)] px-2.5 text-xs font-semibold text-[var(--ink)]"
        >
          <Users className="h-3.5 w-3.5" />
          <span>切换干员 ({ALL_ATLAS_OPERATOR_IDS.length})</span>
        </button>
      </div>

      <BottomSheet
        open={mobilePickerOpen}
        title={`选择干员 (${filteredIds.length}/${ALL_ATLAS_OPERATOR_IDS.length})`}
        onClose={() => setMobilePickerOpen(false)}
        bodyClassName="flex flex-col p-3"
        maxHeightClassName="max-h-[84dvh]"
      >
        {directoryContent}
      </BottomSheet>

      {/* Desktop Left Directory Sidebar */}
      <aside
        data-tour="atlas-directory"
        className="hidden w-[272px] shrink-0 lg:sticky lg:top-[68px] lg:flex lg:max-h-[calc(100vh-84px)] lg:flex-col lg:rounded-md lg:border lg:border-[var(--border)] lg:bg-[var(--surface)] lg:p-3"
      >
        <div className="mb-2.5 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
          <h1 className="text-sm font-bold text-[var(--ink)]">干员图鉴</h1>
          <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
            {filteredIds.length} / {ALL_ATLAS_OPERATOR_IDS.length}
          </span>
        </div>
        {directoryContent}
      </aside>

      {/* Right Main Detail Workspace */}
      <div className="min-w-0 flex-1 space-y-4">
        {/* 1. Identity & Cross-Page Actions */}
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
            <div className="flex min-w-0 items-center gap-3.5">
              <div className="relative shrink-0 overflow-hidden rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]">
                <OperatorAvatar name={combatOp.name} size="lg" className="!h-16 !w-16 !rounded-none sm:!h-20 sm:!w-20" />
                <span
                  aria-hidden="true"
                  className="absolute inset-x-0 bottom-0 h-[3px]"
                  style={{ backgroundColor: rarityColorVar(combatOp.rarity) }}
                />
              </div>

              <div className="min-w-0 space-y-1.5">
                <div className="flex flex-wrap items-baseline gap-2">
                  <h2 className="text-lg font-extrabold tracking-tight text-[var(--ink)]">
                    {combatOp.name}
                  </h2>
                  <span className="text-xs font-medium text-[var(--ink-muted)]">
                    {combatOp.enName}
                  </span>
                  <span
                    className="text-sm font-bold tabular-nums"
                    style={{ color: rarityColorVar(combatOp.rarity) }}
                  >
                    {combatOp.rarity}★
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                  <span
                    className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-bold"
                    style={{ color: ELEMENT_COLORS[combatOp.element] }}
                  >
                    {ELEMENT_LABELS[combatOp.element]}
                  </span>
                  {professionLabel && (
                    <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-medium text-[var(--ink-secondary)]">
                      {professionLabel}
                    </span>
                  )}
                  <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-medium text-[var(--ink-secondary)]">
                    {WEAPON_TYPE_LABEL[combatOp.weaponType] ?? "武器"}
                  </span>
                  <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-medium text-[var(--ink-secondary)]">
                    主 {ATTR_LABELS[combatOp.mainAttr]} / 副 {ATTR_LABELS[combatOp.subAttr]}
                  </span>
                  <span
                    className={`rounded px-2 py-0.5 font-semibold ${
                      isOwned
                        ? "bg-[var(--ok-bg)] text-[var(--ok)]"
                        : "bg-[var(--surface-subtle)] text-[var(--ink-muted)]"
                    }`}
                  >
                    {isOwned && rosterEntry
                      ? `已持有 ${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level}`
                      : "未持有"}
                  </span>
                </div>
              </div>
            </div>

            {/* Cross-Page Quick Links */}
            <div
              data-tour="atlas-links"
              className="flex flex-wrap items-center gap-1.5 sm:justify-end"
            >
              <button
                type="button"
                onClick={() => onOpenCombatWithOperator(combatOp.name)}
                className="inline-flex h-8 items-center gap-1.5 rounded bg-[var(--accent-bright)] px-3 text-xs font-extrabold text-[var(--accent-ink)] transition-colors hover:brightness-95"
              >
                <Swords className="h-3.5 w-3.5" />
                <span>进入排轴</span>
              </button>

              <button
                type="button"
                onClick={() => onTogglePlanOperator(combatOp.name)}
                className={`inline-flex h-8 items-center gap-1 rounded border px-2.5 text-xs font-semibold transition-colors ${
                  plannedGoal
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                {plannedGoal ? (
                  <>
                    <Check className="h-3.5 w-3.5" />
                    <span>已在养成</span>
                  </>
                ) : (
                  <>
                    <Plus className="h-3.5 w-3.5" />
                    <span>加入养成</span>
                  </>
                )}
              </button>

              {plannedGoal && (
                <button
                  type="button"
                  onClick={() => onOpenPlanner(combatOp.name)}
                  className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  <span>查看规划</span>
                  <ArrowRight className="h-3 w-3" />
                </button>
              )}

              <button
                type="button"
                onClick={() => onOpenRoster(combatOp.name)}
                className="inline-flex h-8 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <span>去名册编辑</span>
              </button>
            </div>
          </div>

          {/* 2. Base Stats & Combat Parameters Strip */}
          <div className="mt-4 border-t border-[var(--border-subtle)] pt-3">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                基础属性（{ELITE_LABELS[previewElite]} Lv.{previewLevel}）
              </span>
              <SegmentedControl
                value={effectiveStatMode}
                ariaLabel="基础属性等级预览"
                options={[
                  { value: "lv90", label: "精四 Lv.90" },
                  { value: "lv80", label: "精三 Lv.80" },
                  {
                    value: "roster",
                    label: "我的名册",
                    disabled: !isOwned,
                  },
                ]}
                onChange={setStatMode}
              />
            </div>

            <div className="grid grid-cols-3 gap-1.5 sm:grid-cols-6">
              <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 px-2.5 py-2 tabular-nums">
                <div className="text-[10.5px] text-[var(--ink-muted)]">生命上限</div>
                <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink)]">
                  {baseStats.hp.toLocaleString()}
                </div>
              </div>
              <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55 px-2.5 py-2 tabular-nums">
                <div className="text-[10.5px] text-[var(--ink-muted)]">基础攻击</div>
                <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink)]">
                  {baseStats.atk.toLocaleString()}
                </div>
              </div>
              {attrItems.map(({ key, val }) => {
                const isMain = key === combatOp.mainAttr;
                const isSub = key === combatOp.subAttr;
                return (
                  <div
                    key={key}
                    className={`rounded border px-2.5 py-2 tabular-nums ${
                      isMain
                        ? "border-[var(--accent)]/60 bg-[var(--accent-bg)]/35"
                        : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/55"
                    }`}
                  >
                    <div className="flex items-center justify-between text-[10.5px]">
                      <span className={isMain ? "font-bold text-[var(--ink)]" : "text-[var(--ink-muted)]"}>
                        {ATTR_LABELS[key]}
                      </span>
                      {(isMain || isSub) && (
                        <span className="text-[9.5px] font-semibold text-[var(--ink-muted)]">
                          {isMain ? "主" : "副"}
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 font-display-num text-sm font-bold text-[var(--ink)]">
                      {val}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </section>

        {/* 3. Combat Skills */}
        <section data-tour="atlas-skills" className="space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-sm font-bold text-[var(--ink)]">战斗技能</h2>
            <div className="flex flex-wrap items-center gap-1.5">
              <SegmentedControl
                value={skillLevel}
                options={SKILL_LEVEL_OPTIONS}
                ariaLabel="技能预览等级"
                onChange={setSkillLevel}
              />
              {isOwned && rosterEntry && (
                <button
                  type="button"
                  onClick={() => setSkillLevel(rosterEntry.skills[1] ?? 9)}
                  className="h-7 rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  同步名册等级
                </button>
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
            {SKILL_SLOTS.map((slot) => (
              <SkillCard
                key={`${combatOp.id}-${slot.key}`}
                op={combatOp}
                slotKey={slot.key}
                slotLabel={slot.label}
                ringCls={slot.ringCls}
                skill={combatOp.skills[slot.key]}
                skillLevel={skillLevel}
                defaultTriggerRule={comboTriggerRule}
              />
            ))}
          </div>
        </section>

        {/* 4. Talents & Potentials */}
        <div className="grid grid-cols-1 items-start gap-3 lg:grid-cols-2">
          <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
            <div className="mb-2.5 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
              <h2 className="text-sm font-bold text-[var(--ink)]">干员天赋</h2>
              <SegmentedControl
                value={talentTierIdx}
                ariaLabel="天赋等级"
                options={[
                  { value: 0, label: "1级" },
                  { value: 1, label: "2级" },
                ]}
                onChange={setTalentTierIdx}
              />
            </div>

            <div className="space-y-2.5">
              {combatOp.talents.map((tiers, idx) => {
                const chosen = tiers[Math.min(talentTierIdx, tiers.length - 1)] ?? tiers[0];
                if (!chosen) return null;
                return (
                  <div
                    key={`talent-${idx}`}
                    className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-1.5">
                      <span className="text-xs font-bold text-[var(--ink)]">
                        天赋 {idx + 1} {chosen.name}
                      </span>
                      <span className="rounded bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-muted)]">
                        {ELITE_LABELS[chosen.breakStage] ?? `E${chosen.breakStage}`}解锁
                      </span>
                    </div>
                    <p className="mt-1.5 whitespace-pre-line text-xs leading-relaxed text-[var(--ink-secondary)]">
                      {chosen.desc}
                    </p>
                  </div>
                );
              })}
            </div>
          </section>

          <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
            <div className="mb-2.5 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
              <h2 className="text-sm font-bold text-[var(--ink)]">潜能提升</h2>
              <span className="text-[11px] text-[var(--ink-muted)]">1潜 - 5潜</span>
            </div>

            <div className="divide-y divide-[var(--border-subtle)]">
              {(combatOp.potentials ?? []).map((p) => {
                const highlights: string[] = [];
                if (p.ultCostMult && p.ultCostMult < 0.999) {
                  highlights.push(`能量 ×${p.ultCostMult.toFixed(2)}`);
                }
                if (p.comboCdDelta && Math.abs(p.comboCdDelta) > 0.01) {
                  highlights.push(
                    `连携冷却 ${p.comboCdDelta > 0 ? `+${p.comboCdDelta}` : p.comboCdDelta}s`
                  );
                }
                return (
                  <div key={`pot-${p.level}`} className="py-2 first:pt-0 last:pb-0">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="inline-flex h-5 items-center rounded bg-[var(--ink)] px-1.5 font-display-num text-[10.5px] font-bold text-[var(--surface)]">
                        {p.level}潜
                      </span>
                      <span className="text-xs font-bold text-[var(--ink)]">
                        {p.name}
                      </span>
                      {highlights.map((h) => (
                        <span
                          key={h}
                          className="rounded border border-[var(--accent)]/50 bg-[var(--accent-bg)]/50 px-1.5 py-0.2 text-[10px] font-semibold text-[var(--ink)]"
                        >
                          {h}
                        </span>
                      ))}
                    </div>
                    <p className="mt-1 whitespace-pre-line text-xs leading-relaxed text-[var(--ink-secondary)]">
                      {p.desc}
                    </p>
                  </div>
                );
              })}
            </div>
          </section>
        </div>

        {/* 5. Recommended Weapons & Essence Links */}
        <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
          <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
            <h2 className="text-sm font-bold text-[var(--ink)]">推荐武器与基质</h2>
            <span className="text-[11px] text-[var(--ink-muted)]">
              词条可直接跳转基质联刷
            </span>
          </div>

          <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
            {entry.recommendedWeapons.map((w) => {
              const graduated = essenceGradSet.has(w.weaponId);
              const inList = essenceSelectedSet.has(w.weaponId);
              return (
                <div
                  key={w.weaponId}
                  className="flex flex-col justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/40 p-2.5"
                >
                  <div className="space-y-2">
                    <div className="flex items-start gap-2.5">
                      <img
                        src={w.combatWeapon.icon}
                        alt={w.combatWeapon.name}
                        className="h-11 w-11 shrink-0 rounded border border-[var(--border)] bg-[var(--surface)] object-contain p-0.5"
                        decoding="async"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate text-xs font-bold text-[var(--ink)]">
                            {w.combatWeapon.name}
                          </span>
                          <span
                            className="text-[11px] font-bold tabular-nums"
                            style={{ color: rarityColorVar(w.combatWeapon.rarity) }}
                          >
                            {w.combatWeapon.rarity}★
                          </span>
                          {w.isSignature && (
                            <span className="rounded bg-[var(--accent-bright)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                              专武
                            </span>
                          )}
                          {!w.isSignature && w.isPrimaryRecommended && (
                            <span className="rounded bg-[var(--ink)] px-1.5 py-0.2 text-[10px] font-bold text-[var(--surface)]">
                              首推
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
                          Lv.90 基础攻击 {w.atkAt90}
                        </div>
                        {w.essenceWeapon && (
                          <div className="mt-1">
                            <EssenceTermPills terms={w.essenceWeapon.terms} />
                          </div>
                        )}
                      </div>
                    </div>

                    {w.skillDescsAtBase.length > 0 && (
                      <div className="space-y-0.5 text-[11px] leading-snug text-[var(--ink-secondary)]">
                        {w.skillDescsAtBase.slice(-1).map((sk) => (
                          <p key={sk.name}>
                            <strong className="font-semibold text-[var(--ink)]">
                              {sk.name}：
                            </strong>
                            {sk.desc}
                          </p>
                        ))}
                      </div>
                    )}
                  </div>

                  {w.essenceWeapon && (
                    <div className="flex flex-wrap items-center justify-between gap-1.5 border-t border-[var(--border-subtle)] pt-2">
                      <span className="truncate text-[10.5px] text-[var(--ink-muted)]">
                        {w.bestStop
                          ? `${w.bestStop.spot.region} / ${w.bestStop.spot.shortName}`
                          : "无匹配淤积点"}
                      </span>
                      <div className="flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          onClick={() => onToggleWeaponEssenceGraduated(w.weaponId)}
                          className={`inline-flex h-6 items-center gap-0.5 rounded border px-1.5 text-[10.5px] font-semibold transition-colors ${
                            graduated
                              ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
                              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                          }`}
                        >
                          <Check className="h-2.5 w-2.5" />
                          <span>{graduated ? "已毕业" : "毕业"}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onToggleWeaponInEssenceList(w.weaponId)}
                          className={`inline-flex h-6 items-center gap-0.5 rounded border px-1.5 text-[10.5px] font-semibold transition-colors ${
                            inList
                              ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                              : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                          }`}
                        >
                          {inList ? <Check className="h-2.5 w-2.5" /> : <Plus className="h-2.5 w-2.5" />}
                          <span>{inList ? "已入联刷" : "基质联刷"}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onOpenEssenceForWeapon(w.weaponId)}
                          className="inline-flex h-6 items-center gap-0.5 rounded border border-[var(--border-strong)] bg-[var(--surface)] px-1.5 text-[10.5px] font-semibold text-[var(--ink)] hover:border-[var(--ink)]"
                        >
                          <Crosshair className="h-2.5 w-2.5" />
                          <span>去联刷</span>
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </section>

        {/* 6. Matching Squad Presets */}
        {entry.matchingPresets.length > 0 && (
          <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
            <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
              <h2 className="text-sm font-bold text-[var(--ink)]">
                推荐配队 ({entry.matchingPresets.length})
              </h2>
              <span className="text-[11px] text-[var(--ink-muted)]">
                点击队友头像可直接切换查看
              </span>
            </div>

            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-3">
              {entry.matchingPresets.map((preset) => (
                <div
                  key={preset.id}
                  className="flex flex-col justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/40 p-2.5"
                >
                  <div className="space-y-2">
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-xs font-extrabold text-[var(--ink)]">
                        {preset.name}
                      </span>
                      <span className="shrink-0 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-secondary)]">
                        {preset.badge}
                      </span>
                    </div>

                    <SquadLineupStrip
                      members={preset.members}
                      size="sm"
                      showWeapons
                      roster={roster}
                      onSelectMember={(m) => onSelectOperator(m.operatorId)}
                    />

                    <p className="line-clamp-2 text-[11px] leading-relaxed text-[var(--ink-secondary)]">
                      {preset.description}
                    </p>
                  </div>

                  <button
                    type="button"
                    onClick={() => onOpenCombatWithPreset(preset.id)}
                    className="inline-flex h-7 w-full items-center justify-center gap-1 rounded border border-[var(--border-strong)] bg-[var(--surface)] text-xs font-semibold text-[var(--ink)] transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-bg)]"
                  >
                    <Swords className="h-3 w-3" />
                    <span>载入排轴</span>
                  </button>
                </div>
              ))}
            </div>
          </section>
        )}

        {/* 7. Base / Dijiang Skills & Roster / Planner Summary */}
        <div className="grid grid-cols-1 items-start gap-3 lg:grid-cols-2">
          <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
            <div className="mb-2.5 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
              <h2 className="text-sm font-bold text-[var(--ink)]">帝江号基建技能</h2>
              <button
                type="button"
                onClick={onOpenDijiang}
                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                <Building2 className="h-3 w-3" />
                <span>前往排班</span>
              </button>
            </div>

            {shipOp && shipOp.skills.length > 0 ? (
              <div className="space-y-2">
                {shipOp.skills.map((s) => (
                  <div
                    key={s.skillId}
                    className="flex items-start gap-2.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5"
                  >
                    {s.icon && (
                      <img
                        src={s.icon}
                        alt={s.name}
                        className="h-7 w-7 shrink-0 rounded bg-[var(--surface)] object-contain p-0.5"
                      />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-bold text-[var(--ink)]">
                          {s.name}
                        </span>
                        <span className="rounded bg-[var(--surface)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--ink-secondary)]">
                          {s.roomName}
                        </span>
                        <span className="text-[10px] tabular-nums text-[var(--ink-muted)]">
                          E{s.unlock}解锁
                        </span>
                      </div>
                      <p className="mt-1 text-xs leading-relaxed text-[var(--ink-secondary)]">
                        {s.desc}
                      </p>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="rounded border border-dashed border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35 py-6 text-center text-xs text-[var(--ink-muted)]">
                无帝江号舱室技能
              </div>
            )}
          </section>

          <section className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5">
            <div className="mb-2.5 border-b border-[var(--border-subtle)] pb-2">
              <h2 className="text-sm font-bold text-[var(--ink)]">账号养成进度</h2>
            </div>

            <div className="space-y-2.5 text-xs">
              <div className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5">
                <div className="space-y-0.5">
                  <div className="font-bold text-[var(--ink)]">干员名册</div>
                  <div className="tabular-nums text-[11px] text-[var(--ink-secondary)]">
                    {isOwned && rosterEntry
                      ? `已持有 / ${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level} / 技能 ${rosterEntry.skills.map(formatSkillLevel).join("/")}`
                      : "未在名册中标为持有"}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onOpenRoster(combatOp.name)}
                  className="inline-flex h-7 shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--border-strong)]"
                >
                  去编辑
                </button>
              </div>

              <div className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-2.5">
                <div className="space-y-0.5">
                  <div className="font-bold text-[var(--ink)]">养成规划</div>
                  <div className="tabular-nums text-[11px] text-[var(--ink-secondary)]">
                    {plannedGoal && plannedCost
                      ? `E${plannedGoal.curElite} Lv.${plannedGoal.curLevel} → E${plannedGoal.targetElite} Lv.${plannedGoal.targetLevel}（约 ${Math.ceil(plannedCost.sanityEquiv)} 理智）`
                      : "尚未加入养成队列"}
                  </div>
                </div>
                {plannedGoal ? (
                  <button
                    type="button"
                    onClick={() => onOpenPlanner(combatOp.name)}
                    className="inline-flex h-7 shrink-0 items-center rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2.5 text-[11px] font-semibold text-[var(--ink)]"
                  >
                    查看规划
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => onTogglePlanOperator(combatOp.name)}
                    className="inline-flex h-7 shrink-0 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-2.5 text-[11px] font-semibold text-[var(--ink)] hover:border-[var(--border-strong)]"
                  >
                    <Plus className="h-3 w-3" />
                    <span>加入规划</span>
                  </button>
                )}
              </div>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}
