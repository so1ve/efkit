<script lang="ts">
  import {
    CheckCircle2,
    ExternalLink,
    ListPlus,
    Lock,
    RotateCcw,
    Save,
    Sparkles,
    TableProperties,
  } from "@lucide/svelte";
  import EquipLoadoutGrid from "#lib/components/game/EquipLoadoutGrid.svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import PotentialSelect from "#lib/components/game/PotentialSelect.svelte";
  import WeaponRankEditor from "#lib/components/game/WeaponRankEditor.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { getCombatCatalog } from "#lib/domains/combat/catalog";
  import { inspectSlotLocks } from "#lib/domains/combat/locks";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import {
    clampSkillsForElite,
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    maxSkillForElite,
    minBreakForLevel,
  } from "#lib/domains/operators/progression";
  import { PROGRESSION_SOURCE_LABELS } from "#lib/i18n/combat-core";
  import { plannerHref, weaponHref } from "#lib/routes";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { plannerStore } from "#lib/stores/planner.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { clampInt } from "#lib/utils/math";
  import { ZH_ELITE_LABELS } from "../context";
  import ConsumablesEditor from "./ConsumablesEditor.svelte";
  import ExtraStatsEditor from "./ExtraStatsEditor.svelte";
  import SkillLevelsEditor from "./SkillLevelsEditor.svelte";

  const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
    { value: 0, label: "+0" },
    { value: 1, label: "+1" },
    { value: 2, label: "+2" },
    { value: 3, label: "+3" },
  ];
  const ELITE_OPTIONS = ZH_ELITE_LABELS.map((label, value) => ({
    value,
    label: `${label} (Lv.${ELITE_MIN_LEVEL[value] ?? 1}-${ELITE_MAX_LEVEL[value] ?? 90})`,
    triggerLabel: label,
  }));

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
  const panel = $derived(
    combatStore.activePanels.find((p) => p?.operatorId === resolved.operatorId) ?? null,
  );
  const operatorLabel = $derived(OPERATOR_META[resolved.operatorId].name);
  const weapon = $derived(getCombatCatalog().weapons[resolved.weaponId]);
  const rosterEntry = $derived(rosterStore.roster[resolved.operatorId]);
  const plannedGoal = $derived(
    plannerStore.plannedGoalsByOperator.get(resolved.operatorId) ?? null,
  );
  const masteryReport = $derived(
    combatStore.activeSolution?.masteryBySlot.find(
      (m) => m.slot === activeIdx && m.operatorId === resolved.operatorId,
    ),
  );
  const locks = $derived(inspectSlotLocks(resolved.userInput, combatStore.state.gearScope));
  const isEquipAutoScope = $derived(locks.isEquipAutoScope);
  const lockedEquipCount = $derived(locks.lockedEquipSlots.length);
  const lockedSuitName = $derived(
    locks.suitLocked && resolved.userInput.suitOverride
      ? resolved.userInput.suitOverride === "__scatter__"
        ? "散件混搭"
        : (getCombatCatalog().suits[resolved.userInput.suitOverride]?.name ??
            resolved.userInput.suitOverride)
      : null,
  );
  const hasAnyEquipOverride = $derived(locks.equipLockKind !== "none");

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
    const nextSkills = clampSkillsForElite(resolved.skillLevels, nextElite);
    combatStore.updateSlot(
      activeIdx,
      { elite: nextElite, level: clamped, skillLevels: nextSkills },
      true,
    );
  }
</script>

