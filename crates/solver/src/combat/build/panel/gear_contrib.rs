use rustc_hash::FxHashMap;

use crate::combat::api::{
    AttrKey, Elem, GearStatContributionReport, OperatorPanelReport, SlotLoadoutInput,
};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::operators::{CompileView, DiscoveredOpIdx, compile_discovered_kit};

use super::stats::{
    StatSink, apply_equip_mod, apply_suit_static_bonus, apply_weapon_permanent_stats,
    resolve_active_suit,
};

#[inline]
const fn attr_slug_and_zh(attr: AttrKey) -> (&'static str, &'static str) {
    match attr {
        AttrKey::Str => ("str", "力量"),
        AttrKey::Agi => ("agi", "敏捷"),
        AttrKey::Wisd => ("wisd", "智识"),
        AttrKey::Will => ("will", "意志"),
    }
}

#[inline]
const fn attr_flat_key(attr: AttrKey) -> &'static str {
    match attr {
        AttrKey::Str => "attr_str",
        AttrKey::Agi => "attr_agi",
        AttrKey::Wisd => "attr_wisd",
        AttrKey::Will => "attr_will",
    }
}

#[inline]
const fn attr_pct_key(attr: AttrKey) -> &'static str {
    match attr {
        AttrKey::Str => "pct_str",
        AttrKey::Agi => "pct_agi",
        AttrKey::Wisd => "pct_wisd",
        AttrKey::Will => "pct_will",
    }
}

#[inline]
const fn elem_dmg_key(elem: Elem) -> &'static str {
    match elem {
        Elem::Physical => "phys_dmg",
        Elem::Fire => "fire_dmg",
        Elem::Pulse => "pulse_dmg",
        Elem::Cryst => "cryst_dmg",
        Elem::Natural => "nat_dmg",
    }
}

fn stat_order_meta(key: &str, main_attr: AttrKey, sub_attr: AttrKey) -> (u16, String, bool) {
    let (m_slug, _) = attr_slug_and_zh(main_attr);
    let (s_slug, _) = attr_slug_and_zh(sub_attr);
    let attr_label = |slug: &str, zh: &str| -> String {
        if slug == m_slug {
            format!("{zh} (主能力)")
        } else if slug == s_slug {
            format!("{zh} (副能力)")
        } else {
            zh.to_string()
        }
    };
    let pct_label = |slug: &str, zh: &str| -> String {
        if slug == m_slug {
            format!("{zh}加成 (主能力%)")
        } else if slug == s_slug {
            format!("{zh}加成 (副能力%)")
        } else {
            format!("{zh}百分比加成")
        }
    };

    match key {
        "wpn_base_atk" => (1, "武器基础攻击力".to_string(), false),
        "equip_base_def" => (2, "装备基础防御力".to_string(), false),
        "attr_str" => (10, attr_label("str", "力量"), false),
        "attr_agi" => (11, attr_label("agi", "敏捷"), false),
        "attr_wisd" => (12, attr_label("wisd", "智识"), false),
        "attr_will" => (13, attr_label("will", "意志"), false),
        "pct_str" => (14, pct_label("str", "力量"), true),
        "pct_agi" => (15, pct_label("agi", "敏捷"), true),
        "pct_wisd" => (16, pct_label("wisd", "智识"), true),
        "pct_will" => (17, pct_label("will", "意志"), true),
        "atk_pct" => (20, "常驻攻击力加成".to_string(), true),
        "atk_flat" => (21, "固定攻击力".to_string(), false),
        "hp_flat" => (22, "最大生命值".to_string(), false),
        "hp_pct" => (23, "最大生命值加成".to_string(), true),
        "crit_rate" => (30, "暴击率".to_string(), true),
        "ult_charge" => (31, "终结技充能效率".to_string(), true),
        "arts_intensity" => (32, "源石技艺强度".to_string(), false),
        "combo_cd" => (33, "连携技冷却缩减".to_string(), true),
        "poise_up" => (34, "失衡效率加成".to_string(), true),
        "heal_out" => (35, "治疗效率加成".to_string(), true),
        "dmg_red" => (36, "全类型伤害减免".to_string(), true),
        "phys_dmg" => (40, "物理伤害加成".to_string(), true),
        "fire_dmg" => (41, "灼热伤害加成".to_string(), true),
        "pulse_dmg" => (42, "电磁伤害加成".to_string(), true),
        "cryst_dmg" => (43, "寒冷伤害加成".to_string(), true),
        "nat_dmg" => (44, "自然伤害加成".to_string(), true),
        "spell_dmg" => (45, "法术伤害加成".to_string(), true),
        "all_dmg" => (46, "全类型伤害加成".to_string(), true),
        "normal_atk_dmg" => (50, "普通攻击伤害加成".to_string(), true),
        "battle_skill_dmg" => (51, "战技伤害加成".to_string(), true),
        "combo_skill_dmg" => (52, "连携技伤害加成".to_string(), true),
        "ult_skill_dmg" => (53, "终结技伤害加成".to_string(), true),
        "all_skill_dmg" => (54, "全技能伤害加成".to_string(), true),
        "broken_dmg" => (55, "对失衡目标伤害加成".to_string(), true),
        _ => (99, key.to_string(), false),
    }
}

