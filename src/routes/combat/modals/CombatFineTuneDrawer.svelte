<script lang="ts">
  import { Lock, RotateCcw, Sparkles, TableProperties, X } from "@lucide/svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import {
    getCombatCatalog,
    getCombatOperator,
    PROGRESSION_SOURCE_LABELS,
  } from "#lib/domains/combat/catalog";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    maxSkillForElite,
    minBreakForLevel,
  } from "#lib/domains/planner/constants";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { clampInt } from "#lib/utils/math";
  import CombatEquipLoadoutGrid from "./CombatEquipLoadoutGrid.svelte";
  import ConsumablesEditor from "./ConsumablesEditor.svelte";
  import ExtraStatsEditor from "./ExtraStatsEditor.svelte";
  import SkillLevelsEditor from "./SkillLevelsEditor.svelte";
  import WeaponRankEditor from "./WeaponRankEditor.svelte";

  const FORGE_OPTIONS = [0, 1, 2, 3] as const;
  const POTENTIAL_OPTIONS = [0, 1, 2, 3, 4, 5].map((p) => ({
    value: p,
    label: p === 5 ? "5潜 (满潜)" : `${p}潜`,
    triggerLabel: `${p}潜`,
  }));
  const ELITE_OPTIONS = [
    { value: 0, label: "精零 (Lv.1-20)", triggerLabel: "精零" },
    { value: 1, label: "精一 (Lv.20-40)", triggerLabel: "精一" },
    { value: 2, label: "精二 (Lv.40-60)", triggerLabel: "精二" },
    { value: 3, label: "精三 (Lv.60-80)", triggerLabel: "精三" },
    { value: 4, label: "精四 (Lv.80-90)", triggerLabel: "精四" },
  ] as const;

  let {
    slotIndex,
    onClose,
    onOpenStatsInspector,
  }: {
    slotIndex: number | null;
    onClose: () => void;
    onOpenStatsInspector?: (slotIdx: number, tab: "attributes" | "equipment") => void;
  } = $props();

  const activeIdx = $derived(slotIndex ?? 0);
  const resolved = $derived(combatStore.resolvedSquad[activeIdx]);
  const operatorLabel = $derived(OPERATOR_META[resolved.operatorId].name);
  const op = $derived(getCombatOperator(resolved.operatorId));
  const weapon = $derived(getCombatCatalog().weapons[resolved.weaponId]);
  const rosterEntry = $derived(rosterStore.getEntry(resolved.operatorId));
  const masteryReport = $derived(
    combatStore.activeSolution?.masteryBySlot.find(
      (m) => m.slot === activeIdx && m.operatorId === resolved.operatorId,
    ),
  );
  const isEquipAutoScope = $derived(combatStore.state.gearScope !== "locked_only");
  const lockedEquipCount = $derived(resolved.equipSources.filter((s) => s === "locked").length);
  const lockedSuitName = $derived(
    resolved.userInput.suitOverride
      ? (getCombatCatalog().suits[resolved.userInput.suitOverride]?.name ?? resolved.userInput.suitOverride)
      : null,
  );
  const hasAnyEquipOverride = $derived(lockedEquipCount > 0 || resolved.suitSource === "locked");

  function handleEliteChange(nextElite: number) {
    const prevCap = maxSkillForElite(resolved.elite);
    const nextCap = maxSkillForElite(nextElite);
    const allAtCap = resolved.skillLevels.every((lv) => lv >= prevCap);
    const nextSkills = resolved.skillLevels.map((lv) =>
      allAtCap ? nextCap : Math.min(nextCap, lv),
    ) as [number, number, number, number];
    combatStore.updateSlot(
      activeIdx,
      { elite: nextElite, level: ELITE_MAX_LEVEL[nextElite] ?? 90, skillLevels: nextSkills },
      true,
    );
  }

  function handleLevelChange(lv: number) {
    const clamped = clampInt(lv, 1, 90, 90);
    const nextElite =
      clamped > (ELITE_MAX_LEVEL[resolved.elite] ?? 90) ||
      clamped < (ELITE_MIN_LEVEL[resolved.elite] ?? 1)
        ? minBreakForLevel(clamped)
        : resolved.elite;
    combatStore.updateSlot(activeIdx, { elite: nextElite, level: clamped }, true);
  }

  function syncFromRoster() {
    if (!rosterEntry?.owned) return;
    const rWpn = rosterEntry.weaponId ? getCombatCatalog().weapons[rosterEntry.weaponId] : undefined;
    const validWpn = rWpn && op && rWpn.weaponType === op.weaponType ? rWpn.id : undefined;
    combatStore.updateSlot(
      activeIdx,
      {
        elite: clampInt(rosterEntry.elite, 0, 4, resolved.elite),
        level: clampInt(rosterEntry.level, 1, 90, resolved.level),
        skillLevels: [0, 1, 2, 3].map((k) =>
          clampInt(rosterEntry.skills[k], 1, 12, resolved.skillLevels[k]),
        ) as [number, number, number, number],
        weaponLevel: clampInt(rosterEntry.weaponLevel, 1, 90, resolved.weaponLevel),
        ...(validWpn ? { weaponOverride: validWpn } : {}),
      },
      true,
    );
  }
