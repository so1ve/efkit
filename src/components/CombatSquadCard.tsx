import { useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  RotateCcw,
  SlidersHorizontal,
  X,
} from "lucide-react";
import {
  allowedRolesForOperator,
  ATTR_LABELS,
  COMBAT_CATALOG,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  isFixedUtilityOperator,
  pickEquipSetForSuit,
  PURE_UTILITY_SUIT_OPERATORS,
  recommendGearForRole,
  ROLE_LABELS,
  type BattleSkillRule,
  type CombatElement,
  type CombatRole,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
  type StartMode,
  type UltRule,
} from "../lib/combat-data";
import type { OperatorProfileEntry } from "../lib/profile";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  LevelInput,
  rarityColorVar,
  SearchInput,
  SegmentedControl,
  SelectMenu,
  SkillLevelSelect,
  SlashDivider,
  StageLevelControl,
  usePopoverDismiss,
  WeaponPicker,
} from "./OperatorControls";

const ELEMENT_FILTER_OPTIONS: readonly {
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

const ROLE_OPTIONS: readonly { value: CombatRole; label: string }[] = [
  { value: "main_dps", label: ROLE_LABELS.main_dps },
  { value: "sub_dps", label: ROLE_LABELS.sub_dps },
  { value: "battery", label: ROLE_LABELS.battery },
  { value: "support", label: ROLE_LABELS.support },
];

const POTENTIAL_OPTIONS: readonly {
  value: 0 | 1 | 2 | 3 | 4 | 5;
  label: string;
}[] = [
  { value: 0, label: "0潜 (P0)" },
  { value: 1, label: "1潜 (P1)" },
  { value: 2, label: "2潜 (P2)" },
  { value: 3, label: "3潜 (P3)" },
  { value: 4, label: "4潜 (P4)" },
  { value: 5, label: "5潜 (P5)" },
];

const WEAPON_RANK_PRESETS: readonly {
  value: string;
  label: string;
  ranks: [number, number, number];
}[] = [
  { value: "9-9-4", label: "精1 无瑕 (9/9/4)", ranks: [9, 9, 4] },
  { value: "9-9-5", label: "精2 (9/9/5)", ranks: [9, 9, 5] },
  { value: "9-9-6", label: "精3 (9/9/6)", ranks: [9, 9, 6] },
  { value: "9-9-7", label: "精4 (9/9/7)", ranks: [9, 9, 7] },
  { value: "9-9-8", label: "精5 (9/9/8)", ranks: [9, 9, 8] },
  { value: "9-9-9", label: "精6 满精 (9/9/9)", ranks: [9, 9, 9] },
  { value: "6-6-2", label: "过渡基质 (6/6/2)", ranks: [6, 6, 2] },
  { value: "4-4-1", label: "白板无基质 (4/4/1)", ranks: [4, 4, 1] },
];

const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
  { value: 0, label: "+0" },
  { value: 1, label: "+1" },
  { value: 2, label: "+2" },
  { value: 3, label: "精锻+3" },
];

const BATTLE_RULE_OPTIONS: readonly { value: BattleSkillRule; label: string }[] = [
  { value: "auto", label: "智能循环" },
  { value: "max_stack", label: "攒满层放" },
  { value: "conserve", label: "保留技力" },
];

const ULT_RULE_OPTIONS: readonly { value: UltRule; label: string }[] = [
  { value: "align_burst", label: "对齐爆发" },
  { value: "asap", label: "满能即放" },
];

function stripInterpunct(s: string): string {
  return s.replace(/\u00b7/g, " ");
}

