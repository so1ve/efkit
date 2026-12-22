use crate::combat::api::{Elem, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::{CompiledSlotPanel, SlotPreGearBase};
use crate::combat::catalog::{CatalogOperator, CombatCatalogIndex, SuitStaticBonus};
use crate::combat::engine::world::SlotDamageSensitivity;
use crate::combat::equipment::suits::{CompiledSuitPassive, SuitProcKind};
use crate::combat::operators::{TeamPanelAura, query_operator_stances};

use super::candidates::{EQUIP_VEC_DIMS, SlotEquipUniverse};

/// Lightweight panel-only proxy retained strictly for pre-simulation UI role tie-breaking
/// (never used to prune equipment candidates before simulation).
pub fn score_panel_damage_proxy(panel: &CompiledSlotPanel, role: ResolvedRole) -> f64 {
    let r = &panel.report;
    let crit_mult = 1.0 + r.crit_rate.clamp(0.0, 1.0) * r.crit_dmg;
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
        1.0 + r.all_dmg_bonus + r.all_skill_dmg_bonus + my_elem_bonus + spell_bonus + skill_avg;
    r.panel_atk * crit_mult * bonus_mult * arts_factor
}

/// Scores a candidate `CompiledSlotPanel` using the EXACT first-order partial derivatives
/// (`SlotDamageSensitivity`) measured on the current candidate trajectory!
pub fn score_panel_with_sensitivity(
    panel: &CompiledSlotPanel,
    sens: &SlotDamageSensitivity,
    anomaly_procs: u32,
    role: ResolvedRole,
    team_total_damage: f64,
) -> f64 {
    let r = &panel.report;
    let elem_arr = r.elem_dmg_bonus.to_array();

    let mut val = sens.d_flat_atk * r.flat_atk
        + sens.d_atk_pct * r.permanent_atk_pct
        + sens.d_ability_scalar * r.ability_atk_scalar
        + sens.d_crit_rate * r.crit_rate.clamp(0.0, 1.0)
        + sens.d_crit_dmg * r.crit_dmg
        + sens.d_arts_intensity * (r.arts_intensity.max(0) as f64)
        + sens.d_spell_dmg * r.spell_dmg_bonus
        + sens.d_normal_dmg * (r.normal_attack_dmg_bonus + r.all_dmg_bonus)
        + sens.d_battle_dmg * (r.battle_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_combo_dmg * (r.combo_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_ult_dmg * (r.ult_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_broken_dmg * r.broken_dmg_bonus;

    for e_idx in 0..5 {
        val += sens.d_elem_dmg[e_idx] * elem_arr[e_idx];
    }

    // Anomaly vulnerability amplification from ArtsIntensity (`2*em / (em + 300)` enhances status vuln)
    if anomaly_procs > 0 && r.arts_intensity > 0 {
        let em = r.arts_intensity as f64;
        let enh = (2.0 * em) / (em + 300.0);
        val += (team_total_damage * 0.035) * enh * (anomaly_procs.min(3) as f64 / 3.0);
    }

    // Runtime 3-piece active suit contribution weighted by real trajectory derivatives
    val += estimate_suit_sensitivity_bonus(&panel.suit_passive, sens, role, team_total_damage);

    // Fallback tie-breaker when a pure buffer dealt near-zero direct hits on the probe
    if val.abs() < 1.0 {
        score_panel_damage_proxy(panel, role) * 1e-3
    } else {
        val
    }
}

#[inline]
fn estimate_suit_sensitivity_bonus(
    sp: &CompiledSuitPassive,
    sens: &SlotDamageSensitivity,
    role: ResolvedRole,
    team_total_damage: f64,
) -> f64 {
    match sp.kind {
        SuitProcKind::HotWork => {
            sens.d_elem_dmg[Elem::Fire.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Natural.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::PulserLabs => {
            sens.d_elem_dmg[Elem::Pulse.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Cryst.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::TideSurge => sens.d_spell_dmg * sp.val2 * 0.65,
        SuitProcKind::Bonekrusha => (sens.d_battle_dmg + sens.d_combo_dmg) * sp.val1 * 0.65,
        SuitProcKind::Type50Yinglung => sens.d_combo_dmg * sp.val1 * 1.35,
        SuitProcKind::Qingbo => {
            (sens.d_battle_dmg + sens.d_combo_dmg + sens.d_ult_dmg) * sp.val1 * 1.10
        }
        SuitProcKind::MiSecurity => {
            sens.d_atk_pct * (sp.val1 * 3.8) + sens.d_crit_rate * (sp.val2 * 0.65)
        }
        SuitProcKind::GrizzledEdge => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.6,
        SuitProcKind::Aethertech => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.4,
        SuitProcKind::Xiranflow => {
            (sens.d_elem_dmg[Elem::Pulse.idx()] + sens.d_elem_dmg[Elem::Natural.idx()])
                * sp.val1
                * 1.8
        }
        SuitProcKind::DeepRampart => sens.d_arts_intensity * (sp.val1 * 2.2),
        SuitProcKind::EternalXiranite | SuitProcKind::Frontiers => {
            let other_share = if role == ResolvedRole::PrimaryCore {
                0.25
            } else {
                0.78
            };
            team_total_damage * other_share * (sp.val1 * 0.55)
        }
        _ => 0.0,
    }
}

/// Stack-only pre-gear operator+weapon+aura base constructed directly from `SlotPreGearBase`,
/// enabling 15-nanosecond zero-allocation evaluation of any 4-piece tuple with zero backwards subtraction.
#[derive(Clone, Copy)]
pub(super) struct FastNoEquipBase {
    pub(super) pre: SlotPreGearBase,
}

impl FastNoEquipBase {
    pub(super) fn from_slot(
        catalog: &CombatCatalogIndex,
        op: &CatalogOperator,
        base_slot: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[(usize, TeamPanelAura)],
    ) -> Option<Self> {
        let pre = SlotPreGearBase::from_slot(catalog, op, base_slot, weapon_id, team_auras)?;
        Some(Self { pre })
    }
}

#[derive(Clone, Default)]
pub(super) struct FastSuitAdjust {
    pub(super) static_bonus: SuitStaticBonus,
    pub(super) suit_passive: CompiledSuitPassive,
}

impl FastSuitAdjust {
    pub(super) fn from_suit(catalog: &CombatCatalogIndex, suit_id: Option<&str>) -> Self {
        let Some(sid) = suit_id else {
            return Self::default();
        };
        let Some(suit) = catalog.raw.suits.get(sid) else {
            return Self::default();
        };
        Self {
            static_bonus: suit.static_bonus,
            suit_passive: CompiledSuitPassive::compile(&suit.id, &suit.bb),
        }
    }
}

pub(super) struct FastEvalCtx<'a> {
    pub(super) op: &'a CatalogOperator,
    pub(super) has_multi_stance: bool,
    pub(super) base: &'a FastNoEquipBase,
    pub(super) sens: &'a SlotDamageSensitivity,
    pub(super) anomaly_procs: u32,
    pub(super) role: ResolvedRole,
    pub(super) team_total_damage: f64,
}

pub(super) struct FastEvalOut {
    pub(super) ult_charge_eff: f64,
    pub(super) will_val: i32,
    pub(super) wisd_val: i32,
    pub(super) stance_id: StanceId,
    pub(super) sens_score: f64,
    pub(super) proxy_score: f64,
}

#[inline]
pub(super) fn eval_fast_tuple_sum(
    ctx: &FastEvalCtx<'_>,
    suit_adj: &FastSuitAdjust,
    v: &[f64; EQUIP_VEC_DIMS],
) -> FastEvalOut {
    let p =
        ctx.base
            .pre
            .eval_fast_equip_vec(ctx.op, ctx.has_multi_stance, &suit_adj.static_bonus, v);

    let crit_mult = 1.0 + p.crit_rate * p.crit_dmg;
    let my_elem_bonus = p.elem_dmg[ctx.base.pre.element.idx()];
    let spell_b = if ctx.base.pre.element.is_spell() {
        p.spell_dmg
    } else {
        0.0
    };
    let skill_avg = match ctx.role {
        ResolvedRole::PrimaryCore => {
            0.15 * p.normal_dmg + 0.25 * p.battle_dmg + 0.20 * p.combo_dmg + 0.40 * p.ult_dmg
        }
        ResolvedRole::SubCore => 0.35 * p.battle_dmg + 0.35 * p.combo_dmg + 0.30 * p.ult_dmg,
        ResolvedRole::PureSupport => 0.30 * p.battle_dmg + 0.35 * p.combo_dmg + 0.35 * p.ult_dmg,
    };
    let arts_factor = 1.0 + (p.arts_intensity.max(0) as f64) * 0.0010;
    let proxy_score = p.panel_atk
        * crit_mult
        * (1.0 + p.all_dmg + p.all_skill_dmg + my_elem_bonus + spell_b + skill_avg)
        * arts_factor;

    let sens = ctx.sens;
    let mut val = sens.d_flat_atk * p.flat_atk
        + sens.d_atk_pct * p.perm_atk_pct
        + sens.d_ability_scalar * p.ability_atk_scalar
        + sens.d_crit_rate * p.crit_rate
        + sens.d_crit_dmg * p.crit_dmg
        + sens.d_arts_intensity * (p.arts_intensity.max(0) as f64)
        + sens.d_spell_dmg * p.spell_dmg
        + sens.d_normal_dmg * (p.normal_dmg + p.all_dmg)
        + sens.d_battle_dmg * (p.battle_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_combo_dmg * (p.combo_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_ult_dmg * (p.ult_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_broken_dmg * p.broken_dmg;
    for e_idx in 0..5 {
        val += sens.d_elem_dmg[e_idx] * p.elem_dmg[e_idx];
    }
    if ctx.anomaly_procs > 0 && p.arts_intensity > 0 {
        let em = p.arts_intensity as f64;
        let enh = (2.0 * em) / (em + 300.0);
        val += (ctx.team_total_damage * 0.035) * enh * (ctx.anomaly_procs.min(3) as f64 / 3.0);
    }

    val += estimate_suit_sensitivity_bonus(
        &suit_adj.suit_passive,
        sens,
        ctx.role,
        ctx.team_total_damage,
    );
    let sens_score = if val.abs() < 1.0 {
        proxy_score * 1e-3
    } else {
        val
    };

    FastEvalOut {
        ult_charge_eff: p.ult_charge_eff,
        will_val: p.final_attrs[3],
        wisd_val: p.final_attrs[2],
        stance_id: p.stance_id,
        sens_score,
        proxy_score,
    }
}

pub struct ShortlistQuery<'a> {
    pub base_slot: &'a SlotLoadoutInput,
    pub weapon_id: &'a str,
    pub req_eff: f64,
    pub role: ResolvedRole,
    pub sens: &'a SlotDamageSensitivity,
    pub anomaly_procs: u32,
    pub team_total_damage: f64,
    pub team_auras: &'a [(usize, TeamPanelAura)],
    pub force_stance: Option<StanceId>,
    pub per_suit_cap: usize,
}

impl SlotEquipUniverse {
    /// Picks the top `per_suit_cap` charge-feasible equipment tuples per suit, ranked by
    /// the real trajectory's `SlotDamageSensitivity` + extreme Will/Wisd corners (zero allocations!).
    pub fn shortlist_feasible_tuples_by_sensitivity(
        &self,
        catalog: &CombatCatalogIndex,
        query: &ShortlistQuery<'_>,
    ) -> Vec<[String; 4]> {
        if self.is_fully_locked || self.compact_by_suit.is_empty() {
            return vec![query.base_slot.equip_ids.clone()];
        }
        let Some(op) = catalog.raw.operators.get(&self.op_id) else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let Some(fast_base) = FastNoEquipBase::from_slot(
            catalog,
            op,
            query.base_slot,
            query.weapon_id,
            query.team_auras,
        ) else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let has_multi_stance = query_operator_stances(self.op_idx).len() > 1;

        let mut chosen_arrs: Vec<[u16; 4]> = Vec::with_capacity(self.compact_by_suit.len() * 3);
        let push_uniq = |arr: [u16; 4], out: &mut Vec<[u16; 4]>| {
            if !out.contains(&arr) {
                out.push(arr);
            }
        };

        let mut best_deficit_fallback: Option<(f64, f64, [u16; 4])> = None;
        let mut suit_feasible: Vec<(f64, i32, i32, [u16; 4])> = Vec::with_capacity(512);

        let eval_ctx = FastEvalCtx {
            op,
            has_multi_stance,
            base: &fast_base,
            sens: query.sens,
            anomaly_procs: query.anomaly_procs,
            role: query.role,
            team_total_damage: query.team_total_damage,
        };
        for bucket in &self.compact_by_suit {
            let suit_adj = &bucket.suit_adj;
            let tuples = &bucket.tuples;
            suit_feasible.clear();
            for (arr, sum_v) in tuples {
                let ev = eval_fast_tuple_sum(&eval_ctx, suit_adj, sum_v);
                if let Some(req_st) = query.force_stance
                    && req_st != StanceId::Default
                    && ev.stance_id != req_st
                {
                    continue;
                }
                if ev.ult_charge_eff + 1e-4 >= query.req_eff {
                    suit_feasible.push((ev.sens_score, ev.will_val, ev.wisd_val, *arr));
                } else if best_deficit_fallback
                    .as_ref()
                    .is_none_or(|&(be, bs, _)| (ev.ult_charge_eff, ev.sens_score) > (be, bs))
                {
                    best_deficit_fallback = Some((ev.ult_charge_eff, ev.sens_score, *arr));
                }
            }

            if suit_feasible.is_empty() {
                continue;
            }
            suit_feasible.sort_by(|a, b| b.0.total_cmp(&a.0));

            for item in suit_feasible.iter().take(query.per_suit_cap.max(1)) {
                push_uniq(item.3, &mut chosen_arrs);
            }
            if let Some(max_will) = suit_feasible.iter().max_by_key(|x| x.1) {
                push_uniq(max_will.3, &mut chosen_arrs);
            }
            if has_multi_stance && let Some(max_wisd) = suit_feasible.iter().max_by_key(|x| x.2) {
                push_uniq(max_wisd.3, &mut chosen_arrs);
            }
        }

        if chosen_arrs.is_empty() {
            if let Some((_, _, arr)) = best_deficit_fallback {
                chosen_arrs.push(arr);
            } else {
                return vec![query.base_slot.equip_ids.clone()];
            }
        }

        chosen_arrs
            .into_iter()
            .map(|arr| {
                [
                    catalog.raw.t4_equips[arr[0] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[1] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[2] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[3] as usize].id.clone(),
                ]
            })
            .collect()
    }
}
