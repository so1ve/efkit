<script lang="ts">
  import { maxSkillNodesFor, type CatalogOperator } from "#lib/domains/dijiang/catalog";
  import { getEssenceCatalog } from "#lib/domains/essence/catalog";
  import { getBestSpotForSingleWeapon } from "#lib/domains/essence/route";
  import type { PlannerOperatorCatalog } from "#lib/domains/planner/catalog";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    maxSkillForElite,
    minBreakForLevel,
  } from "#lib/domains/planner/constants";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import SkillLevelSelect from "#lib/components/game/SkillLevelSelect.svelte";
  import WeaponEssenceBar from "#lib/components/game/WeaponEssenceBar.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";

  let {
    op,
    entry,
    effectiveWeaponId,
    catOp = undefined,
  }: {
    op: PlannerOperatorCatalog;
    entry: OperatorProfileEntry;
    effectiveWeaponId: string;
    catOp?: CatalogOperator;
  } = $props();

  const maxSk = $derived(maxSkillForElite(entry.elite));
  const activeNodes = $derived(
    new Set(entry.latestSpaceshipSkillNodes ?? (catOp ? maxSkillNodesFor(catOp, entry.elite) : [])),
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

  function setSkillLevel(idx: number, level: number) {
    const nextSkills = [...entry.skills] as [number, number, number, number];
    nextSkills[idx] = level;
    rosterStore.updateEntry(op.id, { skills: nextSkills });
  }

  function setWeaponLevel(lv: number) {
    const nextBreak =
      lv > ELITE_MAX_LEVEL[entry.weaponBreak] || lv < ELITE_MIN_LEVEL[entry.weaponBreak]
        ? minBreakForLevel(lv)
        : entry.weaponBreak;
    rosterStore.updateEntry(op.id, { weaponLevel: lv, weaponBreak: nextBreak });
  }

  function toggleShipNode(skillId: string, slot: number, unlock: number) {
    if (!catOp) return;
    const current = new Set(entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(catOp, entry.elite));
    const sameSlotIds = catOp.skills.filter((x) => x.slot === slot).map((x) => x.skillId);
    if (current.has(skillId)) current.delete(skillId);
    else {
      sameSlotIds.forEach((id) => current.delete(id));
      current.add(skillId);
    }
    const nextElite = Math.max(entry.elite, unlock);
    rosterStore.updateEntry(op.id, {
      elite: nextElite,
      level: Math.max(entry.level, ELITE_MIN_LEVEL[nextElite]),
      latestSpaceshipSkillNodes: [...current],
    });
  }
</script>

<div class="rcd-skills-grid">
  {#each op.skills.slice(0, 4) as sk, idx (`${sk.type}-${idx}`)}
    <div class="rcd-skill-cell">
      <span class="rcd-skill-label ef-trunc">{sk.type}</span>
      <SkillLevelSelect
        value={entry.skills[idx]}
        maxLevel={maxSk}
        surface="subtle"
        highlightMastery
        ariaLabel="{op.name} {sk.type} 等级"
        onchange={(v) => setSkillLevel(idx, v)}
      />
    </div>
  {/each}
</div>

<div class="rcd-wpn-section">
  <div class="rcd-wpn-row">
    <WeaponPicker
      operatorName={op.name}
      weaponId={effectiveWeaponId}
      fullWidth
      surface="subtle"
      onchange={(wid) => rosterStore.updateEntry(op.id, { weaponId: wid })}
    />
    <LevelInput
      value={entry.weaponLevel}
      min={1}
      max={90}
      surface="subtle"
      ariaLabel="{op.name} 武器等级"
      onchange={setWeaponLevel}
    />
  </div>
  {#if curEssenceWpn}
    <WeaponEssenceBar
      compact
      weapon={curEssenceWpn}
      stop={wpnBestStop}
      graduated={wpnEssenceGrad}
      inEssenceList={wpnInEssenceList}
      onToggleGraduated={() => essenceStore.toggleGraduated(curEssenceWpn.id)}
      onToggleInEssenceList={() => essenceStore.toggleSelected(curEssenceWpn.id)}
    />
  {/if}
</div>

{#if catOp && catOp.skills.length > 0}
  <div class="rcd-base-grid">
    {#each catOp.skills as s (s.skillId)}
      {const active = $derived(activeNodes.has(s.skillId))}
      {const pic = $derived(getSkillPicture(s.icon))}
      <button
        type="button"
        class={["rcd-base-btn", active && "is-active"]}
        title="{s.roomName} / {s.desc}"
        onclick={() => toggleShipNode(s.skillId, s.slot, s.unlock)}
      >
        {#if pic}<EnhancedImg picture={pic} alt="" class="rcd-base-icon" />{/if}
        <span class="ef-trunc rcd-base-name">{s.name}</span>
        <span class="rcd-base-unlock tabular-nums">E{s.unlock}</span>
      </button>
    {/each}
  </div>
{:else}
  <div class="rcd-base-empty">无帝江号舱室技能</div>
{/if}

<style>
  .rcd-skills-grid {
    display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.375rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .rcd-skill-cell { display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .rcd-skill-label { font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .rcd-wpn-section {
    display: flex; flex-direction: column; gap: 0.5rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .rcd-wpn-row { display: flex; align-items: center; gap: 0.375rem; }
  .rcd-base-grid {
    display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem;
    padding-top: 0.625rem; border-top: 1px solid var(--border-subtle);
  }
  .rcd-base-btn {
    display: flex; align-items: center; gap: 0.375rem; height: 1.75rem; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    color: var(--ink-muted); font-size: 0.6875rem; text-align: left;
  }
  .rcd-base-btn.is-active {
    border-color: var(--accent); background: var(--accent-bg);
    color: var(--ink); font-weight: 500;
  }
  :global(.rcd-base-icon) { width: 1rem; height: 1rem; border-radius: 3px; flex-shrink: 0; object-fit: cover; }
  .rcd-base-name { flex: 1; }
  .rcd-base-unlock { font-size: 0.625rem; color: var(--ink-muted); flex-shrink: 0; }
  .rcd-base-empty {
    display: flex; align-items: center; justify-content: center; height: 1.75rem;
    border-radius: 4px; border: 1px dashed var(--border-subtle);
    color: var(--ink-muted); font-size: 0.6875rem;
  }
</style>
