import { useMemo, useState } from "react";
import { Check, Plus } from "lucide-react";
import {
  ESSENCE_CATALOG,
  termName,
  type EssenceRouteStop,
} from "../lib/essence-data";
import type { MutationMeta } from "../lib/history";
import {
  PLANNER_CATALOG,
  type MaterialRequirementRow,
  type PlannerState,
  type PlannerSummary,
} from "../lib/planner-data";
import type { GrowAllocation, MfgKind } from "../lib/types";
import { EnemyAvatar, matchBossIdsInText } from "./EnemyAvatar";
import {
  CheckFillButton,
  ItemIconBox,
  SegmentedControl,
  SlashDivider,
} from "./OperatorControls";

const SANITY_PRESET_OPTIONS = [
  { value: 200, label: "200 自然" },
  { value: 240, label: "240 月卡" },
  { value: 320, label: "320 碎石" },
] as const;

const CURRENCY_STAGE_LABEL: Record<string, string> = {
  item_expcard_stage1_high: "协议空间 干员经验（噩梦昭显之地）",
  item_expcard_stage2_high: "协议空间 干员经验（噩梦昭显之地）",
  item_weapon_expcard_high: "协议空间 武器经验（铳匠们的埋骨冢）",
  item_gold: "协议空间 钱币收集（金币之祝）",
};

function MaterialRow({
  row,
  onChangeOwned,
}: {
  row: MaterialRequirementRow;
  onChangeOwned: (itemId: string, val: number) => void;
}) {
  const { item, gross, owned, net, unit, runs, sanity, growDays } = row;
  const done = net <= 0;

  let subText = item.sourceHint ?? "";
  if (item.category === "currency_exp") {
    const stageName = CURRENCY_STAGE_LABEL[item.id] ?? "协议空间";
    const unitNote = item.id === "item_gold" ? "单位：万" : "1 本 = 1 万经验";
    if (!done && runs != null && runs > 0 && sanity != null) {
      subText = `${stageName} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智) / ${unitNote}`;
    } else {
      subText = `${stageName} / ${unitNote}`;
    }
  } else if (item.category === "grow_cabin" && item.grow) {
    const kindName =
      item.grow.kind === "crystal"
        ? "培养舱 晶植"
        : item.grow.kind === "fungus"
          ? "培养舱 菌类"
          : "培养舱 矿物";
    if (done) {
      subText = kindName;
    } else if (growDays != null && !Number.isFinite(growDays)) {
      subText = `${kindName} / 未分配地块`;
    } else if (growDays != null) {
      subText = `${kindName} / 约 ${growDays.toFixed(1)} 天`;
    }
  } else if (runs != null && runs > 0 && sanity != null) {
    const stageName =
      item.dungeon?.dungeon ??
      (item.boss ? `${item.boss.bossStage}（深潜）` : "危境再现");
    subText = `${stageName} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智)`;
  } else if (item.category === "dungeon" && item.dungeon) {
    subText = item.dungeon.dungeon;
  } else if (item.boss) {
    subText = `${item.boss.bossStage} / ${item.boss.altStage}`;
  }

  const warnUnassigned =
    !done &&
    item.category === "grow_cabin" &&
    growDays != null &&
    !Number.isFinite(growDays);

  return (
    <div
      className={`flex items-center gap-2.5 px-3.5 py-2 transition-colors ${
        done ? "opacity-60" : ""
      }`}
    >
      <ItemIconBox icon={item.icon} name={item.name} rarity={item.rarity} />

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="truncate text-xs font-semibold text-[var(--ink)]">
            {item.name}
          </span>
          {done ? (
            <span className="shrink-0 rounded-xs bg-[var(--ok-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ok)]">
              已齐
            </span>
          ) : (
            <span className="shrink-0 text-[11px] font-semibold tabular-nums text-[var(--ink)]">
              缺 {net}
              {unit}
            </span>
          )}
          <span className="shrink-0 text-[11px] tabular-nums text-[var(--ink-muted)]">
            / 需 {gross}
            {unit}
          </span>
        </div>
        {subText && (
          <div
            className={`flex items-center gap-1 truncate text-[11px] tabular-nums ${
              warnUnassigned
                ? "font-medium text-[var(--warn)]"
                : "text-[var(--ink-muted)]"
            }`}
          >
            {item.boss &&
              matchBossIdsInText(item.boss.bossStage).map((bid) => (
                <EnemyAvatar key={bid} enemyId={bid} size="xs" />
              ))}
            <span className="truncate">{subText}</span>
          </div>
        )}
      </div>

      <div className="flex shrink-0 items-center gap-1">
        <input
          type="number"
          min={0}
          step={1}
          aria-label={`已有 ${item.name} (${unit})`}
          value={owned > 0 ? owned : ""}
          placeholder="0"
          onChange={(e) => {
            const v = Math.max(0, Number(e.target.value) || 0);
            onChangeOwned(item.id, v);
          }}
          className="h-7 w-16 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)] placeholder:text-[var(--ink-muted)]"
        />
        <CheckFillButton
          filled={done}
          fillAmount={gross}
          itemName={item.name}
          onToggle={() => onChangeOwned(item.id, done ? 0 : Math.ceil(gross))}
        />
      </div>
    </div>
  );
}