#[derive(Clone, Copy)]
enum ContributionSrc {
    Equip,
    Suit,
    Weapon,
}

struct ContributionStatSink<'a> {
    rows: &'a mut FxHashMap<&'static str, GearStatContributionReport>,
    src: ContributionSrc,
    main_attr: AttrKey,
    sub_attr: AttrKey,
}

impl<'a> ContributionStatSink<'a> {
    #[inline]
    fn add(&mut self, key: &'static str, delta: f64) {
        if delta.abs() < 1e-6 {
            return;
        }
        let entry = self.rows.entry(key).or_insert_with(|| {
            let (order, label, is_percent) = stat_order_meta(key, self.main_attr, self.sub_attr);
            GearStatContributionReport {
                key: key.to_string(),
                order,
                label,
                is_percent,
                equip_val: 0.0,
                suit_val: 0.0,
                weapon_val: 0.0,
            }
        });
        match self.src {
            ContributionSrc::Equip => entry.equip_val += delta,
            ContributionSrc::Suit => entry.suit_val += delta,
            ContributionSrc::Weapon => entry.weapon_val += delta,
        }
    }
}

impl StatSink for ContributionStatSink<'_> {
    #[inline]
    fn add_raw_attr(&mut self, attr: AttrKey, val: f64) {
        self.add(attr_flat_key(attr), val);
    }
    #[inline]
    fn add_pct_attr(&mut self, attr: AttrKey, val: f64) {
        self.add(attr_pct_key(attr), val);
    }
    #[inline]
    fn add_perm_atk_pct(&mut self, val: f64) {
        self.add("atk_pct", val);
    }
    #[inline]
    fn add_flat_atk(&mut self, val: f64) {
        self.add("atk_flat", val);
    }
    #[inline]
    fn add_hp_flat(&mut self, val: f64) {
        self.add("hp_flat", val);
    }
    #[inline]
    fn add_hp_pct(&mut self, val: f64) {
        self.add("hp_pct", val);
    }
    #[inline]
    fn add_crit_rate(&mut self, val: f64) {
        self.add("crit_rate", val);
    }
    #[inline]
    fn add_ult_charge_eff(&mut self, val: f64) {
        self.add("ult_charge", val);
    }
    #[inline]
    fn add_arts_intensity(&mut self, val: f64) {
        self.add("arts_intensity", val);
    }
    #[inline]
    fn add_combo_cd_reduction(&mut self, val: f64) {
        self.add("combo_cd", val);
    }
    #[inline]
    fn add_poise_bonus(&mut self, val: f64) {
        self.add("poise_up", val);
    }
    #[inline]
    fn add_heal_output(&mut self, val: f64) {
        self.add("heal_out", val);
    }
    #[inline]
    fn mul_dmg_taken_scalar(&mut self, scalar: f64) {
        self.add("dmg_red", (1.0 - scalar).max(0.0));
    }
    #[inline]
    fn add_normal_atk_dmg(&mut self, val: f64) {
        self.add("normal_atk_dmg", val);
    }
    #[inline]
    fn add_battle_skill_dmg(&mut self, val: f64) {
        self.add("battle_skill_dmg", val);
    }
    #[inline]
    fn add_combo_skill_dmg(&mut self, val: f64) {
        self.add("combo_skill_dmg", val);
    }
    #[inline]
    fn add_ult_skill_dmg(&mut self, val: f64) {
        self.add("ult_skill_dmg", val);
    }
    #[inline]
    fn add_all_skill_dmg(&mut self, val: f64) {
        self.add("all_skill_dmg", val);
    }
    #[inline]
    fn add_all_dmg(&mut self, val: f64) {
        self.add("all_dmg", val);
    }
    #[inline]
    fn add_spell_dmg(&mut self, val: f64) {
        self.add("spell_dmg", val);
    }
    #[inline]
    fn add_elem_dmg(&mut self, elem: Elem, val: f64) {
        self.add(elem_dmg_key(elem), val);
    }
    #[inline]
    fn add_broken_dmg(&mut self, val: f64) {
        self.add("broken_dmg", val);
    }
}

