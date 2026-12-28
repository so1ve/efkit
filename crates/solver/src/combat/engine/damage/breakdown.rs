use super::DamageKind;
use super::zones::HitZoneTrace;
use crate::combat::api::DamageBreakdownReport;
use crate::combat::engine::observers::{HitEventKind, SimEvent, SimSink};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::HitOrder;
pub(super) struct HitTraceContext<'a> {
    pub(super) hit: &'a HitOrder,
    pub(super) slot_static: &'a SquadSlotStatic,
    pub(super) kind: DamageKind,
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

pub(super) fn record_hit(
    sink: &mut impl SimSink,
    ctx: &HitTraceContext<'_>,
    zone_trace: HitZoneTrace,
    press_slot: Option<u8>,
) {
    let r = &ctx.slot_static.panel.report;
    let program_index = sink.source().program_index;
    let breakdown_idx = if sink.wants_hud_snapshots()
        && program_index.is_some()
        && (ctx.is_reaction || press_slot == Some(ctx.slot_static.slot))
    {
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
        Some(sink.push_breakdown(bd))
    } else {
        None
    };
    let kind = match ctx.kind {
        DamageKind::Direct => HitEventKind::Direct,
        DamageKind::Physical => HitEventKind::PhysReaction,
        DamageKind::Arts => HitEventKind::ArtsReaction,
    };
    sink.emit(SimEvent::HitDealt {
        program_index,
        press_slot,
        slot: ctx.slot_static.slot,
        target_index: 0,
        hit_key: ctx.hit.hit_key,
        elem: ctx.hit.elem,
        kind,
        is_anchor_hit: ctx.hit.is_anchor_payoff,
        is_final_strike: ctx.hit.is_final_strike,
        clock: crate::combat::engine::clock::DualClock {
            elapsed_ms: ctx.elapsed_now,
            combat_ms: ctx.now,
        },
        damage: ctx.total_expected,
        active_coverages: zone_trace.active_coverages,
        breakdown_idx,
    });
}
