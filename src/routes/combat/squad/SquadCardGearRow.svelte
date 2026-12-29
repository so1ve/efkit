<script lang="ts">
  import { Lock, SlidersHorizontal, Unlock } from "@lucide/svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import type { GearScope, OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator } from "#lib/domains/combat/catalog";
  import { hasExtraStats } from "#lib/domains/combat/loadout";
  import { inspectSlotLocks } from "#lib/domains/combat/locks";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import SuitLoadoutPicker from "#lib/components/game/SuitLoadoutPicker.svelte";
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
  const locks = $derived(inspectSlotLocks(resolved.userInput, gearScope));
  const hasEquipLock = $derived(locks.equipLockKind !== "none");
  const mainLabel = $derived(op ? ATTR_KEY_LABELS[op.mainAttr] : "主能力");
  const subLabel = $derived(op ? ATTR_KEY_LABELS[op.subAttr] : "副能力");
  const hasFineTuneInputs = $derived(
    resolved.userInput.tacticalItemAuto ||
      resolved.userInput.tacticalItemId !== null ||
      resolved.userInput.prebattlePotionAuto ||
      resolved.userInput.prebattlePotionId !== null ||
      hasExtraStats(resolved.userInput),
  );

  const equipLockTitle = $derived.by(() => {
    if (locks.equipLockKind === "suit") {
      return "已锁定 3 件套（散件自动最优），点击解锁恢复自动推荐";
    }
    if (locks.equipLockKind === "pieces") {
      return `已锁定 ${locks.lockedEquipSlots.length}/4 件金装，点击全部解锁恢复自动推荐`;
    }
    if (locks.equipLockKind === "full") {
      return "已锁定全部 4 件金装，点击解锁恢复自动推荐";
    }
    return "未锁定（自动推荐），点击锁定当前 3 件套";
  });

  function toggleWeaponLock() {
    if (!locks.isWeaponAutoScope) return;
    if (locks.weaponLocked) {
      combatStore.setSlotWeaponOverride(slotIndex, null);
    } else if (resolved.weaponId) {
      combatStore.setSlotWeaponOverride(slotIndex, resolved.weaponId);
    }
  }

  function toggleEquipLock() {
    if (!locks.isEquipAutoScope) return;
    if (hasEquipLock) {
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
      locks.weaponLocked ? "is-locked" : locks.isWeaponAutoScope ? "is-auto" : "is-fixed",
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
        allowAuto={locks.isWeaponAutoScope}
        isAuto={locks.isWeaponAutoScope && !locks.weaponLocked}
        isLocked={locks.weaponLocked}
        onchange={(wid) => combatStore.setSlotWeaponOverride(slotIndex, wid)}
        onSelectAuto={() => combatStore.setSlotWeaponOverride(slotIndex, null)}
      />
    {/if}

    {#if locks.isWeaponAutoScope}
      <button
        type="button"
        aria-pressed={locks.weaponLocked}
        aria-label={locks.weaponLocked ? "解锁武器以恢复自动推荐" : "锁定当前推荐武器"}
        title={locks.weaponLocked ? "已锁定武器，点击解锁恢复自动推荐" : "未锁定（自动推荐），点击锁定当前武器"}
        disabled={isWeaponPending}
        class={["scg-lock-toggle", locks.weaponLocked && "is-locked"]}
        onclick={toggleWeaponLock}
      >
        {#if locks.weaponLocked}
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
      hasEquipLock ? "is-locked" : locks.isEquipAutoScope ? "is-auto" : "is-fixed",
    ]}
  >
    {#if isEquipPending}
      <div class="scg-skel-box" data-testid="squad-suit-skeleton-{slotIndex}"><span></span></div>
    {:else}
      <SuitLoadoutPicker
        operatorId={resolved.operatorId}
        {currentSuitId}
        lockedSuitId={locks.suitLocked ? resolved.userInput.suitOverride : null}
        equipIds={resolved.equipIds}
        equipSources={resolved.equipSources}
        isAutoScope={locks.isEquipAutoScope}
        forge={resolved.equipForge}
        {mainLabel}
        {subLabel}
        onSelectSuit={(suitId) =>
          combatStore.setSlotSuitOverride(slotIndex, suitId, !locks.isEquipAutoScope)}
        onOpenPieceGrid={onOpenFineTune}
      />
    {/if}

    {#if locks.isEquipAutoScope}
      <button
        type="button"
        aria-pressed={hasEquipLock}
        aria-label={hasEquipLock ? "解锁金装以恢复自动推荐" : "锁定当前推荐套装"}
        title={equipLockTitle}
        disabled={isEquipPending}
        class={["scg-lock-toggle", hasEquipLock && "is-locked"]}
        onclick={toggleEquipLock}
      >
        {#if hasEquipLock}
          <Lock size={11} />
          {#if locks.equipLockKind === "pieces"}
            <span>{locks.lockedEquipSlots.length}/4</span>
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
    cursor: pointer;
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