pub fn populate_panel_gear_contributions(
    catalog: &'static CombatCatalogIndex,
    loadout: &SlotLoadoutInput,
    op_idx: DiscoveredOpIdx,
    report: &mut OperatorPanelReport,
) {
    let Some(op) = catalog.resolve_operator(loadout.operator_key()) else {
        return;
    };

    let kit = compile_discovered_kit(
        op_idx,
        CompileView {
            op,
            elite: loadout.elite,
            potential: loadout.potential.min(5),
            skill_levels: loadout.skill_levels,
            wisd: report.wisd_val,
            will: report.will_val,
        },
    );
    report.slot0_cd_reduce_sec = (kit.build_profile().slot0_combo_cd_reduce_ms as f64) / 1000.0;

    let mut rows: FxHashMap<&'static str, GearStatContributionReport> = FxHashMap::default();

    // 1. 4 Equipped T4 Gold Pieces (via shared compiled_mods + apply_equip_mod)
    let forge_idx = loadout.equip_forge.min(3) as usize;
    {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Equip,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
        };
        for eid in &loadout.equip_ids {
            let Some(eq) = catalog.equip_by_id(eid) else {
                continue;
            };
            if eq.base_def != 0 {
                sink.add("equip_base_def", eq.base_def as f64);
            }
            for m in &eq.compiled_mods {
                apply_equip_mod(m.kind, m.values[forge_idx], op, &mut sink);
            }
        }
    }

    // 2. Active 3-Piece Set Bonus (via shared resolve_active_suit + SuitStaticBonus)
    if let Some(suit) = resolve_active_suit(catalog, &loadout.equip_ids) {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Suit,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
        };
        apply_suit_static_bonus(&suit.static_bonus, &mut sink);
    }

    // 3. Weapon Base ATK & Permanent Skills (via shared apply_weapon_permanent_stats)
    let w_lv_idx = (loadout.weapon_level.clamp(1, 90) - 1) as usize;
    if let Some(wpn) = catalog.raw.weapons.get(&loadout.weapon_id) {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Weapon,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
        };
        let base_atk = wpn.base_atk.get(w_lv_idx).copied().unwrap_or(400.0);
        if base_atk > 0.0 {
            sink.add("wpn_base_atk", base_atk);
        }
        apply_weapon_permanent_stats(op, wpn, &loadout.weapon_ranks, &mut sink);
    }

    let mut sorted: Vec<GearStatContributionReport> = rows.into_values().collect();
    sorted.sort_by_key(|r| r.order);
    report.gear_stat_contributions = sorted;
}
