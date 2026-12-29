<script lang="ts">
  import { ArrowRight, Check, Plus, RotateCcw, Sparkles } from "@lucide/svelte";
  import { toast } from "svelte-sonner";
  import EquipLoadoutGrid from "#lib/components/game/EquipLoadoutGrid.svelte";
  import PotentialSelect from "#lib/components/game/PotentialSelect.svelte";
  import ShipSkillNodeGrid from "#lib/components/game/ShipSkillNodeGrid.svelte";
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import SuitLoadoutPicker from "#lib/components/game/SuitLoadoutPicker.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import WeaponRankEditor from "#lib/components/game/WeaponRankEditor.svelte";
  import { detectActiveSuitId } from "#lib/components/game/equip-helpers";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import type { OperatorAtlasEntry } from "#lib/domains/atlas";
  import {
    getCombatOperator,
    isCombatCatalogLoaded,
  } from "#lib/domains/combat/catalog";
  import { pickRecommendedEquipSetForSuit } from "#lib/domains/combat/loadout";
  import { getShipCatalogOperator } from "#lib/domains/dijiang/catalog";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { getBestSpotForSingleWeapon } from "#lib/domains/essence/route";
  import {
    isWeaponEssenceFlawless,
    maxSkillForElite,
    type EquipForgeLevel,
  } from "#lib/domains/operators/progression";
  import { getPlannerCatalog } from "#lib/domains/planner/catalog";
  import { computeGoalCost } from "#lib/domains/planner/cost";
  import { resolveGoalWithRoster, type UpgradeGoal } from "#lib/domains/planner/goal";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { plannerHref } from "#lib/routes";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { BREAK_LABELS, ELITE_LABELS } from "#lib/utils/format";

  const FORGE_OPTIONS = (
    [0, 1, 2, 3] as const
  ).map((v) => ({ value: v as EquipForgeLevel, label: `+${v}` }));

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
  const built = $derived(
    rosterStore.resolveBuild(op.id, essenceStore.graduatedWeaponIds),
  );
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const plannerOp = $derived(getPlannerCatalog().operators[op.id]);
  const catOp = $derived(getShipCatalogOperator(op.id));
  const combatOp = $derived(
    isCombatCatalogLoaded() ? getCombatOperator(op.id) : undefined,
  );
  const mainLabel = $derived(combatOp ? ATTR_KEY_LABELS[combatOp.mainAttr] : "主能力");
  const subLabel = $derived(combatOp ? ATTR_KEY_LABELS[combatOp.subAttr] : "副能力");
  const maxSk = $derived(rosterEntry ? maxSkillForElite(rosterEntry.elite) : 12);
  const effectiveWeaponId = $derived(built.weaponId);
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
  const equipIdsTuple = $derived<[string, string, string, string]>(
    built.equipIds ? [...built.equipIds] : ["", "", "", ""],
  );
  const activeSuitId = $derived(detectActiveSuitId(equipIdsTuple));
  const resolvedGoal = $derived(
    plannedGoal
      ? resolveGoalWithRoster(plannedGoal, rosterEntry, rosterStore.weapons)
      : null,
  );
  const plannedCost = $derived(
    plannedGoal
      ? computeGoalCost(plannedGoal, rosterEntry, rosterStore.weapons)
      : null,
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

  function handleWeaponRanksChange(ranks: [number, number, number]) {
    if (!effectiveWeaponId) return;
    rosterStore.updateWeaponProgress(effectiveWeaponId, { ranks });
    const skillCount = weaponSkillCountFor(effectiveWeaponId);
    essenceStore.setGraduated(
      effectiveWeaponId,
      isWeaponEssenceFlawless(ranks, skillCount),
      false,
    );
  }

  function handleSelectSuit(suitId: string | null) {
    if (!suitId) {
      rosterStore.updateEntry(op.id, { equipIds: undefined });
      return;
    }
    const pieces = pickRecommendedEquipSetForSuit(
      { operatorId: op.id, roleIntent: "auto" },
      suitId,
    );
    rosterStore.updateEntry(op.id, { equipIds: pieces });
  }

  function handleSelectEquipPiece(slotIdx: 0 | 1 | 2 | 3, equipId: string | null) {
    const next: [string, string, string, string] = [...equipIdsTuple];
    next[slotIdx] = equipId ?? "";
    rosterStore.updateEntry(op.id, {
      equipIds: next.some(Boolean) ? next : undefined,
    });
  }

  function handleMaxBuild() {
    rosterStore.maxOperatorBuild(op.id, catOp);
    toast.success(`已将「${op.name}」与当前武器设为满级满专三`, {
      action: { label: "撤销", onClick: () => rosterStore.undo() },
    });
  }
</script>

{#if !isOwned || !rosterEntry || !plannerOp}
  <section class="ef-panel obp-empty">
    <p>尚未持有 <strong>{op.name}</strong>，标记持有后可维护精阶、潜能、技能、武器基质、金装与帝江号基建节点。</p>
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
    <div class="obp-col">
      <section class="ef-panel obp-sec">
        <div class="obp-head">
          <h2>干员养成</h2>
          <div class="obp-quick">
            <button type="button" class="ef-btn ef-btn--xs" onclick={handleMaxBuild}>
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
            })}
        />

        <div class="obp-inline-row">
          <span class="obp-field-lbl">潜能</span>
          <PotentialSelect
            value={rosterEntry.potential}
            ariaLabel="{op.name} 潜能"
            surface="subtle"
            highlighted={rosterEntry.potential > 0}
            onchange={(potential) => rosterStore.updateEntry(op.id, { potential })}
          />
        </div>

        <div class="obp-subhead">
          <span>技能等级</span>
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
          <h2>穿戴金装</h2>
          <div class="obp-quick">
            <span class="obp-field-lbl">精锻</span>
            <SegmentedControl
              value={built.equipForge}
              options={FORGE_OPTIONS}
              ariaLabel="{op.name} 金装精锻等级"
              onchange={(equipForge) => rosterStore.updateEntry(op.id, { equipForge })}
            />
            {#if built.equipIds}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                title="清除当前记录的金装"
                onclick={() => rosterStore.updateEntry(op.id, { equipIds: undefined })}
              >
                <RotateCcw size={11} /><span>清除</span>
              </button>
            {/if}
          </div>
        </div>

        <div class="obp-suit-box">
          <SuitLoadoutPicker
            operatorId={op.id}
            currentSuitId={activeSuitId ?? "__custom__"}
            equipIds={equipIdsTuple}
            isAutoScope={false}
            forge={built.equipForge}
            {mainLabel}
            {subLabel}
            onSelectSuit={handleSelectSuit}
          />
        </div>

        <EquipLoadoutGrid
          operatorId={op.id}
          equipIds={equipIdsTuple}
          isAutoScope={false}
          {activeSuitId}
          forge={built.equipForge}
          onSelectPiece={handleSelectEquipPiece}
        />
      </section>
    </div>

    <div class="obp-col">
      <section class="ef-panel obp-sec">
        <div class="obp-head">
          <h2>武器与基质</h2>
          <span class="ef-badge tabular-nums">
            {BREAK_LABELS[built.weapon.breakStage] ?? `突${built.weapon.breakStage}`} Lv.{built.weapon.level}
          </span>
        </div>

        <div class="obp-wpn-row">
          <WeaponPicker
            operatorId={op.id}
            weaponId={effectiveWeaponId}
            fullWidth
            surface="subtle"
            onchange={(wid) =>
              rosterStore.equipWeapon(op.id, wid, {
                graduated: essenceStore.graduatedWeaponIds.includes(wid),
              })}
          />
          <StageLevelControl
            stageLabels={BREAK_LABELS}
            stage={built.weapon.breakStage}
            level={built.weapon.level}
            showMilestones={false}
            inline
            ariaLabelPrefix="{op.name} 武器"
            onchange={(nextBreak, nextLv) =>
              rosterStore.updateWeaponProgress(effectiveWeaponId, {
                breakStage: nextBreak,
                level: nextLv,
              })}
          />
        </div>

        {#if effectiveWeaponId}
          <WeaponRankEditor
            weaponId={effectiveWeaponId}
            weaponRanks={built.weapon.ranks}
            showHeader={false}
            onChangeRanks={handleWeaponRanksChange}
          />
        {/if}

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
      </section>

      <section class="ef-panel obp-sec">
        <div class="obp-head">
          <h2>帝江号基建与养成规划</h2>
        </div>

        {#if catOp}
          <ShipSkillNodeGrid
            shipOp={catOp}
            elite={rosterEntry.elite}
            selectedNodes={rosterEntry.latestSpaceshipSkillNodes}
            variant="detailed"
          />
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
  </div>
{/if}

<style>
  .obp-empty {
    display: flex; flex-direction: column; align-items: flex-start; gap: 0.75rem;
    padding: 1.25rem; font-size: 0.8125rem; color: var(--ink-secondary);
  }
  .obp-empty p { margin: 0; line-height: 1.6; }
  .obp-grid { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .obp-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .obp-col { display: flex; flex-direction: column; gap: 1rem; min-width: 0; }
  .obp-sec { display: flex; flex-direction: column; gap: 0.75rem; padding: 1rem; min-width: 0; }
  .obp-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .obp-head h2 { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .obp-inline-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);
  }
  .obp-field-lbl { font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary); }
  .obp-subhead {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);
    font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary);
  }
  .obp-quick { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; }
  .obp-skills { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .obp-skills { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .obp-skill-cell { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .obp-skill-label { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .obp-wpn-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; min-width: 0; }
  .obp-wpn-row :global(.wp-wrap--full) { flex: 1 1 12.5rem; }
  .obp-suit-box {
    display: flex; align-items: center; min-height: 2rem; border-radius: var(--radius-xs);
    border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.125rem;
  }
  @media (max-width: 359px) {
    .obp-sec { padding: 0.75rem; }
    .obp-head, .obp-subhead { flex-wrap: wrap; }
  }
  .obp-base-empty { font-size: 0.75rem; color: var(--ink-muted); padding: 0.25rem 0; }
  .obp-plan-bar {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .obp-plan-meta { display: flex; flex-direction: column; gap: 2px; font-size: 0.72rem; color: var(--ink-muted); }
  .obp-plan-meta strong { color: var(--ink-secondary); font-weight: 600; }
  .is-planned { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); font-weight: 600; }
</style>
