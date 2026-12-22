<script lang="ts">
  import type { OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import {
    ATTR_LABELS,
    ELEMENT_COLORS,
    type CombatCatalogOperator,
  } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";

  interface StatRow {
    label: string;
    valueText: string;
    subNote?: string;
    isBoosted: boolean;
    elem?: CombatElement;
  }

  let {
    op,
    panel,
    onlyBoosted = false,
  }: {
    op: CombatCatalogOperator;
    panel: OperatorPanelReport;
    onlyBoosted?: boolean;
  } = $props();

  const primaryAttrs = $derived([
    ["str", panel.strVal, panel.baseAttrs?.[0] ?? panel.strVal, `生命 +${(panel.strVal * 5).toLocaleString()}`],
    ["agi", panel.agiVal, panel.baseAttrs?.[1] ?? panel.agiVal, `物抗 +${(panel.physRes * 100).toFixed(1)}%`],
    ["wisd", panel.wisdVal, panel.baseAttrs?.[2] ?? panel.wisdVal, `法抗 +${(panel.spellRes * 100).toFixed(1)}%`],
    ["will", panel.willVal, panel.baseAttrs?.[3] ?? panel.willVal, `受治疗 +${(panel.healTakenBonus * 100).toFixed(1)}%`],
  ] as const);

  const sections = $derived.by(() => {
    const keep = (rows: StatRow[]) => (onlyBoosted ? rows.filter((r) => r.isBoosted) : rows);
    return [
      {
        title: "进阶战斗与充能属性",
        rows: keep([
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
        rows: keep([
          { label: "全类型伤害减免", valueText: `+${(panel.dmgTakenReduction * 100).toFixed(1)}%`, isBoosted: panel.dmgTakenReduction > 1e-4 },
          { label: "物理抗性", valueText: `${(panel.physRes * 100).toFixed(1)}%`, subNote: "敏捷转化", isBoosted: panel.physRes > 1e-4 },
          { label: "法术抗性", valueText: `${(panel.spellRes * 100).toFixed(1)}%`, subNote: "智识转化", isBoosted: panel.spellRes > 1e-4 },
        ]),
      },
      {
        title: "属性与法术伤害加成",
        rows: keep([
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
        rows: keep([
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
</script>

<div class="oat-kpi3 tabular-nums">
  <div class="oat-kpi-box">
    <div class="oat-kpi-top"><span>最大生命值</span><strong class="font-display-num">{panel.hp.toLocaleString()}</strong></div>
    <small>基础 {panel.baseHp.toLocaleString()} + 加成 <em>+{Math.max(0, panel.hp - panel.baseHp).toLocaleString()}</em></small>
  </div>
  <div class="oat-kpi-box is-accent">
    <div class="oat-kpi-top"><span>攻击力</span><strong class="font-display-num">{Math.round(panel.panelAtk).toLocaleString()}</strong></div>
    <small>白值 {panel.baseAtkTotal} / 攻加成 +{(panel.permanentAtkPct * 100).toFixed(1)}% / 能力倍率 +{(panel.abilityAtkScalar * 100).toFixed(1)}%</small>
  </div>
  <div class="oat-kpi-box">
    <div class="oat-kpi-top"><span>防御力</span><strong class="font-display-num">{panel.def.toLocaleString()}</strong></div>
    <small>减伤 {((Math.max(0, panel.def) / (100 + Math.max(0, panel.def))) * 100).toFixed(1)}%</small>
  </div>
</div>

<div class="oat-attrs4 tabular-nums">
  {#each primaryAttrs as [k, val, base, note] (k)}
    {const isMain = $derived(op.mainAttr === k)}
    {const isSub = $derived(op.subAttr === k)}
    <div class={["oat-attr-card", isMain && "is-main", isSub && "is-sub"]}>
      <div class="oat-attr-top">
        <span>{ATTR_LABELS[k]} {#if isMain}<em class="tag-main">主</em>{:else if isSub}<em class="tag-sub">副</em>{/if}</span>
        <strong class="font-display-num">{val}</strong>
      </div>
      <small>基础 {base}{#if val - base > 0} <b>+{val - base}</b>{/if}</small>
      <div class="oat-attr-note">{note}</div>
    </div>
  {/each}
</div>

<div class="oat-tbl-grid">
  {#each sections as sec (sec.title)}
    <div class="oat-tbl">
      <div class="oat-tbl-head">{sec.title}</div>
      <dl>
        {#each sec.rows as row (row.label)}
          <div class="oat-tbl-row tabular-nums">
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

<style>
  .oat-kpi3 { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 640px) { .oat-kpi3 { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .oat-kpi-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.5rem 0.75rem; }
  .oat-kpi-box.is-accent { border-color: color-mix(in srgb, var(--accent) 60%, transparent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .oat-kpi-top { display: flex; align-items: baseline; justify-content: space-between; font-size: 0.75rem; font-weight: 600; }
  .oat-kpi-top strong { font-size: 1.15rem; font-weight: 700; }
  .oat-kpi-box small { display: block; margin-top: 2px; font-size: 0.6875rem; color: var(--ink-muted); }
  .oat-kpi-box em { font-style: normal; font-weight: 600; color: var(--ok); }
  .oat-attrs4 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  @media (min-width: 640px) { .oat-attrs4 { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .oat-attr-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.5rem 0.625rem; }
  .oat-attr-card.is-main { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 30%, transparent); }
  .oat-attr-card.is-sub { border-color: var(--border-strong); }
  .oat-attr-top { display: flex; align-items: center; justify-content: space-between; font-size: 0.75rem; font-weight: 700; }
  .oat-attr-top strong { font-size: 1rem; }
  .tag-main { font-style: normal; border-radius: 2px; background: var(--accent-bright); color: var(--accent-ink); padding: 1px 4px; font-size: 0.6rem; }
  .tag-sub { font-style: normal; border-radius: 2px; border: 1px solid var(--border); background: var(--surface); color: var(--ink-secondary); padding: 1px 4px; font-size: 0.6rem; }
  .oat-attr-card small { font-size: 0.6875rem; color: var(--ink-muted); }
  .oat-attr-card b { color: var(--ok); }
  .oat-attr-note { margin-top: 0.25rem; padding-top: 0.25rem; border-top: 1px solid var(--border-subtle); font-size: 0.656rem; color: var(--ink-secondary); }
  .oat-tbl-grid { display: grid; grid-template-columns: 1fr; gap: 0.75rem; }
  @media (min-width: 768px) { .oat-tbl-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .oat-tbl { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); overflow: hidden; }
  .oat-tbl-head { padding: 0.45rem 0.75rem; border-bottom: 1px solid var(--border-subtle); background: var(--surface-subtle); font-size: 0.75rem; font-weight: 700; }
  .oat-tbl dl { margin: 0; }
  .oat-tbl-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .oat-tbl-row dt { color: var(--ink-muted); }
  .oat-tbl-row dt small { margin-left: 0.35rem; font-size: 0.656rem; color: var(--ink-muted); }
  .oat-tbl-row dd { margin: 0; color: var(--ink-muted); }
  .oat-tbl-row dt.is-bold, .oat-tbl-row dd.is-bold { font-weight: 700; color: var(--ink); }
</style>
