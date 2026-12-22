<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import { ESSENCE_CATALOG, termName, type EssenceRouteStop } from "#lib/essence-data";
  import { PLANNER_CATALOG, type MaterialRequirementRow } from "#lib/planner-data";
  import { account } from "#stores/account.svelte";
  import { CheckFillButton, EnemyAvatar, ItemIconBox, matchBossIdsInText, SegmentedControl } from "#ui/index";

  let {
    activeQueueWeaponIds,
    queueOwnersByWeapon,
    queueEssenceStops,
    essenceGradSet,
    missingInEssenceWeaponIds,
  }: {
    activeQueueWeaponIds: string[];
    queueOwnersByWeapon: Map<string, string[]>;
    queueEssenceStops: EssenceRouteStop[];
    essenceGradSet: ReadonlySet<string>;
    missingInEssenceWeaponIds: string[];
  } = $props();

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

  let rightTab = $state<"materials" | "dungeons">("materials");
  let onlyMissing = $state(false);

  const summary = $derived(account.plannerSummary);
  const allRows = $derived([
    ...summary.materials.currencyExp,
    ...summary.materials.growCabin,
    ...summary.materials.dungeon,
    ...summary.materials.rare,
  ]);
  const missingCount = $derived(allRows.filter((r) => r.net > 0).length);

  function filterRows(rows: MaterialRequirementRow[]) {
    return onlyMissing ? rows.filter((r) => r.net > 0) : rows;
  }

  function updateOwned(itemId: string, val: number) {
    const nextInv = { ...$state.snapshot(account.sharedInventory) };
    if (val <= 0) delete nextInv[itemId];
    else nextInv[itemId] = val;
    const itemName = PLANNER_CATALOG.items[itemId]?.name ?? itemId;
    account.setSharedInventory(nextInv, { label: `修改「${itemName}」库存`, coalesceKey: `inv:${itemId}` });
  }

  function getSubText(row: MaterialRequirementRow): { text: string; warn: boolean } {
    const { item, net, runs, sanity, growDays } = row;
    const done = net <= 0;
    if (item.category === "currency_exp") {
      const st = CURRENCY_STAGE_LABEL[item.id] ?? "协议空间";
      const note = item.id === "item_gold" ? "单位：万" : "1 本 = 1 万经验";
      return {
        text: !done && runs != null && runs > 0 && sanity != null ? `${st} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智) / ${note}` : `${st} / ${note}`,
        warn: false,
      };
    }
    if (item.category === "grow_cabin" && item.grow) {
      const kind = item.grow.kind === "crystal" ? "培养舱 晶植" : item.grow.kind === "fungus" ? "培养舱 菌类" : "培养舱 矿物";
      if (done) return { text: kind, warn: false };
      if (growDays != null && !Number.isFinite(growDays)) return { text: `${kind} / 未分配地块`, warn: true };
      if (growDays != null) return { text: `${kind} / 约 ${growDays.toFixed(1)} 天`, warn: false };
      return { text: kind, warn: false };
    }
    if (runs != null && runs > 0 && sanity != null) {
      const st = item.dungeon?.dungeon ?? (item.boss ? `${item.boss.bossStage}（深潜）` : "危境再现");
      return { text: `${st} / 约 ${Math.ceil(runs)} 把 (${Math.ceil(sanity)} 理智)`, warn: false };
    }
    if (item.dungeon) return { text: item.dungeon.dungeon, warn: false };
    if (item.boss) return { text: `${item.boss.bossStage} / ${item.boss.altStage}`, warn: false };
    return { text: item.sourceHint ?? "", warn: false };
  }
</script>

