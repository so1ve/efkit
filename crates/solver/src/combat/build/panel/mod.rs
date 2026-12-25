mod gear_contrib;
mod stats;

pub use self::gear_contrib::populate_panel_gear_contributions;
pub(crate) use self::stats::{FastTuplePanel, SlotPreGearBase, resolve_active_suit};
pub use self::stats::{collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels};

use crate::combat::api::{OperatorPanelReport, ResolvedRole};
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::tactical_item::CompiledTacticalItem;
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::DiscoveredOpIdx;

#[derive(Clone, Debug)]
pub struct CompiledSlotPanel {
    pub cold_crit_dmg: f64,
    pub immunity: [f64; 2],
    pub damage_taken_pct: [f64; 5],
    pub low_hp_dmg_bonus: f64,
    pub op_idx: DiscoveredOpIdx,
    pub report: OperatorPanelReport,
    pub raw_attrs: [f64; 4],
    pct_attrs: [f64; 4],
    pub stance_attrs: (i32, i32),
    pub arts_intensity_f64: f64,
    pub ult_cost_milli: i64,
    pub weapon_passive: CompiledWeaponPassive,
    pub suit_passive: CompiledSuitPassive,
    pub tactical_item: Option<CompiledTacticalItem>,
}

impl CompiledSlotPanel {
    pub fn runtime_attr(&self, key: crate::combat::api::AttrKey, extra_pct: f64) -> i32 {
        let idx = key.idx();
        (self.raw_attrs[idx] * (1.0 + self.pct_attrs[idx] + extra_pct)).floor() as i32
    }

    pub fn ability_scalar(&self, extra_pct: f64) -> f64 {
        if extra_pct == 0.0 {
            return self.report.ability_atk_scalar;
        }
        let rates = &crate::combat::catalog::CATALOG.raw.battle_const;
        f64::from(self.runtime_attr(self.report.main_attr, extra_pct)) * rates.atk_rate_of_main
            + f64::from(self.runtime_attr(self.report.sub_attr, extra_pct)) * rates.atk_rate_of_sub
    }
}

/// Lightweight panel-only proxy retained strictly for pre-simulation UI role tie-breaking
/// (never used to prune equipment candidates before simulation).
pub fn score_panel_damage_proxy(panel: &CompiledSlotPanel, role: ResolvedRole) -> f64 {
    let r = &panel.report;
    let crit_mult = (1.0 + r.crit_rate.clamp(0.0, 1.0) * r.crit_dmg.max(0.0)).max(0.0);
    let elem_arr = r.elem_dmg_bonus.to_array();
    let my_elem_bonus = elem_arr[r.element.idx()];
    let spell_bonus = if r.element.is_spell() {
        r.spell_dmg_bonus
    } else {
        0.0
    };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * r.normal_attack_dmg_bonus
                + 0.25 * r.battle_skill_dmg_bonus
                + 0.20 * r.combo_skill_dmg_bonus
                + 0.40 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::SubCore => {
            0.35 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.30 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::PureSupport => {
            0.30 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.35 * r.ult_skill_dmg_bonus
        }
    };
    let arts_factor = 1.0 + (r.arts_intensity.max(0) as f64) * 0.0010;
    let bonus_mult =
        (1.0 + r.all_dmg_bonus + r.all_skill_dmg_bonus + my_elem_bonus + spell_bonus + skill_avg)
            .max(0.0);
    r.panel_atk.max(0.0) * crit_mult * bonus_mult * arts_factor
}
