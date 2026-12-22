<script module lang="ts">
  import type { GoalPresetId } from "#lib/planner-data";
  export const GOAL_PRESETS: readonly { id: GoalPresetId; label: string; hint: string }[] = [
    { id: "combat_80", label: "主力 80", hint: "精三 Lv.80 / 四技能 Lv.9 / 武器 Lv.80" },
    { id: "core_m3", label: "80 精四专三", hint: "精四 Lv.80 / 战技+终结专三 / 武器突四 Lv.80" },
    { id: "grad_90", label: "90 满配", hint: "精四 Lv.90 / 四技能全专三 / 武器 Lv.90" },
    { id: "base_e4", label: "基建精四", hint: "精四 Lv.80 + 基建技能节点（不升战技与武器）" },
  ];
</script>

<script lang="ts">
  import {
    CheckCheck,
    ChevronDown,
    ChevronUp,
    GripVertical,
    SlidersHorizontal,
    Swords,
    Trash2,
  } from "@lucide/svelte";
  import { computeVerticalEdge, type PlannerGoalDragPayload } from "#lib/dnd";
  import { ESSENCE_CATALOG, type EssenceRouteStop } from "#lib/essence-data";
  import {
    applyGoalPreset,
    computeGoalCost,
    ELITE_MIN_LEVEL,
    formatSkillLevel,
    getPlannerOperator,
    maxSkillForElite,
    PLANNER_CATALOG,
    sanitizeGoal,
    type UpgradeGoal,
  } from "#lib/planner-data";
  import { account } from "#stores/account.svelte";
  import {
    BREAK_LABELS,
    efDraggable,
    efDropZone,
    ELITE_LABELS,
    formatWan,
    OperatorAvatar,
    rarityColorVar,
    SkillLevelSelect,
    StageLevelControl,
    Switch,
    WeaponEssenceBar,
    WeaponPicker,
  } from "#ui/index";

  let {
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
  }: {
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
    onDropGoal: (payload: PlannerGoalDragPayload, position: "before" | "after") => void;
  } = $props();

  let dropEdge = $state<"before" | "after" | null>(null);

  function detectMatchingPreset(g: UpgradeGoal): GoalPresetId | null {
    for (const p of GOAL_PRESETS) {
      const cand = sanitizeGoal(applyGoalPreset(g, p.id));
      const sameSkills = cand.targetSkills.every((v, i) => v === g.targetSkills[i]);
      const sameWeapon =
        cand.includeWeapon === g.includeWeapon &&
        (!cand.includeWeapon ||
          (cand.targetWeaponLevel === g.targetWeaponLevel && cand.targetWeaponBreak === g.targetWeaponBreak));
      if (
        cand.targetLevel === g.targetLevel &&
        cand.targetElite === g.targetElite &&
        sameSkills &&
        cand.includeTalents === g.includeTalents &&
        cand.includeAttributes === g.includeAttributes &&
        cand.includeBaseSkills === g.includeBaseSkills &&
        sameWeapon
      ) {
        return p.id;
      }
    }
    return null;
  }

  const op = $derived(getPlannerOperator(goal.operatorName));
  const cost = $derived(computeGoalCost(goal));
  const activePreset = $derived(detectMatchingPreset(goal));
  const curMaxSk = $derived(maxSkillForElite(goal.curElite));
  const tgtMaxSk = $derived(maxSkillForElite(goal.targetElite));
  const itemEntries = $derived(
    Object.entries(cost.items)
      .filter(([, cnt]) => cnt > 0)
      .sort((a, b) => {
        const ia = PLANNER_CATALOG.items[a[0]];
        const ib = PLANNER_CATALOG.items[b[0]];
        return (ib?.rarity ?? 0) - (ia?.rarity ?? 0) || b[1] - a[1];
      })
  );
  const selectedWeapon = $derived(goal.weaponId ? PLANNER_CATALOG.weapons[goal.weaponId] : undefined);
  const essenceWeapon = $derived(goal.includeWeapon && goal.weaponId ? ESSENCE_CATALOG.weapons[goal.weaponId] : undefined);
  const anySkillUp = $derived(goal.targetSkills.some((t, i) => t > goal.curSkills[i]));
  const nodeParts = $derived(
    [goal.includeTalents ? "天赋" : "", goal.includeAttributes ? "属性" : "", goal.includeBaseSkills ? "基建" : ""].filter(Boolean)
  );
</script>

