<script lang="ts">
  import { Check, CircleAlert, Lock, SlidersHorizontal, Sparkles, Unlock } from "@lucide/svelte";
  import { detectActiveSuitId, getEquipStatChips } from "#lib/components/game/equip-helpers";
  import EquipThumb from "#lib/components/game/EquipThumb.svelte";
  import EquipTooltipContent from "#lib/components/game/EquipTooltipContent.svelte";
  import SuitLoadoutPicker from "#lib/components/game/SuitLoadoutPicker.svelte";
  import WeaponPicker from "#lib/components/game/WeaponPicker.svelte";
  import AlertIndicator from "#lib/components/ui/AlertIndicator.svelte";
  import Tooltip from "#lib/components/ui/Tooltip.svelte";
  import type { GearScope, OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import { getCombatOperator, getEquipById } from "#lib/domains/combat/catalog";
  import { hasExtraStats } from "#lib/domains/combat/loadout";
  import { inspectSlotLocks } from "#lib/domains/combat/locks";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { getWeaponMeta } from "#lib/domains/weapons/catalog";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { toastWithUndo } from "#lib/stores/history.svelte";
  import { rosterStore } from "#lib/stores/roster.svelte";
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
  const isWeaponAuto = $derived(locks.isWeaponAutoScope && !locks.weaponLocked);
  const isEquipAuto = $derived(locks.isEquipAutoScope && !hasEquipLock);
  const isWeaponUnowned = $derived(
    combatStore.state.progressionSource === "roster" &&
      Boolean(resolved.weaponId) &&
      !rosterStore.isWeaponOwned(resolved.weaponId),
  );
  const weaponName = $derived(
    resolved.weaponId ? (getWeaponMeta(resolved.weaponId)?.name ?? resolved.weaponId) : "",
  );
  const sharedWeaponPeers = $derived(
    combatStore.squadRosterGaps.sharedWeaponPeers[slotIndex] ?? [],
  );
  const isEmptyPoolFallback = $derived(
    combatStore.squadRosterGaps.emptyPoolFallbackSlots.includes(slotIndex),
  );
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

<div class="scg-block">
  <div class="scg-row">
    <div
      class={[
        "scg-gear-box",
        locks.weaponLocked && "ef-state--locked",
        isWeaponAuto && "ef-state--auto",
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
          isAuto={isWeaponAuto}
          isLocked={locks.weaponLocked}
          onchange={(wid) => combatStore.setSlotWeaponOverride(slotIndex, wid)}
          onSelectAuto={() => combatStore.setSlotWeaponOverride(slotIndex, null)}
          onUseOwnedPool={isWeaponUnowned && combatStore.state.weaponPoolMode !== "owned"
            ? () => combatStore.switchToOwnedWeaponPool()
            : undefined}
        />
      {/if}

      {#if isWeaponUnowned && !isWeaponPending}
        <AlertIndicator
          embedded
          tone="danger"
          label={`名册未持有「${weaponName}」`}
          title="名册未持有该武器"
          panelClass="scg-alert-pop"
        >
          {#snippet children({ close })}
            <div class="scg-alert-body" data-testid="weapon-unowned-popover-{slotIndex}">
              <div class="scg-alert-head">
                <CircleAlert size={13} aria-hidden="true" />
                <span>名册未持有「{weaponName}」</span>
              </div>
              <div class="scg-alert-acts">
                <button
                  type="button"
                  class="ef-btn ef-btn--xs ef-btn--primary"
                  onclick={() => {
                    const txId = rosterStore.setWeaponOwned(resolved.weaponId, true);
                    if (txId) toastWithUndo(`已将「${weaponName}」标记为已持有`, txId, "success");
                    close();
                  }}
                >
                  <Check size={11} />
                  <span>标记为已持有</span>
                </button>
                {#if combatStore.state.weaponPoolMode !== "owned"}
                  <button
                    type="button"
                    class="ef-btn ef-btn--xs"
                    onclick={() => {
                      combatStore.switchToOwnedWeaponPool();
                      close();
                    }}
                  >
                    <Sparkles size={11} />
                    <span>改用已有武器</span>
                  </button>
                {:else if locks.isWeaponAutoScope && locks.weaponLocked}
                  <button
                    type="button"
                    class="ef-btn ef-btn--xs"
                    onclick={() => {
                      combatStore.setSlotWeaponOverride(slotIndex, null);
                      close();
                    }}
                  >
                    <Sparkles size={11} />
                    <span>改用已有武器</span>
                  </button>
                {/if}
              </div>
            </div>
          {/snippet}
        </AlertIndicator>
      {/if}

      {#if isWeaponAuto && !isWeaponPending}
        <span class="scg-auto-mark" title="当前由求解器自动挑选武器" aria-hidden="true">
          <Sparkles size={10} />
        </span>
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

  {#if sharedWeaponPeers.length > 0 || isEmptyPoolFallback}
    <div class="scg-wpn-notes">
      {#if sharedWeaponPeers.length > 0}
        <span class="scg-note-txt">
          与 {sharedWeaponPeers.map((id) => OPERATOR_META[id].name).join("、")} 共用
        </span>
      {/if}
      {#if isEmptyPoolFallback}
        <span class="scg-note-txt">武器库无此类型，暂用基准</span>
      {/if}
    </div>
  {/if}

  <div class="scg-row">
    <div
      class={[
        "scg-gear-box",
        hasEquipLock && "ef-state--locked",
        isEquipAuto && "ef-state--auto",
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

      {#if isEquipAuto && !isEquipPending}
        <span class="scg-auto-mark" title="当前由求解器自动挑选金装" aria-hidden="true">
          <Sparkles size={10} />
        </span>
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
</div>

<style>
  .scg-block {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .scg-row { display: flex; height: 1.875rem; align-items: center; gap: 0.3rem; }
  .scg-gear-box {
    display: flex; height: 100%; min-width: 0; flex: 1; align-items: center;
    border-width: 1px;
    border-radius: var(--radius-sm);
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .scg-gear-box:not(.ef-state--locked):not(.ef-state--auto) {
    border-style: solid;
    border-color: var(--border);
    background: var(--surface-subtle);
  }
  .scg-gear-box:hover:not(.ef-state--locked):not(.ef-state--auto) {
    border-color: var(--border-strong);
    background: var(--surface-raised);
  }
  .scg-gear-box.ef-state--auto:hover {
    border-color: color-mix(in srgb, var(--auto) 52%, var(--border));
  }
  .scg-auto-mark {
    display: inline-flex;
    align-items: center;
    color: var(--auto);
    padding-right: 0.2rem;
    flex-shrink: 0;
  }
  .scg-wpn-notes {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.35rem;
    margin-top: -0.1rem;
    font-size: 0.625rem;
  }
  .scg-note-txt { color: var(--ink-muted); }
  .scg-alert-body {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .scg-alert-head {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--danger);
    line-height: 1.4;
  }
  .scg-alert-head :global(svg) {
    flex-shrink: 0;
  }
  .scg-alert-acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .scg-skel-box { display: flex; min-width: 0; flex: 1; align-items: center; padding: 0 0.375rem; }
  .scg-skel { width: 6rem; height: 0.85rem; }
  .scg-lock-toggle {
    display: inline-flex; height: 100%; flex-shrink: 0; align-items: center; justify-content: center; gap: 2px;
    border: 0; border-left: 1px solid var(--border-subtle);
    background: transparent; padding: 0 0.4rem; font-size: 0.625rem; font-weight: 700; color: var(--ink-muted);
    cursor: pointer;
    transition: color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .scg-lock-toggle:hover:not(:disabled) {
    color: var(--ink);
    background: color-mix(in srgb, var(--ink) 5%, transparent);
  }
  .scg-lock-toggle:disabled { opacity: 0.4; cursor: not-allowed; }
  .scg-lock-toggle.is-locked {
    border-left-color: color-mix(in srgb, var(--accent) 55%, transparent);
    color: var(--ink);
  }
  .scg-tune-btn {
    position: relative; height: 100%; flex-shrink: 0;
    padding: 0 0.5rem; font-size: 0.7rem; font-weight: 600;
  }
  .scg-tune-btn:not(.ef-btn--dark) { background: var(--surface-subtle); }
  .scg-tune-btn:not(.ef-btn--dark):hover { background: var(--surface-raised); }
  .scg-tune-btn.has-inputs::after {
    content: ""; position: absolute; top: 3px; right: 3px; width: 5px; height: 5px;
    border-radius: 50%; background: var(--accent-bright); box-shadow: 0 0 0 1px var(--border-strong);
  }
  .scg-equips {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.25rem;
  }
  .scg-eq {
    display: flex;
    height: 1.6rem;
    min-width: 0;
    align-items: center;
    gap: 0.25rem;
    border-radius: var(--radius-xs);
    border: 1px solid var(--border-subtle);
    background: var(--surface-subtle);
    padding: 0 0.3rem 0 0.22rem;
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
    border-color: color-mix(in srgb, var(--equip-gold-edge) 38%, var(--border));
    background: var(--surface-raised);
    color: var(--ink);
  }
  .scg-eq.is-suit:hover:not(.is-locked) {
    border-color: color-mix(in srgb, var(--equip-gold-edge) 68%, var(--border));
  }
  .scg-eq.is-locked,
  .scg-eq.is-locked:hover {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent-bg) 42%, var(--surface-raised));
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
    background: var(--surface);
    border: 1px solid var(--border-subtle);
    padding: 0 0.22rem;
    font-size: 0.59375rem;
    font-weight: 700;
    line-height: 1.3;
    color: var(--ink-muted);
  }
  .scg-eq-tag.is-charge {
    border-color: transparent;
    background: var(--auto-bg);
    color: var(--auto);
  }
  :global(.scg-eq-lock) {
    flex-shrink: 0;
    color: var(--accent-text);
  }
</style>
