use rustc_hash::FxHashMap;

use crate::api::{
    AttrKey, Elem, GearStatContributionReport, OperatorPanelReport, SlotLoadoutInput, StanceId,
};
use crate::catalog::CATALOG;
use crate::kits::{OperatorId, build_operator_ir};
use crate::rules::{DefinitionContext, EffectOp, EntitySelector};

use super::stats::{
    StatSink, apply_equip_mod, apply_suit_static_bonus, apply_weapon_permanent_stats,
    eval_static_expr, resolve_active_suit,
};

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

const fn stat_order_meta(key: &str) -> (u16, bool) {
    match key.as_bytes() {
        b"wpn_base_atk" => (1, false),
        b"equip_base_def" => (2, false),
        b"attr_str" => (10, false),
        b"attr_agi" => (11, false),
        b"attr_wisd" => (12, false),
        b"attr_will" => (13, false),
        b"pct_str" => (14, true),
        b"pct_agi" => (15, true),
        b"pct_wisd" => (16, true),
        b"pct_will" => (17, true),
        b"atk_pct" => (20, true),
        b"atk_flat" => (21, false),
        b"hp_flat" => (22, false),
        b"hp_pct" => (23, true),
        b"crit_rate" => (30, true),
        b"ult_charge" => (31, true),
        b"arts_intensity" => (32, false),
        b"combo_cd" => (33, true),
        b"poise_up" => (34, true),
        b"heal_out" => (35, true),
        b"dmg_red" => (36, true),
        b"phys_dmg" => (40, true),
        b"fire_dmg" => (41, true),
        b"pulse_dmg" => (42, true),
        b"cryst_dmg" => (43, true),
        b"nat_dmg" => (44, true),
        b"spell_dmg" => (45, true),
        b"all_dmg" => (46, true),
        b"normal_atk_dmg" => (50, true),
        b"battle_skill_dmg" => (51, true),
        b"combo_skill_dmg" => (52, true),
        b"ult_skill_dmg" => (53, true),
        b"all_skill_dmg" => (54, true),
        b"broken_dmg" => (55, true),
        _ => (99, false),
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
}

impl<'a> ContributionStatSink<'a> {
    #[inline]
    fn add(&mut self, key: &'static str, delta: f64) {
        if delta.abs() < 1e-6 {
            return;
        }
        let entry = self.rows.entry(key).or_insert_with(|| {
            let (order, is_percent) = stat_order_meta(key);
            GearStatContributionReport {
                key: key.to_string(),
                order,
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
    loadout: &SlotLoadoutInput,
    op_idx: OperatorId,
    report: &mut OperatorPanelReport,
) {
    let catalog = &*CATALOG;
    let Some(op) = catalog.resolve_operator(loadout.operator_key()) else {
        return;
    };

    let (stance_wisd, stance_will) = match report.stance_id {
        StanceId::WillDominant => (0, 1000),
        StanceId::WisdDominant => (1000, 0),
        StanceId::Default => (report.wisd_val, report.will_val),
    };
    let op_ir = build_operator_ir(
        op_idx,
        &DefinitionContext {
            op,
            elite: loadout.elite,
            potential: loadout.potential.min(5),
            skill_levels: loadout.skill_levels,
            wisd: stance_wisd,
            will: stance_will,
        },
    );
    // Derive slot-0 combo CD reduction directly from IR ops (zero hardcoded profile table).
    let slot0_cd_reduce_ms = op_ir
        .effects
        .ops
        .iter()
        .filter_map(|op| match *op {
            EffectOp::ReduceComboCd {
                target: EntitySelector::Formation(0),
                amount_ms,
            } => Some(eval_static_expr(
                &op_ir.exprs,
                &op_ir.preds,
                [
                    report.str_val,
                    report.agi_val,
                    report.wisd_val,
                    report.will_val,
                ],
                amount_ms,
            )),
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    report.slot0_cd_reduce_sec = slot0_cd_reduce_ms / 1000.0;

    let mut rows: FxHashMap<&'static str, GearStatContributionReport> = FxHashMap::default();

    let forge_idx = loadout.equip_forge.min(3) as usize;
    {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Equip,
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

    if let Some(suit) = resolve_active_suit(&loadout.equip_ids) {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Suit,
        };
        apply_suit_static_bonus(&suit.static_bonus, &mut sink);
    }

    let w_lv_idx = (loadout.weapon_level.clamp(1, 90) - 1) as usize;
    if let Some(wpn) = catalog.raw.weapons.get(&loadout.weapon_id) {
        let mut sink = ContributionStatSink {
            rows: &mut rows,
            src: ContributionSrc::Weapon,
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