</script>

{#if slotIndex !== null}
  <ResponsiveModal open={true} title="{operatorLabel} 配装与练度细调" maxWidth="38rem" {onClose}>
    {#snippet header()}
      <div class="cft-head">
        <div class="cft-head-id">
          <span class="cft-slot font-display-num">0{activeIdx + 1}</span>
          <OperatorAvatar name={resolved.operatorId} size="xs" />
          <span class="ef-trunc">{operatorLabel} 配装与练度细调</span>
        </div>
        <div class="cft-acts">
          {#if onOpenStatsInspector}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => onOpenStatsInspector(activeIdx, "equipment")}>
              <TableProperties size={11} />加成详单
            </button>
          {/if}
          <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭细调抽屉" onclick={onClose}>
            <X size={14} />
          </button>
        </div>
      </div>
    {/snippet}

    <div class="cft-body">
      <div class="cft-sec">
        <div class="cft-sec-head">
          <div class="cft-acts">
            <strong>金装配装</strong>
            {#if !isEquipAutoScope}
              <span class="ef-badge">手动设定</span>
            {:else if !hasAnyEquipOverride}
              <span class="ef-badge ef-badge--auto"><Sparkles size={10} />4件自动推荐</span>
            {:else}
              <span class="ef-badge ef-badge--accent">
                <Lock size={10} />
                {lockedSuitName ? `锁${lockedSuitName}3件` : `手动锁 ${lockedEquipCount}/4`}
              </span>
            {/if}
          </div>
          <div class="cft-acts">
            {#if hasAnyEquipOverride}
              <button type="button" class="ef-btn ef-btn--xs ef-btn--auto" onclick={() => combatStore.setSlotSuitOverride(activeIdx, null)}>
                <Sparkles size={10} />全恢复自动
              </button>
            {:else if isEquipAutoScope}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => combatStore.updateSlot(activeIdx, { suitOverride: null, equipOverrides: [...resolved.equipIds] })}
              >
                <Lock size={10} />全部锁定
              </button>
            {/if}
          </div>
        </div>
        <CombatEquipLoadoutGrid slotIndex={activeIdx} />
      </div>

      <div class="cft-sec cft-sep">
        <div class="cft-sec-head">
          <div class="cft-acts">
            <strong>练度与潜能</strong>
            <span class="ef-badge">{PROGRESSION_SOURCE_LABELS[combatStore.state.progressionSource]}</span>
          </div>
          <div class="cft-acts">
            <div class="cft-forge" role="group" aria-label="装备精锻等级">
              <span>精锻</span>
              <div class="cft-forge-seg">
                {#each FORGE_OPTIONS as f (f)}
                  <button
                    type="button"
                    class={[resolved.equipForge === f && "is-active"]}
                    onclick={() => combatStore.updateSlot(activeIdx, { equipForge: f }, true)}
                  >+{f}</button>
                {/each}
              </div>
            </div>
            {#if rosterEntry?.owned}
              <button type="button" class="ef-btn ef-btn--xs" onclick={syncFromRoster}>同步名册</button>
            {/if}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => combatStore.clearSlotOverrides(activeIdx)}>
              <RotateCcw size={10} />清除覆盖
            </button>
          </div>
        </div>

        <div class="cft-lv-card">
          <span class="cft-lv-id"><OperatorAvatar name={resolved.operatorId} size="xs" /><strong>干员</strong></span>
          <span class="cft-lv-ctrl">
            <SelectMenu value={resolved.potential} options={POTENTIAL_OPTIONS} ariaLabel="干员潜能" compact surface="raised" onchange={(p) => combatStore.updateSlot(activeIdx, { potential: p as 0 | 1 | 2 | 3 | 4 | 5 }, true)} />
            <SelectMenu value={resolved.elite} options={ELITE_OPTIONS} ariaLabel="精英阶段" compact surface="raised" onchange={handleEliteChange} />
            <LevelInput value={resolved.level} min={1} max={90} compact surface="raised" ariaLabel="干员等级" onchange={handleLevelChange} />
          </span>
        </div>

        <div class="cft-lv-card">
          <span class="cft-lv-id">
            {#if weapon}<EnhancedImg picture={getWeaponPicture(weapon.icon)} alt={weapon.name} class="cft-wpn-ic" />{/if}
            <strong class="ef-trunc">{weapon?.name ?? "武器"}</strong>
          </span>
          <LevelInput value={resolved.weaponLevel} min={1} max={90} compact surface="raised" ariaLabel="武器等级" onchange={(weaponLevel) => combatStore.updateSlot(activeIdx, { weaponLevel }, true)} />
        </div>

        <div class="cft-wpn-box">
          <WeaponRankEditor
            weaponId={resolved.weaponId}
            weaponRanks={resolved.weaponRanks}
            showHeader={false}
            onChangeRanks={(weaponRanks) => combatStore.updateSlot(activeIdx, { weaponRanks }, true)}
          />
        </div>

        <SkillLevelsEditor slotIndex={activeIdx} {masteryReport} />
      </div>

      <section class="cft-sec cft-sep">
        <ConsumablesEditor slotIndex={activeIdx} />
        <ExtraStatsEditor slotIndex={activeIdx} />
      </section>
    </div>
  </ResponsiveModal>
{/if}

<style>
  .cft-head { display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .cft-head-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.8rem; font-weight: 700; color: var(--ink); }
  .cft-slot { border-radius: 3px; background: var(--ink); padding: 2px 5px; font-size: 0.6875rem; color: var(--surface); }
  .cft-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; min-width: 0; }
  .cft-body, .cft-sec { display: flex; flex-direction: column; gap: 0.55rem; }
  .cft-sep { border-top: 1px solid var(--border-subtle); padding-top: 0.625rem; }
  .cft-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.75rem; }
  .cft-forge { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .cft-forge-seg { display: inline-flex; height: 1.5rem; align-items: center; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 2px; }
  .cft-forge-seg button { height: 100%; border: 0; border-radius: 2px; background: transparent; padding: 0 0.375rem; font-size: 0.656rem; color: var(--ink-muted); }
  .cft-forge-seg button.is-active { background: var(--surface); font-weight: 700; color: var(--ink); box-shadow: var(--shadow-xs); }
  .cft-lv-card {
    display: flex; min-height: 2.25rem; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.375rem; border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.25rem 0.5rem;
  }
  .cft-lv-id { display: inline-flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.75rem; }
  :global(.cft-wpn-ic) { width: 1.25rem; height: 1.25rem; border-radius: 3px; border: 1px solid var(--border-subtle); background: var(--surface); object-fit: contain; padding: 1px; }
  .cft-lv-ctrl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; }
  .cft-wpn-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.5rem; }
</style>
