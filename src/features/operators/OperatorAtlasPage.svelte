<script lang="ts">
  import { goto } from "$app/navigation";
  import {
    ArrowRight,
    Building2,
    Check,
    Crosshair,
    Plus,
    Swords,
    Users,
  } from "@lucide/svelte";
  import {
    ATTR_LABELS,
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    type AttrKey,
  } from "#lib/combat";
  import {
    ALL_ATLAS_OPERATOR_IDS,
    computeAtlasBaseStats,
    getOperatorAtlasEntry,
  } from "#lib/operator-atlas";
  import { OPERATOR_META, type OperatorId } from "#lib/operators.gen";
  import { computeGoalCost, formatSkillLevel } from "#lib/planner-data";
  import { account } from "#stores/account.svelte";
  import {
    BottomSheet,
    ELITE_LABELS,
    EssenceTermPills,
    OperatorAvatar,
    rarityColorVar,
    SegmentedControl,
    SquadLineupStrip,
    WEAPON_TYPE_LABEL,
  } from "#ui/index";
  import OperatorDirectory from "./OperatorDirectory.svelte";
  import OperatorSkillCard from "./OperatorSkillCard.svelte";

  let { operatorId }: { operatorId: OperatorId } = $props();

  const SKILL_LEVEL_OPTIONS = [
    { value: 1, label: "Lv.1" },
    { value: 6, label: "Lv.6" },
    { value: 9, label: "Lv.9" },
    { value: 10, label: "专一" },
    { value: 11, label: "专二" },
    { value: 12, label: "专三" },
  ] as const;

  const SKILL_SLOTS = [
    { key: "attack" as const, label: "普通攻击", ringColor: "#64748b", ringBg: "#1e242c" },
    { key: "battle" as const, label: "战技", ringColor: "#4d7bb0", ringBg: "#1c232d" },
    { key: "combo" as const, label: "连携技", ringColor: "#34d399", ringBg: "#182428" },
    { key: "ultimate" as const, label: "终结技", ringColor: "#f2ca27", ringBg: "#1e2129" },
  ];

  let mobilePickerOpen = $state(false);
  let statMode = $state<"lv90" | "lv80" | "roster">("lv90");
  let skillLevel = $state(12);
  let talentTierIdx = $state<0 | 1>(1);

  const entry = $derived(
    getOperatorAtlasEntry(operatorId) ?? getOperatorAtlasEntry(ALL_ATLAS_OPERATOR_IDS[0]!)
  );
  const essenceGradSet = $derived(new Set(account.essenceState.graduatedWeaponIds));
  const essenceSelectedSet = $derived(new Set(account.essenceState.selectedWeaponIds));

  function selectOperator(id: OperatorId) {
    const slug = OPERATOR_META[id]?.slug;
    if (slug) void goto(`/operators/${slug}`);
    mobilePickerOpen = false;
  }
</script>