{#if slotIndex !== null}
  <ResponsiveModal open={true} title="{operatorLabel} 配装与练度细调" maxWidth="38rem" {onClose}>
    {#snippet titleExtra()}
      <span class="ef-badge ef-badge--dark font-display-num">0{activeIdx + 1}</span>
      <OperatorAvatar name={resolved.operatorId} size="xs" />
    {/snippet}

    {#snippet headerActions()}
      {#if onOpenStatsInspector}
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => onOpenStatsInspector(activeIdx, "equipment")}>
          <TableProperties size={11} />加成详单
        </button>
      {/if}
    {/snippet}

    <div class="cft-body">
      <div class="cft-sec">
        <div class="cft-sec-head">
          <div class="cft-acts">
            <strong>金装配装</strong>
            {#if !isEquipAutoScope}
              <span class="ef-badge">手动设定</span>
            {:else if !hasAnyEquipOverride}
              <span class="ef-badge"><Sparkles size={10} />4件自动推荐</span>
            {:else}
              <span class="ef-badge ef-badge--accent">
                <Lock size={10} />
                {#if lockedSuitName}
                  锁{lockedSuitName === "散件混搭" ? lockedSuitName : `${lockedSuitName}3件`}
                {:else if locks.equipLockKind === "full"}
                  已锁全部 4 件
                {:else}
                  手动锁 {lockedEquipCount}/4
                {/if}
              </span>
            {/if}
          </div>
          <div class="cft-acts">
            {#if isEquipAutoScope && locks.equipLockKind !== "full"}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => combatStore.updateSlot(activeIdx, { suitOverride: null, equipOverrides: [...resolved.equipIds] })}
              >
                <Lock size={10} />锁定当前 4 件
              </button>
            {/if}
            {#if hasAnyEquipOverride}
              <button type="button" class="ef-btn ef-btn--xs" onclick={() => combatStore.setSlotSuitOverride(activeIdx, null)}>
                <Sparkles size={10} />全恢复自动
              </button>
            {/if}
          </div>
        </div>
        <EquipLoadoutGrid
          operatorId={resolved.operatorId}
          equipIds={resolved.equipIds}
          equipSources={resolved.equipSources}
          isAutoScope={isEquipAutoScope}
          activeSuitId={panel?.activeSuitId ?? null}
          forge={resolved.equipForge}
          onSelectPiece={(eqSlot, eqId) =>
            combatStore.setSlotEquipOverride(activeIdx, eqSlot, eqId)}
          onToggleLock={(eqSlot) => {
            const locked = resolved.equipSources[eqSlot] === "locked";
            combatStore.setSlotEquipOverride(
              activeIdx,
              eqSlot,
              locked ? null : resolved.equipIds[eqSlot],
            );
          }}
        />
      </div>

      <div class="cft-sec cft-sep">
        <div class="cft-sec-head">
          <div class="cft-acts">
            <strong>练度与潜能</strong>
            <span class="ef-badge">{PROGRESSION_SOURCE_LABELS[combatStore.state.progressionSource]}</span>
            {#if combatStore.state.progressionSource === "roster" && !rosterEntry?.owned}
              <span class="ef-badge" title="名册未标记持有，当前按 0+1 基准计算">未持有</span>
            {/if}
          </div>
          <div class="cft-acts">
            <div class="cft-forge">
              <span>精锻</span>
              <SegmentedControl
                value={resolved.equipForge as 0 | 1 | 2 | 3}
                options={FORGE_OPTIONS}
                size="xs"
                ariaLabel="装备精锻等级"
                onchange={(equipForge) => combatStore.updateSlot(activeIdx, { equipForge }, true)}
              />
            </div>
            {#if rosterEntry?.owned}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => combatStore.syncSlotFromRoster(activeIdx)}
              >
                同步名册
              </button>
            {/if}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              title="将当前面板练度、潜能、武器与金装写回干员名册"
              onclick={() => combatStore.saveSlotToRoster(activeIdx)}
            >
              <Save size={10} />保存到名册
            </button>
            {#if plannedGoal}
              <a
                href={plannerHref()}
                class="ef-btn ef-btn--xs ef-btn--ok"
                title="前往养成规划查看或编辑目标"
              >
                <CheckCircle2 size={10} />
                <span>养成中 Lv.{plannedGoal.targetLevel}</span>
              </a>
            {:else}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                title="将此干员及当前武器加入养成规划队列"
                onclick={() =>
                  plannerStore.toggleOperator(resolved.operatorId, resolved.weaponId || undefined)}
              >
                <ListPlus size={10} />加入养成队列
              </button>
            {/if}
            {#if locks.hasAnyLock}
              <button type="button" class="ef-btn ef-btn--xs" onclick={() => combatStore.clearSlotOverrides(activeIdx)}>
                <RotateCcw size={10} />解锁本干员
              </button>
            {/if}
          </div>
        </div>

        <div class="ef-panel--subtle cft-lv-card">
          <span class="cft-lv-id"><OperatorAvatar name={resolved.operatorId} size="xs" /><strong>干员</strong></span>
          <span class="cft-lv-ctrl">
            <PotentialSelect value={resolved.potential} ariaLabel="干员潜能" compact surface="raised" onchange={(p) => combatStore.updateSlot(activeIdx, { potential: p }, true)} />
            <SelectMenu value={resolved.elite} options={ELITE_OPTIONS} ariaLabel="精阶" compact surface="raised" onchange={handleEliteChange} />
            <LevelInput value={resolved.level} min={1} max={90} compact surface="raised" ariaLabel="干员等级" onchange={handleLevelChange} />
          </span>
        </div>

        <div class="ef-panel--subtle cft-lv-card">
          <span class="cft-lv-id">
            {#if weapon}<EnhancedImg picture={getWeaponPicture(weapon.icon)} alt={weapon.name} class="cft-wpn-ic" />{/if}
            <strong class="ef-trunc">{weapon?.name ?? "武器"}</strong>
            {#if resolved.weaponId}
              <a href={weaponHref(resolved.weaponId)} class="ef-btn ef-btn--xs ef-btn--ghost" title="在武器库中查看此武器">
                <ExternalLink size={10} /><span>武器库</span>
              </a>
            {/if}
          </span>
          <LevelInput value={resolved.weaponLevel} min={1} max={90} compact surface="raised" ariaLabel="武器等级" onchange={(weaponLevel) => combatStore.updateSlot(activeIdx, { weaponLevel }, true)} />
        </div>

        <div class="ef-panel--subtle cft-wpn-box">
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
  .cft-acts { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; min-width: 0; }
  .cft-body, .cft-sec { display: flex; flex-direction: column; gap: 0.55rem; }
  .cft-sep { border-top: 1px solid var(--border-subtle); padding-top: 0.625rem; }
  .cft-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.75rem; }
  .cft-forge { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .cft-lv-card {
    display: flex; min-height: 2.25rem; flex-wrap: wrap; align-items: center; justify-content: space-between;
    gap: 0.375rem; border-color: var(--border); padding: 0.25rem 0.5rem;
  }
  .cft-lv-id { display: inline-flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.75rem; }
  :global(.cft-wpn-ic) { width: 1.25rem; height: 1.25rem; border-radius: var(--radius-xs); border: 1px solid var(--border-subtle); background: var(--surface); object-fit: contain; padding: 1px; }
  .cft-lv-ctrl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; }
  .cft-wpn-box { border-color: var(--border); padding: 0.5rem; }
</style>