interface PlannerMaterialsPanelProps {
  state: PlannerState;
  summary: PlannerSummary;
  inventory: Record<string, number>;
  currentGrow: GrowAllocation;
  activeQueueWeaponIds: string[];
  queueOwnersByWeapon: Map<string, string[]>;
  queueEssenceStops: EssenceRouteStop[];
  essenceGradSet: Set<string>;
  missingInEssenceWeaponIds: string[];
  onChangeState: (
    updater: (prev: PlannerState) => PlannerState,
    meta?: MutationMeta
  ) => void;
  onChangeInventory: (
    next: Record<string, number>,
    meta?: MutationMeta
  ) => void;
  onToggleWeaponEssenceGraduated: (weaponId: string) => void;
  onMergeWeaponsToEssenceList: (weaponIds: string[]) => void;
  onApplyRecommendedGrow: (grow: GrowAllocation) => void;
  onApplyRecommendedMfg: (mfg: [MfgKind, MfgKind]) => void;
}

export function PlannerMaterialsPanel({
  state,
  summary,
  inventory,
  currentGrow,
  activeQueueWeaponIds,
  queueOwnersByWeapon,
  queueEssenceStops,
  essenceGradSet,
  missingInEssenceWeaponIds,
  onChangeState,
  onChangeInventory,
  onToggleWeaponEssenceGraduated,
  onMergeWeaponsToEssenceList,
  onApplyRecommendedGrow,
  onApplyRecommendedMfg,
}: PlannerMaterialsPanelProps) {
  const [rightTab, setRightTab] = useState<"materials" | "dungeons">(
    "materials"
  );
  const [onlyMissing, setOnlyMissing] = useState(false);

  const allMaterialRows = useMemo(
    () => [
      ...summary.materials.currencyExp,
      ...summary.materials.growCabin,
      ...summary.materials.dungeon,
      ...summary.materials.rare,
    ],
    [summary.materials]
  );
  const missingCount = useMemo(
    () => allMaterialRows.filter((r) => r.net > 0).length,
    [allMaterialRows]
  );

  const updateOwned = (itemId: string, val: number) => {
    const nextInv = { ...inventory };
    if (val <= 0) {
      delete nextInv[itemId];
    } else {
      nextInv[itemId] = val;
    }
    const itemName = PLANNER_CATALOG.items[itemId]?.name ?? itemId;
    onChangeInventory(nextInv, {
      label: `修改「${itemName}」库存`,
      coalesceKey: `inv:${itemId}`,
    });
  };

  const filterRows = (rows: MaterialRequirementRow[]) =>
    onlyMissing ? rows.filter((r) => r.net > 0) : rows;

  return (
    <aside data-tour="planner-step2" className="lg:col-span-5">
      <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border)] bg-[var(--surface)]">
        {/* Step 2 Header */}
        <header className="flex items-center justify-between gap-2 px-3.5 py-2.5">
          <div className="flex items-center gap-2">
            <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-[var(--ink)] text-[11px] font-bold tabular-nums text-[var(--surface)]">
              2
            </span>
            <h2 className="text-sm font-semibold text-[var(--ink)]">
              扣减库存与刷本路线
            </h2>
          </div>
          <span className="text-[11px] tabular-nums text-[var(--ink-muted)]">
            待刷 {missingCount} / {allMaterialRows.length} 项
          </span>
        </header>

        {/* Daily Sanity & Base Output Parameter Bar */}
        <section className="px-3.5 py-2.5 text-xs space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-[var(--ink-secondary)]">
              每日投入理智
            </span>
            <div className="flex items-center gap-1.5">
              <SegmentedControl
                value={state.dailySanity}
                options={SANITY_PRESET_OPTIONS}
                ariaLabel="每日理智档位"
                onChange={(val) =>
                  onChangeState((prev) => ({
                    ...prev,
                    dailySanity: Number(val),
                  }))
                }
              />
              <input
                type="number"
                min={40}
                max={2000}
                step={10}
                aria-label="自定义每日可用理智"
                value={state.dailySanity}
                onChange={(e) =>
                  onChangeState((prev) => ({
                    ...prev,
                    dailySanity: Math.max(40, Number(e.target.value) || 200),
                  }))
                }
                className="h-7 w-16 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-right text-xs font-semibold tabular-nums text-[var(--ink)]"
              />
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-[var(--ink-muted)]">
              <input
                type="checkbox"
                checked={state.includeBaseOutput !== false}
                onChange={(e) =>
                  onChangeState((prev) => ({
                    ...prev,
                    includeBaseOutput: e.target.checked,
                  }))
                }
                className="h-3.5 w-3.5 accent-[var(--ink)]"
              />
              <span>毕业耗时计入制造舱经验日产</span>
            </label>

            {summary.recommendedMfg && (
              <button
                type="button"
                title="按当前干员经验/武器经验缺口比例就地调整帝江号制造舱（不跳转页面）"
                onClick={() => onApplyRecommendedMfg(summary.recommendedMfg!)}
                className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              >
                调配制造舱：{summary.recommendedMfgLabel}
              </button>
            )}
          </div>
        </section>

        {/* View Switcher & Inventory Actions */}
        <section
          data-tour="planner-views"
          className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
        >
          <SegmentedControl
            value={rightTab}
            ariaLabel="清单视图切换"
            options={[
              {
                value: "materials",
                label: `材料与库存 (${missingCount}/${allMaterialRows.length})`,
              },
              {
                value: "dungeons",
                label: `刷本路线 (${
                  summary.dungeonPlan.length + queueEssenceStops.length
                })`,
              },
            ]}
            onChange={setRightTab}
          />

          {rightTab === "materials" && (
            <div className="flex items-center gap-2.5 text-xs">
              <label className="inline-flex cursor-pointer items-center gap-1 text-[11px] text-[var(--ink-secondary)]">
                <input
                  type="checkbox"
                  checked={onlyMissing}
                  onChange={(e) => setOnlyMissing(e.target.checked)}
                  className="h-3.5 w-3.5 accent-[var(--ink)]"
                />
                <span>只看未齐</span>
              </label>
              {Object.keys(inventory).length > 0 && (
                <button
                  type="button"
                  onClick={() =>
                    onChangeInventory(
                      {},
                      {
                        label: "清空材料库存",
                        undoNotice: "已清空已有材料库存",
                      }
                    )
                  }
                  className="text-[11px] text-[var(--ink-muted)] hover:text-[var(--danger)] hover:underline"
                >
                  清空库存
                </button>
              )}
            </div>
          )}
        </section>

        {/* Tab 1: Grouped Material Checklist with Inline Inventory Deduction */}
        {rightTab === "materials" ? (
          allMaterialRows.length === 0 ? (
            <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
              当前队列暂无材料需求。
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)]">
              {(
                [
                  ["经验与折金票", filterRows(summary.materials.currencyExp)],
                  ["帝江号培养舱质料", filterRows(summary.materials.growCabin)],
                  ["协议空间常规素材", filterRows(summary.materials.dungeon)],
                  ["危境再现与高阶专精素材", filterRows(summary.materials.rare)],
                ] as const
              ).map(([groupTitle, rows]) => {
                if (rows.length === 0) return null;
                return (
                  <div key={groupTitle}>
                    <div className="flex items-center justify-between bg-[var(--surface-subtle)]/75 px-3.5 py-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                      <span>{groupTitle}</span>
                      <span>已有库存</span>
                    </div>
                    <div className="divide-y divide-[var(--border-subtle)]">
                      {rows.map((row) => (
                        <MaterialRow
                          key={row.item.id}
                          row={row}
                          onChangeOwned={updateOwned}
                        />
                      ))}
                    </div>
                  </div>
                );
              })}
              {onlyMissing && missingCount === 0 && (
                <div className="p-8 text-center text-xs font-medium text-[var(--ok)]">
                  所有目标所需材料均已齐备！
                </div>
              )}
            </div>
          )
        ) : (
          /* Tab 2: Actionable Dungeon Farming & Growth Cabin Schedule */
          <div className="divide-y divide-[var(--border-subtle)]">
            {summary.dungeonPlan.length === 0 ? (
              <div className="p-8 text-center text-xs text-[var(--ink-muted)]">
                无需刷取任何协议空间或危境再现副本。
              </div>
            ) : (
              <div>
                <div className="grid grid-cols-12 bg-[var(--surface-subtle)]/75 px-3.5 py-1.5 text-[11px] font-semibold text-[var(--ink-muted)]">
                  <span className="col-span-8">副本与首领名称 / 缺口明细</span>
                  <span className="col-span-2 text-right">推荐把数</span>
                  <span className="col-span-2 text-right">等效理智</span>
                </div>
                <div className="divide-y divide-[var(--border-subtle)]">
                  {summary.dungeonPlan.map((d) => (
                    <div
                      key={d.name}
                      className="grid grid-cols-12 items-start gap-2 px-3.5 py-2.5 text-xs"
                    >
                      <div className="col-span-8 min-w-0 space-y-0.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                          {matchBossIdsInText(d.name).map((bid) => (
                            <EnemyAvatar key={bid} enemyId={bid} size="xs" />
                          ))}
                          {d.icons && d.icons.length > 0 && (
                            <span className="inline-flex shrink-0 items-center gap-0.5">
                              {d.icons.map((ic) => (
                                <img
                                  key={ic}
                                  src={ic}
                                  alt=""
                                  className="h-4 w-4 object-contain"
                                />
                              ))}
                            </span>
                          )}
                          <span className="font-semibold text-[var(--ink)]">
                            {d.name}
                          </span>
                        </div>
                        <div className="text-[11px] leading-snug text-[var(--ink-secondary)]">
                          {d.detail}
                        </div>
                        {d.altNote && (
                          <div className="text-[10px] leading-snug text-[var(--ink-muted)]">
                            {d.altNote}
                          </div>
                        )}
                      </div>
                      <div className="col-span-2 pt-0.5 text-right font-semibold tabular-nums text-[var(--ink)]">
                        {d.runs} 把
                      </div>
                      <div className="col-span-2 pt-0.5 text-right tabular-nums text-[var(--ink-secondary)]">
                        {d.sanity}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* Companion Weapon Essence Joint Farming Route */}
            {activeQueueWeaponIds.length > 0 && (
              <div className="p-3.5 space-y-2.5 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 font-semibold text-[var(--ink)]">
                    <img
                      src={ESSENCE_CATALOG.essenceIcon}
                      alt="基质"
                      className="h-4 w-4 object-contain"
                    />
                    <span>专武基质联刷路线</span>
                    <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-[var(--ink-secondary)]">
                      待刷{" "}
                      {
                        activeQueueWeaponIds.filter(
                          (id) => !essenceGradSet.has(id)
                        ).length
                      }{" "}
                      / {activeQueueWeaponIds.length}
                    </span>
                  </div>

                  {missingInEssenceWeaponIds.length > 0 && (
                    <button
                      type="button"
                      onClick={() =>
                        onMergeWeaponsToEssenceList(missingInEssenceWeaponIds)
                      }
                      className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-[11px] font-medium text-[var(--ink-secondary)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                    >
                      <Plus className="h-3 w-3" />
                      全部并入基质联刷 (+{missingInEssenceWeaponIds.length})
                    </button>
                  )}
                </div>

                {queueEssenceStops.length === 0 ? (
                  <div className="rounded border border-[var(--ok)]/30 bg-[var(--ok-bg)] px-3 py-2 text-[11px] font-medium text-[var(--ok)]">
                    当前养成队列中的所有配套武器均已标为「珠子已毕业」。
                  </div>
                ) : (
                  <div className="space-y-2">
                    {queueEssenceStops.map((st, sIdx) => (
                      <div
                        key={st.spot.id}
                        className="rounded border border-[var(--border)] bg-[var(--surface-raised)] p-2.5 space-y-2"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-1.5">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="inline-flex h-4.5 items-center rounded bg-[var(--accent-bright)] px-1.5 text-[10px] font-bold tabular-nums text-[var(--accent-ink)]">
                              第 {sIdx + 1} 站
                            </span>
                            <span className="font-semibold text-[var(--ink)]">
                              {st.spot.fullName}
                            </span>
                            <span className="inline-flex items-center gap-1 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--ink-secondary)]">
                              <img
                                src={st.spot.ticketIcon}
                                alt={st.spot.ticketName}
                                className="h-3 w-3 object-contain"
                              />
                              {st.spot.region}
                            </span>
                          </div>
                          <span className="text-[11px] font-semibold tabular-nums text-[var(--ok)]">
                            {(st.plan.hitProbPerDrop * 100).toFixed(2)}% / 金
                          </span>
                        </div>

                        <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 px-2.5 py-1.5 text-[11px] text-[var(--ink-secondary)]">
                          预刻写勾选{" "}
                          <strong className="font-semibold text-[var(--ink)]">
                            {st.plan.primThree.map(termName).join(" / ")}
                          </strong>
                          <SlashDivider />
                          锁定{st.plan.lockKind === "sec" ? "附加" : "技能"}{" "}
                          <strong className="rounded-xs bg-[var(--accent-bright)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--accent-ink)]">
                            {termName(st.plan.lockTermId)}
                          </strong>
                        </div>

                        <div className="flex flex-wrap items-center gap-1.5">
                          {st.plan.matchedTargets.map((w) => {
                            const owners = queueOwnersByWeapon.get(w.id) ?? [];
                            return (
                              <button
                                key={w.id}
                                type="button"
                                title="点击标记该武器已刷出毕业基质"
                                onClick={() =>
                                  onToggleWeaponEssenceGraduated(w.id)
                                }
                                className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 text-[11px] font-medium text-[var(--ink)] transition-colors hover:border-[var(--ok)] hover:bg-[var(--ok-bg)]"
                              >
                                <img
                                  src={w.icon}
                                  alt={w.name}
                                  className="h-3.5 w-3.5 object-contain"
                                />
                                <span>{w.name}</span>
                                {owners[0] && (
                                  <span className="text-[10px] text-[var(--ink-muted)]">
                                    ({owners.join("/")})
                                  </span>
                                )}
                                <Check className="ml-0.5 h-3 w-3 text-[var(--ink-muted)]" />
                              </button>
                            );
                          })}
                        </div>

                        {st.plan.bonusWeapons.length > 0 && (
                          <div className="text-[10px] text-[var(--ink-muted)]">
                            顺带毕业勿拆：
                            {st.plan.bonusWeapons
                              .slice(0, 4)
                              .map((bw) => `${bw.name}(${bw.rarity}★)`)
                              .join(" / ")}
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Growth Cabin Summary */}
            <div className="p-3.5 space-y-2 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2 font-semibold text-[var(--ink)]">
                <span>培养舱并行排期</span>
                {summary.recommendedGrow ? (
                  <button
                    type="button"
                    onClick={() =>
                      onApplyRecommendedGrow(summary.recommendedGrow!)
                    }
                    className="rounded border border-[var(--accent)] bg-[var(--accent-bg)] px-2 py-0.5 text-[11px] font-semibold text-[var(--ink)] transition-colors hover:bg-[var(--accent-bright)]"
                  >
                    就地调配：{summary.recommendedGrowLabel}
                  </button>
                ) : (
                  <span className="text-[11px] font-normal text-[var(--ink-muted)]">
                    不耗理智 / 随基建并行产出
                  </span>
                )}
              </div>
              <div className="grid grid-cols-3 gap-2">
                {(
                  [
                    ["晶植", "crystal", currentGrow.crystal],
                    ["菌类", "fungus", currentGrow.fungus],
                    ["矿物", "mineral", currentGrow.mineral],
                  ] as const
                ).map(([label, key, plots]) => {
                  const hrs = summary.growBaseHoursByKind[key];
                  const days = summary.growDaysByKind[key];
                  return (
                    <div
                      key={key}
                      className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/60 px-2.5 py-2"
                    >
                      <div className="flex items-center justify-between text-[11px] text-[var(--ink-muted)]">
                        <span>{label}</span>
                        <span>{plots} 地块</span>
                      </div>
                      <div className="mt-1 font-display-num text-base font-semibold text-[var(--ink)]">
                        {hrs <= 0
                          ? "0 天"
                          : !Number.isFinite(days)
                            ? "未排地块"
                            : `${days.toFixed(1)} 天`}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}
