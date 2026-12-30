<script lang="ts">
  import { Lock, SlidersHorizontal, Unlock } from "@lucide/svelte";
  import { detectActiveSuitId, getEquipStatChips } from "#lib/components/game/equip-helpers";
  import EquipThumb from "#lib/components/game/EquipThumb.svelte";
  import EquipTooltipContent from "#lib/components/game/EquipTooltipContent.svelte";
  import SuitLoadoutPicker from "#lib/components/game/SuitLoadoutPicker.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import type { GearScope, OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator, getEquipById } from "#lib/domains/combat/catalog";
  import { hasExtraStats } from "#lib/domains/combat/loadout";
  import { inspectSlotLocks } from "#lib/domains/combat/locks";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import WeaponPotentialControl from "./WeaponPotentialControl.svelte";

  const EQUIP_SLOT_PARTS = [0, 1, 2, 2] as const;
  const EQUIP_SLOT_LABELS = ["护甲", "护手", "配件 1", "配件 2"] as const;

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
  const detectedSuitId = $derived(detectActiveSuitId(resolved.equipIds));
  const activeSuitId = $derived(panel?.activeSuitId ?? detectedSuitId);
  const currentSuitId = $derived(activeSuitId ?? "__custom__");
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
      locks.weaponLocked ? "ef-state--locked" : locks.isWeaponAutoScope ? "ef-state--auto" : "is-fixed",
    ]}
  >
    {#if isWeaponPending}
      <div class="scg-skel-box" data-testid="squad-weapon-skeleton-{slotIndex}"><span class="ef-skel scg-skel"></span></div>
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
      hasEquipLock ? "ef-state--locked" : locks.isEquipAutoScope ? "ef-state--auto" : "is-fixed",
    ]}
  >
    {#if isEquipPending}
      <div class="scg-skel-box" data-testid="squad-suit-skeleton-{slotIndex}"><span class="ef-skel scg-skel"></span></div>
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
        showMiniStrip={false}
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
    class={["ef-btn ef-btn--sm scg-tune-btn", isFineTuning && "ef-btn--dark", hasFineTuneInputs && "has-inputs"]}
    aria-expanded={isFineTuning}
    onclick={onOpenFineTune}
  >
    <SlidersHorizontal size={12} />
    <span>细调</span>
  </button>
</div>

<div class="scg-equips" data-testid="squad-equips-grid-{slotIndex}">
  {#if isEquipPending}
    {#each EQUIP_SLOT_PARTS as _part, idx (`eq-skel-${idx}`)}
      <div class="scg-eq scg-eq--skel"><span class="ef-skel scg-eq-skel"></span></div>
    {/each}
  {:else}
    {#each resolved.equipIds as eid, idx (`${eid}-${idx}`)}
      {const eq = $derived(getEquipById(eid))}
      {const part = $derived(EQUIP_SLOT_PARTS[idx] ?? 2)}
      {const inSuit = $derived(Boolean(activeSuitId && eq?.suitId && eq.suitId === activeSuitId))}
      {const isOffPiece = $derived(Boolean(activeSuitId && eq && eq.suitId !== activeSuitId))}
      {const isPieceLocked = $derived(locks.isEquipAutoScope && resolved.equipSources[idx] === "locked")}
      {const chips = $derived(getEquipStatChips(eq, resolved.equipForge, mainLabel, subLabel))}
      {const hasCharge = $derived(chips.some((c) => c.tone === "charge"))}
      <Tooltip side="top" delayDuration={180}>
        {#snippet child({ props })}
          <button
            {...props}
            type="button"
            class={[
              "scg-eq",
              inSuit && "is-suit",
              isOffPiece && "is-off",
              isPieceLocked && "is-locked",
            ]}
            aria-label="{EQUIP_SLOT_LABELS[idx]}：{eq ? eq.name : '未装备'}"
            onclick={onOpenFineTune}
          >
            <EquipThumb
              equipOrId={eq}
              {part}
              size="xs"
              inActiveSuit={inSuit}
              locked={isPieceLocked}
            />
            <span class="ef-trunc scg-eq-name">{eq ? eq.name : EQUIP_SLOT_LABELS[idx]}</span>
            {#if isPieceLocked}
              <Lock size={9} class="scg-eq-lock" />
            {:else if isOffPiece}
              <span class={["scg-eq-tag", hasCharge && "is-charge"]}>
                {hasCharge ? "散充" : "散"}
              </span>
            {:else if hasCharge}
              <span class="scg-eq-tag is-charge">充</span>
            {/if}
          </button>
        {/snippet}
        {#snippet content()}
          <EquipTooltipContent
            {eq}
            slotIndex={idx}
            {activeSuitId}
            forge={resolved.equipForge}
            {mainLabel}
            {subLabel}
            isAutoScope={locks.isEquipAutoScope}
            isLocked={isPieceLocked}
          />
        {/snippet}
      </Tooltip>
    {/each}
  {/if}
</div>

<style>
  .scg-row { display: flex; height: 1.85rem; align-items: center; gap: 0.3rem; }
  .scg-gear-box {
    display: flex; height: 100%; min-width: 0; flex: 1; align-items: center;
    border-width: 1px; border-radius: var(--radius-sm);
  }
  .scg-gear-box.is-fixed { border-style: solid; border-color: var(--border); background: var(--surface-subtle); }
  .scg-skel-box { display: flex; min-width: 0; flex: 1; align-items: center; padding: 0 0.375rem; }
  .scg-skel { width: 6rem; height: 0.85rem; }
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
    position: relative; height: 100%; flex-shrink: 0;
    padding: 0 0.45rem; font-size: 0.7rem; font-weight: 600;
  }
  .scg-tune-btn:not(.ef-btn--dark) { background: var(--surface-subtle); }
  .scg-tune-btn:not(.ef-btn--dark):hover { background: var(--surface-raised); }
  .scg-tune-btn.has-inputs::after {
    content: ""; position: absolute; top: 2px; right: 2px; width: 5px; height: 5px;
    border-radius: 50%; background: var(--accent-bright); box-shadow: 0 0 0 1px var(--border-strong);
  }
  .scg-equips {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.25rem;
  }
  .scg-eq {
    display: flex;
    height: 1.55rem;
    min-width: 0;
    align-items: center;
    gap: 0.25rem;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    padding: 0 0.3rem 0 0.2rem;
    text-align: left;
    color: var(--ink-secondary);
    cursor: pointer;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .scg-eq:hover {
    border-color: var(--border-strong);
    background: var(--surface-raised);
    color: var(--ink);
  }
  .scg-eq.is-suit {
    border-color: color-mix(in srgb, var(--accent) 36%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 32%, var(--surface-subtle));
    color: var(--ink);
  }
  .scg-eq.is-suit:hover {
    border-color: color-mix(in srgb, var(--accent) 62%, var(--border));
    background: color-mix(in srgb, var(--accent-bg) 52%, var(--surface-raised));
  }
  .scg-eq.is-locked {
    border-color: var(--accent);
  }
  .scg-eq--skel {
    pointer-events: none;
    padding: 0 0.3rem;
  }
  .scg-eq-skel {
    width: 100%;
    height: 0.72rem;
  }
  .scg-eq-name {
    min-width: 0;
    flex: 1;
    font-size: 0.6875rem;
    font-weight: 500;
    line-height: 1.2;
  }
  .scg-eq.is-suit .scg-eq-name {
    font-weight: 600;
  }
  .scg-eq-tag {
    flex-shrink: 0;
    border-radius: var(--radius-xs);
    background: var(--surface-raised);
    padding: 0 0.22rem;
    font-size: 0.59375rem;
    font-weight: 700;
    line-height: 1.35;
    color: var(--ink-muted);
  }
  .scg-eq-tag.is-charge {
    background: var(--auto-bg);
    color: var(--auto);
  }
  :global(.scg-eq-lock) {
    flex-shrink: 0;
    color: var(--accent-text);
  }
</style>
