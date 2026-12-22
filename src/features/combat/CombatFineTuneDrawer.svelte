<script lang="ts">
  import { ChevronDown, Lock, RotateCcw, Sparkles, TableProperties, X } from "@lucide/svelte";
  import {
    ATTR_LABELS,
    COMBAT_CATALOG,
    createOperatorLoadout,
    getCombatOperator,
    PROGRESSION_SOURCE_LABELS,
    syncLoadoutFromRoster,
    type GearScope,
    type OperatorMasteryPriorityReport,
    type OperatorPanelReport,
    type ProgressionSource,
    type SlotLoadoutState,
  } from "#lib/combat";
  import type { CombatEquipPieceDragPayload, CombatSuitDragPayload } from "#lib/dnd";
  import {
    ELITE_MAX_LEVEL,
    ELITE_MIN_LEVEL,
    formatSkillLevel,
    maxSkillForElite,
    minBreakForLevel,
  } from "#lib/planner-data";
  import type { OperatorProfileEntry } from "#lib/profile";
  import { LevelInput, OperatorAvatar, ResponsivePopover, SelectMenu } from "#ui/index";
  import CombatEquipLoadoutGrid from "./CombatEquipLoadoutGrid.svelte";
  import WeaponPotentialControl from "./WeaponPotentialControl.svelte";

  const FORGE_OPTIONS: readonly { value: 0 | 1 | 2 | 3; label: string }[] = [
    { value: 0, label: "+0" },
    { value: 1, label: "+1" },
    { value: 2, label: "+2" },
    { value: 3, label: "+3" },
  ];

  const ELITE_STAGE_OPTIONS: readonly { value: number; label: string; triggerLabel: string }[] = [
    { value: 0, label: "精零 (Lv.1-20)", triggerLabel: "精零" },
    { value: 1, label: "精一 (Lv.20-40)", triggerLabel: "精一" },
    { value: 2, label: "精二 (Lv.40-60)", triggerLabel: "精二" },
    { value: 3, label: "精三 (Lv.60-80)", triggerLabel: "精三" },
    { value: 4, label: "精四 (Lv.80-90)", triggerLabel: "精四" },
  ];

  const SKILL_SLOT_SPECS = [
    { idx: 0, key: "attack", slotLabel: "普攻", ring: "is-atk" },
    { idx: 1, key: "battle", slotLabel: "战技", ring: "is-bat" },
    { idx: 2, key: "combo", slotLabel: "连携", ring: "is-cmb" },
    { idx: 3, key: "ultimate", slotLabel: "终结", ring: "is-ult" },
  ] as const;

  let {
    slotIndex,
    anchorEl = null,
    loadout,
    gearScope = "keep_weapons",
    progressionSource = "benchmark_01",
    effectiveWeaponId = "",
    effectiveEquipIds,
    panel,
    masteryReport,
    rosterEntry,
    onDropEquipPiece,
    onChangeSlot,
    onClose,
    onOpenStatsInspector,
  }: {
    slotIndex: number;
    anchorEl?: HTMLElement | null;
    loadout: SlotLoadoutState;
    gearScope?: GearScope;
    progressionSource?: ProgressionSource;
    effectiveWeaponId?: string;
    effectiveEquipIds: [string, string, string, string];
    panel: OperatorPanelReport | null;
    masteryReport?: OperatorMasteryPriorityReport;
    rosterEntry?: OperatorProfileEntry;
    onDropSuit?: (payload: CombatSuitDragPayload) => void;
    onDropEquipPiece: (payload: CombatEquipPieceDragPayload, explicitEquipSlot?: 0 | 1 | 2 | 3) => void;
    onChangeSlot: (next: SlotLoadoutState, markCustomProgression?: boolean) => void;
    onClose: () => void;
    onOpenStatsInspector?: (tab?: "attributes" | "equipment") => void;
  } = $props();

  let open = $state(true);
  let openSkillIdx = $state<number | null>(null);
  let showExtras = $state(false);

  $effect(() => {
    if (
      loadout.extraAtkPct !== 0 ||
      loadout.extraElemDmg !== 0 ||
      loadout.extraCritRate !== 0 ||
      loadout.extraCritDmg !== 0 ||
      loadout.extraUltCharge !== 0 ||
      loadout.extraArtsIntensity !== 0
    ) {
      showExtras = true;
    }
  });

  const op = $derived(getCombatOperator(loadout.operatorId || loadout.operatorName));
  const currentWeapon = $derived(COMBAT_CATALOG.weapons[effectiveWeaponId || loadout.weaponId]);
  const mainLabel = $derived(op ? ATTR_LABELS[op.mainAttr] : "主能力");
  const subLabel = $derived(op ? ATTR_LABELS[op.subAttr] : "副能力");
  const forge = $derived(loadout.equipForge ?? 3);

  const isEquipAutoScope = $derived(gearScope !== "locked_only");
  const lockedEquipCount = $derived(loadout.equipLocked.filter(Boolean).length);
  const lockedSuitName = $derived(
    loadout.lockedSuitId ? (COMBAT_CATALOG.suits[loadout.lockedSuitId]?.name ?? loadout.lockedSuitId) : null
  );
  const hasAnyEquipOverride = $derived(lockedEquipCount > 0 || Boolean(loadout.lockedSuitId));
  const hasExtraOverrides = $derived(
    loadout.extraAtkPct !== 0 ||
      loadout.extraElemDmg !== 0 ||
      loadout.extraCritRate !== 0 ||
      loadout.extraCritDmg !== 0 ||
      loadout.extraUltCharge !== 0 ||
      loadout.extraArtsIntensity !== 0
  );

  function handleEliteChange(nextElite: number) {
    const prevMaxSk = maxSkillForElite(loadout.elite);
    const nextMaxSk = maxSkillForElite(nextElite);
    const wasAllAtStageCap = loadout.skillLevels.every((lv) => lv >= prevMaxSk);
    const nextSkills = loadout.skillLevels.map((lv) =>
      wasAllAtStageCap ? nextMaxSk : Math.min(nextMaxSk, lv)
    ) as [number, number, number, number];
    onChangeSlot({ ...loadout, elite: nextElite, level: ELITE_MAX_LEVEL[nextElite] ?? 90, skillLevels: nextSkills }, true);
  }

  function handleOpLevelChange(rawLv: number) {
    const clamped = Math.max(1, Math.min(90, rawLv));
    const nextElite =
      clamped > (ELITE_MAX_LEVEL[loadout.elite] ?? 90) || clamped < (ELITE_MIN_LEVEL[loadout.elite] ?? 1)
        ? minBreakForLevel(clamped)
        : loadout.elite;
    onChangeSlot({ ...loadout, elite: nextElite, level: clamped }, true);
  }
