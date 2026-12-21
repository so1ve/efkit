import {
  CheckCheck,
  ChevronDown,
  ChevronUp,
  GripVertical,
  SlidersHorizontal,
  Swords,
  Trash2,
} from "lucide-react";
import {
  computeLinearDropPosition,
  type PlannerGoalDragPayload,
} from "../lib/dnd";
import {
  ESSENCE_CATALOG,
  type EssenceRouteStop,
} from "../lib/essence-data";
import {
  applyGoalPreset,
  computeGoalCost,
  ELITE_MIN_LEVEL,
  formatSkillLevel,
  maxSkillForElite,
  getPlannerOperator,
  PLANNER_CATALOG,
  sanitizeGoal,
  type GoalPresetId,
  type UpgradeGoal,
} from "../lib/planner-data";
import { useDraggable, useDropZone } from "./dnd";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  BREAK_LABELS,
  ELITE_LABELS,
  formatWan,
  rarityColorVar,
  SkillLevelSelect,
  StageLevelControl,
  SwitchToggle,
  WeaponPicker,
} from "./OperatorControls";
import { WeaponEssenceBar } from "./WeaponEssenceBar";

export const GOAL_PRESETS: readonly {
  id: GoalPresetId;
  label: string;
  hint: string;
}[] = [
  {
    id: "combat_80",
    label: "主力 80",
    hint: "精三 Lv.80 / 四技能 Lv.9 / 武器 Lv.80",
  },
  {
    id: "core_m3",
    label: "80 精四专三",
    hint: "精四 Lv.80 / 战技+终结专三 / 武器突四 Lv.80",
  },
  {
    id: "grad_90",
    label: "90 满配",
    hint: "精四 Lv.90 / 四技能全专三 / 武器 Lv.90",
  },
  {
    id: "base_e4",
    label: "基建精四",
    hint: "精四 Lv.80 + 基建技能节点（不升战技与武器）",
  },
];

function detectMatchingPreset(goal: UpgradeGoal): GoalPresetId | null {
  for (const p of GOAL_PRESETS) {
    const cand = sanitizeGoal(applyGoalPreset(goal, p.id));
    const sameSkills =
      cand.targetSkills[0] === goal.targetSkills[0] &&
      cand.targetSkills[1] === goal.targetSkills[1] &&
      cand.targetSkills[2] === goal.targetSkills[2] &&
      cand.targetSkills[3] === goal.targetSkills[3];
    const sameWeapon =
      cand.includeWeapon === goal.includeWeapon &&
      (!cand.includeWeapon ||
        (cand.targetWeaponLevel === goal.targetWeaponLevel &&
          cand.targetWeaponBreak === goal.targetWeaponBreak));
    if (
      cand.targetLevel === goal.targetLevel &&
      cand.targetElite === goal.targetElite &&
      sameSkills &&
      cand.includeTalents === goal.includeTalents &&
      cand.includeAttributes === goal.includeAttributes &&
      cand.includeBaseSkills === goal.includeBaseSkills &&
      sameWeapon
    ) {
      return p.id;
    }
  }
  return null;
}

interface PlannerGoalCardProps {
  goal: UpgradeGoal;
  goalIndex: number;
  expanded: boolean;
  essenceStop: EssenceRouteStop | null;
  essenceGraduated: boolean;
  inEssenceList: boolean;
  onToggleExpand: () => void;
  onMutate: (fn: (g: UpgradeGoal) => UpgradeGoal) => void;
  onGraduate: () => void;
  onRemove: () => void;
  onDropGoal: (
    payload: PlannerGoalDragPayload,
    position: "before" | "after"
  ) => void;
  onToggleEssenceGraduated: (weaponId: string) => void;
  onToggleInEssenceList: (weaponId: string) => void;
  onInspectOperator?: (operatorIdOrName: string) => void;
}

