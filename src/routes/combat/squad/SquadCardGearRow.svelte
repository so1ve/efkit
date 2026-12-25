<script lang="ts">
  import { Lock, SlidersHorizontal, Unlock } from "@lucide/svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import type { GearScope, OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import { ATTR_LABELS, getCombatOperator } from "#lib/domains/combat/catalog";
  import { hasExtraStats } from "#lib/domains/combat/loadout";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { combatStore } from "#lib/stores/combat.svelte";
  import SuitLoadoutPicker from "./SuitLoadoutPicker.svelte";
  import WeaponPotentialControl from "./WeaponPotentialControl.svelte";

  let {
    slotIndex,
    resolved,
    gearScope,
    panel,
    isFineTuning,
    isWeaponPending = false,
    isEquipPending = false,
    onOpenFineTune,
  }: {
    slotIndex: number;
    resolved: ResolvedSlotLoadout;
    gearScope: GearScope;
    panel: OperatorPanelReport | null;
    isFineTuning: boolean;
    isWeaponPending?: boolean;
    isEquipPending?: boolean;
    onOpenFineTune: () => void;
  } = $props();

  const op = $derived(getCombatOperator(resolved.operatorId));
  const currentSuitId = $derived(panel?.activeSuitId ?? "__custom__");

  const isWeaponAutoScope = $derived(gearScope === "weapons_and_equips");
  const isEquipAutoScope = $derived(gearScope !== "locked_only");
  const weaponLocked = $derived(resolved.weaponSource === "locked");
  const suitLocked = $derived(resolved.suitSource === "locked");
  const lockedEquipCount = $derived(
    resolved.equipSources.filter((s) => s === "locked").length,
  );
  const allEquipsLocked = $derived(lockedEquipCount === 4);
  const hasAnyEquipOverride = $derived(suitLocked || lockedEquipCount > 0);
  const mainLabel = $derived(op ? ATTR_LABELS[op.mainAttr] : "主能力");
  const subLabel = $derived(op ? ATTR_LABELS[op.subAttr] : "副能力");
  const hasFineTuneInputs = $derived(
    resolved.userInput.tacticalItemAuto ||
      resolved.userInput.tacticalItemId !== null ||
      resolved.userInput.prebattlePotionAuto ||
      resolved.userInput.prebattlePotionId !== null ||
      hasExtraStats(resolved.userInput),
  );

  function toggleWeaponLock() {
    if (weaponLocked) {
      combatStore.setSlotWeaponOverride(slotIndex, null);
    } else if (resolved.weaponId) {
      combatStore.setSlotWeaponOverride(slotIndex, resolved.weaponId);
    }
  }

  function toggleEquipLock() {
    if (hasAnyEquipOverride) {
      combatStore.setSlotSuitOverride(slotIndex, null);
    } else if (currentSuitId !== "__custom__") {
      combatStore.setSlotSuitOverride(slotIndex, currentSuitId, false);
    } else {
      combatStore.updateSlot(slotIndex, {
        suitOverride: null,
        equipOverrides: [...resolved.equipIds],
      });
    }
  }
</script>

