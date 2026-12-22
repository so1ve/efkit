<script lang="ts">
  import {
    Camera,
    Check,
    ChevronDown,
    ChevronUp,
    Layers,
    Plus,
    RotateCcw,
    Sparkles,
  } from "@lucide/svelte";
  import {
    ESSENCE_CATALOG,
    getBestSpotForSingleWeapon,
  } from "#lib/essence-data";
  import {
    CATALOG_BY_NAME,
    maxSkillNodesFor,
    operatorTagSummary,
  } from "#lib/game-data";
  import {
    defaultWeaponForOperator,
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    formatSkillLevel,
    maxSkillForElite,
    minBreakForLevel,
    PLANNER_CATALOG,
    PLANNER_OPERATORS,
  } from "#lib/planner-data";
  import {
    createDefaultProfileRoster,
    sanitizeProfileEntry,
    type OperatorProfileEntry,
  } from "#lib/profile";
  import { account } from "#stores/account.svelte";
  import {
    ELITE_LABELS,
    LevelInput,
    OperatorAvatar,
    rarityColorVar,
    SearchInput,
    SegmentedControl,
    SelectMenu,
    SkillLevelSelect,
    StageLevelControl,
    WEAPON_TYPE_LABEL,
    WeaponEssenceBar,
    WeaponPicker,
  } from "#ui/index";
  import VisionImportModal from "./VisionImportModal.svelte";

  let { initialQuery = null }: { initialQuery?: string | null } = $props();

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

  let query = $state("");
  let ownedFilter = $state<"all" | "owned" | "unowned">("all");
  let rarityFilter = $state<number>(0);
  let roomFilter = $state("all");
  let expandAll = $state(false);
  let expandedMap = $state<Record<string, boolean>>({});
  let visionOpen = $state(false);
  let appliedInitial = $state<string | null>(null);

  $effect(() => {
    if (initialQuery && initialQuery !== appliedInitial) {
      appliedInitial = initialQuery;
      query = initialQuery;
      expandedMap[initialQuery] = true;
    }
  });

  const essenceGradSet = $derived(new Set(account.essenceState.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(account.essenceState.selectedWeaponIds));

  const stats = $derived.by(() => {
    let owned = 0;
    let e4 = 0;
    for (const op of PLANNER_OPERATORS) {
      const entry = account.profileRoster[op.name];
      if (entry?.owned) {
        owned++;
        if (entry.elite >= 4) e4++;
      }
    }
    return { total: PLANNER_OPERATORS.length, owned, e4 };
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return PLANNER_OPERATORS.filter((op) => {
      const entry = account.profileRoster[op.name];
      const isOwned = Boolean(entry?.owned);
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      const catOp = CATALOG_BY_NAME.get(op.name);
      if (roomFilter !== "all" && (!catOp || !catOp.skills.some((s) => s.roomName === roomFilter))) {
        return false;
      }
      if (!q) return true;
      const hay = `${op.name} ${catOp?.enName ?? ""} ${catOp?.profession ?? ""} ${
        WEAPON_TYPE_LABEL[op.weaponType] ?? ""
      } ${(catOp?.skills ?? []).map((s) => `${s.name} ${s.roomName}`).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  });

  function updateOne(
    name: string,
    fn: (cur: OperatorProfileEntry) => Partial<OperatorProfileEntry>
  ) {
    const roster = $state.snapshot(account.profileRoster) as Record<string, OperatorProfileEntry>;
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
    account.updateRoster(
      { ...roster, [name]: sanitizeProfileEntry({ ...cur, ...fn(cur), name }) },
      { label: `修改「${name}」名册配置`, coalesceKey: `roster:${name}` }
    );
  }
</script>

<div class="ros-page">
  <section data-tour="roster-toolbar" class="ef-panel ros-toolbar">
    <div class="ros-top-row">
      <div class="ros-title-row">
        <h1 class="ros-title">干员名册</h1>
        <span class="ef-badge tabular-nums">已持有 {stats.owned} / {stats.total}</span>
        <span class="ef-badge tabular-nums">精四 {stats.e4} 名</span>
      </div>

      <div class="ros-actions">
        <button type="button" data-tour="roster-vision" class="ef-btn ef-btn--dark ef-btn--sm" onclick={() => (visionOpen = true)}>
          <Camera size={14} />截图识别
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          onclick={() => {
            if (expandAll) {
              expandAll = false;
              expandedMap = {};
            } else {
              expandAll = true;
            }
          }}
        >
          <Layers size={12} />{expandAll ? "收起详情" : "展开技能与武器"}
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          onclick={() =>
            account.updateRoster(createDefaultProfileRoster("maxed"), {
              label: "全员设为满级满专三",
              undoNotice: `已将全部 ${PLANNER_OPERATORS.length} 名干员与武器设为 Lv.90 满级满专三`,
            })}
        >
          <Sparkles size={13} color="var(--accent)" />全员满级满专三
        </button>
        <button
          type="button"
          class="ef-btn ef-btn--sm"
          onclick={() =>
            account.updateRoster(createDefaultProfileRoster("fresh"), {
              label: "重置干员名册",
              undoNotice: "已将干员名册重置为初始状态",
            })}
        >
          <RotateCcw size={12} />重置为初始状态
        </button>
      </div>
    </div>

    <div class="ros-filter-row">
      <SearchInput
        bind:value={query}
        size="md"
        allowClear
        placeholder="搜索干员名、职业、武器类型或基建舱室..."
        class="ros-search"
      />
      <div class="ros-filters">
        <SegmentedControl size="md" ariaLabel="按持有状态筛选" value={ownedFilter} options={OWNED_FILTER_OPTIONS} onchange={(v) => (ownedFilter = v)} />
        <SegmentedControl size="md" ariaLabel="按星级筛选" value={rarityFilter} options={RARITY_FILTER_OPTIONS} onchange={(v) => (rarityFilter = v)} />
        <SelectMenu size="md" surface="subtle" ariaLabel="按基建舱室筛选" value={roomFilter} options={ROOM_FILTER_OPTIONS} onchange={(v) => (roomFilter = v)} />
      </div>
    </div>
  </section>

  <div class="ros-grid">
    {#each filtered as op, cardIndex (op.id)}
      {const entry = $derived(account.profileRoster[op.name] ?? sanitizeProfileEntry({ name: op.name, owned: true, elite: 4, level: 80 }))}
      {const catOp = $derived(CATALOG_BY_NAME.get(op.name))}
      {const tags = $derived(catOp ? operatorTagSummary(catOp) : [])}
      {const maxSk = $derived(maxSkillForElite(entry.elite))}
      {const activeNodes = $derived(new Set(entry.latestSpaceshipSkillNodes ?? (catOp ? maxSkillNodesFor(catOp, entry.elite) : [])))}
      {const plannedGoal = $derived(account.plannedGoalsByOperator.get(op.name))}
      {const inPlanner = $derived(Boolean(plannedGoal))}
      {const detailOpen = $derived(expandAll || Boolean(expandedMap[op.name]))}
      {const curWpn = $derived(PLANNER_CATALOG.weapons[entry.weaponId])}
      {const curEssenceWpn = $derived(entry.weaponId ? ESSENCE_CATALOG.weapons[entry.weaponId] : undefined)}
      {const wpnEssenceGrad = $derived(curEssenceWpn ? essenceGradSet.has(curEssenceWpn.id) : false)}
      {const wpnInEssenceList = $derived(curEssenceWpn ? essenceSelectedSet.has(curEssenceWpn.id) : false)}
      {const wpnBestStop = $derived(curEssenceWpn ? getBestSpotForSingleWeapon(curEssenceWpn.id) : null)}
      {const allSameSk = $derived(entry.skills.every((v) => v === entry.skills[0]))}
      {const skillSummary = $derived(allSameSk ? `四技能 ${formatSkillLevel(entry.skills[0])}` : `技能 ${entry.skills.map(formatSkillLevel).join("/")}`)}

      <article
        data-tour={cardIndex === 0 ? "roster-card" : undefined}
        class={["ros-card", !entry.owned && "is-unowned"]}
      >
        <div class="ros-card-head">
          <div class="ros-card-id">
            <button type="button" class="ros-avatar-btn" title="查看 {op.name} 技能与能力详情" onclick={() => account.inspectOperator(op.name)}>
              <OperatorAvatar name={op.name} size="lg" />
            </button>
            <div class="ros-id-meta">
              <div class="ros-name-line">
                <button type="button" class="ros-name-btn ef-trunc" onclick={() => account.inspectOperator(op.name)}>
                  {op.name}
                </button>
                <span class="ros-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
                <span class="ros-prof">{catOp?.profession || WEAPON_TYPE_LABEL[op.weaponType]}</span>
              </div>
              <div class="ros-tags">
                <span class="ef-badge">{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</span>
                {#each tags as t (t)}
                  <span class="ef-badge">{t}</span>
                {/each}
              </div>
            </div>
          </div>

          <div class="ros-card-btns">
            <button
              type="button"
              data-tour={cardIndex === 0 ? "roster-plan-btn" : undefined}
              class={["ef-btn ef-btn--sm", inPlanner && "is-planned"]}
              title={plannedGoal ? `当前规划目标：E${plannedGoal.targetElite} Lv.${plannedGoal.targetLevel}（点击移出）` : "以当前名册状态加入养成规划"}
              onclick={() => account.togglePlanOperator(op.name)}
            >
              {#if inPlanner}<Check size={12} /><span>规划中</span>{:else}<Plus size={12} /><span>养成</span>{/if}
            </button>
            <button
              type="button"
              aria-pressed={entry.owned}
              class={["ef-btn ef-btn--sm", entry.owned && "ef-btn--dark"]}
              onclick={() => updateOne(op.name, (cur) => ({ owned: !cur.owned }))}
            >
              {#if entry.owned}<Check size={12} /><span>已持有</span>{:else}<Plus size={12} /><span>未持有</span>{/if}
            </button>
          </div>
        </div>

        {#if entry.owned}
          <div class="ros-card-body">
            <StageLevelControl
              stageLabels={ELITE_LABELS}
              stage={entry.elite}
              level={entry.level}
              showMilestones={false}
              ariaLabelPrefix="{op.name} 当前"
              onchange={(nextElite, nextLv) =>
                updateOne(op.name, (cur) => ({
                  elite: nextElite,
                  level: nextLv,
                  latestSpaceshipSkillNodes:
                    nextElite !== cur.elite && catOp ? maxSkillNodesFor(catOp, nextElite) : cur.latestSpaceshipSkillNodes,
                }))}
            />

            <button
              type="button"
              class="ros-disclosure"
              onclick={() => {
                if (expandAll) {
                  expandAll = false;
                  const next: Record<string, boolean> = {};
                  for (const o of PLANNER_OPERATORS) {
                    if (o.name !== op.name) next[o.name] = true;
                  }
                  expandedMap = next;
                } else {
                  expandedMap[op.name] = !expandedMap[op.name];
                }
              }}
            >
              <span class="ros-disc-sum ef-trunc tabular-nums">
                <span>{skillSummary}</span>
                {#if curWpn}
                  <span class="ef-divider-slash">/</span>
                  <img src={curWpn.icon} alt="" class="ros-disc-wpn-icon" />
                  <span class="ef-trunc">{curWpn.name} Lv.{entry.weaponLevel}</span>
                  {#if wpnEssenceGrad}
                    <span class="ef-badge ef-badge--ok">基质已毕业</span>
                  {/if}
                {/if}
              </span>
              <span class="ros-disc-toggle">
                <span>{detailOpen ? "收起" : "展开微调"}</span>
                {#if detailOpen}<ChevronUp size={14} />{:else}<ChevronDown size={14} />{/if}
              </span>
            </button>

            {#if detailOpen}
              <div class="ros-skills-grid">
                {#each op.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
                  <div class="ros-skill-cell">
                    <span class="ros-skill-label ef-trunc">{sk.type}</span>
                    <SkillLevelSelect
                      value={entry.skills[idx]}
                      maxLevel={maxSk}
                      surface="subtle"
                      highlightMastery
                      ariaLabel="{op.name} {sk.type} 等级"
                      onchange={(v) =>
                        updateOne(op.name, (cur) => {
                          const nextSkills = [...cur.skills] as [number, number, number, number];
                          nextSkills[idx] = v;
                          return { skills: nextSkills };
                        })}
                    />
                  </div>
                {/each}
              </div>

              <div class="ros-wpn-section">
                <div class="ros-wpn-row">
                  <WeaponPicker
                    operatorName={op.name}
                    weaponId={entry.weaponId}
                    fullWidth
                    surface="subtle"
                    onchange={(wid) => updateOne(op.name, () => ({ weaponId: wid }))}
                  />
                  <LevelInput
                    value={entry.weaponLevel}
                    min={1}
                    max={90}
                    surface="subtle"
                    ariaLabel="{op.name} 武器等级"
                    onchange={(lv) =>
                      updateOne(op.name, (cur) => ({
                        weaponLevel: lv,
                        weaponBreak:
                          lv > ELITE_MAX_LEVEL[cur.weaponBreak] || lv < ELITE_MIN_LEVEL[cur.weaponBreak]
                            ? minBreakForLevel(lv)
                            : cur.weaponBreak,
                      }))}
                  />
                </div>
                {#if curEssenceWpn}
                  <WeaponEssenceBar
                    compact
                    weapon={curEssenceWpn}
                    stop={wpnBestStop}
                    graduated={wpnEssenceGrad}
                    inEssenceList={wpnInEssenceList}
                    onToggleGraduated={() => account.toggleWeaponEssenceGraduated(curEssenceWpn.id)}
                    onToggleInEssenceList={() => account.toggleWeaponInEssenceList(curEssenceWpn.id)}
                  />
                {/if}
              </div>

              {#if catOp && catOp.skills.length > 0}
                <div class="ros-base-grid">
                  {#each catOp.skills as s (s.skillId)}
                    {const active = $derived(activeNodes.has(s.skillId))}
                    <button
                      type="button"
                      class={["ros-base-btn", active && "is-active"]}
                      title="{s.roomName} / {s.desc}"
                      onclick={() =>
                        updateOne(op.name, (cur) => {
                          const current = new Set(cur.latestSpaceshipSkillNodes ?? maxSkillNodesFor(catOp, cur.elite));
                          const sameSlotIds = catOp.skills.filter((x) => x.slot === s.slot).map((x) => x.skillId);
                          if (current.has(s.skillId)) current.delete(s.skillId);
                          else {
                            sameSlotIds.forEach((id) => current.delete(id));
                            current.add(s.skillId);
                          }
                          const nextElite = Math.max(cur.elite, s.unlock);
                          return {
                            elite: nextElite,
                            level: Math.max(cur.level, ELITE_MIN_LEVEL[nextElite]),
                            latestSpaceshipSkillNodes: [...current],
                          };
                        })}
                    >
                      {#if s.icon}<img src={s.icon} alt="" class="ros-base-icon" />{/if}
                      <span class="ef-trunc ros-base-name">{s.name}</span>
                      <span class="ros-base-unlock tabular-nums">E{s.unlock}</span>
                    </button>
                  {/each}
                </div>
              {:else}
                <div class="ros-base-empty">无帝江号舱室技能</div>
              {/if}
            {/if}
          </div>
        {/if}
      </article>
    {/each}
  </div>

  <VisionImportModal
    bind:open={visionOpen}
    kind="roster"
    onApplyRoster={(updates, mergeMode) => {
      const base = createDefaultProfileRoster("fresh");
      const curRoster = $state.snapshot(account.profileRoster) as Record<string, OperatorProfileEntry>;
      const next: Record<string, OperatorProfileEntry> = {};
      for (const op of PLANNER_OPERATORS) {
        const cur = curRoster[op.name] ?? base[op.name];
        next[op.name] = mergeMode === "replace" ? { ...cur, owned: false } : { ...cur };
      }
      for (const hit of updates) {
        const cur = next[hit.name];
        if (!cur) continue;
        next[hit.name] = sanitizeProfileEntry({ ...cur, name: hit.name, owned: true, elite: hit.elite, level: hit.level });
      }
      account.updateRoster(next, {
        label: "截图识别写入干员名册",
        undoNotice: `已通过截图识别写入 ${updates.length} 名干员`,
      });
    }}
  />
</div>

<style>
  .ros-page { display: flex; flex-direction: column; gap: 1rem; }
  .ros-toolbar { display: flex; flex-direction: column; gap: 0.75rem; padding: 0.875rem 1rem; }
  .ros-top-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.625rem; }
  .ros-title-row, .ros-actions, .ros-filters { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .ros-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .ros-filter-row { display: flex; flex-direction: column; gap: 0.5rem; }
  @media (min-width: 640px) {
    .ros-filter-row { flex-direction: row; flex-wrap: wrap; align-items: center; }
  }
  :global(.ros-search) { flex: 1; min-width: 13rem; }
  .ros-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; align-items: start; }
  @media (min-width: 768px) { .ros-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .ros-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .ros-card {
    display: flex; flex-direction: column; padding: 0.875rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface);
  }
  .ros-card.is-unowned {
    border-color: var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    opacity: 0.78;
  }
  .ros-card-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .ros-card-id { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .ros-avatar-btn { border: 0; padding: 0; background: transparent; flex-shrink: 0; border-radius: 6px; }
  .ros-id-meta { min-width: 0; }
  .ros-name-line { display: flex; align-items: center; gap: 0.375rem; }
  .ros-name-btn {
    border: 0; padding: 0; background: transparent; font-size: 0.875rem;
    font-weight: 600; color: var(--ink);
  }
  .ros-name-btn:hover { text-decoration: underline; text-underline-offset: 2px; }
  .ros-rarity { font-size: 0.75rem; font-weight: 700; }
  .ros-prof { font-size: 0.75rem; color: var(--ink-muted); }
  .ros-tags { display: flex; flex-wrap: wrap; gap: 0.25rem; margin-top: 0.25rem; }
  .ros-card-btns { display: flex; align-items: center; gap: 0.375rem; flex-shrink: 0; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .ros-card-body {
    display: flex; flex-direction: column; gap: 0.625rem;
    margin-top: 0.75rem; padding-top: 0.75rem;
    border-top: 1px solid var(--border-subtle);
  }
  .ros-disclosure {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    height: 1.75rem; width: 100%; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    color: var(--ink-secondary); font-size: 0.6875rem;
  }
  .ros-disclosure:hover { border-color: var(--border-strong); color: var(--ink); }
  .ros-disc-sum { display: flex; align-items: center; gap: 0.25rem; }
  .ros-disc-wpn-icon { width: 0.875rem; height: 0.875rem; object-fit: contain; flex-shrink: 0; }
  .ros-disc-toggle { display: inline-flex; align-items: center; gap: 2px; color: var(--ink-muted); flex-shrink: 0; }
  .ros-skills-grid {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.375rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .ros-skill-cell { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .ros-skill-label { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .ros-wpn-section {
    display: flex; flex-direction: column; gap: 0.5rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .ros-wpn-row { display: flex; align-items: center; gap: 0.375rem; }
  .ros-base-grid {
    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .ros-base-btn {
    display: flex; align-items: center; gap: 0.375rem; height: 1.75rem; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-muted); font-size: 0.6875rem; text-align: left;
  }
  .ros-base-btn.is-active {
    border-color: var(--accent); background: var(--accent-bg);
    color: var(--ink); font-weight: 500;
  }
  .ros-base-icon { width: 1rem; height: 1rem; border-radius: 3px; flex-shrink: 0; }
  .ros-base-name { flex: 1; }
  .ros-base-unlock { font-size: 0.625rem; color: var(--ink-muted); flex-shrink: 0; }
  .ros-base-empty {
    display: flex; align-items: center; justify-content: center; height: 1.75rem;
    border-radius: 4px; border: 1px dashed var(--border-subtle);
    color: var(--ink-muted); font-size: 0.6875rem;
  }
</style>