export function PlannerGoalCard({
  goal,
  goalIndex,
  expanded,
  essenceStop,
  essenceGraduated,
  inEssenceList,
  onToggleExpand,
  onMutate,
  onGraduate,
  onRemove,
  onDropGoal,
  onToggleEssenceGraduated,
  onToggleInEssenceList,
  onInspectOperator,
}: PlannerGoalCardProps) {
  const { isDragging, dragProps } = useDraggable({
    payload: {
      channel: "planner-goal",
      mode: "reorder",
      goalId: goal.id,
      fromIndex: goalIndex,
      operatorName: goal.operatorName,
    },
  });

  const { isOver, position, dropProps } = useDropZone<
    PlannerGoalDragPayload,
    "before" | "after"
  >({
    accept: (p): p is PlannerGoalDragPayload =>
      p.channel === "planner-goal" &&
      !(p.mode === "reorder" && p.goalId === goal.id),
    computePosition: (e) => computeLinearDropPosition(e, "y"),
    onDrop: (p, pos) => onDropGoal(p, pos),
  });
  const op = getPlannerOperator(goal.operatorName);
  const cost = computeGoalCost(goal);
  const activePreset = detectMatchingPreset(goal);
  const curMaxSk = maxSkillForElite(goal.curElite);
  const tgtMaxSk = maxSkillForElite(goal.targetElite);
  const itemEntries = Object.entries(cost.items)
    .filter(([, cnt]) => cnt > 0)
    .sort((a, b) => {
      const ia = PLANNER_CATALOG.items[a[0]];
      const ib = PLANNER_CATALOG.items[b[0]];
      return (ib?.rarity ?? 0) - (ia?.rarity ?? 0) || b[1] - a[1];
    });
  const selectedWeapon = goal.weaponId
    ? PLANNER_CATALOG.weapons[goal.weaponId]
    : undefined;
  const essenceWeapon =
    goal.includeWeapon && goal.weaponId
      ? ESSENCE_CATALOG.weapons[goal.weaponId]
      : undefined;
  const anySkillUp = goal.targetSkills.some((t, i) => t > goal.curSkills[i]);
  const nodeParts = [
    goal.includeTalents ? "天赋" : "",
    goal.includeAttributes ? "属性" : "",
    goal.includeBaseSkills ? "基建" : "",
  ].filter(Boolean);

  return (
    <section
      data-testid={`planner-goal-card-${goal.operatorName}`}
      {...dropProps}
      className={`relative rounded-md border bg-[var(--surface)] transition-all ${
        isDragging ? "opacity-50" : goal.enabled ? "" : "opacity-55"
      } ${
        isOver
          ? "border-[var(--accent)]"
          : "border-[var(--border)]"
      }`}
    >
      {isOver && position === "before" && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 -top-1.5 h-1 rounded-full bg-[var(--accent-bright)] shadow-xs"
        />
      )}
      {isOver && position === "after" && (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 -bottom-1.5 h-1 rounded-full bg-[var(--accent-bright)] shadow-xs"
        />
      )}

      {/* Card Header */}
      <header className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-raised)] px-3.5 py-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <span
            {...dragProps}
            title="按住拖动调整养成队列优先级"
            className="inline-flex h-6 w-4 shrink-0 cursor-grab items-center justify-center rounded text-[var(--ink-muted)] hover:text-[var(--ink)] active:cursor-grabbing"
          >
            <GripVertical className="h-3.5 w-3.5" />
          </span>
          <input
            type="checkbox"
            checked={goal.enabled}
            aria-label={`计入 ${goal.operatorName} 养成目标`}
            title={goal.enabled ? "点击暂停计入总表" : "点击恢复计入总表"}
            onChange={(e) =>
              onMutate((g) => ({
                ...g,
                enabled: e.target.checked,
              }))
            }
            className="h-4 w-4 shrink-0 accent-[var(--ink)]"
          />
          {onInspectOperator ? (
            <button
              type="button"
              onClick={() => onInspectOperator(goal.operatorName)}
              title={`查看 ${goal.operatorName} 技能与能力详情`}
              className="shrink-0 rounded focus-visible:outline-1 focus-visible:outline-[var(--accent)]"
            >
              <OperatorAvatar name={goal.operatorName} size="md" />
            </button>
          ) : (
            <OperatorAvatar name={goal.operatorName} size="md" />
          )}
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              {onInspectOperator ? (
                <button
                  type="button"
                  onClick={() => onInspectOperator(goal.operatorName)}
                  title={`查看 ${goal.operatorName} 技能与能力详情`}
                  className="text-sm font-semibold text-[var(--ink)] underline-offset-2 hover:underline"
                >
                  {goal.operatorName}
                </button>
              ) : (
                <h3 className="text-sm font-semibold text-[var(--ink)]">
                  {goal.operatorName}
                </h3>
              )}
              {op && (
                <span
                  className="text-[11px] font-bold tabular-nums"
                  style={{ color: rarityColorVar(op.rarity) }}
                >
                  {op.rarity}★
                </span>
              )}
              <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                E{goal.curElite} Lv.{goal.curLevel} → E{goal.targetElite} Lv.
                {goal.targetLevel}
              </span>
              {goal.includeWeapon && selectedWeapon && (
                <span className="inline-flex items-center gap-1 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[11px] font-medium tabular-nums text-[var(--ink-muted)]">
                  <img
                    src={selectedWeapon.icon}
                    alt={selectedWeapon.name}
                    className="h-3.5 w-3.5 object-contain"
                  />
                  <span className="max-w-24 truncate">
                    {selectedWeapon.name}
                  </span>
                  <span>
                    Lv.{goal.curWeaponLevel}→{goal.targetWeaponLevel}
                  </span>
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {/* 1-Click Presets */}
          <div className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5">
            {GOAL_PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                title={p.hint}
                onClick={() => onMutate((g) => applyGoalPreset(g, p.id))}
                className={`h-full rounded-xs px-1.5 text-[11px] font-semibold transition-colors ${
                  activePreset === p.id
                    ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                    : "text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                {p.label}
              </button>
            ))}
          </div>

          <span className="ml-1 text-xs tabular-nums text-[var(--ink-muted)]">
            约{" "}
            <strong className="font-display-num text-base font-semibold text-[var(--ink)]">
              {Math.ceil(cost.sanityEquiv)}
            </strong>{" "}
            理智
          </span>

          <button
            type="button"
            onClick={onToggleExpand}
            className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-[11px] font-medium transition-colors ${
              expanded
                ? "border-[var(--border-strong)] bg-[var(--surface)] font-semibold text-[var(--ink)]"
                : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            }`}
          >
            <SlidersHorizontal className="h-3 w-3" />
            <span>{expanded ? "收起" : "细调"}</span>
            {expanded ? (
              <ChevronUp className="h-3 w-3" />
            ) : (
              <ChevronDown className="h-3 w-3" />
            )}
          </button>

          <button
            type="button"
            title="达成归档：将目标状态写入干员名册，并从材料仓库扣减消耗"
            aria-label={`达成并归档 ${goal.operatorName}`}
            onClick={onGraduate}
            className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--ok)]/50 hover:bg-[var(--ok-bg)] hover:text-[var(--ok)]"
          >
            <CheckCheck className="h-3.5 w-3.5" />
            <span>达成</span>
          </button>

          <button
            type="button"
            aria-label={`删除 ${goal.operatorName} 养成目标`}
            onClick={onRemove}
            className="flex h-7 w-7 items-center justify-center rounded text-[var(--ink-muted)] transition-colors hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"
          >
            <Trash2 className="h-3.5 w-3.5" />
          </button>
        </div>
      </header>

      {/* Compact Summary Footer (shown when fine-tune drawer is collapsed) */}
      {!expanded && (
        <div className="px-3.5 py-2.5 space-y-2 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 font-medium tabular-nums text-[var(--ink-secondary)]">
                {anySkillUp
                  ? `技能目标 ${goal.targetSkills
                      .map((lv) => formatSkillLevel(lv))
                      .join(" / ")}`
                  : "不升战斗技能"}
              </span>
              {nodeParts.length > 0 && (
                <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[var(--ink-muted)]">
                  节点：{nodeParts.join("+")}
                </span>
              )}
              {!goal.includeWeapon && (
                <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[var(--ink-muted)]">
                  不含武器
                </span>
              )}
            </div>

            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] tabular-nums text-[var(--ink-muted)]">
              {cost.combatExp > 0 && (
                <span>
                  作战{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(cost.combatExp)}
                  </strong>
                </span>
              )}
              {cost.cognitiveExp > 0 && (
                <span>
                  认知{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(cost.cognitiveExp)}
                  </strong>
                </span>
              )}
              {goal.includeWeapon && cost.weaponExp > 0 && (
                <span>
                  武经{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(cost.weaponExp)}
                  </strong>
                </span>
              )}
              <span>
                折金票{" "}
                <strong className="text-[var(--ink)]">
                  {formatWan(cost.tcreds)}
                </strong>
              </span>
            </div>
          </div>

          {essenceWeapon && (
            <WeaponEssenceBar
              weapon={essenceWeapon}
              stop={essenceStop}
              graduated={essenceGraduated}
              inEssenceList={inEssenceList}
              onToggleGraduated={() =>
                onToggleEssenceGraduated(essenceWeapon.id)
              }
              onToggleInEssenceList={() =>
                onToggleInEssenceList(essenceWeapon.id)
              }
            />
          )}

          {itemEntries.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              {itemEntries.slice(0, 7).map(([iid, cnt]) => {
                const meta = PLANNER_CATALOG.items[iid];
                if (!meta) return null;
                return (
                  <span
                    key={iid}
                    title={meta.name}
                    className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 text-[11px] tabular-nums text-[var(--ink-secondary)]"
                  >
                    <img
                      src={meta.icon}
                      alt={meta.name}
                      className="h-4 w-4 object-contain"
                    />
                    <span className="max-w-20 truncate">{meta.name}</span>
                    <strong className="text-[var(--ink)]">×{cnt}</strong>
                  </span>
                );
              })}
              {itemEntries.length > 7 && (
                <button
                  type="button"
                  onClick={onToggleExpand}
                  className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-raised)] px-2 text-[11px] font-medium text-[var(--ink-muted)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                >
                  +{itemEntries.length - 7} 项材料
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {expanded && (
        <div className="px-3.5 py-3 space-y-3">
          {/* 1. Operator Level & Elite Breakthrough */}
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <StageLevelControl
              title="干员当前"
              stageLabels={ELITE_LABELS}
              stage={goal.curElite}
              level={goal.curLevel}
              tone="current"
              ariaLabelPrefix={`${goal.operatorName} 当前`}
              onChange={(nextElite, nextLv) =>
                onMutate((g) => ({
                  ...g,
                  curElite: nextElite,
                  curLevel: nextLv,
                  targetElite: Math.max(g.targetElite, nextElite),
                  targetLevel: Math.max(g.targetLevel, nextLv),
                }))
              }
            />

            <StageLevelControl
              title="干员目标"
              stageLabels={ELITE_LABELS}
              stage={goal.targetElite}
              minStage={goal.curElite}
              level={goal.targetLevel}
              minLevel={goal.curLevel}
              tone="target"
              ariaLabelPrefix={`${goal.operatorName} 目标`}
              onChange={(nextElite, nextLv) =>
                onMutate((g) => ({
                  ...g,
                  targetElite: nextElite,
                  targetLevel: nextLv,
                }))
              }
            />
          </div>

          {/* 2. Four Battle Skills & Growth Nodes */}
          {op && (
            <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <div className="flex flex-wrap items-center gap-1">
                  <span className="mr-1 font-semibold text-[var(--ink)]">
                    技能与天赋节点
                  </span>
                  {(
                    [
                      ["不升", [1, 1, 1, 1], false],
                      ["全 Lv.6", [6, 6, 6, 6], false],
                      ["全 Lv.9", [9, 9, 9, 9], false],
                      ["战技+终结专三", [9, 12, 9, 12], true],
                      ["全专三", [12, 12, 12, 12], true],
                    ] as const
                  ).map(([label, targets, needsE4]) => (
                    <button
                      key={label}
                      type="button"
                      onClick={() =>
                        onMutate((g) => {
                          const te = needsE4
                            ? 4
                            : Math.max(
                                g.targetElite,
                                targets[0] > 6
                                  ? 3
                                  : targets[0] > 3
                                    ? 2
                                    : g.targetElite
                              );
                          const tl = Math.max(
                            g.targetLevel,
                            ELITE_MIN_LEVEL[te]
                          );
                          const cap = maxSkillForElite(te);
                          return {
                            ...g,
                            targetElite: te,
                            targetLevel: tl,
                            targetSkills: [
                              Math.max(
                                g.curSkills[0],
                                Math.min(cap, targets[0])
                              ),
                              Math.max(
                                g.curSkills[1],
                                Math.min(cap, targets[1])
                              ),
                              Math.max(
                                g.curSkills[2],
                                Math.min(cap, targets[2])
                              ),
                              Math.max(
                                g.curSkills[3],
                                Math.min(cap, targets[3])
                              ),
                            ],
                          };
                        })
                      }
                      className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    >
                      {label}
                    </button>
                  ))}
                </div>

                <div className="flex flex-wrap items-center gap-2.5 text-[11px]">
                  {(
                    [
                      ["includeTalents", "战斗天赋"],
                      ["includeAttributes", "属性节点"],
                      ["includeBaseSkills", "基建技能"],
                    ] as const
                  ).map(([field, label]) => (
                    <label
                      key={field}
                      className="inline-flex cursor-pointer items-center gap-1 text-[var(--ink-secondary)]"
                    >
                      <input
                        type="checkbox"
                        checked={goal[field]}
                        onChange={(e) =>
                          onMutate((g) => ({
                            ...g,
                            [field]: e.target.checked,
                          }))
                        }
                        className="h-3.5 w-3.5 accent-[var(--ink)]"
                      />
                      <span>{label}</span>
                    </label>
                  ))}
                </div>
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                {op.skills.slice(0, 4).map((sk, idx) => (
                  <div
                    key={`${sk.type}-${idx}`}
                    className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 px-2.5 py-1.5 text-xs"
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-1.5">
                      <span className="shrink-0 rounded-xs border border-[var(--border-subtle)] bg-[var(--surface)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ink-muted)]">
                        {sk.type}
                      </span>
                      <span className="truncate font-medium text-[var(--ink)]">
                        {sk.name}
                      </span>
                    </div>

                    <div className="flex shrink-0 items-center gap-1">
                      <SkillLevelSelect
                        value={goal.curSkills[idx]}
                        maxLevel={curMaxSk}
                        className="w-[64px]"
                        ariaLabel={`${sk.type} ${sk.name} 当前等级`}
                        onChange={(val) =>
                          onMutate((g) => {
                            const nextCur = [...g.curSkills] as [
                              number,
                              number,
                              number,
                              number,
                            ];
                            const nextTgt = [...g.targetSkills] as [
                              number,
                              number,
                              number,
                              number,
                            ];
                            nextCur[idx] = val;
                            nextTgt[idx] = Math.max(nextTgt[idx], val);
                            return {
                              ...g,
                              curSkills: nextCur,
                              targetSkills: nextTgt,
                            };
                          })
                        }
                      />
                      <span className="text-[11px] text-[var(--ink-muted)]">
                        →
                      </span>
                      <SkillLevelSelect
                        value={goal.targetSkills[idx]}
                        minLevel={goal.curSkills[idx]}
                        maxLevel={tgtMaxSk}
                        highlightMastery
                        className="w-[64px]"
                        ariaLabel={`${sk.type} ${sk.name} 目标等级`}
                        onChange={(val) =>
                          onMutate((g) => {
                            const nextTgt = [...g.targetSkills] as [
                              number,
                              number,
                              number,
                              number,
                            ];
                            nextTgt[idx] = val;
                            return { ...g, targetSkills: nextTgt };
                          })
                        }
                      />
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* 3. Companion Weapon Picker & Tuning Breakthroughs */}
          <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
              <div className="flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--ink)]">
                  <Swords className="h-3.5 w-3.5 text-[var(--cat-wp)]" />
                  配套武器
                </span>
                {goal.includeWeapon && (
                  <WeaponPicker
                    operatorName={goal.operatorName}
                    weaponId={goal.weaponId}
                    onChange={(wid) =>
                      onMutate((g) => ({
                        ...g,
                        weaponId: wid,
                      }))
                    }
                  />
                )}
              </div>

              <SwitchToggle
                checked={goal.includeWeapon}
                ariaLabel={`同步规划 ${goal.operatorName} 的配套武器`}
                onChange={(checked) =>
                  onMutate((g) => ({
                    ...g,
                    includeWeapon: checked,
                  }))
                }
              />
            </div>

            {goal.includeWeapon && (
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                <StageLevelControl
                  title="武器当前"
                  stageLabels={BREAK_LABELS}
                  stage={goal.curWeaponBreak}
                  level={goal.curWeaponLevel}
                  tone="current"
                  ariaLabelPrefix={`${goal.operatorName} 武器当前`}
                  onChange={(nextBrk, nextLv) =>
                    onMutate((g) => ({
                      ...g,
                      curWeaponBreak: nextBrk,
                      curWeaponLevel: nextLv,
                      targetWeaponBreak: Math.max(g.targetWeaponBreak, nextBrk),
                      targetWeaponLevel: Math.max(g.targetWeaponLevel, nextLv),
                    }))
                  }
                />

                <StageLevelControl
                  title="武器目标"
                  stageLabels={BREAK_LABELS}
                  stage={goal.targetWeaponBreak}
                  minStage={goal.curWeaponBreak}
                  level={goal.targetWeaponLevel}
                  minLevel={goal.curWeaponLevel}
                  tone="target"
                  ariaLabelPrefix={`${goal.operatorName} 武器目标`}
                  onChange={(nextBrk, nextLv) =>
                    onMutate((g) => ({
                      ...g,
                      targetWeaponBreak: nextBrk,
                      targetWeaponLevel: nextLv,
                    }))
                  }
                />
              </div>
            )}

            {essenceWeapon && (
              <WeaponEssenceBar
                weapon={essenceWeapon}
                stop={essenceStop}
                graduated={essenceGraduated}
                inEssenceList={inEssenceList}
                onToggleGraduated={() =>
                  onToggleEssenceGraduated(essenceWeapon.id)
                }
                onToggleInEssenceList={() =>
                  onToggleInEssenceList(essenceWeapon.id)
                }
              />
            )}
          </div>

          {/* 4. Per-Operator Exact Cost & Material Strip */}
          <div className="border-t border-[var(--border-subtle)] pt-3 space-y-2">
            <div className="flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[11px] tabular-nums text-[var(--ink-muted)]">
              <span>
                作战记录{" "}
                <strong className="text-[var(--ink)]">
                  {formatWan(cost.combatExp)}
                </strong>
              </span>
              <span>
                认知载体{" "}
                <strong className="text-[var(--ink)]">
                  {formatWan(cost.cognitiveExp)}
                </strong>
              </span>
              {goal.includeWeapon && (
                <span>
                  武器经验{" "}
                  <strong className="text-[var(--ink)]">
                    {formatWan(cost.weaponExp)}
                  </strong>
                </span>
              )}
              <span>
                折金票{" "}
                <strong className="text-[var(--ink)]">
                  {formatWan(cost.tcreds)}
                </strong>
              </span>
            </div>

            {itemEntries.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5">
                {itemEntries.map(([iid, cnt]) => {
                  const meta = PLANNER_CATALOG.items[iid];
                  if (!meta) return null;
                  return (
                    <span
                      key={iid}
                      title={meta.name}
                      className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 text-[11px] tabular-nums text-[var(--ink-secondary)]"
                    >
                      <img
                        src={meta.icon}
                        alt={meta.name}
                        className="h-4 w-4 object-contain"
                      />
                      <span className="max-w-20 truncate">{meta.name}</span>
                      <strong className="text-[var(--ink)]">×{cnt}</strong>
                    </span>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
