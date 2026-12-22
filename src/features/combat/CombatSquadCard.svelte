<script lang="ts">
  import {
    BookOpen,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    GripVertical,
    Lock,
    SlidersHorizontal,
    Sparkles,
    TableProperties,
  } from "@lucide/svelte";
  import {
    ATTR_LABELS,
    COMBAT_CATALOG,
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    getCombatOperator,
    OPERATOR_ID,
    pickRecommendedEquipSetForSuit,
    resolveEquipIcon,
    resolveOperatorId,
    resolveSuitIcon,
    RESOLVED_ROLE_LABELS,
    ROLE_INTENT_LABELS,
    type CombatElement,
    type GearScope,
    type OperatorMasteryPriorityReport,
    type OperatorPanelReport,
    type ProgressionSource,
    type ResolvedRole,
    type RoleIntent,
    type SlotChargeReport,
    type SlotLoadoutState,
    type SlotRoleReport,
  } from "#lib/combat";
  import type {
    CombatEquipPieceDragPayload,
    CombatMainControlDragPayload,
    CombatOperatorDragPayload,
    CombatSquadSlotDragPayload,
    CombatSuitDragPayload,
    CombatWeaponDragPayload,
    EfkitDragPayload,
  } from "#lib/dnd";
  import type { OperatorProfileEntry } from "#lib/profile";
  import {
    dragState,
    efDraggable,
    efDropZone,
    OperatorAvatar,
    rarityColorVar,
    ResponsivePopover,
    SearchInput,
    SelectMenu,
    WeaponPicker,
  } from "#ui/index";
  import CombatFineTuneDrawer from "./CombatFineTuneDrawer.svelte";
  import SuitLoadoutPicker from "./SuitLoadoutPicker.svelte";
  import WeaponPotentialControl from "./WeaponPotentialControl.svelte";

  const ELEMENT_FILTERS: readonly { value: "ALL" | CombatElement; label: string }[] = [
    { value: "ALL", label: "全部" },
    { value: "Physical", label: "物理" },
    { value: "Fire", label: "灼热" },
    { value: "Pulse", label: "电磁" },
    { value: "Cryst", label: "寒冷" },
    { value: "Natural", label: "自然" },
  ];

  const SHORT_ROLE_LABELS: Record<ResolvedRole, string> = {
    primary_core: "主C",
    sub_core: "副C",
    pure_support: "辅助",
  };

  const POTENTIAL_OPTIONS = [
    { value: 0, label: "0潜 (P0)", triggerLabel: "0潜" },
    { value: 1, label: "1潜 (P1)", triggerLabel: "1潜" },
    { value: 2, label: "2潜 (P2)", triggerLabel: "2潜" },
    { value: 3, label: "3潜 (P3)", triggerLabel: "3潜" },
    { value: 4, label: "4潜 (P4)", triggerLabel: "4潜" },
    { value: 5, label: "5潜 满潜 (P5)", triggerLabel: "5潜" },
  ] as const;

  type SquadCardDropPayload =
    | CombatSquadSlotDragPayload
    | CombatMainControlDragPayload
    | CombatOperatorDragPayload
    | CombatWeaponDragPayload
    | CombatSuitDragPayload
    | CombatEquipPieceDragPayload;

  const ALL_COMBAT_OPS = Object.values(COMBAT_CATALOG.operators).sort(
    (a, b) => b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN")
  );

  let {
    slotIndex,
    loadout,
    gearScope = "keep_weapons",
    progressionSource = "benchmark_01",
    effectiveWeaponId,
    effectiveEquipIds,
    panel,
    roleReport,
    chargeReport,
    masteryReport,
    squadNames,
    rosterEntry,
    isMainControl,
    isMainPinned,
    isFineTuning,
    isWeaponPending = false,
    isEquipPending = false,
    isPanelPending = false,
    isChargePending = false,
    onChangeSlot,
    onTogglePinMainControl,
    onMoveSlot,
    onSwapSquadSlot,
    onDropOperator,
    onDropWeapon,
    onDropSuit,
    onDropEquipPiece,
    onToggleFineTune,
    onCloseFineTune,
    onInspectTheorycraft,
    onOpenStatsInspector,
    onInspectOperator,
    onCollapseMobile,
  }: {
    slotIndex: number;
    loadout: SlotLoadoutState;
    gearScope?: GearScope;
    progressionSource?: ProgressionSource;
    effectiveWeaponId: string;
    effectiveEquipIds: [string, string, string, string];
    panel: OperatorPanelReport | null;
    roleReport?: SlotRoleReport;
    chargeReport?: SlotChargeReport;
    masteryReport?: OperatorMasteryPriorityReport;
    slot0CdReduceSec?: number;
    squadNames: readonly string[];
    rosterEntry?: OperatorProfileEntry;
    isMainControl: boolean;
    isMainPinned: boolean;
    isFineTuning: boolean;
    isWeaponPending?: boolean;
    isEquipPending?: boolean;
    isPanelPending?: boolean;
    isChargePending?: boolean;
    onChangeSlot: (next: SlotLoadoutState, markCustomProgression?: boolean) => void;
    onTogglePinMainControl: () => void;
    onMoveSlot: (delta: -1 | 1) => void;
    onSwapSquadSlot: (fromSlotIndex: number) => void;
    onDropOperator: (operatorName: string) => void;
    onDropWeapon: (payload: CombatWeaponDragPayload) => void;
    onDropSuit: (payload: CombatSuitDragPayload) => void;
    onDropEquipPiece: (payload: CombatEquipPieceDragPayload, explicitEquipSlot?: 0 | 1 | 2 | 3) => void;
    onToggleFineTune: () => void;
    onCloseFineTune: () => void;
    onInspectTheorycraft?: () => void;
    onOpenStatsInspector?: (tab?: "attributes" | "equipment") => void;
    onInspectOperator?: (operatorIdOrName: string) => void;
    onCollapseMobile?: () => void;
  } = $props();

  let cardEl: HTMLElement | undefined = $state();
  let opPickerOpen = $state(false);
  let opQuery = $state("");
  let elemFilter = $state<"ALL" | CombatElement>("ALL");
  let roleOpen = $state(false);
  let isDropOver = $state(false);

  const op = $derived(getCombatOperator(loadout.operatorId || loadout.operatorName));
  const currentWeapon = $derived(COMBAT_CATALOG.weapons[effectiveWeaponId]);
  const currentSuitId = $derived(panel?.activeSuitId ?? "__custom__");
  const currentSuitLabel = $derived(
    panel?.activeSuitName ? `${panel.activeSuitName} 3件` : `${loadout.operatorName}散件`
  );
  const lockedEquipCount = $derived(loadout.equipLocked.filter(Boolean).length);
  const allEquipsLocked = $derived(lockedEquipCount === 4);
  const anyEquipLocked = $derived(lockedEquipCount > 0);
  const hasSuitLock = $derived(Boolean(loadout.lockedSuitId));
  const hasAnyEquipOverride = $derived(hasSuitLock || anyEquipLocked);
  const isWeaponAutoScope = $derived(gearScope === "weapons_and_equips");
  const isEquipAutoScope = $derived(gearScope !== "locked_only");

  const filteredOps = $derived.by(() => {
    const q = opQuery.trim().toLowerCase();
    return ALL_COMBAT_OPS.filter((o) => {
      if (elemFilter !== "ALL" && o.element !== elemFilter) return false;
      if (q && !o.name.toLowerCase().includes(q)) return false;
      return true;
    });
  });

  const hasSiInSquad = $derived(squadNames.some((nm) => resolveOperatorId(nm) === OPERATOR_ID.si));
  const hasSlot01Linkage = $derived(Boolean(slotIndex === 0 && hasSiInSquad && op));
  const resolvedRole = $derived<ResolvedRole>(roleReport?.resolved ?? "sub_core");
  const roleShort = $derived(
    loadout.roleIntent === "auto" ? SHORT_ROLE_LABELS[resolvedRole] : SHORT_ROLE_LABELS[loadout.roleIntent]
  );

  function canAcceptPayload(p: EfkitDragPayload): p is SquadCardDropPayload {
    switch (p.channel) {
      case "combat-squad-slot": return p.fromSlotIndex !== slotIndex;
      case "combat-main-control": return !isMainControl;
      case "combat-operator": return p.operatorName !== loadout.operatorName;
      case "combat-weapon": return Boolean(op && op.weaponType === p.weaponType) && p.fromSlotIndex !== slotIndex;
      case "combat-suit": return p.fromSlotIndex !== slotIndex;
      case "combat-equip-piece": return p.fromSlotIndex !== slotIndex;
      default: return false;
    }
  }

  const dropHint = $derived.by(() => {
    const d = dragState.active;
    if (!d || !canAcceptPayload(d)) return null;
    switch (d.channel) {
      case "combat-squad-slot": return `与 0${d.fromSlotIndex + 1} 互换站位`;
      case "combat-main-control": return "松开锁为主控";
      case "combat-operator": return squadNames.includes(d.operatorName) ? "互换干员站位" : `换入 ${d.operatorName}`;
      case "combat-weapon": return d.fromSlotIndex != null ? "互换武器" : "换装并锁定武器";
      case "combat-suit": return d.fromSlotIndex != null ? "互换全套金装" : "套用并锁定套装";
      case "combat-equip-piece": return "装入对应部位并锁定";
    }
  });