{#if entry}
  {const { combatOp, shipOp, professionLabel, comboTriggerRule } = $derived(entry)}
  {const rosterEntry = $derived(account.profileRoster[combatOp.name])}
  {const isOwned = $derived(Boolean(rosterEntry?.owned))}
  {const plannedGoal = $derived(account.plannedGoalsByOperator.get(combatOp.name))}
  {const plannedCost = $derived(plannedGoal ? computeGoalCost(plannedGoal) : null)}
  {const effectiveStatMode = $derived(statMode === "roster" && !isOwned ? "lv90" : statMode)}
  {const previewLevel = $derived(effectiveStatMode === "roster" && rosterEntry ? rosterEntry.level : effectiveStatMode === "lv80" ? 80 : 90)}
  {const previewElite = $derived(effectiveStatMode === "roster" && rosterEntry ? rosterEntry.elite : effectiveStatMode === "lv80" ? 3 : 4)}
  {const baseStats = $derived(computeAtlasBaseStats(combatOp, previewLevel, previewElite))}
  {const attrItems = $derived([
    { key: "str" as AttrKey, val: baseStats.str },
    { key: "agi" as AttrKey, val: baseStats.agi },
    { key: "wisd" as AttrKey, val: baseStats.wisd },
    { key: "will" as AttrKey, val: baseStats.will },
  ])}

  <div class="atlas-layout">
    <div data-tour="atlas-directory" class="atlas-mobile-bar">
      <div class="atlas-mob-id">
        <OperatorAvatar name={combatOp.name} size="sm" />
        <div class="atlas-mob-meta">
          <div class="atlas-mob-line">
            <span class="ef-trunc atlas-mob-name">{combatOp.name}</span>
            <span class="atlas-mob-rarity" style:color={rarityColorVar(combatOp.rarity)}>{combatOp.rarity}★</span>
          </div>
          <span class="atlas-mob-elem" style:color={ELEMENT_COLORS[combatOp.element]}>
            {ELEMENT_LABELS[combatOp.element]}{professionLabel ? ` / ${professionLabel}` : ""}
          </span>
        </div>
      </div>
      <button type="button" class="ef-btn" onclick={() => (mobilePickerOpen = true)}>
        <Users size={14} /><span>切换干员 ({ALL_ATLAS_OPERATOR_IDS.length})</span>
      </button>
    </div>

    <BottomSheet bind:open={mobilePickerOpen} title="选择干员 ({ALL_ATLAS_OPERATOR_IDS.length})" maxHeight="84dvh">
      <OperatorDirectory selectedOperatorId={combatOp.id} onPick={selectOperator} />
    </BottomSheet>

    <aside data-tour="atlas-directory" class="ef-panel atlas-sidebar">
      <div class="atlas-side-head">
        <h1>干员图鉴</h1>
        <span class="ef-badge tabular-nums">{ALL_ATLAS_OPERATOR_IDS.length} 名</span>
      </div>
      <OperatorDirectory selectedOperatorId={combatOp.id} onPick={selectOperator} />
    </aside>

    <div class="atlas-main">
      <section class="ef-panel atlas-hero">
        <div class="atlas-hero-top">
          <div class="atlas-hero-id">
            <div class="atlas-portrait-box">
              <OperatorAvatar name={combatOp.name} size="xl" />
              <span class="atlas-rarity-bar" aria-hidden="true" style:background={rarityColorVar(combatOp.rarity)}></span>
            </div>
            <div class="atlas-hero-meta">
              <div class="atlas-name-line">
                <h2>{combatOp.name}</h2>
                <span class="atlas-en">{combatOp.enName}</span>
                <span class="atlas-rarity tabular-nums" style:color={rarityColorVar(combatOp.rarity)}>{combatOp.rarity}★</span>
              </div>
              <div class="atlas-tag-line">
                <span class="ef-badge" style:color={ELEMENT_COLORS[combatOp.element]}>{ELEMENT_LABELS[combatOp.element]}</span>
                {#if professionLabel}<span class="ef-badge">{professionLabel}</span>{/if}
                <span class="ef-badge">{WEAPON_TYPE_LABEL[combatOp.weaponType] ?? "武器"}</span>
                <span class="ef-badge">主 {ATTR_LABELS[combatOp.mainAttr]} / 副 {ATTR_LABELS[combatOp.subAttr]}</span>
                <span class={["ef-badge", isOwned && "ef-badge--ok"]}>
                  {isOwned && rosterEntry ? `已持有 ${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level}` : "未持有"}
                </span>
              </div>
            </div>
          </div>

          <div data-tour="atlas-links" class="atlas-links">
            <button type="button" class="ef-btn ef-btn--primary" onclick={() => account.openCombatWithOperator(combatOp.name)}>
              <Swords size={14} /><span>进入排轴</span>
            </button>
            <button
              type="button"
              class={["ef-btn", Boolean(plannedGoal) && "is-planned"]}
              onclick={() => account.togglePlanOperator(combatOp.name)}
            >
              {#if plannedGoal}<Check size={14} /><span>已在养成</span>{:else}<Plus size={14} /><span>加入养成</span>{/if}
            </button>
            {#if plannedGoal}
              <button type="button" class="ef-btn" onclick={() => account.openPlannerForOperator(combatOp.name)}>
                <span>查看规划</span><ArrowRight size={12} />
              </button>
            {/if}
            <button type="button" class="ef-btn" onclick={() => account.openRosterForOperator(combatOp.name)}>
              去名册编辑
            </button>
          </div>
        </div>

        <div class="atlas-stats">
          <div class="atlas-stats-head">
            <span>基础属性（{ELITE_LABELS[previewElite]} Lv.{previewLevel}）</span>
            <SegmentedControl
              value={effectiveStatMode}
              ariaLabel="基础属性等级预览"
              options={[
                { value: "lv90", label: "精四 Lv.90" },
                { value: "lv80", label: "精三 Lv.80" },
                { value: "roster", label: "我的名册", disabled: !isOwned },
              ]}
              onchange={(v) => (statMode = v)}
            />
          </div>
          <div class="atlas-stats-grid">
            <div class="atlas-stat-card tabular-nums">
              <div class="atlas-stat-k">生命上限</div>
              <div class="atlas-stat-v font-display-num">{baseStats.hp.toLocaleString()}</div>
            </div>
            <div class="atlas-stat-card tabular-nums">
              <div class="atlas-stat-k">基础攻击</div>
              <div class="atlas-stat-v font-display-num">{baseStats.atk.toLocaleString()}</div>
            </div>
            {#each attrItems as item (item.key)}
              {const isMain = $derived(item.key === combatOp.mainAttr)}
              {const isSub = $derived(item.key === combatOp.subAttr)}
              <div class={["atlas-stat-card tabular-nums", isMain && "is-main"]}>
                <div class="atlas-stat-k">
                  <span>{ATTR_LABELS[item.key]}</span>
                  {#if isMain || isSub}<span class="atlas-stat-role">{isMain ? "主" : "副"}</span>{/if}
                </div>
                <div class="atlas-stat-v font-display-num">{item.val}</div>
              </div>
            {/each}
          </div>
        </div>
      </section>

      <section data-tour="atlas-skills" class="atlas-sec">
        <div class="atlas-sec-head">
          <h2>战斗技能</h2>
          <div class="atlas-sec-ctrl">
            <SegmentedControl value={skillLevel} options={SKILL_LEVEL_OPTIONS} ariaLabel="技能预览等级" onchange={(v) => (skillLevel = v)} />
            {#if isOwned && rosterEntry}
              <button type="button" class="ef-btn ef-btn--sm" onclick={() => (skillLevel = rosterEntry.skills[1] ?? 9)}>
                同步名册等级
              </button>
            {/if}
          </div>
        </div>
        <div class="atlas-skills-grid">
          {#each SKILL_SLOTS as slot (`${combatOp.id}-${slot.key}`)}
            <OperatorSkillCard
              op={combatOp}
              slotKey={slot.key}
              slotLabel={slot.label}
              ringColor={slot.ringColor}
              ringBg={slot.ringBg}
              skill={combatOp.skills[slot.key]}
              {skillLevel}
              defaultTriggerRule={comboTriggerRule}
            />
          {/each}
        </div>
      </section>

      <div class="atlas-two-col">
        <section class="ef-panel atlas-card">
          <div class="atlas-card-head">
            <h2>干员天赋</h2>
            <SegmentedControl
              value={talentTierIdx}
              ariaLabel="天赋等级"
              options={[{ value: 0, label: "1级" }, { value: 1, label: "2级" }]}
              onchange={(v) => (talentTierIdx = v)}
            />
          </div>
          <div class="atlas-stack">
            {#each combatOp.talents as tiers, idx (idx)}
              {const chosen = $derived(tiers[Math.min(talentTierIdx, tiers.length - 1)] ?? tiers[0])}
              {#if chosen}
                <div class="atlas-sub-card">
                  <div class="atlas-sub-top">
                    <strong>天赋 {idx + 1} {chosen.name}</strong>
                    <span class="ef-badge">{ELITE_LABELS[chosen.breakStage] ?? `E${chosen.breakStage}`}解锁</span>
                  </div>
                  <p class="atlas-pre-text">{chosen.desc}</p>
                </div>
              {/if}
            {/each}
          </div>
        </section>

        <section class="ef-panel atlas-card">
          <div class="atlas-card-head">
            <h2>潜能提升</h2>
            <span class="atlas-muted">1潜 - 5潜</span>
          </div>
          <div class="atlas-pot-list">
            {#each combatOp.potentials ?? [] as p (p.level)}
              <div class="atlas-pot-row">
                <div class="atlas-sub-top">
                  <span class="atlas-pot-lv font-display-num">{p.level}潜</span>
                  <strong>{p.name}</strong>
                  {#if p.ultCostMult && p.ultCostMult < 0.999}
                    <span class="ef-badge ef-badge--accent">能量 ×{p.ultCostMult.toFixed(2)}</span>
                  {/if}
                  {#if p.comboCdDelta && Math.abs(p.comboCdDelta) > 0.01}
                    <span class="ef-badge ef-badge--accent">
                      连携冷却 {p.comboCdDelta > 0 ? `+${p.comboCdDelta}` : p.comboCdDelta}s
                    </span>
                  {/if}
                </div>
                <p class="atlas-pre-text">{p.desc}</p>
              </div>
            {/each}
          </div>
        </section>
      </div>

      <section class="ef-panel atlas-card">
        <div class="atlas-card-head">
          <h2>推荐武器与基质</h2>
          <span class="atlas-muted">词条可直接跳转基质联刷</span>
        </div>
        <div class="atlas-two-col">
          {#each entry.recommendedWeapons as w (w.weaponId)}
            {const graduated = $derived(essenceGradSet.has(w.weaponId))}
            {const inList = $derived(essenceSelectedSet.has(w.weaponId))}
            <div class="atlas-wpn-card">
              <div class="atlas-wpn-top">
                <img src={w.combatWeapon.icon} alt={w.combatWeapon.name} class="atlas-wpn-img" decoding="async" />
                <div class="atlas-wpn-meta">
                  <div class="atlas-wpn-name-row">
                    <strong class="ef-trunc">{w.combatWeapon.name}</strong>
                    <span class="atlas-wpn-r tabular-nums" style:color={rarityColorVar(w.combatWeapon.rarity)}>{w.combatWeapon.rarity}★</span>
                    {#if w.isSignature}
                      <span class="ef-badge ef-badge--solid-accent">专武</span>
                    {:else if w.isPrimaryRecommended}
                      <span class="ef-badge">首推</span>
                    {/if}
                  </div>
                  <div class="atlas-muted tabular-nums">Lv.90 基础攻击 {w.atkAt90}</div>
                  {#if w.essenceWeapon}
                    <div class="atlas-wpn-pills"><EssenceTermPills terms={w.essenceWeapon.terms} /></div>
                  {/if}
                </div>
              </div>
              {#if w.skillDescsAtBase.length > 0}
                {const sk = $derived(w.skillDescsAtBase[w.skillDescsAtBase.length - 1])}
                <p class="atlas-wpn-desc"><strong>{sk.name}：</strong>{sk.desc}</p>
              {/if}
              {#if w.essenceWeapon}
                <div class="atlas-wpn-foot">
                  <span class="ef-trunc atlas-muted">{w.bestStop ? `${w.bestStop.spot.region} / ${w.bestStop.spot.shortName}` : "无匹配淤积点"}</span>
                  <div class="atlas-wpn-btns">
                    <button type="button" class={["ef-btn ef-btn--xs", graduated && "ef-badge--ok"]} onclick={() => account.toggleWeaponEssenceGraduated(w.weaponId)}>
                      <Check size={11} /><span>{graduated ? "已毕业" : "毕业"}</span>
                    </button>
                    <button type="button" class={["ef-btn ef-btn--xs", inList && "is-planned"]} onclick={() => account.toggleWeaponInEssenceList(w.weaponId)}>
                      {#if inList}<Check size={11} /><span>已入联刷</span>{:else}<Plus size={11} /><span>基质联刷</span>{/if}
                    </button>
                    <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.openEssenceForWeapon(w.weaponId)}>
                      <Crosshair size={11} /><span>去联刷</span>
                    </button>
                  </div>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      </section>

      {#if entry.matchingPresets.length > 0}
        <section class="ef-panel atlas-card">
          <div class="atlas-card-head">
            <h2>推荐配队 ({entry.matchingPresets.length})</h2>
            <span class="atlas-muted">点击队友头像可直接切换查看</span>
          </div>
          <div class="atlas-preset-grid">
            {#each entry.matchingPresets as preset (preset.id)}
              <div class="atlas-sub-card atlas-preset-card">
                <div class="atlas-sub-top">
                  <strong class="ef-trunc">{preset.name}</strong>
                  <span class="ef-badge">{preset.badge}</span>
                </div>
                <SquadLineupStrip
                  members={preset.members}
                  size="sm"
                  showWeapons
                  roster={account.profileRoster}
                  onSelectMember={(m) => selectOperator(m.operatorId)}
                />
                <p class="atlas-preset-desc">{preset.description}</p>
                <button type="button" class="ef-btn ef-btn--sm" onclick={() => account.openCombatWithPreset(preset.id)}>
                  <Swords size={12} /><span>载入排轴</span>
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      <div class="atlas-two-col">
        <section class="ef-panel atlas-card">
          <div class="atlas-card-head">
            <h2>帝江号基建技能</h2>
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.openDijiang()}>
              <Building2 size={12} /><span>前往排班</span>
            </button>
          </div>
          {#if shipOp && shipOp.skills.length > 0}
            <div class="atlas-stack">
              {#each shipOp.skills as s (s.skillId)}
                <div class="atlas-base-row">
                  {#if s.icon}<img src={s.icon} alt={s.name} class="atlas-base-icon" />{/if}
                  <div class="atlas-base-meta">
                    <div class="atlas-sub-top">
                      <strong>{s.name}</strong>
                      <span class="ef-badge">{s.roomName}</span>
                      <span class="atlas-muted tabular-nums">E{s.unlock}解锁</span>
                    </div>
                    <p class="atlas-pre-text">{s.desc}</p>
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <div class="ef-empty">无帝江号舱室技能</div>
          {/if}
        </section>

        <section class="ef-panel atlas-card">
          <div class="atlas-card-head"><h2>账号养成进度</h2></div>
          <div class="atlas-stack">
            <div class="atlas-prog-row">
              <div>
                <strong>干员名册</strong>
                <div class="atlas-muted tabular-nums">
                  {isOwned && rosterEntry
                    ? `已持有 / ${ELITE_LABELS[rosterEntry.elite] ?? `E${rosterEntry.elite}`} Lv.${rosterEntry.level} / 技能 ${rosterEntry.skills.map(formatSkillLevel).join("/")}`
                    : "未在名册中标为持有"}
                </div>
              </div>
              <button type="button" class="ef-btn ef-btn--sm" onclick={() => account.openRosterForOperator(combatOp.name)}>去编辑</button>
            </div>
            <div class="atlas-prog-row">
              <div>
                <strong>养成规划</strong>
                <div class="atlas-muted tabular-nums">
                  {plannedGoal && plannedCost
                    ? `E${plannedGoal.curElite} Lv.${plannedGoal.curLevel} → E${plannedGoal.targetElite} Lv.${plannedGoal.targetLevel}（约 ${Math.ceil(plannedCost.sanityEquiv)} 理智）`
                    : "尚未加入养成队列"}
                </div>
              </div>
              {#if plannedGoal}
                <button type="button" class="ef-btn ef-btn--sm is-planned" onclick={() => account.openPlannerForOperator(combatOp.name)}>查看规划</button>
              {:else}
                <button type="button" class="ef-btn ef-btn--sm" onclick={() => account.togglePlanOperator(combatOp.name)}>
                  <Plus size={12} /><span>加入规划</span>
                </button>
              {/if}
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  .atlas-layout { display: flex; flex-direction: column; gap: 1rem; }
  @media (min-width: 1024px) { .atlas-layout { flex-direction: row; align-items: flex-start; } }
  .atlas-mobile-bar {
    position: sticky; top: 2.75rem; z-index: 20;
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.5rem 0.625rem; border-radius: 6px;
    border: 1px solid var(--border); background: color-mix(in srgb, var(--surface) 95%, transparent);
    backdrop-filter: blur(10px);
  }
  @media (min-width: 1024px) { .atlas-mobile-bar { display: none; } }
  .atlas-mob-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .atlas-mob-meta { min-width: 0; }
  .atlas-mob-line { display: flex; align-items: center; gap: 0.35rem; }
  .atlas-mob-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .atlas-mob-rarity { font-size: 0.6875rem; font-weight: 700; }
  .atlas-mob-elem { font-size: 0.65rem; font-weight: 600; }
  .atlas-sidebar { display: none; }
  @media (min-width: 1024px) {
    .atlas-sidebar {
      position: sticky; top: 4.25rem; display: flex; flex-direction: column;
      width: 272px; flex-shrink: 0; max-height: calc(100vh - 5.25rem); padding: 0.75rem;
    }
  }
  .atlas-side-head {
    display: flex; align-items: center; justify-content: space-between;
    padding-bottom: 0.5rem; margin-bottom: 0.625rem; border-bottom: 1px solid var(--border-subtle);
  }
  .atlas-side-head h1 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .atlas-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1rem; }
  .atlas-hero { padding: 1rem; }
  .atlas-hero-top { display: flex; flex-direction: column; gap: 0.75rem; }
  @media (min-width: 640px) { .atlas-hero-top { flex-direction: row; align-items: flex-start; justify-content: space-between; } }
  .atlas-hero-id { display: flex; align-items: center; gap: 0.875rem; min-width: 0; }
  .atlas-portrait-box { position: relative; border-radius: 6px; overflow: hidden; border: 1px solid var(--border); flex-shrink: 0; }
  .atlas-rarity-bar { position: absolute; inset-inline: 0; bottom: 0; height: 3px; }
  .atlas-hero-meta { min-width: 0; display: flex; flex-direction: column; gap: 0.35rem; }
  .atlas-name-line { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.5rem; }
  .atlas-name-line h2 { margin: 0; font-size: 1.125rem; font-weight: 800; color: var(--ink); }
  .atlas-en { font-size: 0.75rem; color: var(--ink-muted); }
  .atlas-rarity { font-size: 0.875rem; font-weight: 700; }
  .atlas-tag-line { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .atlas-links { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
  .atlas-stats { margin-top: 1rem; padding-top: 0.75rem; border-top: 1px solid var(--border-subtle); }
  .atlas-stats-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.5rem; font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary); }
  .atlas-stats-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .atlas-stats-grid { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  .atlas-stat-card { padding: 0.5rem 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 55%, transparent); }
  .atlas-stat-card.is-main { border-color: color-mix(in srgb, var(--accent) 60%, transparent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .atlas-stat-k { display: flex; align-items: center; justify-content: space-between; font-size: 0.65rem; color: var(--ink-muted); }
  .atlas-stat-role { font-weight: 700; }
  .atlas-stat-v { margin-top: 2px; font-size: 0.9rem; font-weight: 700; color: var(--ink); }
  .atlas-sec { display: flex; flex-direction: column; gap: 0.625rem; }
  .atlas-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .atlas-sec-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .atlas-sec-ctrl { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .atlas-skills-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 1280px) { .atlas-skills-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .atlas-two-col { display: grid; grid-template-columns: 1fr; gap: 0.75rem; align-items: start; }
  @media (min-width: 1024px) { .atlas-two-col { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .atlas-card { padding: 0.875rem; }
  .atlas-card-head {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.5rem; margin-bottom: 0.625rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle);
  }
  .atlas-card-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .atlas-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .atlas-stack { display: flex; flex-direction: column; gap: 0.625rem; }
  .atlas-sub-card { padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .atlas-sub-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; font-size: 0.75rem; color: var(--ink); }
  .atlas-pre-text { margin: 0.35rem 0 0; white-space: pre-line; font-size: 0.75rem; line-height: 1.55; color: var(--ink-secondary); }
  .atlas-pot-list { display: flex; flex-direction: column; }
  .atlas-pot-row { padding: 0.5rem 0; border-bottom: 1px solid var(--border-subtle); }
  .atlas-pot-row:first-child { padding-top: 0; }
  .atlas-pot-row:last-child { padding-bottom: 0; border-bottom: 0; }
  .atlas-pot-lv { display: inline-flex; align-items: center; height: 1.25rem; padding: 0 0.375rem; border-radius: 3px; background: var(--ink); color: var(--surface); font-size: 0.65rem; font-weight: 700; }
  .atlas-wpn-card { display: flex; flex-direction: column; justify-content: space-between; gap: 0.5rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 42%, transparent); }
  .atlas-wpn-top { display: flex; align-items: flex-start; gap: 0.625rem; }
  .atlas-wpn-img { width: 2.75rem; height: 2.75rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); object-fit: contain; padding: 2px; flex-shrink: 0; }
  .atlas-wpn-meta { flex: 1; min-width: 0; }
  .atlas-wpn-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; font-size: 0.75rem; }
  .atlas-wpn-r { font-weight: 700; font-size: 0.6875rem; }
  .atlas-wpn-pills { margin-top: 0.25rem; }
  .atlas-wpn-desc { margin: 0; font-size: 0.6875rem; line-height: 1.45; color: var(--ink-secondary); }
  .atlas-wpn-foot { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle); }
  .atlas-wpn-btns { display: flex; align-items: center; gap: 0.25rem; flex-shrink: 0; }
  .atlas-preset-grid { display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 768px) { .atlas-preset-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (min-width: 1280px) { .atlas-preset-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .atlas-preset-card { display: flex; flex-direction: column; gap: 0.5rem; }
  .atlas-preset-desc { margin: 0; font-size: 0.6875rem; line-height: 1.5; color: var(--ink-secondary); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .atlas-base-row { display: flex; align-items: flex-start; gap: 0.625rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .atlas-base-icon { width: 1.75rem; height: 1.75rem; border-radius: 4px; background: var(--surface); object-fit: contain; padding: 2px; flex-shrink: 0; }
  .atlas-base-meta { flex: 1; min-width: 0; }
  .atlas-prog-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); font-size: 0.75rem; }
</style>
