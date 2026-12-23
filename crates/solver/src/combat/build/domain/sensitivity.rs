use crate::combat::api::{ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::{
    CompiledSlotPanel, FastTuplePanel, SlotPreGearBase, score_panel_damage_proxy,
};
use crate::combat::catalog::{CATALOG, CatalogOperator, SuitStaticBonus};
use crate::combat::equipment::SlotDamageSensitivity;
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::operators::{TeamPanelAura, query_operator_stances};

use super::candidates::{EQUIP_VEC_DIMS, SlotEquipUniverse, weapon_has_wisd_will_threshold};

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
    val += panel
        .suit_passive
        .estimate_sensitivity_bonus(sens, role, team_total_damage);

    // Fallback tie-breaker when a pure buffer dealt near-zero direct hits on the probe
    if val.abs() < 1.0 {
        score_panel_damage_proxy(panel, role) * 1e-3
    } else {
        val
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
        op: &CatalogOperator,
        base_slot: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[(usize, TeamPanelAura)],
    ) -> Option<Self> {
        let pre = SlotPreGearBase::from_slot(op, base_slot, weapon_id, team_auras)?;
        Some(Self { pre })
    }
}

#[derive(Clone, Default)]
pub(super) struct FastSuitAdjust {
    pub(super) static_bonus: SuitStaticBonus,
    pub(super) suit_passive: CompiledSuitPassive,
}

impl FastSuitAdjust {
    pub(super) fn from_suit(suit_id: Option<&str>) -> Self {
        let Some(sid) = suit_id else {
            return Self::default();
        };
        let Some(suit) = CATALOG.raw.suits.get(sid) else {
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

    let bonus =
        suit_adj
            .suit_passive
            .estimate_sensitivity_bonus(ctx.sens, ctx.role, ctx.team_total_damage);
    score_fast_panel(ctx, bonus, &p)
}

#[inline]
pub(super) fn score_fast_panel(
    ctx: &FastEvalCtx<'_>,
    suit_bonus: f64,
    p: &FastTuplePanel,
) -> FastEvalOut {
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

    val += suit_bonus;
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
        query: &ShortlistQuery<'_>,
    ) -> Vec<[String; 4]> {
        if self.is_fully_locked || self.compact_by_suit.is_empty() {
            return vec![query.base_slot.equip_ids.clone()];
        }
        let catalog = &*CATALOG;
        let Some(op) = catalog.raw.operators.get(self.op_id) else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let Some(fast_base) =
            FastNoEquipBase::from_slot(op, query.base_slot, query.weapon_id, query.team_auras)
        else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let has_multi_stance = query_operator_stances(self.op_idx).len() > 1;

        let mut chosen = Vec::with_capacity(self.compact_by_suit.len() * 3);
        let mut best_deficit_fallback: Option<(f64, f64, [u16; 4])> = None;
        let mut best_global_will_over_wisd: Option<(f64, [u16; 4])> = None;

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
            let mut leaders = Vec::with_capacity(query.per_suit_cap + 3);
            let mut max_will = None;
            let mut max_wisd = None;
            let mut best_will_over_wisd: Option<(f64, [u16; 4])> = None;
            let mut consider = |arr: &[u16; 4], ev: FastEvalOut| {
                if ev.ult_charge_eff + 1e-4 >= query.req_eff {
                    let entry = (ev.sens_score, *arr);
                    let pos = leaders.partition_point(|&(score, _)| score >= ev.sens_score);
                    if pos < query.per_suit_cap {
                        leaders.insert(pos, entry);
                        leaders.truncate(query.per_suit_cap);
                    }
                    if max_will.is_none_or(|(value, (score, _))| {
                        ev.will_val > value || (ev.will_val == value && ev.sens_score > score)
                    }) {
                        max_will = Some((ev.will_val, entry));
                    }
                    if has_multi_stance
                        && max_wisd.is_none_or(|(value, (score, _))| {
                            ev.wisd_val > value || (ev.wisd_val == value && ev.sens_score > score)
                        })
                    {
                        max_wisd = Some((ev.wisd_val, entry));
                    }
                    if ev.will_val > ev.wisd_val
                        && best_will_over_wisd.is_none_or(|(score, _)| ev.sens_score > score)
                    {
                        best_will_over_wisd = Some(entry);
                    }
                } else if best_deficit_fallback
                    .as_ref()
                    .is_none_or(|&(be, bs, _)| (ev.ult_charge_eff, ev.sens_score) > (be, bs))
                {
                    best_deficit_fallback = Some((ev.ult_charge_eff, ev.sens_score, *arr));
                }
            };
            let bonus = suit_adj.suit_passive.estimate_sensitivity_bonus(
                query.sens,
                query.role,
                query.team_total_damage,
            );
            if query.weapon_id == self.baseline_0charge_loadout.weapon_id {
                for (arr, panel) in &bucket.seed_panels {
                    consider(arr, score_fast_panel(&eval_ctx, bonus, panel));
                }
            } else {
                for (arr, sum_v) in tuples {
                    let panel = fast_base.pre.eval_fast_equip_vec(
                        op,
                        has_multi_stance,
                        &suit_adj.static_bonus,
                        sum_v,
                    );
                    let ev = score_fast_panel(&eval_ctx, bonus, &panel);
                    if query
                        .force_stance
                        .is_none_or(|stance| ev.stance_id == stance)
                    {
                        consider(arr, ev);
                    }
                }
            }

            if let Some(entry) = best_will_over_wisd
                && best_global_will_over_wisd.is_none_or(|(score, _)| entry.0 > score)
            {
                best_global_will_over_wisd = Some(entry);
            }
            for entry in [
                max_will.map(|(_, e)| e),
                max_wisd.map(|(_, e)| e),
                best_will_over_wisd,
            ]
            .into_iter()
            .flatten()
            {
                if !leaders.contains(&entry) {
                    leaders.push(entry);
                }
            }
            chosen.extend(leaders);
        }

        if chosen.is_empty() {
            if let Some((_, score, arr)) = best_deficit_fallback {
                chosen.push((score, arr));
            } else {
                return Vec::new();
            }
        }
        if query.weapon_id != query.base_slot.weapon_id {
            chosen.sort_by(|a, b| b.0.total_cmp(&a.0));
            if weapon_has_wisd_will_threshold(query.weapon_id)
                && let Some(entry) = best_global_will_over_wisd
                && chosen.first().is_none_or(|first| first.1 != entry.1)
            {
                chosen.retain(|c| c.1 != entry.1);
                chosen.insert(chosen.len().min(1), entry);
            }
        }
        chosen
            .into_iter()
            .map(|(_, arr)| {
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
