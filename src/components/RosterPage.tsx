import { useMemo, useState } from "react";
import {
  Camera,
  Check,
  ChevronDown,
  ChevronUp,
  Layers,
  Plus,
  RotateCcw,
  Search,
  Sparkles,
} from "lucide-react";
import {
  ESSENCE_CATALOG,
  getBestSpotForSingleWeapon,
  shortPrimName,
  termName,
  type EssencePlannerState,
} from "../lib/essence-data";
import {
  CATALOG_BY_NAME,
  maxSkillNodesFor,
  operatorTagSummary,
} from "../lib/game-data";
import {
  defaultWeaponForOperator,
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  formatSkillLevel,
  maxSkillForElite,
  minBreakForLevel,
  PLANNER_CATALOG,
  PLANNER_OPERATORS,
  type UpgradeGoal,
} from "../lib/planner-data";
import {
  createDefaultProfileRoster,
  sanitizeProfileEntry,
  type OperatorProfileEntry,
} from "../lib/profile";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  LevelInput,
  rarityColorVar,
  SegmentedControl,
  SelectMenu,
  SkillLevelSelect,
  SlashDivider,
  StageLevelControl,
  WEAPON_TYPE_LABEL,
  WeaponPicker,
} from "./OperatorControls";
import type { MutationMeta } from "./UpgradePlanner";
import { VisionImportModal } from "./VisionImportModal";

interface RosterPageProps {
  roster: Record<string, OperatorProfileEntry>;
  essenceState: EssencePlannerState;
  onChangeRoster: (
    next: Record<string, OperatorProfileEntry>,
    meta?: MutationMeta
  ) => void;
  plannedGoalsByOperator: Map<string, UpgradeGoal>;
  onTogglePlanOperator: (operatorName: string) => void;
  onToggleWeaponEssenceGraduated: (weaponId: string) => void;
  onToggleWeaponInEssenceList: (weaponId: string) => void;
}

const OWNED_FILTER_OPTIONS = [
  { value: "all", label: "全部" },
  { value: "owned", label: "已持有" },
  { value: "unowned", label: "未持有" },
] as const;

const RARITY_FILTER_OPTIONS = [
  { value: 0, label: "全星级" },
  { value: 6, label: "6★" },
  { value: 5, label: "5★" },
  { value: 4, label: "4★" },
] as const;

const ROOM_FILTER_OPTIONS = [
  { value: "all", label: "全部舱室" },
  { value: "总控中枢", label: "总控中枢" },
  { value: "会客室", label: "会客室" },
  { value: "制造舱", label: "制造舱" },
  { value: "培养舱", label: "培养舱" },
] as const;