<section
  data-testid="planner-goal-card-{goal.operatorName}"
  class={["ef-panel goal-card", !goal.enabled && "is-disabled"]}
  {@attach efDropZone({
    accept: (p): p is PlannerGoalDragPayload =>
      p.channel === "planner-goal" && !(p.mode === "reorder" && p.goalId === goal.id),
    computePosition: (_x, y, el) => computeVerticalEdge(el, y),
    onStateChange: ({ isOver, position }) => (dropEdge = isOver ? position : null),
    onDrop: (p, pos) => onDropGoal(p, pos),
  })}
>
  {#if dropEdge === "before"}
    <span class="drop-bar drop-bar--top" aria-hidden="true"></span>
  {:else if dropEdge === "after"}
    <span class="drop-bar drop-bar--bot" aria-hidden="true"></span>
  {/if}

  <header class="goal-head">
    <div class="goal-id">
      <span
        class="goal-grip"
        title="按住拖动调整养成队列优先级"
        {@attach efDraggable({
          payload: () => ({
            channel: "planner-goal",
            mode: "reorder",
            goalId: goal.id,
            fromIndex: goalIndex,
            operatorName: goal.operatorName,
          }),
        })}
      >
        <GripVertical size={14} />
      </span>
      <input
        type="checkbox"
        checked={goal.enabled}
        aria-label="计入 {goal.operatorName} 养成目标"
        onchange={(e) => onMutate((g) => ({ ...g, enabled: (e.currentTarget as HTMLInputElement).checked }))}
      />
      <button type="button" class="goal-avatar-btn" onclick={() => account.inspectOperator(goal.operatorName)}>
        <OperatorAvatar name={goal.operatorName} size="md" />
      </button>
      <div class="goal-id-meta">
        <div class="goal-name-line">
          <button type="button" class="goal-name-btn" onclick={() => account.inspectOperator(goal.operatorName)}>
            {goal.operatorName}
          </button>
          {#if op}
            <span class="goal-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
          {/if}
          <span class="ef-badge tabular-nums">E{goal.curElite} Lv.{goal.curLevel} → E{goal.targetElite} Lv.{goal.targetLevel}</span>
          {#if goal.includeWeapon && selectedWeapon}
            <span class="ef-badge tabular-nums">
              <img src={selectedWeapon.icon} alt={selectedWeapon.name} class="goal-wpn-mini" />
              <span class="goal-wpn-txt">{selectedWeapon.name}</span>
              <span>Lv.{goal.curWeaponLevel}→{goal.targetWeaponLevel}</span>
            </span>
          {/if}
        </div>
      </div>
    </div>

    <div class="goal-actions">
      <div class="goal-presets">
        {#each GOAL_PRESETS as p (p.id)}
          <button
            type="button"
            class={["goal-preset-btn", activePreset === p.id && "is-active"]}
            title={p.hint}
            onclick={() => onMutate((g) => applyGoalPreset(g, p.id))}
          >
            {p.label}
          </button>
        {/each}
      </div>
      <span class="goal-sanity tabular-nums">
        约 <strong class="font-display-num">{Math.ceil(cost.sanityEquiv)}</strong> 理智
      </span>
      <button type="button" class="ef-btn ef-btn--sm" onclick={onToggleExpand}>
        <SlidersHorizontal size={12} />
        <span>{expanded ? "收起" : "细调"}</span>
        {#if expanded}<ChevronUp size={12} />{:else}<ChevronDown size={12} />{/if}
      </button>
      <button type="button" class="ef-btn ef-btn--sm" title="达成归档" onclick={onGraduate}>
        <CheckCheck size={14} /><span>达成</span>
      </button>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon ef-btn--ghost" aria-label="删除 {goal.operatorName} 养成目标" onclick={onRemove}>
        <Trash2 size={14} />
      </button>
    </div>
  </header>

  {#if !expanded}
    <div class="goal-body">
      <div class="goal-sum-row">
        <div class="goal-sum-tags">
          <span class="ef-badge tabular-nums">
            {anySkillUp ? `技能目标 ${goal.targetSkills.map(formatSkillLevel).join(" / ")}` : "不升战斗技能"}
          </span>
          {#if nodeParts.length > 0}<span class="ef-badge">节点：{nodeParts.join("+")}</span>{/if}
          {#if !goal.includeWeapon}<span class="ef-badge">不含武器</span>{/if}
        </div>
        <div class="goal-cost-line tabular-nums">
          {#if cost.combatExp > 0}<span>作战 <strong>{formatWan(cost.combatExp)}</strong></span>{/if}
          {#if cost.cognitiveExp > 0}<span>认知 <strong>{formatWan(cost.cognitiveExp)}</strong></span>{/if}
          {#if goal.includeWeapon && cost.weaponExp > 0}<span>武经 <strong>{formatWan(cost.weaponExp)}</strong></span>{/if}
          <span>折金票 <strong>{formatWan(cost.tcreds)}</strong></span>
        </div>
      </div>

      {#if essenceWeapon}
        <WeaponEssenceBar
          weapon={essenceWeapon}
          stop={essenceStop}
          graduated={essenceGraduated}
          inEssenceList={inEssenceList}
          onToggleGraduated={() => account.toggleWeaponEssenceGraduated(essenceWeapon.id)}
          onToggleInEssenceList={() => account.toggleWeaponInEssenceList(essenceWeapon.id)}
        />
      {/if}

      {#if itemEntries.length > 0}
        <div class="goal-items">
          {#each itemEntries.slice(0, 7) as [iid, cnt] (iid)}
            {const meta = $derived(PLANNER_CATALOG.items[iid])}
            {#if meta}
              <span class="goal-item-chip tabular-nums" title={meta.name}>
                <img src={meta.icon} alt={meta.name} />
                <span class="goal-item-name">{meta.name}</span>
                <strong>×{cnt}</strong>
              </span>
            {/if}
          {/each}
          {#if itemEntries.length > 7}
            <button type="button" class="ef-btn ef-btn--xs" onclick={onToggleExpand}>
              +{itemEntries.length - 7} 项材料
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {:else}
    <div class="goal-body goal-body--exp">
      <div class="goal-two-col">
        <StageLevelControl
          title="干员当前"
          stageLabels={ELITE_LABELS}
          stage={goal.curElite}
          level={goal.curLevel}
          tone="current"
          ariaLabelPrefix="{goal.operatorName} 当前"
          onchange={(nextElite, nextLv) =>
            onMutate((g) => ({
              ...g,
              curElite: nextElite,
              curLevel: nextLv,
              targetElite: Math.max(g.targetElite, nextElite),
              targetLevel: Math.max(g.targetLevel, nextLv),
            }))}
        />
        <StageLevelControl
          title="干员目标"
          stageLabels={ELITE_LABELS}
          stage={goal.targetElite}
          minStage={goal.curElite}
          level={goal.targetLevel}
          minLevel={goal.curLevel}
          tone="target"
          ariaLabelPrefix="{goal.operatorName} 目标"
          onchange={(nextElite, nextLv) => onMutate((g) => ({ ...g, targetElite: nextElite, targetLevel: nextLv }))}
        />
      </div>

      {#if op}
        <div class="goal-sec">
          <div class="goal-sec-head">
            <div class="goal-quick-skills">
              <strong>技能与天赋节点</strong>
              {#each [
                ["不升", [1, 1, 1, 1], false],
                ["全 Lv.6", [6, 6, 6, 6], false],
                ["全 Lv.9", [9, 9, 9, 9], false],
                ["战技+终结专三", [9, 12, 9, 12], true],
                ["全专三", [12, 12, 12, 12], true],
              ] as const as [label, targets, needsE4] (label)}
                <button
                  type="button"
                  class="ef-btn ef-btn--xs"
                  onclick={() =>
                    onMutate((g) => {
                      const te = needsE4 ? 4 : Math.max(g.targetElite, targets[0] > 6 ? 3 : targets[0] > 3 ? 2 : g.targetElite);
                      const tl = Math.max(g.targetLevel, ELITE_MIN_LEVEL[te]);
                      const cap = maxSkillForElite(te);
                      return {
                        ...g,
                        targetElite: te,
                        targetLevel: tl,
                        targetSkills: targets.map((t, i) => Math.max(g.curSkills[i], Math.min(cap, t))) as [number, number, number, number],
                      };
                    })}
                >
                  {label}
                </button>
              {/each}
            </div>
            <div class="goal-node-checks">
              {#each [["includeTalents", "战斗天赋"], ["includeAttributes", "属性节点"], ["includeBaseSkills", "基建技能"]] as const as [field, label] (field)}
                <label class="goal-check-label">
                  <input
                    type="checkbox"
                    checked={goal[field]}
                    onchange={(e) => onMutate((g) => ({ ...g, [field]: (e.currentTarget as HTMLInputElement).checked }))}
                  />
                  <span>{label}</span>
                </label>
              {/each}
            </div>
          </div>

          <div class="goal-two-col">
            {#each op.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
              <div class="goal-sk-row">
                <div class="goal-sk-name">
                  <span class="ef-badge">{sk.type}</span>
                  <span class="ef-trunc">{sk.name}</span>
                </div>
                <div class="goal-sk-sels">
                  <SkillLevelSelect
                    value={goal.curSkills[idx]}
                    maxLevel={curMaxSk}
                    ariaLabel="{sk.type} {sk.name} 当前等级"
                    onchange={(val) =>
                      onMutate((g) => {
                        const nextCur = [...g.curSkills] as [number, number, number, number];
                        const nextTgt = [...g.targetSkills] as [number, number, number, number];
                        nextCur[idx] = val;
                        nextTgt[idx] = Math.max(nextTgt[idx], val);
                        return { ...g, curSkills: nextCur, targetSkills: nextTgt };
                      })}
                  />
                  <span class="goal-arrow">→</span>
                  <SkillLevelSelect
                    value={goal.targetSkills[idx]}
                    minLevel={goal.curSkills[idx]}
                    maxLevel={tgtMaxSk}
                    highlightMastery
                    ariaLabel="{sk.type} {sk.name} 目标等级"
                    onchange={(val) =>
                      onMutate((g) => {
                        const nextTgt = [...g.targetSkills] as [number, number, number, number];
                        nextTgt[idx] = val;
                        return { ...g, targetSkills: nextTgt };
                      })}
                  />
                </div>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      <div class="goal-sec">
        <div class="goal-sec-head">
          <div class="goal-wpn-head">
            <span class="goal-wpn-label"><Swords size={14} color="var(--cat-wp)" />配套武器</span>
            {#if goal.includeWeapon}
              <WeaponPicker
                operatorName={goal.operatorName}
                weaponId={goal.weaponId}
                onchange={(wid) => onMutate((g) => ({ ...g, weaponId: wid }))}
              />
            {/if}
          </div>
          <Switch
            checked={goal.includeWeapon}
            ariaLabel="同步规划 {goal.operatorName} 的配套武器"
            onchange={(checked) => onMutate((g) => ({ ...g, includeWeapon: checked }))}
          />
        </div>

        {#if goal.includeWeapon}
          <div class="goal-two-col">
            <StageLevelControl
              title="武器当前"
              stageLabels={BREAK_LABELS}
              stage={goal.curWeaponBreak}
              level={goal.curWeaponLevel}
              tone="current"
              ariaLabelPrefix="{goal.operatorName} 武器当前"
              onchange={(nextBrk, nextLv) =>
                onMutate((g) => ({
                  ...g,
                  curWeaponBreak: nextBrk,
                  curWeaponLevel: nextLv,
                  targetWeaponBreak: Math.max(g.targetWeaponBreak, nextBrk),
                  targetWeaponLevel: Math.max(g.targetWeaponLevel, nextLv),
                }))}
            />
            <StageLevelControl
              title="武器目标"
              stageLabels={BREAK_LABELS}
              stage={goal.targetWeaponBreak}
              minStage={goal.curWeaponBreak}
              level={goal.targetWeaponLevel}
              minLevel={goal.curWeaponLevel}
              tone="target"
              ariaLabelPrefix="{goal.operatorName} 武器目标"
              onchange={(nextBrk, nextLv) => onMutate((g) => ({ ...g, targetWeaponBreak: nextBrk, targetWeaponLevel: nextLv }))}
            />
          </div>
        {/if}

        {#if essenceWeapon}
          <WeaponEssenceBar
            weapon={essenceWeapon}
            stop={essenceStop}
            graduated={essenceGraduated}
            inEssenceList={inEssenceList}
            onToggleGraduated={() => account.toggleWeaponEssenceGraduated(essenceWeapon.id)}
            onToggleInEssenceList={() => account.toggleWeaponInEssenceList(essenceWeapon.id)}
          />
        {/if}
      </div>

      <div class="goal-sec">
        <div class="goal-cost-line tabular-nums">
          <span>作战记录 <strong>{formatWan(cost.combatExp)}</strong></span>
          <span>认知载体 <strong>{formatWan(cost.cognitiveExp)}</strong></span>
          {#if goal.includeWeapon}<span>武器经验 <strong>{formatWan(cost.weaponExp)}</strong></span>{/if}
          <span>折金票 <strong>{formatWan(cost.tcreds)}</strong></span>
        </div>
        {#if itemEntries.length > 0}
          <div class="goal-items">
            {#each itemEntries as [iid, cnt] (iid)}
              {const meta = $derived(PLANNER_CATALOG.items[iid])}
              {#if meta}
                <span class="goal-item-chip tabular-nums" title={meta.name}>
                  <img src={meta.icon} alt={meta.name} />
                  <span class="goal-item-name">{meta.name}</span>
                  <strong>×{cnt}</strong>
                </span>
              {/if}
            {/each}
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>

<style>
  .goal-card { position: relative; transition: opacity 0.14s ease; }
  .goal-card.is-disabled { opacity: 0.55; }
  .drop-bar {
    position: absolute; inset-inline: 0; height: 4px; border-radius: 999px;
    background: var(--accent-bright); pointer-events: none; z-index: 5;
  }
  .drop-bar--top { top: -5px; }
  .drop-bar--bot { bottom: -5px; }
  .goal-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.625rem 0.875rem;
    border-bottom: 1px solid var(--border-subtle); background: var(--surface-raised);
    border-radius: 6px 6px 0 0;
  }
  .goal-id { display: flex; align-items: center; gap: 0.45rem; min-width: 0; }
  .goal-grip { display: inline-flex; cursor: grab; color: var(--ink-muted); }
  .goal-grip:hover { color: var(--ink); }
  .goal-avatar-btn { border: 0; padding: 0; background: transparent; flex-shrink: 0; }
  .goal-id-meta { min-width: 0; }
  .goal-name-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .goal-name-btn { border: 0; padding: 0; background: transparent; font-size: 0.875rem; font-weight: 600; color: var(--ink); }
  .goal-name-btn:hover { text-decoration: underline; text-underline-offset: 2px; }
  .goal-rarity { font-size: 0.6875rem; font-weight: 700; }
  .goal-wpn-mini { width: 0.875rem; height: 0.875rem; object-fit: contain; }
  .goal-wpn-txt { max-width: 5.5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .goal-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .goal-presets {
    display: inline-flex; height: 1.75rem; padding: 2px; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .goal-preset-btn {
    height: 100%; padding: 0 0.4rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600; white-space: nowrap;
  }
  .goal-preset-btn.is-active { background: var(--accent-bright); color: var(--accent-ink); }
  .goal-sanity { font-size: 0.72rem; color: var(--ink-muted); margin-left: 0.2rem; }
  .goal-sanity strong { font-size: 1rem; color: var(--ink); }
  .goal-body { padding: 0.625rem 0.875rem; display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .goal-body--exp { gap: 0.75rem; padding: 0.75rem 0.875rem; }
  .goal-sum-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .goal-sum-tags { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .goal-cost-line { display: flex; flex-wrap: wrap; gap: 0.25rem 0.75rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .goal-cost-line strong { color: var(--ink); }
  .goal-items { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .goal-item-chip {
    display: inline-flex; align-items: center; gap: 0.25rem; height: 1.5rem; padding: 0 0.4rem;
    border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle);
    font-size: 0.6875rem; color: var(--ink-secondary);
  }
  .goal-item-chip img { width: 1rem; height: 1rem; object-fit: contain; }
  .goal-item-name { max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .goal-item-chip strong { color: var(--ink); }
  .goal-two-col { display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 640px) { .goal-two-col { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .goal-sec { display: flex; flex-direction: column; gap: 0.6rem; padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); }
  .goal-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .goal-quick-skills { display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; font-size: 0.75rem; }
  .goal-quick-skills strong { margin-right: 0.25rem; }
  .goal-node-checks { display: flex; flex-wrap: wrap; gap: 0.625rem; font-size: 0.6875rem; }
  .goal-check-label { display: inline-flex; align-items: center; gap: 0.25rem; cursor: pointer; color: var(--ink-secondary); }
  .goal-sk-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.375rem 0.625rem; border-radius: 4px;
    border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
  }
  .goal-sk-name { display: flex; align-items: center; gap: 0.35rem; min-width: 0; font-size: 0.75rem; font-weight: 500; }
  .goal-sk-sels { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .goal-arrow { color: var(--ink-muted); font-size: 0.6875rem; }
  .goal-wpn-head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
  .goal-wpn-label { display: inline-flex; align-items: center; gap: 0.35rem; font-weight: 600; font-size: 0.75rem; }
</style>