<aside data-tour="planner-step2" class="ef-panel pm-aside">
  <header class="pm-head">
    <div class="pm-step">
      <span class="pm-num">2</span>
      <h2>扣减库存与刷本路线</h2>
    </div>
    <span class="pm-muted tabular-nums">待刷 {missingCount} / {allRows.length} 项</span>
  </header>

  <section class="pm-sec">
    <div class="pm-row">
      <span class="pm-label">每日投入理智</span>
      <div class="pm-ctrl">
        <SegmentedControl
          value={account.plannerState.dailySanity}
          options={SANITY_PRESET_OPTIONS}
          ariaLabel="每日理智档位"
          onchange={(val) => account.setPlannerState((prev) => ({ ...prev, dailySanity: Number(val) }))}
        />
        <input
          type="number"
          min={40}
          max={2000}
          step={10}
          aria-label="自定义每日可用理智"
          value={account.plannerState.dailySanity}
          class="ef-input pm-num-input tabular-nums"
          oninput={(e) => {
            const v = Math.max(40, Number((e.currentTarget as HTMLInputElement).value) || 200);
            account.setPlannerState((prev) => ({ ...prev, dailySanity: v }));
          }}
        />
      </div>
    </div>
    <div class="pm-row">
      <label class="pm-check">
        <input
          type="checkbox"
          checked={account.plannerState.includeBaseOutput !== false}
          onchange={(e) => {
            const checked = (e.currentTarget as HTMLInputElement).checked;
            account.setPlannerState((prev) => ({ ...prev, includeBaseOutput: checked }));
          }}
        />
        <span>毕业耗时计入制造舱经验日产</span>
      </label>
      {#if summary.recommendedMfg}
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.applyRecommendedMfg(summary.recommendedMfg!)}>
          调配制造舱：{summary.recommendedMfgLabel}
        </button>
      {/if}
    </div>
  </section>

  <section data-tour="planner-views" class="pm-sec pm-row">
    <SegmentedControl
      value={rightTab}
      ariaLabel="清单视图切换"
      options={[
        { value: "materials", label: `材料与库存 (${missingCount}/${allRows.length})` },
        { value: "dungeons", label: `刷本路线 (${summary.dungeonPlan.length + queueEssenceStops.length})` },
      ]}
      onchange={(v) => (rightTab = v)}
    />
    {#if rightTab === "materials"}
      <div class="pm-ctrl">
        <label class="pm-check"><input type="checkbox" bind:checked={onlyMissing} /><span>只看未齐</span></label>
        {#if Object.keys(account.sharedInventory).length > 0}
          <button
            type="button"
            class="pm-link-danger"
            onclick={() => account.setSharedInventory({}, { label: "清空材料库存", undoNotice: "已清空已有材料库存" })}
          >
            清空库存
          </button>
        {/if}
      </div>
    {/if}
  </section>

  {#if rightTab === "materials"}
    {#if allRows.length === 0}
      <div class="ef-empty pm-empty">当前队列暂无材料需求。</div>
    {:else}
      {#each [
        ["经验与折金票", filterRows(summary.materials.currencyExp)],
        ["帝江号培养舱质料", filterRows(summary.materials.growCabin)],
        ["协议空间常规素材", filterRows(summary.materials.dungeon)],
        ["危境再现与高阶专精素材", filterRows(summary.materials.rare)],
      ] as const as [groupTitle, rows] (groupTitle)}
        {#if rows.length > 0}
          <div>
            <div class="pm-group-head"><span>{groupTitle}</span><span>已有库存</span></div>
            <div class="pm-list">
              {#each rows as row (row.item.id)}
                {const done = $derived(row.net <= 0)}
                {const sub = $derived(getSubText(row))}
                <div class={["pm-mat-row", done && "is-done"]}>
                  <ItemIconBox icon={row.item.icon} name={row.item.name} rarity={row.item.rarity} />
                  <div class="pm-mat-info">
                    <div class="pm-mat-top">
                      <span class="ef-trunc pm-mat-name">{row.item.name}</span>
                      {#if done}
                        <span class="ef-badge ef-badge--ok">已齐</span>
                      {:else}
                        <span class="pm-mat-net tabular-nums">缺 {row.net}{row.unit}</span>
                      {/if}
                      <span class="pm-muted tabular-nums">/ 需 {row.gross}{row.unit}</span>
                    </div>
                    {#if sub.text}
                      <div class={["pm-mat-sub tabular-nums", sub.warn && "is-warn"]}>
                        {#if row.item.boss}
                          {#each matchBossIdsInText(row.item.boss.bossStage) as bid (bid)}
                            <EnemyAvatar enemyId={bid} size="xs" />
                          {/each}
                        {/if}
                        <span class="ef-trunc">{sub.text}</span>
                      </div>
                    {/if}
                  </div>
                  <div class="pm-mat-ctrl">
                    <input
                      type="number"
                      min={0}
                      step={1}
                      aria-label="已有 {row.item.name} ({row.unit})"
                      value={row.owned > 0 ? row.owned : ""}
                      placeholder="0"
                      class="ef-input pm-num-input tabular-nums"
                      oninput={(e) => updateOwned(row.item.id, Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0))}
                    />
                    <CheckFillButton
                      filled={done}
                      fillAmount={row.gross}
                      itemName={row.item.name}
                      onclick={() => updateOwned(row.item.id, done ? 0 : Math.ceil(row.gross))}
                    />
                  </div>
                </div>
              {/each}
            </div>
          </div>
        {/if}
      {/each}
      {#if onlyMissing && missingCount === 0}
        <div class="pm-all-ok">所有目标所需材料均已齐备！</div>
      {/if}
    {/if}
  {:else}
    {#if summary.dungeonPlan.length === 0}
      <div class="ef-empty pm-empty">无需刷取任何协议空间或危境再现副本。</div>
    {:else}
      <div class="pm-dg-head"><span>副本与首领 / 缺口明细</span><span>把数</span><span>理智</span></div>
      <div class="pm-list">
        {#each summary.dungeonPlan as d (d.name)}
          <div class="pm-dg-row">
            <div class="pm-dg-info">
              <div class="pm-dg-title">
                {#each matchBossIdsInText(d.name) as bid (bid)}
                  <EnemyAvatar enemyId={bid} size="xs" />
                {/each}
                {#if d.icons?.length}
                  {#each d.icons as ic (ic)}<img src={ic} alt="" class="pm-mini-ic" />{/each}
                {/if}
                <strong>{d.name}</strong>
              </div>
              <div class="pm-dg-detail">{d.detail}</div>
              {#if d.altNote}<div class="pm-muted">{d.altNote}</div>{/if}
            </div>
            <div class="pm-dg-num tabular-nums">{d.runs} 把</div>
            <div class="pm-dg-san tabular-nums">{d.sanity}</div>
          </div>
        {/each}
      </div>
    {/if}

    {#if activeQueueWeaponIds.length > 0}
      <div class="pm-sec">
        <div class="pm-row">
          <span class="pm-ess-title">
            <img src={ESSENCE_CATALOG.essenceIcon} alt="基质" class="pm-mini-ic" />
            <span>专武基质联刷路线</span>
            <span class="ef-badge tabular-nums">
              待刷 {activeQueueWeaponIds.filter((id) => !essenceGradSet.has(id)).length} / {activeQueueWeaponIds.length}
            </span>
          </span>
          {#if missingInEssenceWeaponIds.length > 0}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.mergeWeaponsToEssenceList(missingInEssenceWeaponIds)}>
              <Plus size={11} />全部并入 (+{missingInEssenceWeaponIds.length})
            </button>
          {/if}
        </div>

        {#if queueEssenceStops.length === 0}
          <div class="pm-ok-box">当前养成队列中的所有配套武器均已标为「珠子已毕业」。</div>
        {:else}
          <div class="pm-stops">
            {#each queueEssenceStops as st, sIdx (st.spot.id)}
              <div class="pm-stop-card">
                <div class="pm-row">
                  <div class="pm-dg-title">
                    <span class="ef-badge ef-badge--solid-accent tabular-nums">第 {sIdx + 1} 站</span>
                    <strong>{st.spot.fullName}</strong>
                    <span class="ef-badge"><img src={st.spot.ticketIcon} alt={st.spot.ticketName} class="pm-tiny-ic" />{st.spot.region}</span>
                  </div>
                  <span class="pm-prob tabular-nums">{(st.plan.hitProbPerDrop * 100).toFixed(2)}% / 金</span>
                </div>
                <div class="pm-plan-line">
                  预刻写 <strong>{st.plan.primThree.map(termName).join(" / ")}</strong>
                  <span class="ef-divider-slash">/</span>
                  锁定{st.plan.lockKind === "sec" ? "附加" : "技能"}
                  <span class="pm-lock">{termName(st.plan.lockTermId)}</span>
                </div>
                <div class="pm-chips">
                  {#each st.plan.matchedTargets as w (w.id)}
                    {const owners = $derived(queueOwnersByWeapon.get(w.id) ?? [])}
                    <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.toggleWeaponEssenceGraduated(w.id)}>
                      <img src={w.icon} alt={w.name} class="pm-tiny-ic" />
                      <span>{w.name}</span>
                      {#if owners[0]}<span class="pm-muted">({owners.join("/")})</span>{/if}
                      <Check size={11} />
                    </button>
                  {/each}
                </div>
                {#if st.plan.bonusWeapons.length > 0}
                  <div class="pm-muted">
                    顺带毕业勿拆：{st.plan.bonusWeapons.slice(0, 4).map((bw) => `${bw.name}(${bw.rarity}★)`).join(" / ")}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    <div class="pm-sec">
      <div class="pm-row">
        <strong class="pm-label">培养舱并行排期</strong>
        {#if summary.recommendedGrow}
          <button type="button" class="ef-btn ef-btn--xs pm-accent-btn" onclick={() => account.applyRecommendedGrow(summary.recommendedGrow!)}>
            就地调配：{summary.recommendedGrowLabel}
          </button>
        {:else}
          <span class="pm-muted">不耗理智 / 随基建并行产出</span>
        {/if}
      </div>
      <div class="pm-grow-grid">
        {#each [["晶植", "crystal", account.config.grow.crystal], ["菌类", "fungus", account.config.grow.fungus], ["矿物", "mineral", account.config.grow.mineral]] as const as [label, key, plots] (key)}
          {const hrs = $derived(summary.growBaseHoursByKind[key])}
          {const days = $derived(summary.growDaysByKind[key])}
          <div class="pm-grow-cell">
            <div class="pm-row pm-muted"><span>{label}</span><span>{plots} 地块</span></div>
            <div class="pm-grow-val font-display-num">
              {hrs <= 0 ? "0 天" : !Number.isFinite(days) ? "未排地块" : `${days.toFixed(1)} 天`}
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</aside>

<style>
  .pm-aside { overflow: hidden; }
  .pm-head {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle);
  }
  .pm-step { display: flex; align-items: center; gap: 0.5rem; }
  .pm-step h2 { margin: 0; font-size: 0.875rem; font-weight: 600; }
  .pm-num {
    display: inline-flex; align-items: center; justify-content: center;
    width: 1.25rem; height: 1.25rem; border-radius: 999px;
    background: var(--ink); color: var(--surface); font-size: 0.6875rem; font-weight: 700;
  }
  .pm-sec { display: flex; flex-direction: column; gap: 0.5rem; padding: 0.625rem 0.875rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .pm-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.45rem; }
  .pm-ctrl { display: flex; align-items: center; gap: 0.4rem; }
  .pm-label { font-weight: 600; color: var(--ink-secondary); }
  .pm-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .pm-check { display: inline-flex; align-items: center; gap: 0.3rem; font-size: 0.6875rem; color: var(--ink-secondary); cursor: pointer; }
  .pm-num-input { width: 4rem; text-align: right; font-weight: 600; background: var(--surface-subtle); }
  .pm-link-danger { border: 0; padding: 0; background: transparent; color: var(--ink-muted); font-size: 0.6875rem; }
  .pm-link-danger:hover { color: var(--danger); text-decoration: underline; }
  .pm-group-head {
    display: flex; justify-content: space-between; padding: 0.375rem 0.875rem;
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted);
  }
  .pm-list { display: flex; flex-direction: column; }
  .pm-mat-row {
    display: flex; align-items: center; gap: 0.625rem; padding: 0.5rem 0.875rem;
    border-top: 1px solid var(--border-subtle);
  }
  .pm-mat-row.is-done { opacity: 0.6; }
  .pm-mat-info { flex: 1; min-width: 0; }
  .pm-mat-top { display: flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; }
  .pm-mat-name { font-weight: 600; color: var(--ink); }
  .pm-mat-net { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .pm-mat-sub { display: flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .pm-mat-sub.is-warn { color: var(--warn); font-weight: 500; }
  .pm-mat-ctrl { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .pm-empty { margin: 0.875rem; }
  .pm-all-ok { padding: 1.5rem; text-align: center; font-size: 0.75rem; font-weight: 600; color: var(--ok); }
  .pm-dg-head {
    display: grid; grid-template-columns: 1fr 3.5rem 3.25rem; gap: 0.5rem;
    padding: 0.375rem 0.875rem; background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted);
  }
  .pm-dg-head span:nth-child(n+2) { text-align: right; }
  .pm-dg-row {
    display: grid; grid-template-columns: 1fr 3.5rem 3.25rem; gap: 0.5rem; align-items: start;
    padding: 0.625rem 0.875rem; border-top: 1px solid var(--border-subtle); font-size: 0.75rem;
  }
  .pm-dg-info { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .pm-dg-title { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; color: var(--ink); }
  .pm-dg-detail { font-size: 0.6875rem; color: var(--ink-secondary); }
  .pm-dg-num { text-align: right; font-weight: 600; color: var(--ink); }
  .pm-dg-san { text-align: right; color: var(--ink-secondary); }
  .pm-mini-ic { width: 1rem; height: 1rem; object-fit: contain; }
  .pm-tiny-ic { width: 0.8rem; height: 0.8rem; object-fit: contain; }
  .pm-ess-title { display: inline-flex; align-items: center; gap: 0.35rem; font-weight: 600; color: var(--ink); }
  .pm-ok-box { padding: 0.5rem 0.75rem; border-radius: 4px; border: 1px solid color-mix(in srgb, var(--ok) 30%, transparent); background: var(--ok-bg); color: var(--ok); font-size: 0.6875rem; }
  .pm-stops { display: flex; flex-direction: column; gap: 0.5rem; }
  .pm-stop-card { display: flex; flex-direction: column; gap: 0.45rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised); }
  .pm-prob { font-size: 0.6875rem; font-weight: 700; color: var(--ok); }
  .pm-plan-line { padding: 0.35rem 0.5rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); font-size: 0.6875rem; color: var(--ink-secondary); }
  .pm-plan-line strong { color: var(--ink); }
  .pm-lock { display: inline-block; margin-left: 3px; padding: 1px 5px; border-radius: 3px; background: var(--accent-bright); color: var(--accent-ink); font-weight: 700; }
  .pm-chips { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .pm-accent-btn { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .pm-grow-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.5rem; }
  .pm-grow-cell { padding: 0.5rem 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); }
  .pm-grow-val { margin-top: 0.25rem; font-size: 1rem; font-weight: 600; color: var(--ink); }
</style>