</script>

<div
  bind:this={cardEl}
  data-testid="combat-squad-card-{slotIndex}"
  class={[
    "csc-card",
    isDropOver && "is-over",
    isFineTuning && "is-tuning",
    isMainControl && !isFineTuning && "is-main",
  ]}
  {@attach efDropZone({
    accept: canAcceptPayload,
    onStateChange: ({ isOver }) => (isDropOver = isOver),
    onDrop: (p) => {
      switch (p.channel) {
        case "combat-squad-slot": onSwapSquadSlot(p.fromSlotIndex); break;
        case "combat-main-control": onTogglePinMainControl(); break;
        case "combat-operator": onDropOperator(p.operatorName); break;
        case "combat-weapon": onDropWeapon(p); break;
        case "combat-suit": onDropSuit(p); break;
        case "combat-equip-piece": onDropEquipPiece(p); break;
      }
    },
  })}
>
  {#if isDropOver && dropHint}
    <span class="csc-drop-hint">{dropHint}</span>
  {/if}

  <div class="csc-row1">
    <div class="csc-r1-l">
      <span
        class={["csc-slot font-display-num", slotIndex === 0 && "is-first"]}
        title="按住拖动可与其他号位互换干员站位"
        {@attach efDraggable({
          payload: () => ({ channel: "combat-squad-slot", fromSlotIndex: slotIndex, operatorName: loadout.operatorName }),
        })}
      >
        <GripVertical size={10} /><span>0{slotIndex + 1}</span>
      </span>
      <div class="csc-move-btns">
        <button type="button" disabled={slotIndex === 0} aria-label="将 {loadout.operatorName} 左移站位" onclick={() => onMoveSlot(-1)}><ChevronLeft size={12} /></button>
        <button type="button" disabled={slotIndex === 3} aria-label="将 {loadout.operatorName} 右移站位" onclick={() => onMoveSlot(1)}><ChevronRight size={12} /></button>
      </div>
      {#if hasSlot01Linkage && op}
        <span class="csc-link-tag" title="祀战技对此位挂{op.element === "Fire" ? "灼热" : "寒冷"}附着">
          祀挂{op.element === "Fire" ? "火" : "冰"}
        </span>
      {/if}
      {#if roleReport?.badge}
        <span class="ef-trunc csc-role-badge">{roleReport.badge}</span>
      {/if}
    </div>

    <div class="csc-r1-r">
      {#if onInspectOperator && loadout.operatorName}
        <button
          type="button"
          class="csc-icon-btn"
          title="查看 {loadout.operatorName} 技能与天赋详情"
          aria-label="查看 {loadout.operatorName} 技能与天赋详情"
          onclick={() => onInspectOperator(loadout.operatorId || loadout.operatorName)}
        >
          <BookOpen size={12} />
        </button>
      {/if}
      <button
        type="button"
        class={["csc-mc-pill", isMainControl && (isMainPinned ? "is-pinned" : "is-auto")]}
        {@attach efDraggable({
          disabled: !isMainControl,
          payload: () => ({ channel: "combat-main-control", fromOperatorName: loadout.operatorName }),
        })}
        onclick={onTogglePinMainControl}
      >
        {#if isMainControl && isMainPinned}<Lock size={10} />{:else if isMainControl}<Sparkles size={10} />{/if}
        <span>{isMainControl ? (isMainPinned ? "锁主控" : "主控") : "设为主控"}</span>
      </button>
      {#if onCollapseMobile}
        <button type="button" class="csc-mob-col" aria-label="收起干员配装卡片" onclick={onCollapseMobile}>
          <ChevronUp size={12} />收起
        </button>
      {/if}
    </div>
  </div>

  <div class="csc-row2">
    <div class="csc-op-wrap">
      <ResponsivePopover bind:open={opPickerOpen} title="切换干员（当前：{loadout.operatorName}）" scrollable={false} panelClass="csc-op-pop">
        {#snippet trigger({ props })}
          <button {...props} type="button" class="csc-op-btn" aria-label="切换干员 {loadout.operatorName}">
            <span class="csc-op-inner">
              <OperatorAvatar name={loadout.operatorName} size="sm" />
              <span class="csc-op-line">
                <span class="ef-trunc csc-op-name">{loadout.operatorName}</span>
                {#if op}
                  <span class="csc-op-rar tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
                  <span class="csc-op-elem" style:color={ELEMENT_COLORS[op.element]}>{ELEMENT_LABELS[op.element]}</span>
                {/if}
              </span>
            </span>
            <ChevronDown size={13} />
          </button>
        {/snippet}
        <SearchInput bind:value={opQuery} allowClear placeholder="搜索干员..." />
        <div class="csc-elem-chips">
          {#each ELEMENT_FILTERS as opt (opt.value)}
            <button type="button" class={[elemFilter === opt.value && "is-active"]} onclick={() => (elemFilter = opt.value)}>{opt.label}</button>
          {/each}
        </div>
        <div class="csc-op-list">
          {#each filteredOps as o (o.id)}
            {const isCur = $derived(o.name === loadout.operatorName)}
            {const inOther = $derived(!isCur && squadNames.includes(o.name))}
            <button
              type="button"
              class={["csc-op-row", isCur && "is-cur"]}
              {@attach efDraggable({ payload: { channel: "combat-operator", operatorName: o.name } })}
              onclick={() => { onDropOperator(o.name); opPickerOpen = false; opQuery = ""; }}
            >
              <OperatorAvatar name={o.name} size="sm" />
              <span class="ef-trunc csc-op-row-name">{o.name}</span>
              <span style:color={ELEMENT_COLORS[o.element]}>{ELEMENT_LABELS[o.element]}</span>
              <span style:color={rarityColorVar(o.rarity)}>{o.rarity}★</span>
              {#if inOther}<span class="ef-badge">互换</span>{/if}
            </button>
          {/each}
        </div>
      </ResponsivePopover>
    </div>

    <SelectMenu
      value={loadout.potential}
      options={POTENTIAL_OPTIONS}
      ariaLabel="{loadout.operatorName} 潜能"
      size="md"
      surface="subtle"
      compact
      align="end"
      class="csc-pot-sel"
      onchange={(potential) => onChangeSlot({ ...loadout, potential }, true)}
    />

    <ResponsivePopover bind:open={roleOpen} title="{loadout.operatorName} 战术定位" align="end" panelClass="csc-role-pop">
      {#snippet trigger({ props })}
        <button
          {...props}
          type="button"
          aria-label="{loadout.operatorName} 战术定位"
          class={["csc-role-btn", loadout.roleIntent === "auto" ? "is-auto" : "is-manual"]}
          title={loadout.roleIntent === "auto" ? `自动识别定位：${RESOLVED_ROLE_LABELS[resolvedRole]}` : `已手动指定定位：${ROLE_INTENT_LABELS[loadout.roleIntent]}`}
        >
          {#if loadout.roleIntent === "auto"}<Sparkles size={11} />{:else}<Lock size={10} />{/if}
          <span>{roleShort}</span>
          <ChevronDown size={11} />
        </button>
      {/snippet}
      <button type="button" class={["ef-menu-item", loadout.roleIntent === "auto" && "is-selected"]} onclick={() => { onChangeSlot({ ...loadout, roleIntent: "auto" }); roleOpen = false; }}>
        <span class="csc-role-opt"><Sparkles size={12} />自动识别定位</span>
        <small>{SHORT_ROLE_LABELS[resolvedRole]}</small>
      </button>
      <div class="csc-pop-sep"></div>
      {#each (["primary_core", "sub_core", "pure_support"] as RoleIntent[]) as val (val)}
        <button
          type="button"
          class={["ef-menu-item", loadout.roleIntent === val && "is-selected"]}
          onclick={() => { onChangeSlot({ ...loadout, roleIntent: val }); roleOpen = false; }}
        >
          <span>指定为{ROLE_INTENT_LABELS[val]}</span>
          {#if loadout.roleIntent === val}<Lock size={11} />{/if}
        </button>
      {/each}
    </ResponsivePopover>
  </div>

  <div class="csc-row3">
    <div class={["csc-gear-box", !isWeaponAutoScope ? "is-fixed" : loadout.weaponLocked ? "is-locked" : "is-auto"]}>
      <span
        class="csc-grip"
        title="拖动可与同武器类型队友互换武器"
        {@attach efDraggable({
          disabled: !currentWeapon || !op,
          payload: () => ({
            channel: "combat-weapon",
            weaponId: effectiveWeaponId,
            weaponName: currentWeapon?.name ?? effectiveWeaponId,
            weaponType: op?.weaponType ?? 1,
            weaponRanks: [...loadout.weaponRanks],
            fromSlotIndex: slotIndex,
          }),
          ghost: { kind: "pill", badge: "武器", label: currentWeapon?.name ?? effectiveWeaponId, iconUrl: currentWeapon?.icon },
        })}
      ><GripVertical size={12} /></span>

      {#if isWeaponPending}
        <div class="csc-skel-box" data-testid="squad-weapon-skeleton-{slotIndex}"><span></span></div>
      {:else}
        <WeaponPicker
          operatorName={loadout.operatorName}
          weaponId={effectiveWeaponId}
          fullWidth
          compactTrigger
          borderless
          onchange={(wid) => onChangeSlot({ ...loadout, weaponId: wid, weaponLocked: isWeaponAutoScope ? true : loadout.weaponLocked })}
        />
      {/if}

      {#if isWeaponAutoScope}
        <button
          type="button"
          aria-pressed={loadout.weaponLocked}
          aria-label={loadout.weaponLocked ? "武器已锁定，点击恢复自动推荐" : "武器自动推荐中，点击锁定当前武器"}
          class={["csc-lock-toggle", loadout.weaponLocked && "is-locked"]}
          onclick={() => onChangeSlot({ ...loadout, weaponId: effectiveWeaponId, weaponLocked: !loadout.weaponLocked })}
        >
          {#if loadout.weaponLocked}<Lock size={11} />{:else}<Sparkles size={11} />{/if}
        </button>
      {/if}
    </div>

    <WeaponPotentialControl
      operatorName={loadout.operatorName}
      weaponId={effectiveWeaponId}
      weaponRanks={loadout.weaponRanks}
      align="right"
      onChangeRanks={(nextRanks) => onChangeSlot({ ...loadout, weaponRanks: nextRanks }, true)}
    />
  </div>

  <div class="csc-row3">
    <div class={["csc-gear-box", !isEquipAutoScope ? "is-fixed" : hasAnyEquipOverride ? "is-locked" : "is-auto"]}>
      <span
        class="csc-grip"
        title="拖动可与其他队友互换整套金装搭配"
        {@attach efDraggable({
          payload: () => ({
            channel: "combat-suit",
            suitId: currentSuitId,
            suitName: currentSuitLabel,
            equipIds: [...effectiveEquipIds],
            fromSlotIndex: slotIndex,
          }),
          ghost: {
            kind: "pill",
            badge: "装备",
            label: currentSuitLabel,
            iconUrl: currentSuitId !== "__custom__" ? resolveSuitIcon(currentSuitId) : resolveEquipIcon(effectiveEquipIds[0], 0),
          },
        })}
      ><GripVertical size={12} /></span>

      {#if isEquipPending}
        <div class="csc-skel-box" data-testid="squad-suit-skeleton-{slotIndex}"><span></span></div>
      {:else}
        <SuitLoadoutPicker
          operatorName={loadout.operatorName}
          {currentSuitId}
          lockedSuitId={loadout.lockedSuitId}
          equipIds={effectiveEquipIds}
          equipLocked={loadout.equipLocked}
          isAutoScope={isEquipAutoScope}
          forge={loadout.equipForge ?? 3}
          mainLabel={op ? ATTR_LABELS[op.mainAttr] : "主能力"}
          subLabel={op ? ATTR_LABELS[op.subAttr] : "副能力"}
          onSelectSuit={(suitId) => {
            if (suitId === "__custom__" || !op) return;
            onChangeSlot({ ...loadout, lockedSuitId: suitId, equipIds: pickRecommendedEquipSetForSuit(loadout, suitId) });
          }}
          onUnlockSuit={() => onChangeSlot({ ...loadout, equipIds: [...effectiveEquipIds], lockedSuitId: null, equipLocked: [false, false, false, false] })}
        />
      {/if}

      {#if isEquipAutoScope}
        <button
          type="button"
          aria-pressed={hasAnyEquipOverride}
          aria-label={hasAnyEquipOverride ? "金装已锁定，点击恢复自动推荐" : "金装自动推荐中，点击锁定当前套装"}
          class={["csc-lock-toggle", hasAnyEquipOverride && "is-locked"]}
          onclick={() =>
            onChangeSlot(
              hasAnyEquipOverride
                ? { ...loadout, equipIds: [...effectiveEquipIds], lockedSuitId: null, equipLocked: [false, false, false, false] }
                : currentSuitId !== "__custom__"
                  ? { ...loadout, equipIds: [...effectiveEquipIds], lockedSuitId: currentSuitId }
                  : { ...loadout, equipIds: [...effectiveEquipIds], equipLocked: [true, true, true, true] }
            )}
        >
          {#if hasAnyEquipOverride}
            <Lock size={11} />
            {#if anyEquipLocked && !allEquipsLocked}<span>{lockedEquipCount}/4</span>{/if}
          {:else}
            <Sparkles size={11} />
          {/if}
        </button>
      {/if}
    </div>

    <button
      type="button"
      class={["csc-tune-btn", isFineTuning && "is-open"]}
      aria-expanded={isFineTuning}
      onclick={onToggleFineTune}
    >
      <SlidersHorizontal size={12} /><span>细调</span>
    </button>
  </div>

  {#if isPanelPending}
    <div data-combat-panel-box="true" data-testid="squad-panel-skeleton-{slotIndex}" class="csc-stats csc-stats--skel">
      <div><span></span><span></span></div>
      <div><span></span><span></span></div>
    </div>
  {:else if panel && op}
    <div data-combat-panel-box="true" class="csc-stats tabular-nums">
      <button type="button" class="csc-stat-row" onclick={() => onOpenStatsInspector?.("attributes")}>
        <strong class="font-display-num">攻 {Math.round(panel.panelAtk).toLocaleString()}</strong>
        <span class="csc-stat-sub">
          <span class="ef-trunc">
            {ATTR_LABELS[op.mainAttr]} {panel.mainStatVal} / {ATTR_LABELS[op.subAttr]} {panel.subStatVal}
            {panel.artsIntensity > 0 ? ` / 技艺 ${panel.artsIntensity}` : ` / 暴 ${(panel.critRate * 100).toFixed(0)}%`}
          </span>
          <TableProperties size={11} />
        </span>
      </button>

      <div class="csc-charge-row">
        <span class="ef-trunc csc-charge-l">充能 <strong>{(panel.ultChargeEff * 100).toFixed(1)}%</strong></span>
        <button type="button" class="csc-charge-r" onclick={onInspectTheorycraft}>
          {#if isChargePending || !chargeReport}
            <span class="csc-mini-skel"></span>
          {:else if chargeReport.status === "no_target"}
            <span class="is-muted">{chargeReport.label}</span>
          {:else if chargeReport.status === "deficit"}
            <span class="is-danger">需 {(chargeReport.requiredEff * 100).toFixed(1)}% (缺 {Math.abs(chargeReport.marginPctPoints).toFixed(1)}%)</span>
          {:else if chargeReport.status === "tight"}
            <span class="is-warn">需 {(chargeReport.requiredEff * 100).toFixed(1)}% (卡线)</span>
          {:else}
            <span class="is-ok">需 {(chargeReport.requiredEff * 100).toFixed(1)}% (+{Math.max(0, chargeReport.marginPctPoints).toFixed(1)}%)</span>
          {/if}
        </button>
      </div>
    </div>
  {/if}

  {#if isFineTuning}
    <CombatFineTuneDrawer
      {slotIndex}
      anchorEl={cardEl ?? null}
      {loadout}
      {gearScope}
      {progressionSource}
      {effectiveWeaponId}
      {effectiveEquipIds}
      {panel}
      {masteryReport}
      {rosterEntry}
      {onDropSuit}
      {onDropEquipPiece}
      {onChangeSlot}
      onClose={onCloseFineTune}
      {onOpenStatsInspector}
    />
  {/if}
</div>

<style>
  .csc-card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 0.375rem;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.5rem 0.625rem;
    transition: border-color 0.14s ease, box-shadow 0.14s ease;
  }
  .csc-card.is-main { border-top: 2px solid var(--accent); }
  .csc-card.is-tuning { border-color: var(--ink); }
  .csc-card.is-over { border-color: var(--accent); box-shadow: 0 0 0 2px var(--accent-bright); }
  .csc-drop-hint {
    pointer-events: none; position: absolute; top: -0.65rem; right: 0.5rem; z-index: 20;
    border-radius: 4px; background: var(--accent-bright); padding: 2px 6px;
    font-size: 0.625rem; font-weight: 700; color: var(--accent-ink); box-shadow: var(--shadow-xs);
  }
  .csc-row1 { display: flex; height: 1.4rem; align-items: center; justify-content: space-between; gap: 0.35rem; }
  .csc-r1-l, .csc-r1-r { display: flex; align-items: center; gap: 0.25rem; min-width: 0; }
  .csc-slot {
    display: inline-flex; height: 1.25rem; flex-shrink: 0; align-items: center; gap: 2px;
    border-radius: 3px; background: var(--surface-subtle); padding: 0 0.3rem;
    font-size: 0.6875rem; font-weight: 700; color: var(--ink-secondary); cursor: grab; user-select: none;
  }
  .csc-slot.is-first { background: var(--ink); color: var(--surface); }
  .csc-move-btns { display: inline-flex; opacity: 0.7; }
  .csc-move-btns button {
    display: inline-flex; width: 1.2rem; height: 1.2rem; align-items: center; justify-content: center;
    border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted); padding: 0;
  }
  .csc-move-btns button:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .csc-move-btns button:disabled { opacity: 0.25; }
  .csc-link-tag {
    display: inline-flex; height: 1.2rem; align-items: center; border-radius: 3px;
    background: color-mix(in srgb, var(--cat-op) 14%, transparent);
    padding: 0 0.35rem; font-size: 0.625rem; font-weight: 600; color: var(--ink);
  }
  .csc-role-badge {
    display: inline-flex; height: 1.2rem; align-items: center; border-radius: 3px;
    background: var(--auto-bg); padding: 0 0.35rem; font-size: 0.625rem; font-weight: 600; color: var(--auto);
  }
  .csc-icon-btn {
    display: inline-flex; width: 1.25rem; height: 1.25rem; align-items: center; justify-content: center;
    border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted);
  }
  .csc-icon-btn:hover { background: var(--surface-subtle); color: var(--ink); }
  .csc-mc-pill {
    display: inline-flex; height: 1.25rem; flex-shrink: 0; align-items: center; gap: 2px;
    border: 0; border-radius: 3px; background: transparent; padding: 0 0.35rem;
    font-size: 0.656rem; font-weight: 500; color: var(--ink-muted); white-space: nowrap;
  }
  .csc-mc-pill:hover { background: var(--surface-subtle); color: var(--ink); }
  .csc-mc-pill.is-pinned { background: var(--accent-bg); font-weight: 700; color: var(--ink); cursor: grab; }
  .csc-mc-pill.is-auto { background: var(--auto-bg); font-weight: 700; color: var(--auto); cursor: grab; }
  .csc-mob-col {
    display: inline-flex; height: 1.45rem; align-items: center; gap: 2px;
    border-radius: 3px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.35rem; font-size: 0.656rem; color: var(--ink-secondary);
  }
  @media (min-width: 640px) { .csc-mob-col { display: none; } }
  .csc-row2 { display: flex; align-items: center; gap: 0.3rem; }
  .csc-op-wrap { min-width: 0; flex: 1; }
  .csc-op-btn {
    display: flex; height: 2rem; width: 100%; align-items: center; justify-content: space-between;
    gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    padding: 0 0.375rem; text-align: left; color: var(--ink);
  }
  .csc-op-btn:hover { border-color: var(--border-strong); }
  .csc-op-inner { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .csc-op-line { display: flex; min-width: 0; align-items: baseline; gap: 0.25rem; white-space: nowrap; }
  .csc-op-name { font-size: 0.75rem; font-weight: 700; }
  .csc-op-rar { font-size: 0.6875rem; font-weight: 600; flex-shrink: 0; }
  .csc-op-elem { font-size: 0.625rem; font-weight: 600; flex-shrink: 0; }
  :global(.csc-op-pop) { width: 20rem; max-height: 23rem; padding: 0.625rem; gap: 0.45rem; }
  .csc-elem-chips {
    display: flex; flex-wrap: wrap; gap: 0.35rem; flex-shrink: 0;
    padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle);
  }
  .csc-elem-chips button {
    border: 0; border-radius: 4px; background: var(--surface-subtle);
    min-height: 1.75rem; padding: 0.25rem 0.55rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted);
  }
  @media (min-width: 640px) {
    .csc-elem-chips button { min-height: 0; padding: 0.2rem 0.45rem; }
  }
  .csc-elem-chips button.is-active { background: var(--ink); color: var(--surface); }
  .csc-op-list { display: flex; flex-direction: column; gap: 2px; min-height: 0; flex: 1; overflow-y: auto; overscroll-behavior: contain; }
  .csc-op-row {
    display: flex; align-items: center; gap: 0.45rem; width: 100%;
    border: 0; border-radius: 4px; background: transparent; padding: 0.35rem 0.45rem;
    text-align: left; font-size: 0.75rem; color: var(--ink); cursor: grab;
  }
  .csc-op-row:hover { background: var(--surface-subtle); }
  .csc-op-row.is-cur { background: var(--accent-bg); font-weight: 700; }
  .csc-op-row-name { flex: 1; font-weight: 600; }
  :global(.csc-pot-sel) { height: 2rem; flex-shrink: 0; }
  .csc-role-btn {
    display: inline-flex; height: 2rem; flex-shrink: 0; align-items: center; gap: 0.2rem;
    border-radius: 4px; padding: 0 0.4rem; font-size: 0.75rem; font-weight: 600; color: var(--ink); white-space: nowrap;
  }
  .csc-role-btn.is-auto { border: 1px dashed var(--auto-border); background: var(--auto-bg); color: var(--ink); }
  .csc-role-btn.is-manual { border: 1px solid var(--accent); background: var(--accent-bg); font-weight: 700; }
  :global(.csc-role-pop) { width: 12rem; padding: 0.25rem; }
  .csc-role-opt { display: inline-flex; align-items: center; gap: 0.3rem; color: var(--auto); }
  .csc-pop-sep { margin: 0.25rem 0; border-top: 1px solid var(--border-subtle); }
  .csc-row3 { display: flex; height: 1.85rem; align-items: center; gap: 0.3rem; }
  .csc-gear-box {
    display: flex; height: 100%; min-width: 0; flex: 1; align-items: center;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .csc-gear-box.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .csc-gear-box.is-locked { border-color: var(--accent); background: var(--accent-bg); }
  .csc-grip {
    display: none; height: 100%; width: 1rem; flex-shrink: 0;
    align-items: center; justify-content: center; color: var(--ink-muted); cursor: grab;
  }
  @media (min-width: 640px) { .csc-grip { display: inline-flex; } }
  .csc-skel-box { display: flex; min-width: 0; flex: 1; align-items: center; padding: 0 0.375rem; }
  .csc-skel-box span { width: 6rem; height: 0.85rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 75%, transparent); }
  .csc-lock-toggle {
    display: inline-flex; height: 100%; flex-shrink: 0; align-items: center; justify-content: center; gap: 2px;
    border: 0; border-left: 1px solid color-mix(in srgb, var(--auto-border) 70%, transparent);
    background: transparent; padding: 0 0.375rem; font-size: 0.625rem; font-weight: 700; color: var(--auto);
  }
  .csc-lock-toggle.is-locked { border-left-color: color-mix(in srgb, var(--accent) 55%, transparent); color: var(--ink); }
  .csc-tune-btn {
    display: inline-flex; height: 100%; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.45rem; font-size: 0.7rem; font-weight: 600; color: var(--ink-secondary); white-space: nowrap;
  }
  .csc-tune-btn:hover { border-color: var(--border-strong); color: var(--ink); }
  .csc-tune-btn.is-open { border-color: var(--ink); background: var(--ink); color: var(--surface); }
  .csc-stats {
    display: flex; flex-direction: column; gap: 2px;
    margin-top: 2px; padding-top: 0.35rem; border-top: 1px solid var(--border-subtle); font-size: 0.6875rem;
  }
  .csc-stats--skel div { display: flex; justify-content: space-between; height: 1rem; align-items: center; }
  .csc-stats--skel span { width: 42%; height: 0.75rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .csc-stat-row {
    display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 0.375rem;
    border: 0; border-radius: 3px; background: transparent; padding: 0 2px; text-align: left; color: var(--ink);
  }
  .csc-stat-row:hover { background: var(--surface-subtle); }
  .csc-stat-row strong { font-size: 0.75rem; flex-shrink: 0; }
  .csc-stat-sub { display: inline-flex; min-width: 0; align-items: center; gap: 0.25rem; color: var(--ink-secondary); }
  .csc-charge-row { display: flex; align-items: center; justify-content: space-between; gap: 0.35rem; padding: 0 2px; }
  .csc-charge-l { color: var(--ink-secondary); }
  .csc-charge-l strong { color: var(--ink); }
  .csc-charge-r { border: 0; border-radius: 3px; background: transparent; padding: 0 3px; font-size: 0.6875rem; flex-shrink: 0; }
  .csc-charge-r:hover { background: var(--surface-subtle); }
  .csc-mini-skel { display: inline-block; width: 4.5rem; height: 0.75rem; border-radius: 3px; background: color-mix(in srgb, var(--border) 70%, transparent); }
  .is-muted { color: var(--ink-muted); }
  .is-danger { font-weight: 700; color: var(--danger); }
  .is-warn { font-weight: 600; color: var(--warn); }
  .is-ok { font-weight: 600; color: var(--ok); }
</style>
