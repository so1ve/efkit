<script module lang="ts">
  import type { OperatorPanelReport, SlotLoadoutState } from "#lib/combat";
  export type StatsInspectorTab = "attributes" | "equipment";
  export interface CombatStatsInspectorSlotData {
    slotIndex: number;
    loadout: SlotLoadoutState;
    effectiveWeaponId: string;
    effectiveEquipIds: readonly string[];
    panel: OperatorPanelReport | null;
  }
</script>

<script lang="ts">
  import { BookOpen, Lock, Shield, Sparkles, X } from "@lucide/svelte";
  import {
    ATTR_LABELS,
    COMBAT_CATALOG,
    decomposeWeaponRanks,
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    EQUIP_BY_ID,
    formatWeaponPotentialLabel,
    getCombatOperator,
    interpolateGameDesc,
    resolveSuitIcon,
    type AttrKey,
    type CombatElement,
    type CombatT4Equip,
    type GearScope,
  } from "#lib/combat";
  import { getShipCatalogOperator } from "#lib/game-data";
  import { ELITE_LABELS, OperatorAvatar, rarityColorVar, ResponsiveModal, SegmentedControl, WEAPON_TYPE_LABEL } from "#ui/index";
  import EquipThumb from "./EquipThumb.svelte";

  const ZH_ELITE = ["精零", "精一", "精二", "精三", "精四"] as const;
  const SLOT_TITLES = ["护甲", "护手", "配件 1", "配件 2"] as const;
  const SLOT_PARTS = [0, 1, 2, 2] as const;
  const WPN_TAGS = ["基础词条", "附加词条", "特性技能"] as const;

  let {
    open = $bindable(false),
    initialTab = "attributes",
    activeSlotIndex,
    slots,
    gearScope,
    onSelectSlot,
    onInspectOperator,
    onClose,
  }: {
    open: boolean;
    initialTab?: StatsInspectorTab;
    activeSlotIndex: number;
    slots: readonly CombatStatsInspectorSlotData[];
    gearScope: GearScope;
    onSelectSlot: (slotIdx: number) => void;
    onInspectOperator?: (operatorIdOrName: string) => void;
    onClose: () => void;
  } = $props();

  let tab = $state<StatsInspectorTab>("attributes");
  let onlyBoostedAttrs = $state(false);
  let gearSummaryScope = $state<"equips_only" | "all_gear">("all_gear");

  $effect(() => {
    if (open) tab = initialTab;
  });

  function formatBonusVal(val: number, isPercent: boolean): string {
    if (isPercent) return `+${(val * 100).toFixed(1)}%`;
    const r = Math.abs(val - Math.round(val)) < 0.05 ? Math.round(val) : Number(val.toFixed(1));
    return `+${r.toLocaleString()}`;
  }

  function resolveEquipModMeta(attr: string, val: number, mainAttr: AttrKey, subAttr: AttrKey) {
    const ml = ATTR_LABELS[mainAttr];
    const sl = ATTR_LABELS[subAttr];
    switch (attr) {
      case "Str": return { label: "力量", isPercent: false, effectiveDelta: val };
      case "Agi": return { label: "敏捷", isPercent: false, effectiveDelta: val };
      case "Wisd": return { label: "智识", isPercent: false, effectiveDelta: val };
      case "Will": return { label: "意志", isPercent: false, effectiveDelta: val };
      case "Main": return val < 2 ? { label: `${ml}加成`, isPercent: true, effectiveDelta: val } : { label: `${ml} (主能力)`, isPercent: false, effectiveDelta: val };
      case "Sub": return val < 2 ? { label: `${sl}加成`, isPercent: true, effectiveDelta: val } : { label: `${sl} (副能力)`, isPercent: false, effectiveDelta: val };
      case "Atk": return val < 2 ? { label: "攻击力加成", isPercent: true, effectiveDelta: val } : { label: "固定攻击力", isPercent: false, effectiveDelta: val };
      case "MaxHp": return val < 5 ? { label: "最大生命加成", isPercent: true, effectiveDelta: val } : { label: "最大生命值", isPercent: false, effectiveDelta: val };
      case "CriticalRate": return { label: "暴击率", isPercent: true, effectiveDelta: val };
      case "UltimateSpGainScalar": return { label: "终结技充能效率", isPercent: true, effectiveDelta: val };
      case "PhysicalAndSpellInflictionEnhance": return { label: "源石技艺强度", isPercent: false, effectiveDelta: val };
      case "NormalAttackDamageIncrease": return { label: "普通攻击伤害加成", isPercent: true, effectiveDelta: val };
      case "NormalSkillDamageIncrease": return { label: "战技伤害加成", isPercent: true, effectiveDelta: val };
      case "ComboSkillDamageIncrease": return { label: "连携技伤害加成", isPercent: true, effectiveDelta: val };
      case "UltimateSkillDamageIncrease": return { label: "终结技伤害加成", isPercent: true, effectiveDelta: val };
      case "AllSkillDamageIncrease": return { label: "全技能伤害加成", isPercent: true, effectiveDelta: val };
      case "SpellDamageIncrease": return { label: "法术伤害加成", isPercent: true, effectiveDelta: val };
      case "PhysicalDamageIncrease": return { label: "物理伤害加成", isPercent: true, effectiveDelta: val };
      case "FireAndNaturalDamageIncrease": return { label: "灼热与自然伤害加成", isPercent: true, effectiveDelta: val };
      case "CrystAndPulseDamageIncrease": return { label: "寒冷与电磁伤害加成", isPercent: true, effectiveDelta: val };
      case "DamageToBrokenUnitIncrease": return { label: "对失衡目标伤害加成", isPercent: true, effectiveDelta: val };
      case "HealOutputIncrease": return { label: "治疗效率加成", isPercent: true, effectiveDelta: val };
      case "AllDamageTakenScalar": return { label: "全类型伤害减免", isPercent: true, effectiveDelta: Math.max(0, 1 - val) };
      default: return { label: attr, isPercent: Math.abs(val) < 2, effectiveDelta: val };
    }
  }

  function formatMods(eq: CombatT4Equip | undefined, forge: number, mainAttr: AttrKey, subAttr: AttrKey) {
    if (!eq) return [];
    const fIdx = Math.max(0, Math.min(3, forge));
    return eq.mods.map((m, idx) => {
      const cur = resolveEquipModMeta(m.attr, m.values[fIdx] ?? m.values[0] ?? 0, mainAttr, subAttr);
      const base = resolveEquipModMeta(m.attr, m.values[0] ?? 0, mainAttr, subAttr);
      const max = resolveEquipModMeta(m.attr, m.values[3] ?? 0, mainAttr, subAttr);
      const ct = formatBonusVal(cur.effectiveDelta, cur.isPercent);
      const bt = formatBonusVal(base.effectiveDelta, base.isPercent);
      const mt = formatBonusVal(max.effectiveDelta, max.isPercent);
      const rangeNote = bt === mt ? null : fIdx === 3 ? `初值 ${bt}` : fIdx === 0 ? `满锻 ${mt}` : `初值 ${bt} / 满锻 ${mt}`;
      return { key: `${m.attr}-${idx}`, label: cur.label, currentText: ct, rangeNote };
    });
  }

  const currentSlot = $derived(
    slots.find((s) => s.slotIndex === activeSlotIndex && s.loadout.operatorName) ??
      slots.find((s) => s.loadout.operatorName) ??
      null
  );
  const op = $derived(currentSlot ? getCombatOperator(currentSlot.loadout.operatorId || currentSlot.loadout.operatorName) : undefined);
  const shipOp = $derived(currentSlot ? getShipCatalogOperator(currentSlot.loadout.operatorId || currentSlot.loadout.operatorName) : undefined);
  const panel = $derived(currentSlot?.panel ?? null);
  const weapon = $derived(currentSlot ? COMBAT_CATALOG.weapons[currentSlot.effectiveWeaponId] : undefined);
  const weaponPotInfo = $derived(currentSlot ? decomposeWeaponRanks(currentSlot.loadout.weaponRanks) : null);

  const primarySuitInfo = $derived.by(() => {
    if (!currentSlot) return { suit: undefined, slots: [] as number[], active: false };
    const map = new Map<string, number[]>();
    currentSlot.effectiveEquipIds.slice(0, 4).forEach((eid, idx) => {
      const eq = EQUIP_BY_ID.get(eid);
      if (eq?.suitId) map.set(eq.suitId, [...(map.get(eq.suitId) ?? []), idx]);
    });
    let bestId: string | null = null;
    let bestSlots: number[] = [];
    for (const [sid, idxs] of map) {
      if (idxs.length > bestSlots.length) {
        bestId = sid;
        bestSlots = idxs;
      }
    }
    const suit = bestId ? COMBAT_CATALOG.suits[bestId] : undefined;
    return { suit, slots: bestSlots, active: Boolean(suit && bestSlots.length >= suit.equipCount) };
  });

  type StatRow = { label: string; valueText: string; subNote?: string; isBoosted: boolean; elem?: CombatElement };

  const statSections = $derived.by(() => {
    if (!panel) return [];
    const filter = (rows: StatRow[]) => (onlyBoostedAttrs ? rows.filter((r) => r.isBoosted) : rows);
    return [
      {
        title: "进阶战斗与充能属性",
        rows: filter([
          { label: "暴击率", valueText: `${(panel.critRate * 100).toFixed(1)}%`, subNote: panel.critRate > 0.0505 ? `基础 5.0% + ${((panel.critRate - 0.05) * 100).toFixed(1)}%` : "基础 5.0%", isBoosted: panel.critRate > 0.0505 },
          { label: "暴击伤害", valueText: `${(panel.critDmg * 100).toFixed(1)}%`, subNote: panel.critDmg > 0.5005 ? `基础 50.0% + ${((panel.critDmg - 0.5) * 100).toFixed(1)}%` : "基础 50.0%", isBoosted: panel.critDmg > 0.5005 },
          { label: "终结技充能效率", valueText: `${(panel.ultChargeEff * 100).toFixed(1)}%`, subNote: `终结技能量 ${panel.effectiveUltCost}`, isBoosted: panel.ultChargeEff > 1.0005 },
          { label: "源石技艺强度", valueText: `${panel.artsIntensity}`, subNote: panel.artsIntensity > 0 ? `法术爆发/异常反应 +${panel.artsIntensity}.0%` : undefined, isBoosted: panel.artsIntensity > 0 },
          { label: "失衡效率加成", valueText: `+${(panel.poiseBonus * 100).toFixed(1)}%`, isBoosted: panel.poiseBonus > 1e-4 },
          { label: "连携技冷却缩减", valueText: `+${(panel.comboCdReduction * 100).toFixed(1)}%`, isBoosted: panel.comboCdReduction > 1e-4 || Math.abs(panel.potentialComboCdDelta) > 1e-4 },
          { label: "治疗效率加成", valueText: `+${(panel.healOutputBonus * 100).toFixed(1)}%`, isBoosted: panel.healOutputBonus > 1e-4 },
          { label: "承受治疗效率加成", valueText: `+${(panel.healTakenBonus * 100).toFixed(1)}%`, subNote: "意志转化", isBoosted: panel.healTakenBonus > 1e-4 },
        ]),
      },
      {
        title: "防御与抗性属性",
        rows: filter([
          { label: "全类型伤害减免", valueText: `+${(panel.dmgTakenReduction * 100).toFixed(1)}%`, isBoosted: panel.dmgTakenReduction > 1e-4 },
          { label: "物理抗性", valueText: `${(panel.physRes * 100).toFixed(1)}%`, subNote: "敏捷转化", isBoosted: panel.physRes > 1e-4 },
          { label: "法术抗性", valueText: `${(panel.spellRes * 100).toFixed(1)}%`, subNote: "智识转化", isBoosted: panel.spellRes > 1e-4 },
        ]),
      },
      {
        title: "属性与法术伤害加成",
        rows: filter([
          { label: "物理伤害加成", valueText: `+${(panel.elemDmgBonus.Physical * 100).toFixed(1)}%`, isBoosted: panel.elemDmgBonus.Physical > 1e-4, elem: "Physical" },
          { label: "灼热伤害加成", valueText: `+${(panel.elemDmgBonus.Fire * 100).toFixed(1)}%`, isBoosted: panel.elemDmgBonus.Fire > 1e-4, elem: "Fire" },
          { label: "电磁伤害加成", valueText: `+${(panel.elemDmgBonus.Pulse * 100).toFixed(1)}%`, isBoosted: panel.elemDmgBonus.Pulse > 1e-4, elem: "Pulse" },
          { label: "寒冷伤害加成", valueText: `+${(panel.elemDmgBonus.Cryst * 100).toFixed(1)}%`, isBoosted: panel.elemDmgBonus.Cryst > 1e-4, elem: "Cryst" },
          { label: "自然伤害加成", valueText: `+${(panel.elemDmgBonus.Natural * 100).toFixed(1)}%`, isBoosted: panel.elemDmgBonus.Natural > 1e-4, elem: "Natural" },
          { label: "法术伤害加成", valueText: `+${(panel.spellDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.spellDmgBonus > 1e-4 },
          { label: "全类型伤害加成", valueText: `+${(panel.allDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.allDmgBonus > 1e-4 },
        ]),
      },
      {
        title: "技能与失衡伤害加成",
        rows: filter([
          { label: "普通攻击伤害加成", valueText: `+${(panel.normalAttackDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.normalAttackDmgBonus > 1e-4 },
          { label: "战技伤害加成", valueText: `+${(panel.battleSkillDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.battleSkillDmgBonus > 1e-4 },
          { label: "连携技伤害加成", valueText: `+${(panel.comboSkillDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.comboSkillDmgBonus > 1e-4 },
          { label: "终结技伤害加成", valueText: `+${(panel.ultSkillDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.ultSkillDmgBonus > 1e-4 },
          { label: "全技能伤害加成", valueText: `+${(panel.allSkillDmgBonus * 100).toFixed(1)}%`, isBoosted: panel.allSkillDmgBonus > 1e-4 },
          { label: "对失衡目标伤害加成", valueText: `+${(panel.brokenDmgBonus * 100).toFixed(1)}%`, subNote: "失衡易伤另计 +30%", isBoosted: panel.brokenDmgBonus > 1e-4 },
        ]),
      },
    ].filter((s) => s.rows.length > 0);
  });

  const visibleAggGear = $derived(
    (panel?.gearStatContributions ?? []).filter((row) => {
      const total = gearSummaryScope === "equips_only" ? row.equipVal + row.suitVal : row.equipVal + row.suitVal + row.weaponVal;
      return Math.abs(total) > 1e-5;
    })
  );
</script>

{#if currentSlot && op}
  <ResponsiveModal bind:open title="{op.name} 属性与装备加成详情" maxWidth="56rem" bodyClass="csi-body" {onClose}>
    {#snippet header()}
      <div class="csi-head">
        <div class="csi-op-tabs" role="tablist" aria-label="切换查看小队干员">
          {#each slots as s (s.slotIndex)}
            {#if s.loadout.operatorName}
              <button
                type="button"
                role="tab"
                aria-selected={s.slotIndex === currentSlot.slotIndex}
                class={["csi-op-tab", s.slotIndex === currentSlot.slotIndex && "is-active"]}
                onclick={() => onSelectSlot(s.slotIndex)}
              >
                <span class="csi-slot font-display-num">0{s.slotIndex + 1}</span>
                <OperatorAvatar name={s.loadout.operatorName} size="xs" />
                <span class="ef-trunc">{s.loadout.operatorName}</span>
              </button>
            {/if}
          {/each}
        </div>
        <div class="csi-head-r">
          <SegmentedControl
            value={tab}
            ariaLabel="面板视图切换"
            options={[
              { value: "attributes", label: "干员属性面板" },
              { value: "equipment", label: "装备属性加成" },
            ]}
            onchange={(v) => (tab = v)}
          />
          <button type="button" class="ef-btn ef-btn--sm ef-btn--icon" aria-label="关闭属性与装备详情" onclick={onClose}>
            <X size={15} />
          </button>
        </div>
      </div>
    {/snippet}

    <div class="csi-id-strip">
      <div class="csi-id-left">
        <OperatorAvatar name={op.name} size="md" />
        <div class="csi-id-meta">
          <div class="csi-id-line">
            <h2>{op.name}</h2>
            <span style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
            <span class="csi-elem" style:color={ELEMENT_COLORS[op.element]}>{ELEMENT_LABELS[op.element]}</span>
            <small>{shipOp?.profession ? `${shipOp.profession} / ` : ""}{WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}</small>
            {#if panel?.activeStance}<span class="ef-badge">{panel.activeStance}</span>{/if}
          </div>
          <div class="csi-id-sub tabular-nums">
            <span>{ZH_ELITE[currentSlot.loadout.elite] ?? ELITE_LABELS[currentSlot.loadout.elite]} Lv.{currentSlot.loadout.level}</span>
            <span>/ 干员 {currentSlot.loadout.potential}潜</span>
            {#if weapon && weaponPotInfo}<span>/ {weapon.name} Lv.{currentSlot.loadout.weaponLevel} {formatWeaponPotentialLabel(weaponPotInfo.potential)}</span>{/if}
            <span>/ 精锻 +{currentSlot.loadout.equipForge ?? 3}</span>
            {#if onInspectOperator}
              <button type="button" class="csi-atlas-btn" onclick={() => { onClose(); onInspectOperator(op.id); }}>
                <BookOpen size={11} />查看技能天赋
              </button>
            {/if}
          </div>
        </div>
      </div>
      {#if tab === "attributes"}
        <SegmentedControl
          value={onlyBoostedAttrs ? "boost" : "all"}
          ariaLabel="属性行筛选"
          options={[{ value: "all", label: "全部属性" }, { value: "boost", label: "仅加成项" }]}
          onchange={(v) => (onlyBoostedAttrs = v === "boost")}
        />
      {:else}
        <SegmentedControl
          value={gearSummaryScope}
          ariaLabel="装备加成汇总口径"
          options={[{ value: "all_gear", label: "含武器全部穿戴" }, { value: "equips_only", label: "仅4件装备+套装" }]}
          onchange={(v) => (gearSummaryScope = v)}
        />
      {/if}
    </div>

    {#if tab === "attributes"}
      {#if panel}
        <div class="csi-kpi3 tabular-nums">
          <div class="csi-kpi-box">
            <div class="csi-kpi-top"><span>最大生命值</span><strong class="font-display-num">{panel.hp.toLocaleString()}</strong></div>
            <small>基础 {panel.baseHp.toLocaleString()} + 加成 <em>+{Math.max(0, panel.hp - panel.baseHp).toLocaleString()}</em></small>
          </div>
          <div class="csi-kpi-box is-accent">
            <div class="csi-kpi-top"><span>攻击力</span><strong class="font-display-num">{Math.round(panel.panelAtk).toLocaleString()}</strong></div>
            <small>白值 {panel.baseAtkTotal} / 攻加成 +{(panel.permanentAtkPct * 100).toFixed(1)}% / 能力倍率 +{(panel.abilityAtkScalar * 100).toFixed(1)}%</small>
          </div>
          <div class="csi-kpi-box">
            <div class="csi-kpi-top"><span>防御力</span><strong class="font-display-num">{panel.def.toLocaleString()}</strong></div>
            <small>减伤 {((Math.max(0, panel.def) / (100 + Math.max(0, panel.def))) * 100).toFixed(1)}%</small>
          </div>
        </div>

        <div class="csi-attrs4 tabular-nums">
          {#each ([
            ["str", panel.strVal, panel.baseAttrs?.[0] ?? panel.strVal, `生命 +${(panel.strVal * 5).toLocaleString()}`],
            ["agi", panel.agiVal, panel.baseAttrs?.[1] ?? panel.agiVal, `物抗 +${(panel.physRes * 100).toFixed(1)}%`],
            ["wisd", panel.wisdVal, panel.baseAttrs?.[2] ?? panel.wisdVal, `法抗 +${(panel.spellRes * 100).toFixed(1)}%`],
            ["will", panel.willVal, panel.baseAttrs?.[3] ?? panel.willVal, `受治疗 +${(panel.healTakenBonus * 100).toFixed(1)}%`],
          ] as const) as [k, val, base, note] (k)}
            {const isMain = $derived(op.mainAttr === k)}
            {const isSub = $derived(op.subAttr === k)}
            <div class={["csi-attr-card", isMain && "is-main", isSub && "is-sub"]}>
              <div class="csi-attr-top">
                <span>{ATTR_LABELS[k]} {#if isMain}<em class="tag-main">主</em>{:else if isSub}<em class="tag-sub">副</em>{/if}</span>
                <strong class="font-display-num">{val}</strong>
              </div>
              <small>基础 {base}{#if val - base > 0} <b>+{val - base}</b>{/if}</small>
              <div class="csi-attr-note">{note}</div>
            </div>
          {/each}
        </div>

        <div class="csi-tbl-grid">
          {#each statSections as sec (sec.title)}
            <div class="csi-tbl">
              <div class="csi-tbl-head">{sec.title}</div>
              <dl>
                {#each sec.rows as row (row.label)}
                  <div class="csi-tbl-row tabular-nums">
                    <dt style:color={row.elem && row.isBoosted ? ELEMENT_COLORS[row.elem] : undefined} class={[row.isBoosted && "is-bold"]}>
                      {row.label}
                      {#if row.subNote}<small>{row.subNote}</small>{/if}
                    </dt>
                    <dd class={["font-display-num", row.isBoosted && "is-bold"]}>{row.valueText}</dd>
                  </div>
                {/each}
              </dl>
            </div>
          {/each}
        </div>
      {:else}
        <div class="ef-empty">正在同步计算干员完整属性面板…</div>
      {/if}
    {:else}
      <div class="csi-tbl">
        <div class="csi-tbl-head">
          <span>{gearSummaryScope === "all_gear" ? "穿戴装备与武器常驻属性加成总计" : "4件金装与套装常驻属性加成总计"}</span>
          <small>共 {visibleAggGear.length} 项</small>
        </div>
        {#if visibleAggGear.length > 0}
          <div class="csi-agg-grid">
            {#each visibleAggGear as row (row.key)}
              {const total = $derived(gearSummaryScope === "equips_only" ? row.equipVal + row.suitVal : row.equipVal + row.suitVal + row.weaponVal)}
              <div class="csi-tbl-row tabular-nums">
                <span class="is-bold">{row.label}</span>
                <strong class="font-display-num is-ok">{formatBonusVal(total, row.isPercent)}</strong>
              </div>
            {/each}
          </div>
        {:else}
          <div class="ef-empty">当前未穿戴提供常驻属性加成的装备</div>
        {/if}
      </div>

      <div class={["csi-suit-box", primarySuitInfo.active && "is-active"]}>
        <div class="csi-suit-head">
          {#if primarySuitInfo.suit}
            <img src={resolveSuitIcon(primarySuitInfo.suit.id)} alt={primarySuitInfo.suit.name} class="csi-suit-ic" />
            <strong>{primarySuitInfo.suit.name} 套组效果</strong>
            <span class="ef-badge">{primarySuitInfo.slots.length}/{primarySuitInfo.suit.equipCount} 件{primarySuitInfo.active ? "已激活" : ""}</span>
          {:else}
            <strong>散搭金装配置</strong>
          {/if}
        </div>
        {#if primarySuitInfo.suit}<p>{primarySuitInfo.suit.desc}</p>{/if}
      </div>

      <div class="csi-eq-grid">
        {#each SLOT_TITLES as slotTitle, idx (`${slotTitle}-${idx}`)}
          {const eq = $derived(EQUIP_BY_ID.get(currentSlot.effectiveEquipIds[idx] ?? ""))}
          {const part = $derived(SLOT_PARTS[idx] ?? 2)}
          {const forge = $derived(currentSlot.loadout.equipForge ?? 3)}
          {const isLocked = $derived(Boolean(currentSlot.loadout.equipLocked[idx]))}
          {const inSuit = $derived(Boolean(primarySuitInfo.active && eq?.suitId && eq.suitId === primarySuitInfo.suit?.id))}
          <div class="csi-eq-card">
            <div class="csi-eq-top">
              <div class="csi-eq-id">
                <EquipThumb equipOrId={eq} {part} size="lg" inActiveSuit={inSuit} />
                <div class="csi-eq-meta">
                  <small>{slotTitle}{eq?.suitId && COMBAT_CATALOG.suits[eq.suitId] ? ` / ${COMBAT_CATALOG.suits[eq.suitId].name}` : ""}</small>
                  <strong>{eq?.name ?? "未穿戴装备"}</strong>
                </div>
              </div>
              {#if gearScope !== "locked_only"}
                <span class={["ef-badge", isLocked ? "ef-badge--accent" : "ef-badge--auto"]}>
                  {#if isLocked}<Lock size={10} />已锁{:else}<Sparkles size={10} />自动{/if}
                </span>
              {/if}
            </div>
            {#if eq}
              <dl class="csi-eq-mods tabular-nums">
                <div class="csi-eq-def">
                  <dt><Shield size={12} />基础防御力</dt>
                  <dd class="font-display-num">+{eq.baseDef ?? 0}</dd>
                </div>
                {#each formatMods(eq, forge, op.mainAttr, op.subAttr) as m (m.key)}
                  <div class="csi-eq-mod">
                    <dt>{m.label}{#if m.rangeNote}<small>({m.rangeNote})</small>{/if}</dt>
                    <dd class="font-display-num">{m.currentText}</dd>
                  </div>
                {/each}
              </dl>
            {/if}
          </div>
        {/each}
      </div>

      {#if weapon && weaponPotInfo}
        <div class="csi-wpn-box">
          <div class="csi-wpn-head">
            <div class="csi-eq-id">
              {#if weapon.icon}<img src={weapon.icon} alt={weapon.name} class="csi-wpn-ic" />{/if}
              <div>
                <strong>{weapon.name} <span style:color={rarityColorVar(weapon.rarity)}>{weapon.rarity}★</span></strong>
                <small>Lv.{currentSlot.loadout.weaponLevel} / {formatWeaponPotentialLabel(weaponPotInfo.potential)} / 词条 {currentSlot.loadout.weaponRanks.join(" / ")}</small>
              </div>
            </div>
            <div class="csi-wpn-atk tabular-nums">
              <small>基础攻击力</small>
              <strong class="font-display-num">+{weapon.baseAtk[Math.max(0, Math.min(89, (currentSlot.loadout.weaponLevel || 90) - 1))] ?? 0}</strong>
            </div>
          </div>
          <div class="csi-wpn-skills">
            {#each weapon.skills as sk, sIdx (`${sk.id}-${sIdx}`)}
              {const rank = $derived(Math.max(1, Math.min(Math.max(1, sk.ranks.length), currentSlot.loadout.weaponRanks[sIdx] ?? 4)))}
              <div class="csi-wpn-sk">
                <div class="csi-wpn-sk-top">
                  <span><em class="ef-badge">{WPN_TAGS[sIdx] ?? `词条${sIdx + 1}`}</em> {sk.name}</span>
                  <strong class="font-display-num">Lv.{rank}</strong>
                </div>
                <p>{interpolateGameDesc(sk.rawDesc, sk.ranks[rank - 1], sk.desc)}</p>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    {/if}
  </ResponsiveModal>
{/if}

<style>
  :global(.csi-body) { display: flex; flex-direction: column; gap: 0.75rem; }
  .csi-head { display: flex; flex-wrap: wrap; width: 100%; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .csi-op-tabs { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  @media (min-width: 640px) { .csi-op-tabs { display: flex; flex-wrap: wrap; } }
  .csi-op-tab {
    display: inline-flex; height: 1.9rem; align-items: center; justify-content: center; gap: 0.3rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface);
    padding: 0 0.5rem; font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary); min-width: 0;
  }
  .csi-op-tab.is-active { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .csi-slot { display: none; font-size: 0.6875rem; color: var(--ink-muted); }
  @media (min-width: 640px) { .csi-slot { display: inline; } }
  .csi-head-r { display: flex; align-items: center; gap: 0.45rem; }
  .csi-id-strip {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding-bottom: 0.625rem; border-bottom: 1px solid var(--border-subtle);
  }
  .csi-id-left { display: flex; min-width: 0; align-items: center; gap: 0.625rem; }
  .csi-id-meta { min-width: 0; }
  .csi-id-line { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .csi-id-line h2 { margin: 0; font-size: 0.9rem; font-weight: 700; }
  .csi-elem { border-radius: 3px; background: var(--surface-subtle); padding: 1px 5px; font-size: 0.6875rem; font-weight: 600; }
  .csi-id-line small { font-size: 0.72rem; color: var(--ink-secondary); }
  .csi-id-sub { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem; margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-atlas-btn { display: inline-flex; align-items: center; gap: 3px; border: 0; background: transparent; padding: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .csi-atlas-btn:hover { text-decoration: underline; }
  .csi-kpi3 { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 640px) { .csi-kpi3 { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .csi-kpi-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.5rem 0.75rem; }
  .csi-kpi-box.is-accent { border-color: color-mix(in srgb, var(--accent) 60%, transparent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .csi-kpi-top { display: flex; align-items: baseline; justify-content: space-between; font-size: 0.75rem; font-weight: 600; }
  .csi-kpi-top strong { font-size: 1.15rem; font-weight: 700; }
  .csi-kpi-box small { display: block; margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-kpi-box em { font-style: normal; font-weight: 600; color: var(--ok); }
  .csi-attrs4 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .csi-attrs4 { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .csi-attr-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.5rem 0.625rem; }
  .csi-attr-card.is-main { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 30%, transparent); }
  .csi-attr-card.is-sub { border-color: var(--border-strong); }
  .csi-attr-top { display: flex; align-items: center; justify-content: space-between; font-size: 0.75rem; font-weight: 700; }
  .csi-attr-top strong { font-size: 1rem; }
  .tag-main { font-style: normal; border-radius: 2px; background: var(--accent-bright); color: var(--accent-ink); padding: 1px 4px; font-size: 0.6rem; }
  .tag-sub { font-style: normal; border-radius: 2px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary); padding: 1px 4px; font-size: 0.6rem; }
  .csi-attr-card small { font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-attr-card b { color: var(--ok); }
  .csi-attr-note { margin-top: 0.25rem; padding-top: 0.25rem; border-top: 1px solid var(--border-subtle); font-size: 0.656rem; color: var(--ink-secondary); }
  .csi-tbl-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 768px) { .csi-tbl-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .csi-tbl { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); overflow: hidden; }
  .csi-tbl-head {
    display: flex; align-items: center; justify-content: space-between;
    padding: 0.45rem 0.75rem; border-bottom: 1px solid var(--border-subtle);
    background: var(--surface-subtle); font-size: 0.75rem; font-weight: 700;
  }
  .csi-tbl-head small { font-weight: 500; color: var(--ink-muted); }
  .csi-tbl dl { margin: 0; }
  .csi-agg-grid { display: grid; grid-template-columns: 1fr; }
  @media (min-width: 640px) { .csi-agg-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .csi-tbl-row {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem;
  }
  .csi-tbl-row dt { color: var(--ink-muted); }
  .csi-tbl-row dt small { margin-left: 0.35rem; font-size: 0.656rem; color: var(--ink-muted); }
  .csi-tbl-row dd { margin: 0; color: var(--ink-muted); }
  .is-bold { font-weight: 700; color: var(--ink) !important; }
  .is-ok { color: var(--ok); }
  .csi-suit-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.625rem 0.75rem; }
  .csi-suit-box.is-active { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 32%, transparent); }
  .csi-suit-head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; font-size: 0.75rem; }
  .csi-suit-ic { width: 1.75rem; height: 1.75rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); object-fit: contain; padding: 2px; }
  .csi-suit-box p { margin: 0.375rem 0 0; font-size: 0.75rem; line-height: 1.5; color: var(--ink-secondary); white-space: pre-line; }
  .csi-eq-grid { display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 640px) { .csi-eq-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .csi-eq-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem; }
  .csi-eq-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  .csi-eq-id { display: flex; min-width: 0; align-items: center; gap: 0.5rem; }
  .csi-eq-meta { display: flex; flex-direction: column; min-width: 0; font-size: 0.75rem; }
  .csi-eq-meta small { font-size: 0.656rem; color: var(--ink-muted); }
  .csi-eq-mods { margin: 0.5rem 0 0; display: flex; flex-direction: column; gap: 0.3rem; font-size: 0.75rem; }
  .csi-eq-def { display: flex; align-items: center; justify-content: space-between; border-radius: 4px; background: var(--surface-subtle); padding: 0.25rem 0.5rem; }
  .csi-eq-def dt { display: inline-flex; align-items: center; gap: 0.25rem; color: var(--ink-secondary); }
  .csi-eq-def dd, .csi-eq-mod dd { margin: 0; font-weight: 700; }
  .csi-eq-mod { display: flex; align-items: center; justify-content: space-between; padding: 0 0.25rem; }
  .csi-eq-mod dt small { margin-left: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .csi-wpn-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.75rem; }
  .csi-wpn-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  .csi-wpn-ic { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); object-fit: contain; padding: 2px; }
  .csi-wpn-head strong { display: block; font-size: 0.8rem; }
  .csi-wpn-head small { font-size: 0.6875rem; color: var(--ink-muted); }
  .csi-wpn-atk { text-align: right; border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.25rem 0.625rem; }
  .csi-wpn-atk strong { display: block; font-size: 0.9rem; }
  .csi-wpn-skills { display: flex; flex-direction: column; gap: 0.45rem; margin-top: 0.5rem; }
  .csi-wpn-sk { border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.45rem 0.625rem; font-size: 0.75rem; }
  .csi-wpn-sk-top { display: flex; align-items: center; justify-content: space-between; font-weight: 700; }
  .csi-wpn-sk p { margin: 0.25rem 0 0; line-height: 1.5; color: var(--ink-secondary); white-space: pre-line; }
</style>
