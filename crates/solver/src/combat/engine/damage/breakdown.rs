use crate::combat::api::{DamageBreakdownReport, HitTickReport};
use crate::combat::engine::observers::TraceSink;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::HitOrder;

use super::zones::HitZoneTrace;

pub(super) struct HitTraceContext<'a> {
    pub(super) hit: &'a HitOrder,
    pub(super) slot_static: &'a SquadSlotStatic,
    pub(super) slot_u8: u8,
    pub(super) is_reaction: bool,
    pub(super) now: u64,
    pub(super) elapsed_now: u64,
    pub(super) runtime_atk: f64,
    pub(super) runtime_atk_pct: f64,
    pub(super) ability_scalar: f64,
    pub(super) level_coeff: f64,
    pub(super) arts_mult: f64,
    pub(super) crit_mult: f64,
    pub(super) dmg_bonus_mult: f64,
    pub(super) amp_mult: f64,
    pub(super) vuln_mult: f64,
    pub(super) stagger_mult: f64,
    pub(super) def_mult: f64,
    pub(super) res_mult: f64,
    pub(super) base_res: f64,
    pub(super) eff_res: f64,
    pub(super) total_expected: f64,
}

pub(super) fn record_hit_trace(
    trace: &mut TraceSink,
    ctx: &HitTraceContext<'_>,
    zone_trace: HitZoneTrace,
) {
    let r = &ctx.slot_static.panel.report;
    let prog_idx = trace.active_program_index;
    let press_slot = trace.active_press_slot;

    trace.hits.push(HitTickReport {
        elapsed_ms: ctx.elapsed_now,
        combat_ms: ctx.now,
        slot: ctx.slot_static.slot,
        operator_id: ctx.slot_static.operator_id.to_string(),
        program_index: prog_idx,
        hit_key: ctx.hit.hit_key.to_string(),
        element: ctx.hit.elem,
        damage: ctx.total_expected,
        is_anchor_hit: ctx.hit.is_anchor_payoff,
        is_final_strike: ctx.hit.is_final_strike,
        is_reaction: ctx.is_reaction,
        is_fixed_true_dmg: false,
        active_coverages: zone_trace.active_coverages,
        missed_coverages: Vec::new(),
    });

    if let Some(pidx) = prog_idx
        && let Some(bucket) = trace.step_buckets.get_mut(pidx)
    {
        if ctx.is_reaction {
            bucket.reaction += ctx.total_expected;
        } else if press_slot == Some(ctx.slot_u8) {
            bucket.direct += ctx.total_expected;
        } else {
            bucket.follow_up += ctx.total_expected;
            if bucket.follow_up_operator_id.is_none() {
                bucket.follow_up_operator_id = Some(ctx.slot_static.operator_id.to_string());
            }
        }

        let want_bd = if ctx.is_reaction {
            ctx.total_expected > bucket.reaction_max_hit
        } else {
            press_slot == Some(ctx.slot_u8) && ctx.total_expected > bucket.primary_max_hit
        };
        if want_bd && !trace.audit_only {
            let bd = DamageBreakdownReport {
                hit_key: ctx.hit.hit_key.to_string(),
                element: ctx.hit.elem,
                is_reaction: ctx.is_reaction,
                is_fixed_true_dmg: false,
                base_atk: r.base_atk_total,
                runtime_atk_pct: ctx.runtime_atk_pct,
                ability_atk_scalar: ctx.ability_scalar,
                panel_atk: r.panel_atk,
                runtime_atk: ctx.runtime_atk,
                skill_multiplier: ctx.hit.mult,
                level_coeff: ctx.level_coeff,
                link_mult: ctx.hit.link_mult,
                arts_intensity_mult: ctx.arts_mult,
                crit_mult: ctx.crit_mult,
                dmg_bonus_mult: ctx.dmg_bonus_mult,
                dmg_bonus_sources: zone_trace.dmg_sources,
                amp_mult: ctx.amp_mult,
                amp_sources: zone_trace.amp_sources,
                vuln_mult: ctx.vuln_mult,
                vuln_sources: zone_trace.vuln_sources,
                stagger_mult: ctx.stagger_mult,
                def_mult: ctx.def_mult,
                res_mult: ctx.res_mult,
                base_res: ctx.base_res,
                effective_res: ctx.eff_res,
                res_sources: zone_trace.res_sources,
                expected_damage: ctx.total_expected,
            };
            if ctx.is_reaction {
                bucket.reaction_max_hit = ctx.total_expected;
                bucket.reaction_breakdown = Some(bd);
            } else {
                bucket.primary_max_hit = ctx.total_expected;
                bucket.primary_breakdown = Some(bd);
            }
        }
    }
}

pub(super) fn record_fixed_true_damage_trace(
    world: &WorldState,
    trace: &mut TraceSink,
    slot_idx: usize,
    slot_static: &SquadSlotStatic,
    amount: f64,
    hit_key: &'static str,
) {
    let now = world.clock.combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let prog_idx = trace.active_program_index;
    let press_slot = trace.active_press_slot;

    trace.hits.push(HitTickReport {
        elapsed_ms: elapsed_now,
        combat_ms: now,
        slot: slot_static.slot,
        operator_id: slot_static.operator_id.to_string(),
        program_index: prog_idx,
        hit_key: hit_key.to_string(),
        element: slot_static.panel.report.element,
        damage: amount,
        is_anchor_hit: false,
        is_final_strike: false,
        is_reaction: false,
        is_fixed_true_dmg: true,
        active_coverages: Vec::new(),
        missed_coverages: Vec::new(),
    });

    if let Some(pidx) = prog_idx
        && let Some(bucket) = trace.step_buckets.get_mut(pidx)
    {
        if press_slot == Some(slot_idx as u8) {
            bucket.direct += amount;
        } else {
            bucket.follow_up += amount;
            if bucket.follow_up_operator_id.is_none() {
                bucket.follow_up_operator_id = Some(slot_static.operator_id.to_string());
            }
        }
    }
}
