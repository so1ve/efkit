<script lang="ts">
  import { Lock, Shield, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { GearScope, OperatorPanelReport } from "#lib/domains/combat/api.gen";
  import {
    ATTR_LABELS,
    getCombatCatalog,
    getEquipById,
    interpolateGameDesc,
    resolveSuitIcon,
    type CombatCatalogOperator,
    type CombatT4Equip,
  } from "#lib/domains/combat/catalog";
  import { decomposeWeaponRanks, formatWeaponPotentialLabel } from "#lib/domains/combat/loadout";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { getEquipPicture } from "#lib/utils/assets/equips";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { formatAttrMod, rarityColorVar } from "#lib/utils/format";
  import { clampInt } from "#lib/utils/math";
  import EquipThumb from "../squad/EquipThumb.svelte";

  const SLOT_TITLES = ["护甲", "护手", "配件 1", "配件 2"] as const;
  const SLOT_PARTS = [0, 1, 2, 2] as const;
  const WPN_TAGS = ["基础词条", "附加词条", "特性技能"] as const;

  let {
    op,
    resolved,
    panel,
    gearScope,
    scope = "all_gear",
  }: {
    op: CombatCatalogOperator;
    resolved: ResolvedSlotLoadout;
    panel: OperatorPanelReport | null;
    gearScope: GearScope;
    scope: "all_gear" | "equips_only";
  } = $props();

  const mainLabel = $derived(ATTR_LABELS[op.mainAttr]);
  const subLabel = $derived(ATTR_LABELS[op.subAttr]);
  const weapon = $derived(getCombatCatalog().weapons[resolved.weaponId]);
  const weaponPot = $derived(decomposeWeaponRanks(resolved.weaponRanks));

  function fmtAgg(val: number, isPercent: boolean): string {
    if (isPercent) return `+${(val * 100).toFixed(1)}%`;
    const r = Math.abs(val - Math.round(val)) < 0.05 ? Math.round(val) : Number(val.toFixed(1));
    return `+${r.toLocaleString()}`;
  }

  function formatEquipMods(eq: CombatT4Equip | undefined, forge: number) {
    if (!eq) return [];
    const fIdx = clampInt(forge, 0, 3, 3);
    return eq.mods
      .map((m, idx) => {
        const cur = formatAttrMod(m.attr, m.values[fIdx] ?? m.values[0] ?? 0, mainLabel, subLabel);
        if (!cur) return null;
        const base = formatAttrMod(m.attr, m.values[0] ?? 0, mainLabel, subLabel);
        const max = formatAttrMod(m.attr, m.values[3] ?? 0, mainLabel, subLabel);
        const rangeNote =
          !base || !max || base.valueText === max.valueText
            ? null
            : fIdx === 3
              ? `初值 ${base.valueText}`
              : fIdx === 0
                ? `满锻 ${max.valueText}`
                : `初值 ${base.valueText} / 满锻 ${max.valueText}`;
        return { key: `${m.attr}-${idx}`, label: cur.label, valueText: cur.valueText, rangeNote };
      })
      .filter((x): x is NonNullable<typeof x> => x !== null);
  }

  const primarySuit = $derived.by(() => {
    const map = new Map<string, number[]>();
    resolved.equipIds.forEach((eid, idx) => {
      const eq = getEquipById(eid);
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
    const suit = bestId ? getCombatCatalog().suits[bestId] : undefined;
    return { suit, slots: bestSlots, active: Boolean(suit && bestSlots.length >= suit.equipCount) };
  });

  const visibleAgg = $derived(
    (panel?.gearStatContributions ?? []).filter((row) => {
      const total = scope === "equips_only" ? row.equipVal + row.suitVal : row.equipVal + row.suitVal + row.weaponVal;
      return Math.abs(total) > 1e-5;
    }),
  );
</script>

<div class="gcb-tbl">
  <div class="gcb-tbl-head">
    <span>{scope === "all_gear" ? "穿戴装备与武器常驻属性加成总计" : "4件金装与套装常驻属性加成总计"}</span>
    <small>共 {visibleAgg.length} 项</small>
  </div>
  {#if visibleAgg.length > 0}
    <div class="gcb-agg-grid">
      {#each visibleAgg as row (row.key)}
        {const total = $derived(scope === "equips_only" ? row.equipVal + row.suitVal : row.equipVal + row.suitVal + row.weaponVal)}
        <div class="gcb-tbl-row tabular-nums">
          <span class="gcb-bold">{row.label}</span>
          <strong class="font-display-num gcb-ok">{fmtAgg(total, row.isPercent)}</strong>
        </div>
      {/each}
    </div>
  {:else}
    <div class="ef-empty">当前未穿戴提供常驻属性加成的装备</div>
  {/if}
</div>

<div class={["gcb-suit-box", primarySuit.active && "is-active"]}>
  <div class="gcb-suit-head">
    {#if primarySuit.suit}
      <EnhancedImg picture={getEquipPicture(resolveSuitIcon(primarySuit.suit.id))} alt={primarySuit.suit.name} class="gcb-suit-ic" />
      <strong>{primarySuit.suit.name} 套组效果</strong>
      <span class="ef-badge">{primarySuit.slots.length}/{primarySuit.suit.equipCount} 件{primarySuit.active ? "已激活" : ""}</span>
    {:else}
      <strong>散搭金装配置</strong>
    {/if}
  </div>
  {#if primarySuit.suit}<p>{primarySuit.suit.desc}</p>{/if}
</div>

<div class="gcb-eq-grid">
  {#each SLOT_TITLES as slotTitle, idx (`${slotTitle}-${idx}`)}
    {const eq = $derived(getEquipById(resolved.equipIds[idx] ?? ""))}
    {const part = $derived(SLOT_PARTS[idx] ?? 2)}
    {const isLocked = $derived(resolved.equipSources[idx] === "locked")}
    {const inSuit = $derived(Boolean(primarySuit.active && eq?.suitId && eq.suitId === primarySuit.suit?.id))}
    <div class="gcb-eq-card">
      <div class="gcb-eq-top">
        <div class="gcb-eq-id">
          <EquipThumb equipOrId={eq} {part} size="lg" inActiveSuit={inSuit} source={resolved.equipSources[idx]} />
          <div class="gcb-eq-meta">
            <small>{slotTitle}{eq?.suitId && getCombatCatalog().suits[eq.suitId] ? ` / ${getCombatCatalog().suits[eq.suitId].name}` : ""}</small>
            <strong>{eq?.name ?? "未穿戴装备"}</strong>
          </div>
        </div>
        {#if gearScope !== "locked_only" || isLocked}
          <span class={["ef-badge", isLocked ? "ef-badge--accent" : "ef-badge--auto"]}>
            {#if isLocked}<Lock size={10} />已锁{:else}<Sparkles size={10} />自动{/if}
          </span>
        {/if}
      </div>
      {#if eq}
        <dl class="gcb-eq-mods tabular-nums">
          <div class="gcb-eq-def">
            <dt><Shield size={12} />基础防御力</dt>
            <dd class="font-display-num">+{eq.baseDef ?? 0}</dd>
          </div>
          {#each formatEquipMods(eq, resolved.equipForge) as m (m.key)}
            <div class="gcb-eq-mod">
              <dt>{m.label}{#if m.rangeNote}<small>({m.rangeNote})</small>{/if}</dt>
              <dd class="font-display-num">{m.valueText}</dd>
            </div>
          {/each}
        </dl>
      {/if}
    </div>
  {/each}
</div>

{#if weapon}
  <div class="gcb-wpn-box">
    <div class="gcb-wpn-head">
      <div class="gcb-eq-id">
        <EnhancedImg picture={getWeaponPicture(weapon.icon)} alt={weapon.name} class="gcb-wpn-ic" />
        <div>
          <strong>{weapon.name} <span style:color={rarityColorVar(weapon.rarity)}>{weapon.rarity}★</span></strong>
          <small>Lv.{resolved.weaponLevel} / {formatWeaponPotentialLabel(weaponPot.potential)} / 词条 {resolved.weaponRanks.join(" / ")}</small>
        </div>
      </div>
      <div class="gcb-wpn-atk tabular-nums">
        <small>基础攻击力</small>
        <strong class="font-display-num">+{weapon.baseAtk[clampInt(resolved.weaponLevel - 1, 0, 89, 89)] ?? 0}</strong>
      </div>
    </div>
    <div class="gcb-wpn-skills">
      {#each weapon.skills as sk, sIdx (`${sk.id}-${sIdx}`)}
        {const rank = $derived(clampInt(resolved.weaponRanks[sIdx], 1, Math.max(1, sk.ranks.length), 4))}
        <div class="gcb-wpn-sk">
          <div class="gcb-wpn-sk-top">
            <span><em class="ef-badge">{WPN_TAGS[sIdx] ?? `词条${sIdx + 1}`}</em> {sk.name}</span>
            <strong class="font-display-num">Lv.{rank}</strong>
          </div>
          <p>{interpolateGameDesc(sk.rawDesc, sk.ranks[rank - 1], sk.desc)}</p>
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .gcb-tbl { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); overflow: hidden; }
  .gcb-tbl-head { display: flex; align-items: center; justify-content: space-between; padding: 0.45rem 0.75rem; border-bottom: 1px solid var(--border-subtle); background: var(--surface-subtle); font-size: 0.75rem; font-weight: 700; }
  .gcb-tbl-head small { font-weight: 500; color: var(--ink-muted); }
  .gcb-agg-grid { display: grid; grid-template-columns: 1fr; }
  @media (min-width: 640px) { .gcb-agg-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .gcb-tbl-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .gcb-bold { font-weight: 700; color: var(--ink); }
  .gcb-ok { color: var(--ok); }
  .gcb-suit-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.625rem 0.75rem; }
  .gcb-suit-box.is-active { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 32%, transparent); }
  .gcb-suit-head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; font-size: 0.75rem; }
  :global(.gcb-suit-ic) { width: 1.75rem; height: 1.75rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); object-fit: contain; padding: 2px; }
  .gcb-suit-box p { margin: 0.375rem 0 0; font-size: 0.75rem; line-height: 1.5; color: var(--ink-secondary); white-space: pre-line; }
  .gcb-eq-grid { display: grid; grid-template-columns: 1fr; gap: 0.625rem; }
  @media (min-width: 640px) { .gcb-eq-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .gcb-eq-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.625rem; }
  .gcb-eq-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  .gcb-eq-id { display: flex; min-width: 0; align-items: center; gap: 0.5rem; }
  .gcb-eq-meta { display: flex; flex-direction: column; min-width: 0; font-size: 0.75rem; }
  .gcb-eq-meta small { font-size: 0.656rem; color: var(--ink-muted); }
  .gcb-eq-mods { margin: 0.5rem 0 0; display: flex; flex-direction: column; gap: 0.3rem; font-size: 0.75rem; }
  .gcb-eq-def { display: flex; align-items: center; justify-content: space-between; border-radius: 4px; background: var(--surface-subtle); padding: 0.25rem 0.5rem; }
  .gcb-eq-def dt { display: inline-flex; align-items: center; gap: 0.25rem; color: var(--ink-secondary); }
  .gcb-eq-def dd, .gcb-eq-mod dd { margin: 0; font-weight: 700; }
  .gcb-eq-mod { display: flex; align-items: center; justify-content: space-between; padding: 0 0.25rem; }
  .gcb-eq-mod dt small { margin-left: 0.25rem; font-size: 0.656rem; color: var(--ink-muted); }
  .gcb-wpn-box { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.75rem; }
  .gcb-wpn-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  :global(.gcb-wpn-ic) { width: 2.25rem; height: 2.25rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); object-fit: contain; padding: 2px; }
  .gcb-wpn-head strong { display: block; font-size: 0.8rem; }
  .gcb-wpn-head small { font-size: 0.6875rem; color: var(--ink-muted); }
  .gcb-wpn-atk { text-align: right; border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.25rem 0.625rem; }
  .gcb-wpn-atk strong { display: block; font-size: 0.9rem; }
  .gcb-wpn-skills { display: flex; flex-direction: column; gap: 0.45rem; margin-top: 0.5rem; }
  .gcb-wpn-sk { border-radius: 4px; border: 1px solid var(--border-subtle); background: var(--surface-subtle); padding: 0.45rem 0.625rem; font-size: 0.75rem; }
  .gcb-wpn-sk-top { display: flex; align-items: center; justify-content: space-between; font-weight: 700; }
  .gcb-wpn-sk p { margin: 0.25rem 0 0; line-height: 1.5; color: var(--ink-secondary); white-space: pre-line; }
</style>