<div class="scg-row">
  <div
    class={[
      "scg-gear-box",
      weaponLocked ? "is-locked" : isWeaponAutoScope ? "is-auto" : "is-fixed",
    ]}
  >
    {#if isWeaponPending}
      <div class="scg-skel-box" data-testid="squad-weapon-skeleton-{slotIndex}"><span></span></div>
    {:else}
      <WeaponPicker
        operatorId={resolved.operatorId}
        weaponId={resolved.weaponId}
        fullWidth
        compactTrigger
        borderless
        onchange={(wid) => combatStore.setSlotWeaponOverride(slotIndex, wid)}
      />
    {/if}

    {#if isWeaponAutoScope || weaponLocked}
      <button
        type="button"
        aria-pressed={weaponLocked}
        aria-label={weaponLocked ? "解锁武器以恢复自动推荐" : "锁定当前推荐武器"}
        title={weaponLocked ? "已锁定武器，点击解锁恢复自动" : "未锁定（自动推荐），点击锁定当前武器"}
        disabled={isWeaponPending}
        class={["scg-lock-toggle", weaponLocked && "is-locked"]}
        onclick={toggleWeaponLock}
      >
        {#if weaponLocked}
          <Lock size={11} />
        {:else}
          <Unlock size={11} />
        {/if}
      </button>
    {/if}
  </div>

  <WeaponPotentialControl
    operatorId={resolved.operatorId}
    weaponId={resolved.weaponId}
    weaponRanks={resolved.weaponRanks}
    align="right"
    onChangeRanks={(nextRanks) => combatStore.updateSlot(slotIndex, { weaponRanks: nextRanks }, true)}
  />
</div>

<div class="scg-row">
  <div
    class={[
      "scg-gear-box",
      hasAnyEquipOverride ? "is-locked" : isEquipAutoScope ? "is-auto" : "is-fixed",
    ]}
  >
    {#if isEquipPending}
      <div class="scg-skel-box" data-testid="squad-suit-skeleton-{slotIndex}"><span></span></div>
    {:else}
      <SuitLoadoutPicker
        operatorId={resolved.operatorId}
        {currentSuitId}
        lockedSuitId={resolved.userInput.suitOverride}
        equipIds={resolved.equipIds}
        equipSources={resolved.equipSources}
        isAutoScope={isEquipAutoScope}
        forge={resolved.equipForge}
        {mainLabel}
        {subLabel}
        onSelectSuit={(suitId) =>
          combatStore.setSlotSuitOverride(slotIndex, suitId, !isEquipAutoScope)}
        onOpenPieceGrid={onOpenFineTune}
      />
    {/if}

    {#if isEquipAutoScope || hasAnyEquipOverride}
      <button
        type="button"
        aria-pressed={hasAnyEquipOverride}
        aria-label={hasAnyEquipOverride ? "解锁金装以恢复自动推荐" : "锁定当前推荐套装"}
        title={hasAnyEquipOverride ? "已锁定金装，点击解锁恢复全部自动" : "未锁定（自动推荐），点击锁定当前套装"}
        disabled={isEquipPending}
        class={["scg-lock-toggle", hasAnyEquipOverride && "is-locked"]}
        onclick={toggleEquipLock}
      >
        {#if hasAnyEquipOverride}
          <Lock size={11} />
          {#if lockedEquipCount > 0 && !allEquipsLocked}
            <span>{lockedEquipCount}/4</span>
          {/if}
        {:else}
          <Unlock size={11} />
        {/if}
      </button>
    {/if}
  </div>

  <button
    type="button"
    class={["scg-tune-btn", isFineTuning && "is-open", hasFineTuneInputs && "has-inputs"]}
    aria-expanded={isFineTuning}
    onclick={onOpenFineTune}
  >
    <SlidersHorizontal size={12} />
    <span>细调</span>
  </button>
</div>

<style>
  .scg-row { display: flex; height: 1.85rem; align-items: center; gap: 0.3rem; }
  .scg-gear-box {
    display: flex; height: 100%; min-width: 0; flex: 1; align-items: center;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .scg-gear-box.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .scg-gear-box.is-locked { border-color: var(--accent); background: var(--accent-bg); }
  .scg-skel-box { display: flex; min-width: 0; flex: 1; align-items: center; padding: 0 0.375rem; }
  .scg-skel-box span { width: 6rem; height: 0.85rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 75%, transparent); }
  .scg-lock-toggle {
    display: inline-flex; height: 100%; flex-shrink: 0; align-items: center; justify-content: center; gap: 2px;
    border: 0; border-left: 1px solid color-mix(in srgb, var(--auto-border) 70%, transparent);
    background: transparent; padding: 0 0.375rem; font-size: 0.625rem; font-weight: 700; color: var(--ink-muted);
  }
  .scg-lock-toggle:hover:not(:disabled) { color: var(--ink); }
  .scg-lock-toggle:disabled { opacity: 0.4; cursor: not-allowed; }
  .scg-lock-toggle.is-locked { border-left-color: color-mix(in srgb, var(--accent) 55%, transparent); color: var(--ink); }
  .scg-tune-btn {
    position: relative; display: inline-flex; height: 100%; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.45rem; font-size: 0.7rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap;
  }
  .scg-tune-btn:hover { border-color: var(--border-strong); color: var(--ink); }
  .scg-tune-btn.is-open { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .scg-tune-btn.has-inputs::after {
    content: ""; position: absolute; top: 2px; right: 2px; width: 5px; height: 5px;
    border-radius: 50%; background: var(--accent-bright); box-shadow: 0 0 0 1px var(--border-strong);
  }
</style>