export function RosterPage({
  roster,
  essenceState,
  onChangeRoster,
  plannedGoalsByOperator,
  onTogglePlanOperator,
  onToggleWeaponEssenceGraduated,
  onToggleWeaponInEssenceList,
}: RosterPageProps) {
  const [query, setQuery] = useState("");
  const [ownedFilter, setOwnedFilter] = useState<"all" | "owned" | "unowned">("all");
  const [rarityFilter, setRarityFilter] = useState<number>(0);
  const [roomFilter, setRoomFilter] = useState<string>("all");
  const [expandAll, setExpandAll] = useState(false);
  const [expandedMap, setExpandedMap] = useState<Record<string, boolean>>({});
  const [visionOpen, setVisionOpen] = useState(false);

  const essenceGradSet = useMemo(
    () => new Set(essenceState.graduatedWeaponIds),
    [essenceState.graduatedWeaponIds]
  );
  const essenceSelectedSet = useMemo(
    () => new Set(essenceState.selectedWeaponIds),
    [essenceState.selectedWeaponIds]
  );

  const stats = useMemo(() => {
    let owned = 0;
    let e4 = 0;
    for (const op of PLANNER_OPERATORS) {
      const entry = roster[op.name];
      if (entry?.owned) {
        owned++;
        if (entry.elite >= 4) e4++;
      }
    }
    return { total: PLANNER_OPERATORS.length, owned, e4 };
  }, [roster]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return PLANNER_OPERATORS.filter((op) => {
      const entry = roster[op.name];
      const isOwned = Boolean(entry?.owned);
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;

      const catOp = CATALOG_BY_NAME.get(op.name);
      if (roomFilter !== "all") {
        if (!catOp || !catOp.skills.some((s) => s.roomName === roomFilter)) {
          return false;
        }
      }

      if (!q) return true;
      const hay = `${op.name} ${catOp?.enName ?? ""} ${catOp?.profession ?? ""} ${
        WEAPON_TYPE_LABEL[op.weaponType] ?? ""
      } ${(catOp?.skills ?? []).map((s) => `${s.name} ${s.roomName}`).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [query, ownedFilter, rarityFilter, roomFilter, roster]);

  const updateOne = (
    name: string,
    fn: (cur: OperatorProfileEntry) => Partial<OperatorProfileEntry>
  ) => {
    const cur =
      roster[name] ??
      sanitizeProfileEntry({
        name,
        owned: false,
        elite: 0,
        level: 1,
        skills: [1, 1, 1, 1],
        weaponId: defaultWeaponForOperator(name),
        weaponBreak: 0,
        weaponLevel: 1,
      });
    const nextEntry = sanitizeProfileEntry({ ...cur, ...fn(cur), name });
    onChangeRoster(
      { ...roster, [name]: nextEntry },
      { label: `修改「${name}」名册配置`, coalesceKey: `roster:${name}` }
    );
  };

  return (
    <div className="space-y-4">
      {/* Top Toolbar & Filters */}
      <section
        data-tour="roster-toolbar"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3.5 sm:p-4 space-y-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="flex flex-wrap items-center gap-2">
            <span
              aria-hidden="true"
              className="h-4 w-1 rounded-xs bg-[var(--accent-bright)]"
            />
            <h1 className="text-sm font-semibold text-[var(--ink)]">干员名册</h1>
            <span className="rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-xs font-semibold tabular-nums text-[var(--ink-secondary)]">
              已持有 {stats.owned} / {stats.total}
            </span>
            <span className="rounded bg-[var(--surface-subtle)] px-2 py-0.5 text-xs tabular-nums text-[var(--ink-muted)]">
              精四 {stats.e4} 名
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              data-tour="roster-vision"
              onClick={() => setVisionOpen(true)}
              className="inline-flex h-7 items-center gap-1.5 rounded bg-[var(--ink)] px-2.5 text-xs font-semibold text-[var(--surface)] transition-opacity hover:opacity-90"
            >
              <Camera className="h-3.5 w-3.5" />
              截图识别
            </button>
            <button
              type="button"
              onClick={() => {
                if (expandAll) {
                  setExpandAll(false);
                  setExpandedMap({});
                } else {
                  setExpandAll(true);
                }
              }}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <Layers className="h-3 w-3" />
              {expandAll ? "收起全部微调" : "展开战技与专武"}
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeRoster(createDefaultProfileRoster("maxed"), {
                  label: "全员设为精四 Lv.80",
                  undoNotice: `已将全部 ${PLANNER_OPERATORS.length} 名干员设为精四 Lv.80`,
                })
              }
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs font-medium text-[var(--ink)] transition-colors hover:border-[var(--border-strong)]"
            >
              <Sparkles className="h-3.5 w-3.5 text-[var(--accent)]" />
              全员设为精四 Lv.80
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeRoster(createDefaultProfileRoster("fresh"), {
                  label: "重置干员名册",
                  undoNotice: "已将干员名册重置为初始状态",
                })
              }
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2.5 text-xs text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <RotateCcw className="h-3 w-3" />
              重置为初始状态
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-52 flex-1">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--ink-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索干员名、职业、武器类型或基建舱室..."
              className="h-8 w-full rounded border border-[var(--border)] bg-[var(--surface-subtle)] pl-8 pr-3 text-xs text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
            />
          </div>

          <SegmentedControl
            size="md"
            ariaLabel="按持有状态筛选"
            value={ownedFilter}
            options={OWNED_FILTER_OPTIONS}
            onChange={setOwnedFilter}
          />

          <SegmentedControl
            size="md"
            ariaLabel="按星级筛选"
            value={rarityFilter}
            options={RARITY_FILTER_OPTIONS}
            onChange={setRarityFilter}
          />

          <SelectMenu
            size="md"
            surface="subtle"
            ariaLabel="按基建舱室筛选"
            value={roomFilter}
            options={ROOM_FILTER_OPTIONS}
            className="w-28"
            onChange={setRoomFilter}
          />
        </div>
      </section>

      {/* Operator Form Grid */}
      <div className="grid grid-cols-1 items-start gap-3 md:grid-cols-2 xl:grid-cols-3">
        {filtered.map((op, cardIndex) => {
          const entry =
            roster[op.name] ??
            sanitizeProfileEntry({
              name: op.name,
              owned: true,
              elite: 4,
              level: 80,
            });
          const catOp = CATALOG_BY_NAME.get(op.name);
          const tags = catOp ? operatorTagSummary(catOp) : [];
          const maxSk = maxSkillForElite(entry.elite);
          const activeNodes = new Set(
            entry.latestSpaceshipSkillNodes ??
              (catOp ? maxSkillNodesFor(catOp, entry.elite) : [])
          );
          const plannedGoal = plannedGoalsByOperator.get(op.name);
          const inPlanner = Boolean(plannedGoal);
          const detailOpen = expandAll || Boolean(expandedMap[op.name]);
          const curWpn = PLANNER_CATALOG.weapons[entry.weaponId];
          const curEssenceWpn = entry.weaponId
            ? ESSENCE_CATALOG.weapons[entry.weaponId]
            : undefined;
          const wpnEssenceGrad = curEssenceWpn
            ? essenceGradSet.has(curEssenceWpn.id)
            : false;
          const wpnInEssenceList = curEssenceWpn
            ? essenceSelectedSet.has(curEssenceWpn.id)
            : false;
          const wpnBestStop = curEssenceWpn
            ? getBestSpotForSingleWeapon(curEssenceWpn.id)
            : null;
          const allSameSk = entry.skills.every((v) => v === entry.skills[0]);
          const skillSummary = allSameSk
            ? `四技能 ${formatSkillLevel(entry.skills[0])}`
            : `技能 ${entry.skills.map(formatSkillLevel).join("/")}`;

          return (
            <article
              key={op.id}
              data-tour={cardIndex === 0 ? "roster-card" : undefined}
              className={`flex flex-col rounded-md border p-3.5 transition-colors ${
                entry.owned
                  ? "border-[var(--border)] bg-[var(--surface)]"
                  : "border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 opacity-75"
              }`}
            >
              {/* Card Header */}
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2.5">
                  <OperatorAvatar name={op.name} size="lg" />
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <h2 className="truncate text-sm font-semibold text-[var(--ink)]">
                        {op.name}
                      </h2>
                      <span
                        className="text-xs font-bold tabular-nums"
                        style={{ color: rarityColorVar(op.rarity) }}
                      >
                        {op.rarity}★
                      </span>
                      <span className="text-xs text-[var(--ink-muted)]">
                        {catOp?.profession || WEAPON_TYPE_LABEL[op.weaponType]}
                      </span>
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1">
                      <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]">
                        {WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}
                      </span>
                      {tags.map((t) => (
                        <span
                          key={t}
                          className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-muted)]"
                        >
                          {t}
                        </span>
                      ))}
                    </div>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    data-tour={cardIndex === 0 ? "roster-plan-btn" : undefined}
                    onClick={() => onTogglePlanOperator(op.name)}
                    title={
                      plannedGoal
                        ? `当前规划目标：E${plannedGoal.targetElite} Lv.${plannedGoal.targetLevel}（点击移出养成规划，可撤销）`
                        : `以当前名册状态加入养成规划（不跳转页面）`
                    }
                    className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
                      inPlanner
                        ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                        : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {inPlanner ? (
                      <>
                        <Check className="h-3 w-3" />
                        <span>规划中</span>
                      </>
                    ) : (
                      <>
                        <Plus className="h-3 w-3" />
                        <span>养成</span>
                      </>
                    )}
                  </button>
                  <button
                    type="button"
                    aria-pressed={entry.owned}
                    onClick={() =>
                      updateOne(op.name, (cur) => ({ owned: !cur.owned }))
                    }
                    className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-semibold transition-colors ${
                      entry.owned
                        ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                        : "border-[var(--border-strong)] bg-[var(--surface)] text-[var(--ink-muted)] hover:text-[var(--ink)]"
                    }`}
                  >
                    {entry.owned ? (
                      <>
                        <Check className="h-3 w-3" />
                        <span>已持有</span>
                      </>
                    ) : (
                      <>
                        <Plus className="h-3 w-3" />
                        <span>未持有</span>
                      </>
                    )}
                  </button>
                </div>
              </div>

              {/* Editable Current State */}
              {entry.owned && (
                <div className="mt-3 flex flex-col space-y-2.5 border-t border-[var(--border-subtle)] pt-3 text-xs">
                  {/* Row 1 (Always Visible): Elite & Level */}
                  <StageLevelControl
                    stageLabels={ELITE_LABELS}
                    stage={entry.elite}
                    level={entry.level}
                    showMilestones={false}
                    ariaLabelPrefix={`${op.name} 当前`}
                    onChange={(nextElite, nextLv) =>
                      updateOne(op.name, (cur) => ({
                        elite: nextElite,
                        level: nextLv,
                        latestSpaceshipSkillNodes:
                          nextElite !== cur.elite && catOp
                            ? maxSkillNodesFor(catOp, nextElite)
                            : cur.latestSpaceshipSkillNodes,
                      }))
                    }
                  />

                  {/* Progressive Disclosure Toggle Summary Bar */}
                  <button
                    type="button"
                    onClick={() => {
                      if (expandAll) {
                        setExpandAll(false);
                        const next: Record<string, boolean> = {};
                        for (const o of PLANNER_OPERATORS) {
                          if (o.name !== op.name) next[o.name] = true;
                        }
                        setExpandedMap(next);
                      } else {
                        setExpandedMap((prev) => ({
                          ...prev,
                          [op.name]: !prev[op.name],
                        }));
                      }
                    }}
                    className="flex h-7 w-full items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2 text-[11px] text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                  >
                    <span className="flex min-w-0 items-center truncate tabular-nums">
                      <span>{skillSummary}</span>
                      {curWpn && (
                        <>
                          <SlashDivider />
                          <img
                            src={curWpn.icon}
                            alt=""
                            className="mr-1 h-3.5 w-3.5 shrink-0 object-contain"
                          />
                          <span className="truncate">
                            {curWpn.name} Lv.{entry.weaponLevel}
                          </span>
                          {wpnEssenceGrad && (
                            <span className="ml-1.5 shrink-0 rounded-xs bg-[var(--ok-bg)] px-1 py-0.5 text-[10px] font-semibold leading-none text-[var(--ok)]">
                              珠子已毕业
                            </span>
                          )}
                        </>
                      )}
                    </span>
                    <span className="inline-flex shrink-0 items-center gap-0.5 font-medium text-[var(--ink-muted)]">
                      <span>{detailOpen ? "收起" : "展开微调"}</span>
                      {detailOpen ? (
                        <ChevronUp className="h-3.5 w-3.5" />
                      ) : (
                        <ChevronDown className="h-3.5 w-3.5" />
                      )}
                    </span>
                  </button>

                  {detailOpen && (
                    <>
                      {/* Row 2: Four Battle Skills */}
                      <div className="grid grid-cols-4 gap-1.5 border-t border-[var(--border-subtle)] pt-2.5">
                        {op.skills.slice(0, 4).map((sk, idx) => (
                          <div
                            key={`${sk.type}-${idx}`}
                            className="flex min-w-0 flex-col gap-1"
                          >
                            <span className="truncate text-[11px] font-medium text-[var(--ink-muted)]">
                              {sk.type}
                            </span>
                            <SkillLevelSelect
                              value={entry.skills[idx]}
                              maxLevel={maxSk}
                              surface="subtle"
                              highlightMastery
                              className="w-full"
                              ariaLabel={`${op.name} ${sk.type} 等级`}
                              onChange={(v) =>
                                updateOne(op.name, (cur) => {
                                  const nextSkills = [...cur.skills] as [
                                    number,
                                    number,
                                    number,
                                    number,
                                  ];
                                  nextSkills[idx] = v;
                                  return { skills: nextSkills };
                                })
                              }
                            />
                          </div>
                        ))}
                      </div>

                      {/* Row 3: Equipped Weapon, Level & Essence Linkage */}
                      <div className="space-y-2 border-t border-[var(--border-subtle)] pt-2.5">
                        <div className="flex items-center gap-1.5">
                          <WeaponPicker
                            operatorName={op.name}
                            weaponId={entry.weaponId}
                            fullWidth
                            surface="subtle"
                            onChange={(wid) =>
                              updateOne(op.name, () => ({ weaponId: wid }))
                            }
                          />
                          <LevelInput
                            value={entry.weaponLevel}
                            min={1}
                            max={90}
                            surface="subtle"
                            ariaLabel={`${op.name} 武器等级`}
                            onChange={(lv) =>
                              updateOne(op.name, (cur) => ({
                                weaponLevel: lv,
                                weaponBreak:
                                  lv > ELITE_MAX_LEVEL[cur.weaponBreak] ||
                                  lv < ELITE_MIN_LEVEL[cur.weaponBreak]
                                    ? minBreakForLevel(lv)
                                    : cur.weaponBreak,
                              }))
                            }
                          />
                        </div>

                        {curEssenceWpn && (
                          <div className="flex flex-wrap items-center justify-between gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-2 py-1.5 text-[11px]">
                            <div className="flex min-w-0 flex-wrap items-center gap-1 text-[10px] text-[var(--ink-secondary)]">
                              <img
                                src={ESSENCE_CATALOG.essenceIcon}
                                alt="基质"
                                className="h-3.5 w-3.5 shrink-0 object-contain"
                              />
                              <span>{curEssenceWpn.terms.map(termName).join("+")}</span>
                              {!wpnEssenceGrad && wpnBestStop && (
                                <span className="text-[var(--ink-muted)]">
                                  ({wpnBestStop.spot.shortName}{" "}
                                  {wpnBestStop.plan.primThree
                                    .map(shortPrimName)
                                    .join("/")}
                                  +锁{termName(wpnBestStop.plan.lockTermId)})
                                </span>
                              )}
                            </div>

                            <div className="flex shrink-0 items-center gap-1">
                              <button
                                type="button"
                                onClick={() =>
                                  onToggleWeaponEssenceGraduated(curEssenceWpn.id)
                                }
                                className={`inline-flex h-5 items-center gap-0.5 rounded border px-1.5 text-[10px] font-semibold leading-none transition-colors ${
                                  wpnEssenceGrad
                                    ? "border-[var(--ok)]/40 bg-[var(--ok-bg)] text-[var(--ok)]"
                                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)]"
                                }`}
                              >
                                <Check className="h-2.5 w-2.5" />
                                <span>{wpnEssenceGrad ? "珠子已毕业" : "珠子毕业"}</span>
                              </button>
                              <button
                                type="button"
                                onClick={() =>
                                  onToggleWeaponInEssenceList(curEssenceWpn.id)
                                }
                                className={`inline-flex h-5 items-center gap-0.5 rounded border px-1.5 text-[10px] font-medium leading-none transition-colors ${
                                  wpnInEssenceList
                                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-semibold text-[var(--ink)]"
                                    : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                                }`}
                              >
                                {wpnInEssenceList ? (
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
                        )}
                      </div>

                      {/* Row 4: Base Skills */}
                      {catOp && catOp.skills.length > 0 ? (
                        <div className="grid grid-cols-2 gap-1.5 border-t border-[var(--border-subtle)] pt-2.5">
                          {catOp.skills.map((s) => {
                            const active = activeNodes.has(s.skillId);
                            return (
                              <button
                                key={s.skillId}
                                type="button"
                                title={`${s.roomName} / ${s.desc}`}
                                onClick={() =>
                                  updateOne(op.name, (cur) => {
                                    const current = new Set(
                                      cur.latestSpaceshipSkillNodes ??
                                        maxSkillNodesFor(catOp, cur.elite)
                                    );
                                    const sameSlotIds = catOp.skills
                                      .filter((x) => x.slot === s.slot)
                                      .map((x) => x.skillId);
                                    if (current.has(s.skillId)) {
                                      current.delete(s.skillId);
                                    } else {
                                      sameSlotIds.forEach((id) => current.delete(id));
                                      current.add(s.skillId);
                                    }
                                    const nextElite = Math.max(cur.elite, s.unlock);
                                    return {
                                      elite: nextElite,
                                      level: Math.max(
                                        cur.level,
                                        ELITE_MIN_LEVEL[nextElite]
                                      ),
                                      latestSpaceshipSkillNodes: [...current],
                                    };
                                  })
                                }
                                className={`flex h-7 items-center gap-1.5 rounded border px-2 text-left text-[11px] transition-colors ${
                                  active
                                    ? "border-[var(--accent)] bg-[var(--accent-bg)] font-medium text-[var(--ink)]"
                                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-muted)] hover:border-[var(--border-strong)]"
                                }`}
                              >
                                {s.icon && (
                                  <img
                                    src={s.icon}
                                    alt=""
                                    className="h-4 w-4 shrink-0 rounded-xs"
                                  />
                                )}
                                <span className="min-w-0 flex-1 truncate">
                                  {s.name}
                                </span>
                                <span className="shrink-0 text-[10px] tabular-nums text-[var(--ink-muted)]">
                                  E{s.unlock}
                                </span>
                              </button>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="flex h-7 items-center justify-center rounded border border-dashed border-[var(--border-subtle)] bg-[var(--surface-subtle)]/35 px-2 text-[11px] text-[var(--ink-muted)]">
                          无帝江号舱室技能
                        </div>
                      )}
                    </>
                  )}
                </div>
              )}
            </article>
          );
        })}
      </div>

      <VisionImportModal
        open={visionOpen}
        kind="roster"
        onClose={() => setVisionOpen(false)}
        onApplyRoster={(updates, mergeMode) => {
          const base = createDefaultProfileRoster("fresh");
          const next: Record<string, OperatorProfileEntry> = {};
          for (const op of PLANNER_OPERATORS) {
            const cur = roster[op.name] ?? base[op.name];
            next[op.name] =
              mergeMode === "replace" ? { ...cur, owned: false } : { ...cur };
          }
          for (const hit of updates) {
            const cur = next[hit.name];
            if (!cur) continue;
            next[hit.name] = sanitizeProfileEntry({
              ...cur,
              name: hit.name,
              owned: true,
              elite: hit.elite,
              level: hit.level,
            });
          }
          onChangeRoster(next, {
            label: "截图识别写入干员名册",
            undoNotice: `已通过截图识别写入 ${updates.length} 名干员`,
          });
        }}
      />
    </div>
  );
}