function CombatOperatorPicker({
  currentName,
  squadNames,
  onSelect,
}: {
  currentName: string;
  squadNames: readonly string[];
  onSelect: (nextName: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [elemFilter, setElemFilter] = useState<"ALL" | CombatElement>("ALL");
  const wrapRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(open, () => setOpen(false), [wrapRef]);

  const allOperators = useMemo(
    () =>
      Object.values(COMBAT_CATALOG.operators).sort(
        (a, b) => b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN")
      ),
    []
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allOperators.filter((op) => {
      if (elemFilter !== "ALL" && op.element !== elemFilter) return false;
      if (q && !op.name.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [allOperators, query, elemFilter]);

  const currentOp = COMBAT_CATALOG.operators[currentName];

  return (
    <div ref={wrapRef} className="relative min-w-0 flex-1">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={`切换干员 ${currentName}`}
        className="flex h-[52px] w-full items-center justify-between gap-2 rounded border border-[var(--border)] bg-[var(--surface)] px-2 py-1 text-left transition-colors hover:border-[var(--border-strong)]"
      >
        <span className="flex min-w-0 items-center gap-2">
          <OperatorAvatar name={currentName} size="md" />
          <span className="min-w-0">
            <span className="flex items-center gap-1.5 whitespace-nowrap">
              <span className="truncate text-sm font-bold text-[var(--ink)]">
                {currentName}
              </span>
              {currentOp && (
                <span
                  className="shrink-0 text-[11px] font-semibold tabular-nums"
                  style={{ color: rarityColorVar(currentOp.rarity) }}
                >
                  {currentOp.rarity}★
                </span>
              )}
            </span>
            {currentOp && (
              <span className="flex items-center truncate whitespace-nowrap text-[11px] text-[var(--ink-muted)]">
                <span
                  className="font-semibold"
                  style={{ color: ELEMENT_COLORS[currentOp.element] }}
                >
                  {ELEMENT_LABELS[currentOp.element]}
                </span>
                <SlashDivider />
                <span>
                  主{ATTR_LABELS[currentOp.mainAttr]} 副{ATTR_LABELS[currentOp.subAttr]}
                </span>
              </span>
            )}
          </span>
        </span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--ink-muted)]" />
      </button>

      {open && (
        <div className="absolute left-0 z-40 mt-1 w-80 max-w-[calc(100vw-2rem)] rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2.5 shadow-xl">
          <SearchInput
            value={query}
            onChange={setQuery}
            allowClear
            placeholder="搜索 36 名终末地干员..."
            className="mb-2"
          />
          <div className="mb-2 flex flex-wrap gap-1">
            {ELEMENT_FILTER_OPTIONS.map((opt) => {
              const active = elemFilter === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => setElemFilter(opt.value)}
                  className={`rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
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
          <div className="max-h-64 space-y-0.5 overflow-y-auto pr-0.5">
            {filtered.map((op) => {
              const isCurrent = op.name === currentName;
              const inSquadOther =
                !isCurrent && squadNames.includes(op.name);
              return (
                <button
                  key={op.id}
                  type="button"
                  disabled={inSquadOther}
                  onClick={() => {
                    onSelect(op.name);
                    setOpen(false);
                    setQuery("");
                  }}
                  className={`flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs transition-colors disabled:opacity-45 ${
                    isCurrent
                      ? "bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                      : "text-[var(--ink)] hover:bg-[var(--surface-subtle)]"
                  }`}
                >
                  <OperatorAvatar name={op.name} size="sm" />
                  <span className="min-w-0 flex-1 truncate font-medium">
                    {op.name}
                  </span>
                  <span
                    className="shrink-0 text-[11px] font-semibold"
                    style={{ color: ELEMENT_COLORS[op.element] }}
                  >
                    {ELEMENT_LABELS[op.element]}
                  </span>
                  <span
                    className="w-6 shrink-0 text-right text-[11px] font-semibold tabular-nums"
                    style={{ color: rarityColorVar(op.rarity) }}
                  >
                    {op.rarity}★
                  </span>
                  {inSquadOther && (
                    <span className="shrink-0 rounded-xs bg-[var(--surface-subtle)] px-1 py-0.5 text-[10px] text-[var(--ink-muted)]">
                      在队
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

export function CombatSquadCard({
  slotIndex,
  loadout,
  panel,
  startMode,
  requiredChargeEff,
  squadNames,
  isMainControl,
  isFineTuning,
  onChangeSlot,
  onSelectOperator,
  onSetMainControl,
  onMoveSlot,
  onToggleFineTune,
}: {
  slotIndex: number;
  loadout: OperatorCombatLoadout;
  panel: OperatorPanelStats | undefined;
  startMode: StartMode;
  requiredChargeEff?: number;
  squadNames: readonly string[];
  isMainControl: boolean;
  isFineTuning: boolean;
  onChangeSlot: (next: OperatorCombatLoadout) => void;
  onSelectOperator: (nextOperatorName: string) => void;
  onSetMainControl: () => void;
  onMoveSlot: (delta: -1 | 1) => void;
  onToggleFineTune: () => void;
}) {
  const op = COMBAT_CATALOG.operators[loadout.operatorName];
  const currentSuitId = panel?.activeSuit?.id ?? "__custom__";

  const roleOptions = useMemo(() => {
    const allowed = allowedRolesForOperator(loadout.operatorName);
    return ROLE_OPTIONS.filter((opt) => allowed.includes(opt.value));
  }, [loadout.operatorName]);

  const suitOptions = useMemo(() => {
    const pureUtility = PURE_UTILITY_SUIT_OPERATORS.has(loadout.operatorName);
    const selfishDpsSuits = new Set([
      "suit_fire_natr01",
      "suit_pulse_cryst01",
      "suit_crush_fracture",
      "suit_poise01",
      "suit_phy01",
    ]);
    const utilityPriority: Record<string, number> = {
      suit_usp02: 1,
      suit_atb01: 2,
      suit_usp01: 3,
      suit_combo_cd01: 4,
    };
    const suits = Object.values(COMBAT_CATALOG.suits)
      .filter(
        (s) =>
          !pureUtility ||
          !selfishDpsSuits.has(s.id) ||
          s.id === currentSuitId
      )
      .sort((a, b) => {
        if (!pureUtility) return 0;
        return (utilityPriority[a.id] ?? 99) - (utilityPriority[b.id] ?? 99);
      })
      .map((s) => ({
        value: s.id,
        label: `${stripInterpunct(s.name)} 3件套`,
      }));
    return [{ value: "__custom__", label: "散件混搭 (无3件套)" }, ...suits];
  }, [loadout.operatorName, currentSuitId]);

  const rankPresetVal = useMemo(() => {
    const key = loadout.weaponRanks.join("-");
    return WEAPON_RANK_PRESETS.some((p) => p.value === key) ? key : "custom";
  }, [loadout.weaponRanks]);

  const rankOptions = useMemo(() => {
    const base = WEAPON_RANK_PRESETS.map((p) => ({
      value: p.value,
      label: p.label,
    }));
    if (rankPresetVal === "custom") {
      base.push({
        value: "custom",
        label: `自定义 (${loadout.weaponRanks.join("/")})`,
      });
    }
    return base;
  }, [rankPresetVal, loadout.weaponRanks]);

  const handleSuitQuickPick = (suitId: string) => {
    if (suitId === "__custom__" || !op) return;
    if (
      loadout.operatorName === "诀" &&
      (loadout.role === "support" || loadout.role === "battery") &&
      suitId === "suit_usp02"
    ) {
      const rec = recommendGearForRole("诀", "support");
      onChangeSlot({ ...loadout, equipIds: rec.equipIds });
      return;
    }
    const preferMod =
      loadout.role === "support" || loadout.role === "battery"
        ? "charge"
        : op.element === "Physical"
          ? "phys_dmg"
          : "skill_dmg";
    const preferAttr =
      loadout.operatorName === "诀" && loadout.role === "support"
        ? "will"
        : op.mainAttr;
    const nextEquips = pickEquipSetForSuit(suitId, preferAttr, preferMod);
    onChangeSlot({ ...loadout, equipIds: nextEquips });
  };

  const handleApplyRecommendedBuild = () => {
    const rec = recommendGearForRole(loadout.operatorName, loadout.role);
    onChangeSlot({
      ...loadout,
      weaponId: rec.weaponId || loadout.weaponId,
      equipIds: rec.equipIds,
      battleRule: rec.battleRule,
      ultRule: rec.ultRule,
    });
  };

  const isOffMetaJet =
    loadout.operatorName === "小刻" &&
    loadout.weaponId === "wpn_lance_0011" &&
    panel?.activeSuit?.id === "suit_fire_natr01";

  const hasJsspsiInSquad = squadNames.includes("祀");
  const hasSlot01Linkage = Boolean(slotIndex === 0 && hasJsspsiInSquad && op);

  return (
    <div
      className={`flex flex-col rounded-md border bg-[var(--surface)] p-3 ${
        isMainControl ? "border-[var(--accent)]" : "border-[var(--border)]"
      }`}
    >
      {/* Row 1 (h-6): Formation Slot Reorder + Inline 01 Linkage Pill + Main Control */}
      <div className="mb-1.5 flex h-6 items-center justify-between gap-1.5">
        <div className="flex min-w-0 items-center gap-1">
          <span
            className={`inline-flex h-5 shrink-0 items-center rounded px-1.5 font-display-num text-[11px] font-bold ${
              slotIndex === 0
                ? "bg-[var(--ink)] text-[var(--surface)]"
                : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
            }`}
          >
            0{slotIndex + 1}号位
          </span>
          <div className="inline-flex shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)]">
            <button
              type="button"
              disabled={slotIndex === 0}
              title="左移编队站位"
              aria-label={`将 ${loadout.operatorName} 左移站位`}
              onClick={() => onMoveSlot(-1)}
              className="inline-flex h-5 w-5 items-center justify-center text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronLeft className="h-3 w-3" />
            </button>
            <button
              type="button"
              disabled={slotIndex === 3}
              title="右移编队站位"
              aria-label={`将 ${loadout.operatorName} 右移站位`}
              onClick={() => onMoveSlot(1)}
              className="inline-flex h-5 w-5 items-center justify-center border-l border-[var(--border)] text-[var(--ink-secondary)] transition-colors hover:text-[var(--ink)] disabled:opacity-30"
            >
              <ChevronRight className="h-3 w-3" />
            </button>
          </div>
          {hasSlot01Linkage && op && (
            <span
              title={`01号位联动：祀战技挂${op.element === "Fire" ? "灼热" : "寒冷"}附着，祀终结技减此位 20s 连携冷却`}
              className="inline-flex h-5 min-w-0 items-center truncate rounded border border-[var(--cat-op)]/35 bg-[var(--cat-op)]/10 px-1.5 text-[10px] font-semibold text-[var(--ink)]"
            >
              01祀挂{op.element === "Fire" ? "火" : "冰"}
            </span>
          )}
        </div>

        <button
          type="button"
          onClick={onSetMainControl}
          title="切换实战场上直接手操平A、重击与下落攻击的主控干员（与01号位独立）"
          className={`inline-flex h-5 shrink-0 items-center rounded px-2 text-[11px] font-bold transition-colors ${
            isMainControl
              ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
              : "border border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          }`}
        >
          {isMainControl ? "实战主控" : "设为主控"}
        </button>
      </div>

      {/* Row 2 (h-[52px]): Operator Picker */}
      <div className="mb-2 flex items-center">
        <CombatOperatorPicker
          currentName={loadout.operatorName}
          squadNames={squadNames}
          onSelect={onSelectOperator}
        />
      </div>

      {/* Row 3 (h-7): Role + Recommended Build */}
      <div className="mb-1.5 flex h-7 items-center gap-1.5">
        <SelectMenu
          value={loadout.role}
          options={roleOptions}
          ariaLabel={`${loadout.operatorName} 队伍定位`}
          surface="subtle"
          className="min-w-0 flex-1"
          onChange={(nextRole) => {
            const rec = recommendGearForRole(loadout.operatorName, nextRole);
            onChangeSlot({
              ...loadout,
              role: nextRole,
              weaponId: rec.weaponId || loadout.weaponId,
              equipIds: rec.equipIds,
              battleRule: rec.battleRule,
              ultRule: rec.ultRule,
            });
          }}
        />
        <button
          type="button"
          title="按当前定位重置推荐武器与装备套装"
          onClick={handleApplyRecommendedBuild}
          className="inline-flex h-7 shrink-0 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
        >
          推荐配装
        </button>
      </div>

      {/* Row 4 (h-7): Weapon Picker + Weapon Level */}
      <div className="mb-1.5 flex h-7 items-center gap-1.5">
        <WeaponPicker
          operatorName={loadout.operatorName}
          weaponId={loadout.weaponId}
          fullWidth
          surface="subtle"
          onChange={(wid) => onChangeSlot({ ...loadout, weaponId: wid })}
        />
        <LevelInput
          value={loadout.weaponLevel}
          min={1}
          max={90}
          surface="subtle"
          ariaLabel={`${loadout.operatorName} 武器等级`}
          onChange={(wlv) => onChangeSlot({ ...loadout, weaponLevel: wlv })}
        />
      </div>

      {/* Row 5 (h-7): Operator Potential (P0..P5) + Weapon Refine (R1..R6) */}
      <div className="mb-1.5 grid h-7 grid-cols-2 gap-1.5">
        <SelectMenu
          value={loadout.potential ?? 0}
          options={POTENTIAL_OPTIONS}
          ariaLabel={`${loadout.operatorName} 干员潜能`}
          surface="subtle"
          highlighted={(loadout.potential ?? 0) > 0}
          onChange={(potential) => onChangeSlot({ ...loadout, potential })}
        />
        <SelectMenu
          value={rankPresetVal}
          options={rankOptions}
          ariaLabel={`${loadout.operatorName} 武器精炼与基质阶数`}
          surface="subtle"
          highlighted={rankPresetVal === "9-9-9"}
          onChange={(val) => {
            const found = WEAPON_RANK_PRESETS.find((p) => p.value === val);
            if (found) {
              onChangeSlot({ ...loadout, weaponRanks: [...found.ranks] });
            }
          }}
        />
      </div>

      {/* Row 6 (h-7): 3-Piece Equipment Suit Selector */}
      <div className="mb-1.5 h-7">
        <SelectMenu
          value={currentSuitId}
          options={suitOptions}
          ariaLabel={`${loadout.operatorName} 装备3件套`}
          surface="subtle"
          className="w-full"
          highlighted={currentSuitId !== "__custom__"}
          onChange={handleSuitQuickPick}
        />
      </div>

      {/* Row 7 (h-7): Uniform Training, Gear Pieces & Strategy Fine-Tuning Bar */}
      <button
        type="button"
        onClick={onToggleFineTune}
        aria-expanded={isFineTuning}
        aria-label={`${loadout.operatorName} 练度与散件细调`}
        className={`mb-2.5 flex h-7 w-full items-center justify-between gap-1.5 rounded border px-2 text-[11px] transition-colors ${
          isFineTuning
            ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
            : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
        }`}
      >
        <span className="min-w-0 truncate tabular-nums">
          E{loadout.elite} Lv.{loadout.level}
          <SlashDivider />
          技能 {loadout.skillLevels.join("/")}
          <SlashDivider />
          精锻+{loadout.equipForge}
        </span>
        <span className="inline-flex shrink-0 items-center gap-1 font-semibold">
          <SlidersHorizontal className="h-3 w-3" />
          <span>{isFineTuning ? "收起" : "细调"}</span>
          {isFineTuning ? (
            <ChevronUp className="h-3 w-3" />
          ) : (
            <ChevronDown className="h-3 w-3" />
          )}
        </span>
      </button>

      {/* Row 8 (mt-auto, uniform 4-line fixed height): Live Panel Readout Box */}
      {panel && op && (
        <div
          data-combat-panel-box="true"
          className="mt-auto rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 px-2.5 py-2 text-xs"
        >
          <div className="flex h-6 items-baseline justify-between gap-2 whitespace-nowrap">
            <span className="truncate text-[11px] text-[var(--ink-muted)]">
              面板攻击（终结 {panel.effectiveUltCost} 能）
            </span>
            <span className="shrink-0 font-display-num text-base font-bold text-[var(--ink)]">
              {Math.round(panel.panelAtk).toLocaleString()}
            </span>
          </div>

          <div className="mt-1 grid grid-cols-2 gap-x-2.5 gap-y-0.5 text-[11px] tabular-nums text-[var(--ink-secondary)]">
            <div className="flex h-[18px] items-center justify-between whitespace-nowrap">
              <span className="text-[var(--ink-muted)]">
                {ATTR_LABELS[op.mainAttr]}/{ATTR_LABELS[op.subAttr]}
              </span>
              <span className="font-semibold">
                {panel.mainStatVal}/{panel.subStatVal}
              </span>
            </div>
            <div className="flex h-[18px] items-center justify-between whitespace-nowrap">
              <span className="text-[var(--ink-muted)]">充能效率</span>
              <span
                className={`font-semibold ${
                  requiredChargeEff != null &&
                  panel.ultChargeEff + 1e-6 < requiredChargeEff
                    ? "text-[var(--warn)]"
                    : "text-[var(--ink)]"
                }`}
              >
                {(panel.ultChargeEff * 100).toFixed(1)}%
              </span>
            </div>
            <div className="flex h-[18px] items-center justify-between whitespace-nowrap">
              <span className="text-[var(--ink-muted)]">源石技艺</span>
              <span className="font-semibold">{panel.artsIntensity}</span>
            </div>
            <div className="flex h-[18px] items-center justify-between whitespace-nowrap">
              <span className="text-[var(--ink-muted)]">暴击/暴伤</span>
              <span className="font-semibold">
                {(panel.critRate * 100).toFixed(1)}%/+
                {(panel.critDmg * 100).toFixed(0)}%
              </span>
            </div>
          </div>

          <div className="mt-1.5 flex h-5 items-center justify-between gap-1.5 border-t border-[var(--border-subtle)] pt-1 text-[11px] tabular-nums whitespace-nowrap">
            <span className="min-w-0 truncate">
              {loadout.operatorName === "诀" && panel.activeStance ? (
                <span className="font-semibold text-[var(--ink)]">
                  {stripInterpunct(panel.activeStance)}
                </span>
              ) : isOffMetaJet ? (
                <span className="font-semibold text-[var(--ink)]">
                  J.E.T. 邪修副C
                </span>
              ) : hasSlot01Linkage ? (
                <span className="font-semibold text-[var(--ink)]">
                  01减20s连携CD
                </span>
              ) : (
                <span className="text-[var(--ink-muted)]">本轮充能阈值</span>
              )}
            </span>

            <span className="shrink-0">
              {requiredChargeEff != null ? (
                panel.ultChargeEff + 1e-6 >= requiredChargeEff ? (
                  <span className="font-semibold text-[var(--ok)]">
                    {(requiredChargeEff * 100).toFixed(1)}% 已达标
                  </span>
                ) : (
                  <span className="font-semibold text-[var(--warn)]">
                    需 {(requiredChargeEff * 100).toFixed(1)}%（差{" "}
                    {((requiredChargeEff - panel.ultChargeEff) * 100).toFixed(1)}
                    %）
                  </span>
                )
              ) : startMode === "hot" ? (
                <span className="text-[var(--ink-muted)]">满能进战</span>
              ) : (
                <span className="text-[var(--ink-muted)]">无充能缺口</span>
              )}
            </span>
          </div>
        </div>
      )}
    </div>
  );
}

export function CombatFineTuneDrawer({
  squad,
  activeSlotIndex,
  roster,
  onSelectSlot,
  onChangeSlot,
  onClose,
}: {
  squad: readonly OperatorCombatLoadout[];
  activeSlotIndex: number;
  roster: Record<string, OperatorProfileEntry>;
  onSelectSlot: (idx: number) => void;
  onChangeSlot: (idx: number, next: OperatorCombatLoadout) => void;
  onClose: () => void;
}) {
  const loadout = squad[activeSlotIndex];
  const rosterEntry = loadout ? roster[loadout.operatorName] : undefined;

  const bodyEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[0].map((e) => ({
        value: e.id,
        label: stripInterpunct(e.name),
      })),
    []
  );
  const handEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[1].map((e) => ({
        value: e.id,
        label: stripInterpunct(e.name),
      })),
    []
  );
  const edcEquipOptions = useMemo(
    () =>
      EQUIPS_BY_PART[2].map((e) => ({
        value: e.id,
        label: stripInterpunct(e.name),
      })),
    []
  );

  if (!loadout) return null;

  const hasExtraOverrides =
    loadout.extraAtkPct !== 0 ||
    loadout.extraElemDmg !== 0 ||
    loadout.extraCritRate !== 0 ||
    loadout.extraCritDmg !== 0 ||
    loadout.extraUltCharge !== 0 ||
    loadout.extraArtsIntensity !== 0;

  return (
    <section
      aria-label={`${loadout.operatorName} 练度与散件细调面板`}
      className="rounded-md border border-[var(--accent)]/60 bg-[var(--surface)] p-3.5"
    >
      {/* Top Operator Switcher Tabs + Quick Actions */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
        <div className="flex flex-wrap items-center gap-1.5">
          {squad.map((slot, idx) => {
            const active = idx === activeSlotIndex;
            return (
              <button
                key={`ft-tab-${idx}`}
                type="button"
                onClick={() => onSelectSlot(idx)}
                className={`inline-flex h-8 items-center gap-1.5 rounded border px-2.5 text-xs transition-colors ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                }`}
              >
                <span className="font-display-num text-[11px] text-[var(--ink-muted)]">
                  0{idx + 1}
                </span>
                <OperatorAvatar name={slot.operatorName} size="xs" />
                <span>{slot.operatorName}</span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {rosterEntry?.owned && (
            <button
              type="button"
              onClick={() => {
                const rosterWpn = COMBAT_CATALOG.weapons[rosterEntry.weaponId];
                const rec = recommendGearForRole(
                  loadout.operatorName,
                  loadout.role
                );
                const opMeta = COMBAT_CATALOG.operators[loadout.operatorName];
                const keepUtilityWpn =
                  isFixedUtilityOperator(loadout.operatorName) &&
                  rec.weaponId !==
                    (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId);
                onChangeSlot(activeSlotIndex, {
                  ...loadout,
                  elite: rosterEntry.elite,
                  level: rosterEntry.level,
                  skillLevels: [...rosterEntry.skills],
                  weaponId:
                    !keepUtilityWpn && rosterWpn && rosterWpn.rarity >= 4
                      ? rosterEntry.weaponId
                      : loadout.weaponId,
                  weaponLevel: rosterEntry.weaponLevel,
                });
              }}
              className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              按干员名册同步练度
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              const rec = recommendGearForRole(
                loadout.operatorName,
                loadout.role
              );
              onChangeSlot(activeSlotIndex, {
                ...loadout,
                elite: 4,
                level: 90,
                skillLevels: [12, 12, 12, 12],
                weaponId: rec.weaponId || loadout.weaponId,
                weaponLevel: 90,
                equipIds: rec.equipIds,
                equipForge: 3,
                battleRule: rec.battleRule,
                ultRule: rec.ultRule,
              });
            }}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <RotateCcw className="h-3 w-3" />
            <span>拉满练度与推荐散件</span>
          </button>
          <button
            type="button"
            onClick={onClose}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
          >
            <X className="h-3.5 w-3.5" />
            <span>收起细调</span>
          </button>
        </div>
      </div>

      {/* 3-Column Horizontal Fine-Tuning Workbench */}
      <div className="mt-3 grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Col 1: Elite/Level, 4 Skill Masteries & Rotation AI Rules */}
        <div className="space-y-3 lg:col-span-4">
          <div className="space-y-1">
            <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
              精英阶段与干员等级
            </span>
            <StageLevelControl
              stageLabels={ELITE_LABELS}
              stage={loadout.elite}
              level={loadout.level}
              showMilestones={false}
              ariaLabelPrefix={loadout.operatorName}
              onChange={(elite, level) =>
                onChangeSlot(activeSlotIndex, { ...loadout, elite, level })
              }
            />
          </div>

          <div className="space-y-1">
            <span className="block text-[11px] font-semibold text-[var(--ink-secondary)]">
              四项战斗技能等级
            </span>
            <div className="grid grid-cols-4 gap-1.5">
              {(["普攻", "战技", "连携", "终结"] as const).map((lbl, sIdx) => (
                <div key={lbl} className="space-y-0.5">
                  <span className="block text-[10px] text-[var(--ink-muted)]">
                    {lbl}
                  </span>
                  <SkillLevelSelect
                    value={loadout.skillLevels[sIdx]}
                    maxLevel={12}
                    highlightMastery
                    surface="subtle"
                    className="w-full"
                    ariaLabel={`${loadout.operatorName} ${lbl}等级`}
                    onChange={(lv) => {
                      const next: [number, number, number, number] = [
                        ...loadout.skillLevels,
                      ];
                      next[sIdx] = lv;
                      onChangeSlot(activeSlotIndex, {
                        ...loadout,
                        skillLevels: next,
                      });
                    }}
                  />
                </div>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div className="space-y-0.5">
              <span className="block text-[10px] font-medium text-[var(--ink-muted)]">
                战技施放策略
              </span>
              <SelectMenu
                value={loadout.battleRule}
                options={BATTLE_RULE_OPTIONS}
                ariaLabel={`${loadout.operatorName} 战技策略`}
                surface="subtle"
                className="w-full"
                onChange={(battleRule) =>
                  onChangeSlot(activeSlotIndex, { ...loadout, battleRule })
                }
              />
            </div>
            <div className="space-y-0.5">
              <span className="block text-[10px] font-medium text-[var(--ink-muted)]">
                终结技策略
              </span>
              <SelectMenu
                value={loadout.ultRule}
                options={ULT_RULE_OPTIONS}
                ariaLabel={`${loadout.operatorName} 终结技策略`}
                surface="subtle"
                className="w-full"
                onChange={(ultRule) =>
                  onChangeSlot(activeSlotIndex, { ...loadout, ultRule })
                }
              />
            </div>
          </div>
        </div>

        {/* Col 2: 4 T4 Gold Gear Pieces + Forging +0..+3 */}
        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-3 lg:col-span-5">
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <span className="text-[11px] font-semibold text-[var(--ink-secondary)]">
              T4 金装散件与精锻等级
            </span>
            <SegmentedControl
              value={loadout.equipForge}
              options={FORGE_OPTIONS}
              ariaLabel={`${loadout.operatorName} 装备精锻等级`}
              onChange={(equipForge) =>
                onChangeSlot(activeSlotIndex, { ...loadout, equipForge })
              }
            />
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {(
              [
                [0, "护甲", bodyEquipOptions],
                [1, "护手", handEquipOptions],
                [2, "配件 1", edcEquipOptions],
                [3, "配件 2", edcEquipOptions],
              ] as const
            ).map(([idx, label, opts]) => {
              const curId = loadout.equipIds[idx];
              const eq = EQUIP_BY_ID.get(curId);
              const suitName =
                eq?.suitId && COMBAT_CATALOG.suits[eq.suitId]
                  ? stripInterpunct(COMBAT_CATALOG.suits[eq.suitId].name)
                  : null;
              return (
                <div key={label} className="space-y-0.5">
                  <span className="flex items-center justify-between text-[10px] text-[var(--ink-muted)]">
                    <span>{label}</span>
                    {suitName && (
                      <span className="font-medium text-[var(--ink-secondary)]">
                        {suitName}
                      </span>
                    )}
                  </span>
                  <SelectMenu
                    value={curId}
                    options={opts}
                    ariaLabel={`${loadout.operatorName} ${label}`}
                    surface="raised"
                    className="w-full"
                    onChange={(nextId) => {
                      const nextEquips: [string, string, string, string] = [
                        ...loadout.equipIds,
                      ];
                      nextEquips[idx] = nextId;
                      onChangeSlot(activeSlotIndex, {
                        ...loadout,
                        equipIds: nextEquips,
                      });
                    }}
                  />
                </div>
              );
            })}
          </div>
        </div>

        {/* Col 3: Extra Panel Overrides (Consumables / External Buffs) */}
        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 p-3 lg:col-span-3">
          <div className="mb-2 flex h-7 items-center justify-between gap-2">
            <span className="text-[11px] font-semibold text-[var(--ink-secondary)]">
              额外增益补偿（消耗品）
            </span>
            {hasExtraOverrides && (
              <button
                type="button"
                onClick={() =>
                  onChangeSlot(activeSlotIndex, {
                    ...loadout,
                    extraAtkPct: 0,
                    extraElemDmg: 0,
                    extraCritRate: 0,
                    extraCritDmg: 0,
                    extraUltCharge: 0,
                    extraArtsIntensity: 0,
                  })
                }
                className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
              >
                清零
              </button>
            )}
          </div>

          <div className="grid grid-cols-2 gap-1.5">
            {(
              [
                ["extraAtkPct", "攻击%"],
                ["extraElemDmg", "增伤%"],
                ["extraCritRate", "暴击%"],
                ["extraCritDmg", "暴伤%"],
                ["extraUltCharge", "充能%"],
                ["extraArtsIntensity", "技艺值"],
              ] as const
            ).map(([field, label]) => (
              <label
                key={field}
                className="flex h-7 items-center justify-between rounded border border-[var(--border)] bg-[var(--surface)] px-2 text-[11px]"
              >
                <span className="text-[var(--ink-muted)]">{label}</span>
                <input
                  type="number"
                  step="0.1"
                  value={loadout[field]}
                  aria-label={`${loadout.operatorName} 额外${label}`}
                  onChange={(e) =>
                    onChangeSlot(activeSlotIndex, {
                      ...loadout,
                      [field]: Number(e.target.value) || 0,
                    })
                  }
                  className="w-12 bg-transparent text-right text-xs font-semibold tabular-nums text-[var(--ink)] focus:outline-none"
                />
              </label>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}