</script>

<ResponsivePopover
  bind:open
  title="{loadout.operatorName} 配装与练度细调"
  {anchorEl}
  align={slotIndex >= 2 ? "end" : "start"}
  sideOffset={6}
  panelClass="cft-panel"
  onClose={onClose}
>
  {#snippet mobileHeader()}
    <div class="cft-mob-head">
      <div class="cft-mob-id">
        <span class="cft-slot-tag font-display-num">0{slotIndex + 1}</span>
        <OperatorAvatar name={loadout.operatorName} size="xs" />
        <span class="ef-trunc">{loadout.operatorName} 配装与练度细调</span>
      </div>
      <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭细调抽屉" onclick={onClose}>
        <X size={14} />
      </button>
    </div>
  {/snippet}

  <div class="cft-body">
    <div class="cft-sec">
      <div class="cft-sec-head">
        <div class="cft-sec-left">
          <strong>金装配装</strong>
          {#if !isEquipAutoScope}
            <span class="ef-badge">手动设定</span>
          {:else if !hasAnyEquipOverride}
            <span class="cft-auto-pill"><Sparkles size={10} />4件自动推荐</span>
          {:else}
            <span class="cft-lock-pill">
              <Lock size={10} />
              {#if lockedSuitName && lockedEquipCount === 0}
                锁{lockedSuitName}3件 (第4件自动)
              {:else if lockedSuitName}
                锁{lockedSuitName} + {lockedEquipCount}/4
              {:else}
                已手动锁定 {lockedEquipCount}/4
              {/if}
            </span>
          {/if}
        </div>
        <div class="cft-sec-btns">
          {#if onOpenStatsInspector}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => onOpenStatsInspector("equipment")}>
              <TableProperties size={11} />加成详单
            </button>
          {/if}
          {#if isEquipAutoScope}
            {#if hasAnyEquipOverride}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => onChangeSlot({ ...loadout, equipIds: [...effectiveEquipIds], lockedSuitId: null, equipLocked: [false, false, false, false] })}
              >
                <Sparkles size={10} />全恢复自动
              </button>
            {:else}
              <button
                type="button"
                class="ef-btn ef-btn--xs"
                onclick={() => onChangeSlot({ ...loadout, equipIds: [...effectiveEquipIds], equipLocked: [true, true, true, true] })}
              >
                <Lock size={10} />全部锁定
              </button>
            {/if}
          {/if}
          <button type="button" class="ef-btn ef-btn--xs ef-btn--icon cft-desk-x" aria-label="收起细调" onclick={onClose}>
            <X size={13} />
          </button>
        </div>
      </div>

      <CombatEquipLoadoutGrid
        operatorSlotIndex={slotIndex}
        operatorName={loadout.operatorName}
        {effectiveEquipIds}
        equipLocked={loadout.equipLocked}
        isAutoScope={isEquipAutoScope}
        activeSuitId={panel?.activeSuitId}
        {forge}
        {mainLabel}
        {subLabel}
        onSelectEquip={(idx, nextId) => {
          const nextEquips: [string, string, string, string] = [...effectiveEquipIds];
          nextEquips[idx] = nextId;
          const nextLocks: [boolean, boolean, boolean, boolean] = [...loadout.equipLocked];
          nextLocks[idx] = true;
          onChangeSlot({ ...loadout, equipIds: nextEquips, equipLocked: nextLocks });
        }}
        onToggleLock={(idx) => {
          const nextEquips: [string, string, string, string] = [...effectiveEquipIds];
          const nextLocks: [boolean, boolean, boolean, boolean] = [...loadout.equipLocked];
          nextLocks[idx] = !nextLocks[idx];
          onChangeSlot({ ...loadout, equipIds: nextEquips, equipLocked: nextLocks });
        }}
        onDropPiece={(payload, idx) => onDropEquipPiece(payload, idx)}
      />
    </div>

    <div class="cft-sec cft-sec--sep">
      <div class="cft-sec-head">
        <div class="cft-sec-left">
          <strong>练度设定</strong>
          <span class="ef-badge">{PROGRESSION_SOURCE_LABELS[progressionSource]} / 满天赋</span>
        </div>
        <div class="cft-sec-btns">
          <div class="cft-forge" role="group" aria-label="{loadout.operatorName} 装备精锻等级">
            <span>精锻</span>
            <div class="cft-forge-seg">
              {#each FORGE_OPTIONS as opt (opt.value)}
                <button
                  type="button"
                  class={[loadout.equipForge === opt.value && "is-active"]}
                  onclick={() => onChangeSlot({ ...loadout, equipForge: opt.value }, true)}
                >{opt.label}</button>
              {/each}
            </div>
          </div>
          {#if rosterEntry?.owned}
            <button type="button" class="ef-btn ef-btn--xs" onclick={() => onChangeSlot(syncLoadoutFromRoster(loadout, rosterEntry), true)}>名册</button>
          {/if}
          <button
            type="button"
            class="ef-btn ef-btn--xs"
            onclick={() => {
              const reset = createOperatorLoadout(loadout.operatorName, undefined, "auto");
              onChangeSlot({ ...reset, weaponLocked: false, lockedSuitId: null, equipLocked: [false, false, false, false] });
            }}
          >
            <RotateCcw size={10} />重置
          </button>
        </div>
      </div>

      <div class="cft-lv-grid">
        <div class="cft-lv-card">
          <span class="cft-lv-id"><OperatorAvatar name={loadout.operatorName} size="xs" /><strong>干员</strong></span>
          <span class="cft-lv-ctrl">
            <SelectMenu value={loadout.elite} options={ELITE_STAGE_OPTIONS} ariaLabel="{loadout.operatorName} 精英阶段" compact surface="raised" onchange={handleEliteChange} />
            <LevelInput value={loadout.level} min={1} max={90} compact surface="raised" ariaLabel="{loadout.operatorName}等级" onchange={handleOpLevelChange} />
          </span>
        </div>
        <div class="cft-lv-card">
          <span class="cft-lv-id">
            {#if currentWeapon?.icon}<img src={currentWeapon.icon} alt={currentWeapon.name} loading="lazy" draggable="false" class="cft-wpn-ic" />{/if}
            <strong>武器</strong>
          </span>
          <span class="cft-lv-ctrl">
            <WeaponPotentialControl
              operatorName={loadout.operatorName}
              weaponId={effectiveWeaponId || loadout.weaponId}
              weaponRanks={loadout.weaponRanks}
              align="right"
              onChangeRanks={(nextRanks) => onChangeSlot({ ...loadout, weaponRanks: nextRanks }, true)}
            />
            <LevelInput
              value={loadout.weaponLevel}
              min={1}
              max={90}
              compact
              surface="raised"
              ariaLabel="{loadout.operatorName} 武器等级"
              onchange={(wlv) => onChangeSlot({ ...loadout, weaponLevel: wlv }, true)}
            />
          </span>
        </div>
      </div>

      <div class="cft-skills-sec">
        <div class="cft-sec-head">
          <span class="cft-sub-lbl">技能专精</span>
          {#if masteryReport}
            <span class="ef-badge" title="本轴 Lv.9 -> 全专三总提升: 全队秒伤 +{masteryReport.fullM3TeamGainPct.toFixed(1)}%">
              优先级 <strong>{masteryReport.expression}</strong>
            </span>
          {/if}
        </div>
        <div class="cft-skill-grid">
          {#each SKILL_SLOT_SPECS as spec (spec.key)}
            {const skEntry = $derived(op?.skills[spec.key])}
            {const val = $derived(loadout.skillLevels[spec.idx])}
            {const mastery = $derived(masteryReport?.skills[spec.idx])}
            {const isOpen = $derived(openSkillIdx === spec.idx)}
            <div class="cft-sk-wrap">
              <button
                type="button"
                class={["cft-sk-card", isOpen && "is-open"]}
                onclick={() => (openSkillIdx = isOpen ? null : spec.idx)}
              >
                {#if mastery && mastery.priorityTier > 0}
                  <span class={["cft-sk-tier", `is-t${mastery.priorityTier}`]}>{mastery.tierLabel}</span>
                {/if}
                <span class={["cft-sk-ring", spec.ring]}>
                  {#if skEntry?.icon}<img src={skEntry.icon} alt="" loading="lazy" draggable="false" />{/if}
                </span>
                <span class="cft-sk-meta">
                  <small>{spec.slotLabel}</small>
                  <strong class="tabular-nums">{formatSkillLevel(val)}</strong>
                </span>
              </button>
              {#if isOpen}
                <div class="cft-sk-pop">
                  <div class="cft-sk-nums">
                    {#each [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] as lv (lv)}
                      <button
                        type="button"
                        class={[val === lv && "is-active"]}
                        onclick={() => {
                          const next: [number, number, number, number] = [...loadout.skillLevels];
                          next[spec.idx] = lv;
                          onChangeSlot({ ...loadout, skillLevels: next }, true);
                          openSkillIdx = null;
                        }}
                      >{formatSkillLevel(lv)}</button>
                    {/each}
                  </div>
                  <div class="cft-sk-batch">
                    <button type="button" onclick={() => { onChangeSlot({ ...loadout, skillLevels: [9, 9, 9, 9] }, true); openSkillIdx = null; }}>全设 Lv.9</button>
                    <button type="button" onclick={() => { onChangeSlot({ ...loadout, skillLevels: [12, 12, 12, 12] }, true); openSkillIdx = null; }}>全设专三</button>
                  </div>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      </div>

      <div class="cft-extras">
        <div class="cft-sec-head">
          <button type="button" class="cft-extra-toggle" aria-expanded={showExtras} onclick={() => (showExtras = !showExtras)}>
            <span class={["cft-chev", showExtras && "is-open"]}><ChevronDown size={12} /></span>
            <span>料理与额外面板输入</span>
            {#if hasExtraOverrides}<span class="ef-badge">已填入</span>{/if}
          </button>
          {#if hasExtraOverrides}
            <button
              type="button"
              class="ef-btn ef-btn--xs"
              onclick={() => onChangeSlot({ ...loadout, extraAtkPct: 0, extraElemDmg: 0, extraCritRate: 0, extraCritDmg: 0, extraUltCharge: 0, extraArtsIntensity: 0 })}
            >清零</button>
          {/if}
        </div>
        {#if showExtras}
          <div class="cft-extra-grid">
            {#each [["extraAtkPct", "攻击%"], ["extraElemDmg", "增伤%"], ["extraCritRate", "暴击%"], ["extraCritDmg", "暴伤%"], ["extraUltCharge", "充能%"], ["extraArtsIntensity", "技艺"]] as const as [field, lbl] (field)}
              <label class="cft-extra-in">
                <span>{lbl}</span>
                <input
                  type="number"
                  step="0.1"
                  value={loadout[field]}
                  aria-label="{loadout.operatorName} 额外{lbl}"
                  onchange={(e) => onChangeSlot({ ...loadout, [field]: Number((e.currentTarget as HTMLInputElement).value) || 0 })}
                />
              </label>
            {/each}
          </div>
        {/if}
      </div>
    </div>
  </div>
</ResponsivePopover>

<style>
  :global(.cft-panel) { width: min(440px, calc(100vw - 1rem)); padding: 0.625rem; }
  .cft-mob-head { display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .cft-mob-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .cft-slot-tag { border-radius: 3px; background: var(--ink); padding: 2px 5px; font-size: 0.6875rem; color: var(--surface); }
  .cft-body { display: flex; flex-direction: column; gap: 0.625rem; }
  .cft-sec { display: flex; flex-direction: column; gap: 0.45rem; }
  .cft-sec--sep { border-top: 1px solid var(--border-subtle); padding-top: 0.5rem; }
  .cft-sec-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.375rem; font-size: 0.75rem; }
  .cft-sec-left, .cft-sec-btns { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; min-width: 0; }
  .cft-auto-pill {
    display: inline-flex; align-items: center; gap: 2px; border-radius: 3px;
    border: 1px dashed var(--auto-border); background: var(--auto-bg);
    padding: 1px 5px; font-size: 0.625rem; font-weight: 600; color: var(--auto);
  }
  .cft-lock-pill {
    display: inline-flex; align-items: center; gap: 2px; border-radius: 3px;
    border: 1px solid var(--accent); background: var(--accent-bg);
    padding: 1px 5px; font-size: 0.625rem; font-weight: 700; color: var(--ink);
  }
  .cft-desk-x { display: none; }
  @media (min-width: 640px) { .cft-desk-x { display: inline-flex; } }
  .cft-forge { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .cft-forge-seg {
    display: inline-flex; height: 1.5rem; align-items: center; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle); padding: 2px;
  }
  .cft-forge-seg button {
    height: 100%; border: 0; border-radius: 2px; background: transparent;
    padding: 0 0.375rem; font-size: 0.656rem; font-weight: 500; color: var(--ink-muted);
  }
  .cft-forge-seg button.is-active { background: var(--surface); font-weight: 700; color: var(--ink); box-shadow: var(--shadow-xs); }
  .cft-lv-grid { display: grid; grid-template-columns: 1fr; gap: 0.375rem; }
  @media (min-width: 640px) { .cft-lv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .cft-lv-card {
    display: flex; height: 2.25rem; align-items: center; justify-content: space-between; gap: 0.375rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.5rem;
  }
  .cft-lv-id { display: inline-flex; min-width: 0; align-items: center; gap: 0.375rem; font-size: 0.75rem; }
  .cft-wpn-ic { width: 1.25rem; height: 1.25rem; border-radius: 3px; border: 1px solid var(--border-subtle); background: var(--surface); object-fit: contain; padding: 1px; }
  .cft-lv-ctrl { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.25rem; }
  .cft-skills-sec { display: flex; flex-direction: column; gap: 0.375rem; }
  .cft-sub-lbl { font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .cft-skill-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; padding-top: 0.25rem; }
  @media (min-width: 640px) { .cft-skill-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .cft-sk-wrap { position: relative; }
  .cft-sk-card {
    position: relative; display: flex; width: 100%; align-items: center; gap: 0.375rem;
    border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0.375rem; text-align: left;
  }
  .cft-sk-card.is-open { border-color: var(--ink); }
  .cft-sk-tier {
    position: absolute; top: -0.45rem; right: 0.25rem; border-radius: 2px;
    padding: 1px 4px; font-size: 0.5625rem; line-height: 1.1; white-space: nowrap;
    border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary);
  }
  .cft-sk-tier.is-t1 { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .cft-sk-tier.is-t2 { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 600; color: var(--auto); }
  .cft-sk-ring {
    display: inline-flex; width: 1.625rem; height: 1.625rem; flex-shrink: 0;
    align-items: center; justify-content: center; border-radius: 999px; border: 2px solid #64748b; background: #1e242c;
  }
  .cft-sk-ring.is-bat { border-color: #4d7bb0; background: #1c232d; }
  .cft-sk-ring.is-cmb { border-color: #34d399; background: #182428; }
  .cft-sk-ring.is-ult { border-color: #f2ca27; background: #1e2129; }
  .cft-sk-ring img { width: 14px; height: 14px; object-fit: contain; }
  .cft-sk-meta { display: flex; flex-direction: column; min-width: 0; }
  .cft-sk-meta small { font-size: 0.625rem; color: var(--ink-muted); }
  .cft-sk-meta strong { font-size: 0.75rem; color: var(--ink); }
  .cft-sk-pop {
    margin-top: 0.25rem; border-radius: 6px; border: 1px solid var(--border-strong);
    background: var(--surface); padding: 0.375rem; box-shadow: var(--shadow-sm);
  }
  .cft-sk-nums { display: grid; grid-template-columns: repeat(3, 1fr); gap: 3px; }
  .cft-sk-nums button {
    height: 1.5rem; border-radius: 3px; border: 1px solid var(--border-subtle);
    background: var(--surface-subtle); font-size: 0.656rem; font-weight: 500; color: var(--ink-secondary);
  }
  .cft-sk-nums button.is-active { border-color: var(--ink); background: var(--ink); font-weight: 700; color: var(--surface); }
  .cft-sk-batch { display: flex; gap: 0.25rem; margin-top: 0.3rem; padding-top: 0.3rem; border-top: 1px solid var(--border-subtle); }
  .cft-sk-batch button {
    flex: 1; height: 1.5rem; border-radius: 3px; border: 1px solid var(--border);
    background: var(--surface-subtle); font-size: 0.625rem; font-weight: 600; color: var(--ink);
  }
  .cft-extras { display: flex; flex-direction: column; gap: 0.375rem; padding-top: 0.25rem; }
  .cft-extra-toggle {
    display: inline-flex; align-items: center; gap: 0.25rem; border: 0; background: transparent;
    padding: 0; font-size: 0.6875rem; font-weight: 500; color: var(--ink-secondary);
  }
  .cft-chev { display: inline-flex; transform: rotate(-90deg); transition: transform 0.14s ease; }
  .cft-chev.is-open { transform: rotate(0deg); }
  .cft-extra-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .cft-extra-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .cft-extra-in {
    display: flex; height: 1.85rem; align-items: center; justify-content: space-between;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.45rem; font-size: 0.6875rem; color: var(--ink-muted);
  }
  .cft-extra-in input { width: 3rem; border: 0; background: transparent; text-align: right; font-size: 0.72rem; font-weight: 600; color: var(--ink); outline: none; }
</style>
