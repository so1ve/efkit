<script lang="ts">
  import { ArrowRight, Check, Plus, Sparkles } from "@lucide/svelte";
  import { getShipCatalogOperator, maxSkillNodesFor } from "#lib/domains/dijiang/catalog";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { getBestSpotForSingleWeapon } from "#lib/domains/essence/route";
  import type { OperatorAtlasEntry } from "#lib/domains/operators/atlas";
  import { defaultWeaponForOperator, getPlannerCatalog } from "#lib/domains/planner/catalog";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    maxSkillForElite,
    minBreakForLevel,
  } from "#lib/domains/planner/constants";
  import { computeGoalCost } from "#lib/domains/planner/cost";
  import { resolveGoalWithRoster, type UpgradeGoal } from "#lib/domains/planner/goal";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { plannerHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { ELITE_LABELS } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";

  let {
    entry,
    rosterEntry,
    plannedGoal,
  }: {
    entry: OperatorAtlasEntry;
    rosterEntry?: OperatorProfileEntry;
    plannedGoal?: UpgradeGoal;
  } = $props();

  const op = $derived(entry.op);
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const plannerOp = $derived(getPlannerCatalog().operators[op.id]);
  const catOp = $derived(getShipCatalogOperator(op.id));
  const maxSk = $derived(rosterEntry ? maxSkillForElite(rosterEntry.elite) : 12);
  const effectiveWeaponId = $derived(rosterEntry?.weaponId || defaultWeaponForOperator(op.id));
  const activeNodes = $derived(
    new Set(
      rosterEntry?.latestSpaceshipSkillNodes ??
        (catOp && rosterEntry ? maxSkillNodesFor(catOp, rosterEntry.elite) : []),
    ),
  );
  const curEssenceWpn = $derived(
    effectiveWeaponId ? getEssenceCatalog().weapons[effectiveWeaponId] : undefined,
  );
  const wpnEssenceGrad = $derived(
    curEssenceWpn ? essenceStore.graduatedWeaponIds.includes(curEssenceWpn.id) : false,
  );
  const wpnInEssenceList = $derived(
    curEssenceWpn ? essenceStore.selectedWeaponIds.includes(curEssenceWpn.id) : false,
  );
  const wpnBestStop = $derived(
    curEssenceWpn ? getBestSpotForSingleWeapon(curEssenceWpn.id) : null,
  );
  const resolvedGoal = $derived(
    plannedGoal ? resolveGoalWithRoster(plannedGoal, rosterEntry) : null,
  );
  const plannedCost = $derived(
    plannedGoal ? computeGoalCost(plannedGoal, rosterEntry) : null,
  );

  function setSkillLevel(idx: number, level: number) {
    if (!rosterEntry) return;
    const nextSkills = [...rosterEntry.skills] as [number, number, number, number];
    nextSkills[idx] = level;
    rosterStore.updateEntry(op.id, { skills: nextSkills });
  }

  function setAllSkills(level: number) {
    const capped = Math.min(level, maxSk);
    rosterStore.updateEntry(op.id, { skills: [capped, capped, capped, capped] });
  }

  function setWeaponLevel(lv: number) {
    if (!rosterEntry) return;
    const nextBreak =
      lv > ELITE_MAX_LEVEL[rosterEntry.weaponBreak] || lv < ELITE_MIN_LEVEL[rosterEntry.weaponBreak]
        ? minBreakForLevel(lv)
        : rosterEntry.weaponBreak;
    rosterStore.updateEntry(op.id, {
      ...(!rosterEntry.weaponId && effectiveWeaponId ? { weaponId: effectiveWeaponId } : {}),
      weaponLevel: lv,
      weaponBreak: nextBreak,
    });
  }

  function toggleShipNode(skillId: string, slot: number, unlock: number) {
    if (!catOp || !rosterEntry) return;
    const current = new Set(
      rosterEntry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(catOp, rosterEntry.elite),
    );
    const sameSlotIds = catOp.skills.filter((x) => x.slot === slot).map((x) => x.skillId);
    if (current.has(skillId)) current.delete(skillId);
    else {
      sameSlotIds.forEach((id) => current.delete(id));
      current.add(skillId);
    }
    const nextElite = Math.max(rosterEntry.elite, unlock);
    rosterStore.updateEntry(op.id, {
      elite: nextElite,
      level: Math.max(rosterEntry.level, ELITE_MIN_LEVEL[nextElite]),
      latestSpaceshipSkillNodes: [...current],
    });
  }
</script>

{#if !isOwned || !rosterEntry || !plannerOp}
  <section class="ef-panel obp-empty">
    <p>尚未持有 <strong>{op.name}</strong>，标记持有后可维护精阶、技能、武器与帝江号基建节点。</p>
    <button
      type="button"
      class="ef-btn ef-btn--primary"
      onclick={() => rosterStore.updateEntry(op.id, { owned: true })}
    >
      <Plus size={14} /><span>标记为已持有并配置练度</span>
    </button>
  </section>
{:else}
  <div class="obp-grid">
    <section class="ef-panel obp-sec">
      <div class="obp-head">
        <h2>等级与战斗技能</h2>
        <div class="obp-quick">
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            onclick={() =>
              rosterStore.updateEntry(op.id, {
                elite: 4,
                level: 90,
                skills: [12, 12, 12, 12],
                latestSpaceshipSkillNodes: catOp ? maxSkillNodesFor(catOp, 4) : undefined,
              })}
          >
            <Sparkles size={11} color="var(--accent)" /><span>满级满专三</span>
          </button>
        </div>
      </div>

      <StageLevelControl
        title="精阶与等级"
        stageLabels={ELITE_LABELS}
        stage={rosterEntry.elite}
        level={rosterEntry.level}
        ariaLabelPrefix="{op.name} 当前"
        onchange={(nextElite, nextLv) =>
          rosterStore.updateEntry(op.id, {
            elite: nextElite,
            level: nextLv,
            latestSpaceshipSkillNodes:
              nextElite !== rosterEntry.elite && catOp
                ? maxSkillNodesFor(catOp, nextElite)
                : rosterEntry.latestSpaceshipSkillNodes,
          })}
      />

      <div class="obp-subhead">
        <span>技能专精</span>
        <div class="obp-quick">
          <button type="button" class="ef-btn ef-btn--xs" onclick={() => setAllSkills(9)}>全 Lv.9</button>
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            disabled={maxSk < 12}
            onclick={() => setAllSkills(12)}
          >
            全专三
          </button>
        </div>
      </div>

      <div class="obp-skills">
        {#each plannerOp.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
          <div class="obp-skill-cell">
            <span class="obp-skill-label ef-trunc">{sk.type}</span>
            <SkillLevelSelect
              value={rosterEntry.skills[idx]}
              maxLevel={maxSk}
              surface="subtle"
              highlightMastery
              ariaLabel="{op.name} {sk.type} 等级"
              onchange={(v) => setSkillLevel(idx, v)}
            />
          </div>
        {/each}
      </div>
    </section>

    <section class="ef-panel obp-sec">
      <div class="obp-head">
        <h2>武器、基质与帝江号基建</h2>
      </div>

      <div class="obp-wpn-row">
        <WeaponPicker
          operatorId={op.id}
          weaponId={effectiveWeaponId}
          fullWidth
          surface="subtle"
          onchange={(wid) => rosterStore.updateEntry(op.id, { weaponId: wid })}
        />
        <LevelInput
          value={rosterEntry.weaponLevel}
          min={1}
          max={90}
          surface="subtle"
          ariaLabel="{op.name} 武器等级"
          onchange={setWeaponLevel}
        />
      </div>

      {#if curEssenceWpn}
        <WeaponEssenceBar
          weapon={curEssenceWpn}
          stop={wpnBestStop}
          graduated={wpnEssenceGrad}
          inEssenceList={wpnInEssenceList}
          onToggleGraduated={() => essenceStore.toggleGraduated(curEssenceWpn.id)}
          onToggleInEssenceList={() => essenceStore.toggleSelected(curEssenceWpn.id)}
        />
      {/if}

      <div class="obp-subhead">
        <span>帝江号基建技能节点</span>
      </div>

      {#if catOp && catOp.skills.length > 0}
        <div class="obp-base-grid">
          {#each catOp.skills as s (s.skillId)}
            {const active = $derived(activeNodes.has(s.skillId))}
            {const pic = $derived(getSkillPicture(s.icon))}
            <button
              type="button"
              class={["obp-base-btn", active && "is-active"]}
              title="{s.roomName} / {s.desc}"
              onclick={() => toggleShipNode(s.skillId, s.slot, s.unlock)}
            >
              {#if pic}<EnhancedImg picture={pic} alt="" class="obp-base-ic" />{/if}
              <div class="obp-base-meta">
                <div class="obp-base-top">
                  <span class="ef-trunc obp-base-name">{s.name}</span>
                  <span class="obp-base-room">{s.roomName} / E{s.unlock}</span>
                </div>
                <span class="obp-base-desc ef-trunc">{s.desc}</span>
              </div>
            </button>
          {/each}
        </div>
      {:else}
        <div class="obp-base-empty">该干员无帝江号舱室技能</div>
      {/if}

      <div class="obp-plan-bar">
        <div class="obp-plan-meta tabular-nums">
          <strong>养成规划联动</strong>
          <span>
            {resolvedGoal && plannedCost
              ? `E${resolvedGoal.curElite} Lv.${resolvedGoal.curLevel} → E${resolvedGoal.targetElite} Lv.${resolvedGoal.targetLevel}（约 ${Math.ceil(plannedCost.sanityEquiv)} 理智）`
              : "尚未加入养成规划队列"}
          </span>
        </div>
        <div class="obp-quick">
          <button
            type="button"
            class={["ef-btn ef-btn--xs", Boolean(plannedGoal) && "is-planned"]}
            onclick={() => plannerStore.toggleOperator(op.id, effectiveWeaponId || undefined)}
          >
            {#if plannedGoal}<Check size={11} /><span>移出队列</span>{:else}<Plus size={11} /><span>加入规划</span>{/if}
          </button>
          {#if plannedGoal}
            <a href={plannerHref()} class="ef-btn ef-btn--xs">
              <span>前往规划</span><ArrowRight size={11} />
            </a>
          {/if}
        </div>
      </div>
    </section>
  </div>
{/if}

<style>
  .obp-empty {
    display: flex; flex-direction: column; align-items: flex-start; gap: 0.75rem;
    padding: 1.25rem; font-size: 0.8125rem; color: var(--ink-secondary);
  }
  .obp-empty p { margin: 0; line-height: 1.6; }
  .obp-grid { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; }
  @media (min-width: 1024px) { .obp-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .obp-sec { display: flex; flex-direction: column; gap: 0.75rem; padding: 1rem; min-width: 0; }
  .obp-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .obp-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .obp-subhead {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary);
  }
  .obp-quick { display: flex; align-items: center; gap: 0.35rem; }
  .obp-skills { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .obp-skills { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .obp-skill-cell { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .obp-skill-label { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .obp-wpn-row { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  @media (max-width: 359px) {
    .obp-sec { padding: 0.75rem; }
    .obp-head, .obp-subhead, .obp-wpn-row { flex-wrap: wrap; }
  }
  .obp-base-grid { display: grid; grid-template-columns: 1fr; gap: 0.45rem; }
  .obp-base-btn {
    display: flex; align-items: center; gap: 0.5rem; width: 100%; padding: 0.45rem 0.6rem;
    border-radius: var(--radius-xs); border: 1px solid var(--border);
    background: var(--surface-subtle); text-align: left; color: var(--ink-secondary);
    transition: border-color 0.12s ease, background-color 0.12s ease;
  }
  .obp-base-btn:hover { border-color: var(--border-strong); }
  .obp-base-btn.is-active {
    border-color: var(--ok);
    background: color-mix(in srgb, var(--ok-bg) 55%, var(--surface));
    color: var(--ink);
  }
  :global(.obp-base-ic) { width: 1.5rem; height: 1.5rem; object-fit: contain; flex-shrink: 0; }
  .obp-base-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .obp-base-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .obp-base-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .obp-base-room { font-size: 0.6875rem; color: var(--ink-muted); flex-shrink: 0; }
  .obp-base-desc { font-size: 0.6875rem; color: var(--ink-muted); }
  .obp-base-empty { font-size: 0.75rem; color: var(--ink-muted); padding: 0.25rem 0; }
  .obp-plan-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .obp-plan-meta { display: flex; flex-direction: column; gap: 2px; font-size: 0.72rem; color: var(--ink-muted); }
  .obp-plan-meta strong { color: var(--ink-secondary); font-weight: 600; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
</style>
