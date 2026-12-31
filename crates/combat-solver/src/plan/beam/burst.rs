use crate::operators::{
    ActionButton, BlockDisposition, FormId, MoveBlock, MoveFlags, MoveList, SimMoveList, StateTags,
    UnlockEvent,
};
use arrayvec::ArrayVec;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::api::{
    BuffTarget, CueConditionKind, DerivedPolicyEntry, InstructionActionKind, ProgramInstruction,
    ResolvedRole, ScenarioMode, SectionKind, TargetInput, TierKey,
};
use crate::build::domain::UltimateChargeProfile;
use crate::engine::observers::NoopSink;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{ComboPrecedence, SquadSlotStatic};

use super::rollout::{
    PendingPreciseWindow, RolloutScratch, battle_sp_wait_budget_ms, calibrate_squad_potential,
    can_interleave_precise, can_interleave_precise_switch, collect_pending_precise_windows,
    estimate_sp_wait_ms, preserves_precise_windows, probe_battle_wait_profile,
    rollout_burst_completion,
};
use super::state::{
    ActionSpace, BeamCtx, BeamProbeScratch, BurstBeamNode, CompletedTrajectory, RawActionStep,
    RolloutCtx, SlotChargeEnvelope, allows_burst_ultimate, append_sustained_controller_closure,
    apply_executed_derived_policy, cast_edge, charge_borrow_cost_damage,
    compute_charge_profile_bucket, copy_stepper, enumerate_legal_edges,
    has_unclosed_energy_locked_followup, impact_states, make_program_instruction,
    preferred_controller_switch_targets, preferred_steps_bonus, prune_pareto_trajectories,
    pure_support_wastes_link, should_defer_support_derived_ult,
    slot_has_active_non_pool_chain_continuation, slot_ult_cast_counts, spent_derived_forms_mask,
    squad_opening_setup_priorities, squad_supports_plunge, sustained_controller_closed,
    used_in_burst,
};

const UNCLOSED_FOLLOWUP_SCORE_FACTOR: f64 = 0.55;

#[derive(Clone, Copy, Debug)]
struct DomEntry {
    elapsed_ms: u64,
    total_damage: f64,
    sp_milli: i64,
    convertible_sp_milli: i64,
    energy_milli: [i32; 4],
    base_energy_milli: [i32; 4],
    flat_energy_milli: [i32; 4],
    peak_req_eff_x1000: [u32; 4],
    hp_ratio_x100: [u8; 4],
    shield_bucket: [u16; 4],
    team_buff_area: f32,
    enemy_debuff_area: f32,
    combo_precedence: ComboPrecedence,
}

impl DomEntry {
    fn new(st: &SimStepper<'_>) -> Self {
        let mut energy_milli = [0; 4];
        let mut base_energy_milli = [0; 4];
        let mut flat_energy_milli = [0; 4];
        let mut peak_req_eff_x1000 = [1_000; 4];
        let mut hp_ratio_x100 = [100u8; 4];
        let mut shield_bucket = [0u16; 4];
        let has_health = st.world.has_health_state();
        let now = st.world.clock.combat_ms;
        for i in 0..st.squad().len().min(4) {
            let sw = &st.world.active_slots()[i];
            energy_milli[i] = st.world.effective_energy_milli(i) as i32;
            base_energy_milli[i] = sw
                .spend_acc
                .total_base_milli()
                .clamp(0, i64::from(i32::MAX)) as i32;
            flat_energy_milli[i] = sw
                .spend_acc
                .start_milli
                .saturating_add(sw.spend_acc.flat_milli);
            peak_req_eff_x1000[i] = (st.world.slot_peak_required_eff(i) * 1000.0).ceil() as u32;
            if has_health {
                hp_ratio_x100[i] = (st.world.hp_ratio(i, st.squad()) * 100.0).round() as u8;
                let h = st.world.health(i);
                if h.shield_until_ms > now && h.shield > 0.0 {
                    shield_bucket[i] =
                        ((h.shield / 250.0).round() as u32).min(u32::from(u16::MAX)) as u16;
                }
            }
        }
        let (team_buff_area, enemy_debuff_area) = active_buff_and_debuff_area(st);
        let sp_milli = st.world.sp_milli;
        let convertible_sp_milli = (sp_milli - st.world.refunded_sp_milli).max(0);
        Self {
            elapsed_ms: st.world.clock.elapsed_ms,
            total_damage: st.world.total_damage,
            sp_milli,
            convertible_sp_milli,
            energy_milli,
            base_energy_milli,
            flat_energy_milli,
            peak_req_eff_x1000,
            hp_ratio_x100,
            shield_bucket,
            team_buff_area: team_buff_area as f32,
            enemy_debuff_area: enemy_debuff_area as f32,
            combo_precedence: st.world.combo_precedence,
        }
    }

    fn dominates(&self, other: &Self) -> bool {
        self.elapsed_ms <= other.elapsed_ms
            && self.total_damage >= other.total_damage
            && self.sp_milli >= other.sp_milli
            && self.convertible_sp_milli >= other.convertible_sp_milli
            && self.team_buff_area >= other.team_buff_area
            && self.enemy_debuff_area >= other.enemy_debuff_area
            && self.combo_precedence.dominates(&other.combo_precedence)
            && self.hp_ratio_x100 == other.hp_ratio_x100
            && (0..4).all(|i| {
                self.energy_milli[i] >= other.energy_milli[i]
                    && self.base_energy_milli[i] >= other.base_energy_milli[i]
                    && self.flat_energy_milli[i] >= other.flat_energy_milli[i]
                    && self.peak_req_eff_x1000[i] <= other.peak_req_eff_x1000[i]
                    && self.shield_bucket[i] >= other.shield_bucket[i]
            })
    }
}

type DominanceTable = FxHashMap<u64, ArrayVec<DomEntry, 3>>;

fn is_dominated_by(table: &DominanceTable, key: u64, entry: &DomEntry) -> bool {
    table
        .get(&key)
        .is_some_and(|bucket| bucket.iter().any(|old| old.dominates(entry)))
}

fn record_dominance(table: &mut DominanceTable, key: u64, entry: DomEntry) {
    let bucket = table.entry(key).or_default();
    if bucket.iter().any(|old| old.dominates(&entry)) {
        return;
    }
    bucket.retain(|old| !entry.dominates(old));
    if bucket.is_full() {
        bucket.remove(0);
    }
    bucket.push(entry);
}

fn canonical_state_hash(
    st: &SimStepper<'_>,
    space: ActionSpace,
    steps: &[RawActionStep],
    cue_offsets: &[u64],
    moves: &mut SimMoveList,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    let w = &st.world;
    let now = w.clock.combat_ms;
    let remain = |end: u64| end.saturating_sub(now).div_ceil(250);
    let remain_buff = |end: u64| {
        let r = end.saturating_sub(now);
        if r <= 15_000 {
            r.div_ceil(250)
        } else {
            60 + (r - 15_000).div_ceil(1_000)
        }
    };
    (
        now / 250,
        w.current_controller_slot(),
        w.base_controller_slot,
        w.forced_controller.map(|(s, u)| (s, remain(u))),
        w.sp_milli / 50_000,
        w.link_stacks,
        space,
        w.controller_switch_cd_remain_ms() / 250,
        w.combo_precedence.after_bits(),
    )
        .hash(&mut h);
    let t = &w.target;
    (
        t.break_stacks,
        remain(t.stagger_until_ms),
        t.poise_current as i32,
        t.finisher_ready,
        t.charging,
        remain(t.fracture_until_ms),
        remain(t.weaken_until_ms),
        remain(t.airborne_until_ms),
        remain(t.immobilized_until_ms),
        t.slowed_until_ms.map(|u| remain(u64::from(u))),
    )
        .hash(&mut h);
    for a in std::iter::once(&t.primary).chain(t.secondaries()) {
        (
            a.inflict_elem,
            a.inflict_stacks,
            remain(a.inflict_until_ms),
            a.burning_level,
            a.conduct_level,
            a.corrupt_level,
            a.frozen_level,
            remain(a.burning_until_ms),
            remain(a.conduct_until_ms),
            remain(a.corrupt_until_ms),
            remain(a.frozen_until_ms),
        )
            .hash(&mut h);
    }
    for f in &w.active_fields {
        (
            f.owner_slot,
            f.key,
            f.consume_on_plunge,
            f.link_stacks,
            f.weapon_stacks,
            remain(f.expires_combat_ms),
        )
            .hash(&mut h);
    }
    for a in &t.attachments {
        (a.owner_slot, a.key, remain(a.expires_combat_ms)).hash(&mut h);
    }
    for p in &t.damage_pools {
        (
            p.owner_slot,
            p.key,
            remain(p.expires_combat_ms),
            p.accumulated.to_bits(),
        )
            .hash(&mut h);
    }
    for c in &w.sp_coupons {
        if c.expires_combat_ms > now {
            (
                c.owner_slot,
                c.elem_mask,
                c.min_cost_milli,
                c.refund_milli,
                remain(c.expires_combat_ms),
            )
                .hash(&mut h);
        }
    }
    for c in &w.saved_casts {
        if c.expires_combat_ms > now {
            (
                c.slot,
                c.cast.kind,
                c.cast.link_stacks,
                c.cast.weapon_stacks,
                remain(c.expires_combat_ms),
            )
                .hash(&mut h);
        }
    }
    // Include ALL active buffs regardless of total duration (e.g. 20s weapon / 60s support buffs).
    for b in &w.buffs {
        if b.expires_combat_ms > now {
            (
                b.owner_slot,
                b.target,
                b.stat,
                b.elem_filter,
                b.key,
                b.stacks,
                b.consume_on,
                b.value.to_bits(),
                remain_buff(b.expires_combat_ms),
            )
                .hash(&mut h);
        }
    }
    let has_tactical_items = w.tactical_items().is_some();
    let squad = st.squad();
    for (i, s) in w.active_slots().iter().enumerate() {
        let prompt_sig = w.combo_prompts[i]
            .filter(|p| p.expires_ms() > now)
            .map(|p| {
                (
                    p.trigger,
                    p.consumed_stacks,
                    p.elem,
                    (p.expires_ms() - now) / 250,
                )
            });
        (
            st.state_tags(i),
            w.combo_cd_remain_ms(i) / 250,
            remain(s.ult_cd_until_ms),
            remain(s.actor_busy_until_ms),
            remain(s.energy_lock_until_ms),
            s.stats.ult_casts,
            s.combo_hit_pending,
            prompt_sig,
        )
            .hash(&mut h);
        squad[i].kit.state_dedup_hash(&s.local_state, now, &mut h);
        s.weapon_rt.state_dedup_hash(now, &mut h);
        s.suit_rt.state_dedup_hash(now, &mut h);
        if w.has_health_state() {
            let hp_pct = (w.hp_ratio(i, squad) * 20.0).round() as u8;
            let health = w.health(i);
            let shield_on = health.shield_until_ms > now && health.shield > 0.0;
            let shield_rem = if shield_on {
                remain(health.shield_until_ms)
            } else {
                0
            };
            (hp_pct, shield_on, shield_rem).hash(&mut h);
        }
        // Preserve fine timing whenever a precise subwindow is open so coarse 250ms buckets
        // cannot conflate precise vs expired states.
        if squad[i].kit.has_precise_followup() {
            st.describe_slot_moves(i, false, moves);
            for mv in moves.iter() {
                if let Some(rem) = mv.precise_subwindow_ms {
                    (mv.form, rem.div_ceil(50)).hash(&mut h);
                }
            }
        }
        if let Some(items) = w.tactical_items() {
            let rt = &items[i];
            (
                rt.charges_left,
                rt.in_flight,
                remain(rt.cooldown_until_ms.into()),
                remain(rt.recover_at_ms.into()),
            )
                .hash(&mut h);
        }
        if has_tactical_items {
            // Low-energy tactical item thresholds are non-monotonic in energy.
            (w.effective_energy_milli(i) / 1_000).hash(&mut h);
        }
    }
    // Preserve burst OncePerRound consumption and satisfied Prefer policies in state identity.
    let mut once_seen: SmallVec<[&'static str; 4]> = SmallVec::new();
    for s in steps
        .iter()
        .rev()
        .take_while(|s| s.section == SectionKind::BurstPayoff)
    {
        if let Some(k) = s.once_policy
            && !once_seen.contains(&k)
        {
            once_seen.push(k);
        }
    }
    once_seen.sort_unstable();
    once_seen.hash(&mut h);
    let mut pref_seen: SmallVec<[&'static str; 4]> = SmallVec::new();
    for s in steps {
        if let Some(k) = s.preferred_policy
            && !pref_seen.contains(&k)
        {
            pref_seen.push(k);
        }
    }
    pref_seen.sort_unstable();
    pref_seen.hash(&mut h);

    st.controller_chain_progress().hash(&mut h);
    st.has_pending_active_cues().hash(&mut h);
    cue_offsets.hash(&mut h);
    h.finish()
}

fn active_buff_and_debuff_area(stepper: &SimStepper<'_>) -> (f64, f64) {
    let now_ms = stepper.world.clock.combat_ms;
    let mut team_area = 0.0;
    let mut enemy_area = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms <= now_ms {
            continue;
        }
        let rem_sec = (b.expires_combat_ms - now_ms) as f64 / 1000.0;
        let weight = b.value.abs() * rem_sec;
        match b.target {
            BuffTarget::Enemy => {
                if b.stat.is_enemy_debuff() {
                    enemy_area += weight;
                }
            }
            BuffTarget::AllAllies
            | BuffTarget::OtherAllies
            | BuffTarget::SelfOnly
            | BuffTarget::Slot(_) => {
                if b.stat.is_offensive_ally_buff() {
                    team_area += weight;
                }
            }
        }
    }
    (team_area, enemy_area)
}

fn burst_screen_buff_area(stepper: &SimStepper<'_>) -> f64 {
    let now_ms = stepper.world.clock.combat_ms;
    let mut area = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms > now_ms
            && b.duration_combat_ms > 0
            && b.duration_combat_ms <= 15_000
            && matches!(
                b.target,
                BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
            )
            && b.stat.is_short_window_trigger()
        {
            let rem_sec = ((b.expires_combat_ms - now_ms) as f64 / 1000.0).min(10.0);
            area += b.value.abs() * rem_sec;
        }
    }
    area
}

fn score_burst_sim(
    ctx: &RolloutCtx<'_>,
    sim_stepper_after: &SimStepper<'_>,
    steps: &[RawActionStep],
    sim: &SimStepper<'_>,
) -> (f64, [f64; 4]) {
    let squad = sim_stepper_after.squad();
    let n_slots = squad.len().min(4);
    let mut req_effs = [1.0; 4];
    for (i, slot_req) in req_effs.iter_mut().enumerate().take(n_slots) {
        *slot_req = sim
            .world
            .slot_peak_required_eff(i)
            .max(sim_stepper_after.world.slot_peak_required_eff(i));
    }
    let cushion = ctx.beam.tier.charge_cushion();
    let mut tight_cnt = 0u8;
    if ctx.beam.scenario == ScenarioMode::Sustained && ctx.beam.tier == TierKey::Easy {
        for (i, &req) in req_effs.iter().enumerate().take(n_slots) {
            if sim.world.active_slots()[i].stats.ult_casts > 0
                && crate::report::energy::charge_target(req, cushion)
                    > ctx.beam.envelopes[i].max_eff + 1e-4
            {
                tight_cnt += 1;
            }
        }
    }
    let borrow_pen =
        charge_borrow_cost_damage(squad, ctx.beam.envelopes, &req_effs, sim.world.total_damage);
    let pref_bonus = preferred_steps_bonus(steps, ctx.beam.calib.ref_dps) * 10.0;
    let eff_dmg = (sim.world.total_damage + pref_bonus - borrow_pen).max(0.0);
    let mut obj = ctx
        .beam
        .scenario
        .primary_metric(eff_dmg, sim.world.clock.elapsed_ms);
    if tight_cnt > 0 {
        obj *= crate::report::energy::tight_charge_factor(tight_cnt, cushion);
    }
    (obj, req_effs)
}

fn primary_ult_requirement_met(
    ctx: &RolloutCtx<'_>,
    squad: &[SquadSlotStatic],
    world: &crate::engine::world::WorldState,
) -> bool {
    if ctx.beam.scenario != ScenarioMode::Sustained {
        return true;
    }
    let n_slots = squad.len().min(4);
    for (idx, s) in squad.iter().enumerate().take(n_slots) {
        if (ctx.allowed_ult_mask & (1u8 << idx)) != 0
            && s.role == ResolvedRole::PrimaryCore
            && world.active_slots()[idx].stats.ult_casts == 0
        {
            return false;
        }
    }
    true
}

fn push_finished_trajectory(
    ctx: &RolloutCtx<'_>,
    traj_steps: Vec<RawActionStep>,
    sim: &SimStepper<'_>,
    (eval_score, req_effs): (f64, [f64; 4]),
    out: &mut Vec<CompletedTrajectory>,
) {
    let n_slots = sim.squad().len().min(4);
    let bucket = compute_charge_profile_bucket(&req_effs, ctx.beam.envelopes, n_slots);
    out.push(CompletedTrajectory {
        form_signature: spent_derived_forms_mask(&traj_steps),
        peak_requirements: req_effs,
        steps: traj_steps,
        eval_score,
        charge_profile_bucket: bucket,
        ult_cast_counts: slot_ult_cast_counts(&sim.world),
    });
}

fn record_burst_terminal<'a>(
    ctx: &RolloutCtx<'_>,
    st: &SimStepper<'a>,
    steps: &[RawActionStep],
    out: &mut Vec<CompletedTrajectory>,
    probe: &mut BeamProbeScratch<'a>,
) {
    let squad = st.squad();
    if !primary_ult_requirement_met(ctx, squad, &st.world) {
        return;
    }
    let term = copy_stepper(&mut probe.preview, st);
    let mut closed_steps = steps.to_vec();
    if ctx.beam.scenario == ScenarioMode::Sustained {
        if has_unclosed_energy_locked_followup(st, &mut probe.moves) {
            return;
        }
        if !append_sustained_controller_closure(
            term,
            closed_steps.len(),
            |s| closed_steps.push(s),
            &mut probe.exec,
            &mut probe.child,
        ) {
            return;
        }
    }
    term.finish_in_place(&mut NoopSink);
    if !term.any_blocked
        && !term.world.combo_precedence.has_conflict()
        && primary_ult_requirement_met(ctx, squad, &term.world)
        && (ctx.beam.scenario != ScenarioMode::Sustained
            || (sustained_controller_closed(&term.world)
                && !has_unclosed_energy_locked_followup(term, &mut probe.moves)))
    {
        let score = score_burst_sim(ctx, st, &closed_steps, term);
        push_finished_trajectory(ctx, closed_steps, term, score, out);
    }
}

fn record_burst_rollout(
    ctx: &RolloutCtx<'_>,
    full_steps: Vec<RawActionStep>,
    sim: &SimStepper<'_>,
    score: (f64, [f64; 4]),
    move_scratch: &mut SimMoveList,
    out: &mut Vec<CompletedTrajectory>,
) {
    if sim.any_blocked
        || sim.world.combo_precedence.has_conflict()
        || !primary_ult_requirement_met(ctx, sim.squad(), &sim.world)
        || (ctx.beam.scenario == ScenarioMode::Sustained
            && (!sustained_controller_closed(&sim.world)
                || has_unclosed_energy_locked_followup(sim, move_scratch)))
    {
        return;
    }
    push_finished_trajectory(ctx, full_steps, sim, score, out);
}

#[derive(Default)]
pub(super) struct BurstScratch<'a> {
    dominance: DominanceTable,
    layer_dominance: DominanceTable,
    rollout: RolloutScratch<'a>,
    probe: BeamProbeScratch<'a>,
    candidates: Vec<(RawActionStep, u16)>,
    pending_precise: SmallVec<[PendingPreciseWindow; 2]>,
    sim_steps: usize,
}

impl BurstScratch<'_> {
    pub(super) fn reset(&mut self) {
        self.dominance.clear();
        self.layer_dominance.clear();
        self.rollout.reset_for_beam();
        self.candidates.clear();
        self.pending_precise.clear();
        self.sim_steps = 0;
    }
}

fn collect_burst_candidates<'a>(
    ctx: &RolloutCtx<'_>,
    node: &BurstBeamNode<'a>,
    plunge: bool,
    scratch: &mut BurstScratch<'a>,
) {
    let st = &node.stepper;
    let w = &st.world;
    let BurstScratch {
        candidates: edges,
        probe,
        pending_precise,
        ..
    } = scratch;
    let impacts = impact_states(st, &mut probe.impacts);
    edges.clear();
    let prev = node.steps.last();

    collect_pending_precise_windows(
        st,
        impacts,
        prev,
        SectionKind::BurstPayoff,
        &ctx.beam.policy_map,
        &mut probe.moves,
        &mut probe.probe_list,
        pending_precise,
    );
    for pw in pending_precise.iter() {
        edges.push((pw.step.clone(), pw.input_lock_ms));
    }

    let settled = ctx.beam.scenario == ScenarioMode::Sustained
        && !needs_completion(st, ctx, node.space, &mut probe.probe_list)
        && primary_ult_requirement_met(ctx, st.squad(), w);
    let has_uncast_allowed_ult = st.squad().iter().enumerate().any(|(slot_idx, _)| {
        (ctx.allowed_ult_mask & (1u8 << slot_idx)) != 0
            && w.active_slots()[slot_idx].stats.ult_casts == 0
    });
    let in_active_window = !w.target.damage_pools.is_empty()
        || w.has_any_active_field()
        || burst_screen_buff_area(st) > 0.0;
    let can_plunge_now = plunge
        && w.has_plunge_field()
        && !w
            .control_tags()
            .intersects(StateTags::LOCK_PLUNGE | StateTags::LOCK_GROUND_MOVE);

    // Always offer the exact next PV decision if it isn't already listed as a precise followup.
    if let Some(first) = node.pv_tail.first()
        && !edges.iter().any(|(a, _)| a.same_move(first))
    {
        let pv_lock_ms = match first.action {
            InstructionActionKind::Ultimate => 180,
            InstructionActionKind::Battle | InstructionActionKind::Pickup => 170,
            _ => 150,
        };
        edges.push((first.clone(), pv_lock_ms));
    }

    for i in 0..st.squad().len() {
        enumerate_legal_edges(
            st,
            i,
            plunge,
            impacts,
            &mut probe.moves,
            &mut probe.probe_list,
        );
        for mv in probe.moves.iter() {
            if !can_interleave_precise(st, impacts, i, mv, pending_precise) {
                continue;
            }
            if mv.button == ActionButton::Combo
                && mv.form.explicit().is_some()
                && mv.precise_subwindow_ms.is_none()
            {
                continue;
            }
            let Some(step) = cast_edge(st, i, mv, SectionKind::BurstPayoff, &ctx.beam.policy_map)
            else {
                continue;
            };
            if step
                .once_policy
                .is_some_and(|key| used_in_burst(&node.steps, key))
            {
                continue;
            }
            if mv.button == ActionButton::Battle
                && mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
                && st.has_pending_active_cues()
            {
                let imm = RawActionStep {
                    cue: CueConditionKind::Immediate,
                    ..step.clone()
                };
                if !edges.iter().any(|(a, _)| a.same_move(&imm)) {
                    edges.push((imm, mv.input_lock_ms));
                }
            }
            if edges.iter().any(|(a, _)| a.same_move(&step)) {
                continue;
            }
            if mv.is_derived_ult()
                && should_defer_support_derived_ult(
                    st,
                    i,
                    w.forced_controller
                        .filter(|&(_, until)| until > w.clock.combat_ms)
                        .map(|(fc, _)| fc),
                    false,
                )
            {
                continue;
            }
            if step.preferred_policy.is_none() && pure_support_wastes_link(st, i, mv.form) {
                continue;
            }
            if mv.form == FormId::ULTIMATE {
                if ctx.allowed_ult_mask & (1 << i) == 0
                    || (ctx.beam.scenario == ScenarioMode::Sustained
                        && w.active_slots()[i].stats.ult_casts > 0
                        && !allows_burst_ultimate(st, i))
                {
                    continue;
                }
                if matches!(
                    mv.disposition(),
                    BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                ) && !(ctx.allow_inflight_combo_ult && st.has_pending_active_cues()
                    || w.tactical_items().is_some())
                {
                    continue;
                }
            }
            if let BlockDisposition::Waitable(UnlockEvent::TimeMs(rem)) = mv.disposition() {
                if rem > 3500 && ctx.beam.scenario == ScenarioMode::Sustained {
                    continue;
                }
                if mv.button == ActionButton::Combo
                    && w.active_prompt_for_slot(i as u8).is_none()
                    && !st.has_pending_active_cues()
                {
                    continue;
                }
            }
            if mv.form.explicit().is_some()
                && prev.is_some_and(|last| last.same_move(&step))
                && st.has_pending_active_cues()
            {
                continue;
            }
            if mv.button == ActionButton::Battle && mv.form == FormId::BATTLE {
                let cost = i64::from(mv.sp_cost_milli.max(0));
                let est_wait_ms = match mv.disposition() {
                    BlockDisposition::Waitable(UnlockEvent::SpMilli(req)) => {
                        estimate_sp_wait_ms(st, impacts, i64::from(req))
                    }
                    _ if cost > w.sp_milli => estimate_sp_wait_ms(st, impacts, cost),
                    _ => 0,
                };
                let needs_profile = est_wait_ms > 0
                    && (settled || ctx.beam.scenario == ScenarioMode::Sustained || can_plunge_now);
                let profile = if needs_profile {
                    probe_battle_wait_profile(st, impacts, i, mv, &mut probe.exec)
                } else {
                    Default::default()
                };
                if settled
                    && est_wait_ms > 0
                    && step.preferred_policy.is_none()
                    && !mv.flags.contains(MoveFlags::OPENS_DAMAGE_POOL)
                    && !(profile.has_setup_effect && est_wait_ms <= 3_500)
                {
                    continue;
                }
                if can_plunge_now
                    && est_wait_ms > 2_500
                    && !profile.has_setup_effect
                    && !has_uncast_allowed_ult
                    && step.preferred_policy.is_none()
                {
                    continue;
                }
                if let BlockDisposition::Waitable(UnlockEvent::SpMilli(_)) = mv.disposition()
                    && ctx.beam.scenario == ScenarioMode::Sustained
                {
                    let stance_allows = w
                        .active_stance_until_ms(i, st.squad())
                        .is_some_and(|until| w.clock.combat_ms.saturating_add(est_wait_ms) < until);
                    let max_wait_ms = battle_sp_wait_budget_ms(
                        profile,
                        has_uncast_allowed_ult,
                        step.preferred_policy.is_some(),
                        in_active_window,
                    );
                    if !stance_allows && est_wait_ms > max_wait_ms {
                        continue;
                    }
                }
            }
            if mv.precise_subwindow_ms.is_some() {
                edges.insert(0, (step, mv.input_lock_ms));
            } else {
                edges.push((step, mv.input_lock_ms));
            }
        }
    }
    if can_interleave_precise_switch(st, pending_precise) {
        for slot_idx in preferred_controller_switch_targets(st, impacts, &node.steps) {
            let switch = RawActionStep {
                slot_idx,
                action: InstructionActionKind::SwitchController,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: w.clock.combat_ms,
                section: SectionKind::BurstPayoff,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            };
            if !edges.iter().any(|(a, _)| a.same_move(&switch)) {
                edges.push((switch, 150));
            }
        }
    }
}

fn needs_completion(
    st: &SimStepper<'_>,
    ctx: &RolloutCtx<'_>,
    space: ActionSpace,
    moves: &mut SimMoveList,
) -> bool {
    let w = &st.world;
    if let Some(h) = st.horizon_combat_ms() {
        return w.clock.combat_ms < h;
    }
    if !primary_ult_requirement_met(ctx, st.squad(), w) {
        return true;
    }
    if !w.target.damage_pools.is_empty()
        || w.has_any_active_field()
        || !w.target.attachments.is_empty()
        || st.has_pending_active_cues()
        || w.active_prompt_count() > 0
        || !space.tags.is_empty()
    {
        return true;
    }
    let now = w.clock.combat_ms;
    let squad = st.squad();
    for (i, slot) in squad.iter().enumerate().take(4) {
        let sw = &w.active_slots()[i];
        let allowed_ult_ready = (ctx.allowed_ult_mask & (1 << i)) != 0
            && allows_burst_ultimate(st, i)
            && w.effective_energy_milli(i) >= sw.ult_cost_milli;
        if allowed_ult_ready
            || w.active_stance_until_ms(i, squad).is_some()
            || sw.energy_lock_until_ms > now
        {
            return true;
        }
        if !slot.kit.has_derived_forms() && !slot.kit.has_precise_followup() {
            continue;
        }
        if slot_has_active_non_pool_chain_continuation(st, i, moves, &ctx.beam.policy_map) {
            return true;
        }
        if slot.kit.has_precise_followup()
            && moves.iter().any(|m| {
                m.precise_subwindow_ms.is_some()
                    && matches!(m.block, None | Some(MoveBlock::ActorBusy { .. }))
            })
        {
            return true;
        }
    }
    false
}

// Heuristic ordering estimate (NOT a provable upper bound; used only for ordering,
// never hard pruning): value remaining uncast allowed ults, already-accumulated
// damage pools (which already include `pool.rate`), unspent SP, and open windows.
fn optimistic_score(st: &SimStepper<'_>, ctx: &RolloutCtx<'_>, remaining: usize) -> f64 {
    let w = &st.world;
    let mut extra = 0.0;
    for (i, sw) in w.active_slots().iter().enumerate() {
        if ctx.allowed_ult_mask & (1 << i) != 0 && sw.stats.ult_casts == 0 {
            extra += ctx.beam.calib.slot_ult_value[i];
        }
    }
    // `pool.accumulated` already stores `seg_dmg * pool.rate` (settled directly on pool close).
    let pool: f64 = w.target.damage_pools.iter().map(|p| p.accumulated).sum();
    let open = st.has_pending_active_cues()
        || w.has_any_active_field()
        || !w.target.attachments.is_empty()
        || w.active_slots()
            .iter()
            .enumerate()
            .any(|(i, _)| w.active_stance_until_ms(i, st.squad()).is_some());
    let future = ctx.beam.calib.burst_total_dmg
        * (remaining as f64 / 6.0).min(if open { 1.5 } else { 0.65 });
    ctx.beam.scenario.primary_metric(
        w.total_damage
            + extra
            + pool
            + future
            + w.sp_milli.max(0) as f64 * ctx.beam.calib.sp_unit_value_per_milli,
        w.clock.elapsed_ms,
    )
}

fn evaluate_rollout<'a>(
    node: &mut BurstBeamNode<'a>,
    ctx: &RolloutCtx<'_>,
    plunge: bool,
    scratch: &mut RolloutScratch<'a>,
    move_scratch: &mut SimMoveList,
    completed: &mut Vec<CompletedTrajectory>,
) {
    let (roll, tail) = rollout_burst_completion(
        &node.stepper,
        scratch,
        ctx.allowed_ult_mask,
        plunge,
        ctx.beam.tier,
        &ctx.beam.policy_map,
        &ctx.beam.ult_profiles,
        &node.steps,
    );
    let mut full = node.steps.clone();
    full.extend_from_slice(tail);
    let score = score_burst_sim(ctx, &node.stepper, &full, roll);
    let invalid_rollout = roll.any_blocked || roll.world.combo_precedence.has_conflict();
    let unclosed_followup = ctx.beam.scenario == ScenarioMode::Sustained
        && has_unclosed_energy_locked_followup(roll, move_scratch);
    let missing_primary = !primary_ult_requirement_met(ctx, roll.squad(), &roll.world);
    let unclosed_ctrl =
        ctx.beam.scenario == ScenarioMode::Sustained && !sustained_controller_closed(&roll.world);
    node.rollout_score = if invalid_rollout {
        0.0
    } else if unclosed_followup || missing_primary || unclosed_ctrl {
        score.0 * UNCLOSED_FOLLOWUP_SCORE_FACTOR
    } else {
        score.0
    };
    node.terminal_dmg = roll.world.total_damage;
    node.pv_tail = tail.to_vec();
    if !invalid_rollout && !unclosed_followup && !missing_primary && !unclosed_ctrl {
        record_burst_rollout(ctx, full, roll, score, move_scratch, completed);
    }
}

fn expand_burst_layer<'a>(
    ctx: &RolloutCtx<'_>,
    beam: &[BurstBeamNode<'a>],
    depth: usize,
    plunge: bool,
    scratch: &mut BurstScratch<'a>,
    completed: &mut Vec<CompletedTrajectory>,
    budget: usize,
) -> Vec<BurstBeamNode<'a>> {
    scratch.layer_dominance.clear();
    let mut screened = Vec::new();
    let mut scored = Vec::new();
    for parent in beam {
        if scratch.sim_steps + scratch.rollout.sim_steps >= budget {
            break;
        }
        let st = &parent.stepper;
        let has_ready_or_sp = parent.space.ready_forms_mask != 0
            || st.world.sp_milli >= 50_000
            || burst_screen_buff_area(st) > 0.0;
        if depth >= 6
            && parent.pv_tail.is_empty()
            && !parent.delta.has_unlock()
            && !needs_completion(st, ctx, parent.space, &mut scratch.probe.probe_list)
            && !has_ready_or_sp
        {
            continue;
        }
        collect_burst_candidates(ctx, parent, plunge, scratch);
        let mut candidates = std::mem::take(&mut scratch.candidates);
        for (mut step, step_input_lock_ms) in candidates.drain(..) {
            if scratch.sim_steps + scratch.rollout.sim_steps >= budget {
                break;
            }
            let child = copy_stepper(&mut scratch.probe.child, st);
            scratch.sim_steps += 1;
            if !child.step_request(parent.steps.len(), &step.request(), &mut scratch.probe.exec)
                || child.any_blocked
                || child.world.combo_precedence.has_conflict()
            {
                continue;
            }
            if !apply_executed_derived_policy(&mut step, child, &ctx.beam.policy_map)
                || step
                    .once_policy
                    .is_some_and(|key| used_in_burst(&parent.steps, key))
            {
                continue;
            }
            if !preserves_precise_windows(
                child,
                &scratch.pending_precise,
                &step,
                step_input_lock_ms,
                &mut scratch.probe.moves,
            ) {
                continue;
            }
            step.press_combat_ms = child.world.clock.combat_ms;
            child.flush_now();
            let mut steps = parent.steps.clone();
            steps.push(step.clone());
            let mut space = ActionSpace::at(child, &mut scratch.probe.moves);
            let cue_offsets =
                child.pending_active_cue_offsets_ms(super::state::MAX_INFLIGHT_PROBE_MS);
            let key =
                canonical_state_hash(child, space, &steps, &cue_offsets, &mut scratch.probe.moves);
            let entry = DomEntry::new(child);
            if is_dominated_by(&scratch.dominance, key, &entry) {
                continue;
            }
            let inherited = parent.pv_tail.first().is_some_and(|a| a.same_move(&step));
            let mut partial = entry.total_damage;
            let mut pool_dmg: f64 = child
                .world
                .target
                .damage_pools
                .iter()
                .map(|p| p.accumulated)
                .sum();
            if let Some(&at) = cue_offsets.last() {
                let impact = copy_stepper(&mut scratch.probe.preview, child);
                impact.advance_by_combat_ms(at);
                let after = ActionSpace::at(impact, &mut scratch.probe.moves);
                space = space.union_with(after);
                partial = impact.world.total_damage;
                pool_dmg = impact
                    .world
                    .target
                    .damage_pools
                    .iter()
                    .map(|p| p.accumulated)
                    .sum();
            }
            let delta = space.unlocked_since(parent.space);
            if !inherited
                && !delta.has_unlock()
                && is_dominated_by(&scratch.layer_dominance, key, &entry)
            {
                continue;
            }
            record_dominance(&mut scratch.layer_dominance, key, entry);
            let mut next = BurstBeamNode {
                stepper: child.clone(),
                steps,
                space,
                delta,
                pv_tail: Vec::new(),
                rollout_score: parent.rollout_score,
                terminal_dmg: parent.terminal_dmg,
            };
            if inherited {
                next.pv_tail.extend_from_slice(&parent.pv_tail[1..]);
                scored.push(next);
            } else {
                let opt =
                    optimistic_score(child, ctx, ctx.max_burst_steps.saturating_sub(depth + 1));
                let opt_bonus = if ctx.beam.scenario == ScenarioMode::Sustained {
                    opt * 2.0
                } else {
                    opt * 0.25
                };
                let value = partial
                    + pool_dmg
                    + opt_bonus
                    + ctx.beam.calib.ref_dps
                        * (burst_screen_buff_area(child) - entry.elapsed_ms as f64 / 1000.0)
                    + preferred_steps_bonus(&next.steps, ctx.beam.calib.ref_dps);
                screened.push((value, next));
            }
        }
        scratch.candidates = candidates;
    }
    screened.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (rank, (_, mut node)) in screened.into_iter().enumerate() {
        if scratch.sim_steps + scratch.rollout.sim_steps >= budget {
            break;
        }
        if rank >= ctx.beam_width * 2 && !node.delta.has_unlock() {
            continue;
        }
        scratch.rollout.step_limit = Some(budget - scratch.sim_steps);
        evaluate_rollout(
            &mut node,
            ctx,
            plunge,
            &mut scratch.rollout,
            &mut scratch.probe.moves,
            completed,
        );
        scored.push(node);
    }
    scored.sort_by(|a, b| {
        b.rollout_score
            .total_cmp(&a.rollout_score)
            .then_with(|| b.terminal_dmg.total_cmp(&a.terminal_dmg))
    });
    let mut signatures = FxHashSet::default();
    let mut selected = Vec::with_capacity(ctx.beam_width);
    let mut ordinary = Vec::new();
    for node in scored {
        if selected.len() < (ctx.beam_width / 3).max(1)
            && node.delta.has_unlock()
            && signatures.insert(node.delta)
        {
            selected.push(node);
        } else {
            ordinary.push(node);
        }
    }
    selected.extend(ordinary.into_iter().take(ctx.beam_width - selected.len()));
    for node in &selected {
        let raw_space = ActionSpace::at(&node.stepper, &mut scratch.probe.moves);
        let cue_offsets = node
            .stepper
            .pending_active_cue_offsets_ms(super::state::MAX_INFLIGHT_PROBE_MS);
        let key = canonical_state_hash(
            &node.stepper,
            raw_space,
            &node.steps,
            &cue_offsets,
            &mut scratch.probe.moves,
        );
        record_dominance(&mut scratch.dominance, key, DomEntry::new(&node.stepper));
        record_burst_terminal(
            ctx,
            &node.stepper,
            &node.steps,
            completed,
            &mut scratch.probe,
        );
    }
    selected
}

pub(super) fn run_rollout_burst_beam<'a>(
    entry_stepper: SimStepper<'a>,
    prefix_steps: Vec<RawActionStep>,
    ctx: &RolloutCtx<'_>,
) -> Vec<CompletedTrajectory> {
    let mut scratch = BurstScratch::default();
    run_rollout_burst_beam_with_scratch(entry_stepper, prefix_steps, ctx, &mut scratch)
}

pub(super) fn run_rollout_burst_beam_with_scratch<'a>(
    mut entry_stepper: SimStepper<'a>,
    prefix_steps: Vec<RawActionStep>,
    ctx: &RolloutCtx<'_>,
    scratch: &mut BurstScratch<'a>,
) -> Vec<CompletedTrajectory> {
    scratch.reset();
    let mut completed = Vec::new();
    let plunge = ctx.beam.include_plunge;
    entry_stepper.flush_now();
    let mut root = BurstBeamNode {
        space: ActionSpace::at(&entry_stepper, &mut scratch.probe.moves),
        delta: ActionSpace::default(),
        stepper: entry_stepper,
        steps: prefix_steps,
        rollout_score: 0.0,
        terminal_dmg: 0.0,
        pv_tail: Vec::new(),
    };
    let root_cue_offsets = root
        .stepper
        .pending_active_cue_offsets_ms(super::state::MAX_INFLIGHT_PROBE_MS);
    let root_key = canonical_state_hash(
        &root.stepper,
        root.space,
        &root.steps,
        &root_cue_offsets,
        &mut scratch.probe.moves,
    );
    record_dominance(
        &mut scratch.dominance,
        root_key,
        DomEntry::new(&root.stepper),
    );
    evaluate_rollout(
        &mut root,
        ctx,
        plunge,
        &mut scratch.rollout,
        &mut scratch.probe.moves,
        &mut completed,
    );
    record_burst_terminal(
        ctx,
        &root.stepper,
        &root.steps,
        &mut completed,
        &mut scratch.probe,
    );
    // Equipped stance rotations and bounded scenarios need enough steps to
    // evaluate repeated attacks through the end of the damage window.
    let equipped_stance = ctx
        .beam
        .envelopes
        .iter()
        .take(ctx.beam.n_slots)
        .all(|env| (env.max_eff - env.free_0chg_eff).abs() < 1e-4)
        && root.stepper.squad().iter().enumerate().any(|(i, s)| {
            s.role == ResolvedRole::PrimaryCore && {
                root.stepper
                    .describe_slot_moves(i, false, &mut scratch.probe.moves);
                scratch.probe.moves.iter().any(|m| {
                    m.form == FormId::ULTIMATE && m.tags.contains(StateTags::ENHANCED_BASIC)
                })
            }
        });
    let budget = ctx.beam_width
        * if ctx.beam.scenario != ScenarioMode::Sustained || equipped_stance {
            540
        } else {
            150
        };
    let mut beam = vec![root];
    for depth in 0..ctx.max_burst_steps {
        if beam.is_empty() || scratch.sim_steps + scratch.rollout.sim_steps >= budget {
            break;
        }
        beam = expand_burst_layer(ctx, &beam, depth, plunge, scratch, &mut completed, budget);
    }
    prune_pareto_trajectories(completed, 8)
}

pub struct BurstPolishInput<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub tier: TierKey,
    pub derived_policies: &'a [DerivedPolicyEntry],
    pub existing_program: &'a [ProgramInstruction],
    pub allow_inflight_combo_ult: bool,
}

/// Rebuild the burst on the equipped squad. The finalist search also tries
/// local edits on the incumbent, even if this beam has no better completion.
pub fn polish_program_burst_on_squad(
    input: &BurstPolishInput<'_>,
) -> Option<Vec<ProgramInstruction>> {
    let squad = input.squad;
    let existing_program = input.existing_program;
    if squad.is_empty() || existing_program.is_empty() {
        return None;
    }
    let policy_map = super::build_policy_map(input.derived_policies);
    let ult_profiles = UltimateChargeProfile::probe_squad(squad, input.ctrl_slot);
    let calib = calibrate_squad_potential(
        squad,
        input.target,
        input.ctrl_slot,
        &policy_map,
        &ult_profiles,
    );
    let n_slots = squad.len().min(4);

    // Envelopes locked to the actual equipped charge efficiency of `squad`!
    let mut locked_envelopes = [SlotChargeEnvelope::default(); 4];
    let mut exact_effs = [1.0; 4];
    for (i, slot) in squad.iter().enumerate().take(n_slots) {
        let eff = slot.panel.report.ult_charge_eff;
        exact_effs[i] = eff;
        locked_envelopes[i] = SlotChargeEnvelope {
            free_0chg_eff: eff,
            max_eff: eff,
            max_3pc_eff: eff,
            mild_slope: 0.0,
            steep_slope: 0.0,
        };
    }

    let first_burst = existing_program.partition_point(|p| p.section != SectionKind::BurstPayoff);
    let first_burst =
        if input.scenario == ScenarioMode::Timed && first_burst == existing_program.len() {
            // A timed terminal can reach the horizon without entering the burst beam.
            // Reopen its final charging Battle and follow-ups on the equipped squad.
            existing_program
                .iter()
                .rposition(|p| p.action == InstructionActionKind::Battle)
                .unwrap_or(0)
        } else {
            first_burst
        };

    let mut stepper = SimStepper::new(
        squad,
        input.target,
        input.scenario,
        input.horizon_ms,
        input.ctrl_slot,
    );
    stepper.world.virtual_max_charge_eff = Some(exact_effs);
    let mut scratch = MoveList::default();
    let mut prefix_raw: Vec<RawActionStep> = Vec::with_capacity(first_burst);

    for (idx, inst) in existing_program[..first_burst].iter().enumerate() {
        let slot_idx = crate::operators::resolve_instruction_slot(
            squad,
            inst.slot,
            &inst.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        )
        .unwrap_or(0);
        if !stepper.step_instruction(idx, inst, &mut scratch)
            || stepper.any_blocked
            || stepper.world.combo_precedence.has_conflict()
        {
            return None;
        }
        // Preserve prefix `ProgramInstruction`s verbatim
        prefix_raw.push(RawActionStep {
            slot_idx: slot_idx as u8,
            action: inst.action,
            form_id: inst
                .form_id
                .as_deref()
                .and_then(|key| squad[slot_idx].kit.derived_form(key)),
            cue: inst.cue,
            cue_value: inst.cue_value,
            press_combat_ms: stepper.world.clock.combat_ms,
            section: inst.section,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        });
    }

    let full_mask = (1u8 << n_slots) - 1;
    let include_plunge = squad_supports_plunge(&ult_profiles, n_slots, &policy_map);
    let beam_ctx = BeamCtx {
        squad,
        target: input.target,
        scenario: input.scenario,
        horizon_ms: input.horizon_ms,
        ctrl_slot: input.ctrl_slot,
        tier: input.tier,
        envelopes: &locked_envelopes,
        max_effs: exact_effs,
        ult_profiles,
        calib,
        policy_map,
        opening_priorities: squad_opening_setup_priorities(squad),
        include_plunge,
        n_slots,
        full_mask,
        core_mask: full_mask,
    };
    let rollout_ctx = RolloutCtx {
        beam: &beam_ctx,
        beam_width: 12,
        max_burst_steps: 26,
        allowed_ult_mask: full_mask,
        allow_inflight_combo_ult: input.allow_inflight_combo_ult,
    };
    let trajs = run_rollout_burst_beam(stepper, prefix_raw.clone(), &rollout_ctx);
    let best = trajs.into_iter().next()?;
    if best.steps.len() <= prefix_raw.len() && first_burst > 0 {
        return None;
    }

    let mut new_prog = Vec::with_capacity(best.steps.len());
    for inst in &existing_program[..first_burst] {
        new_prog.push(inst.clone());
    }
    for raw in &best.steps[prefix_raw.len()..] {
        let mut b = raw.clone();
        b.section = SectionKind::BurstPayoff;
        new_prog.push(make_program_instruction(squad, &b, 0));
    }
    Some(new_prog)
}

#[cfg(test)]
mod tests {
    use super::{DomEntry, DominanceTable, is_dominated_by, record_dominance};
    use crate::plan::beam::rollout::{BattleWaitProfile, battle_sp_wait_budget_ms};

    fn sample_dom() -> DomEntry {
        DomEntry {
            elapsed_ms: 2000,
            total_damage: 800.0,
            sp_milli: 50_000,
            convertible_sp_milli: 50_000,
            energy_milli: [5000, 5000, 0, 0],
            base_energy_milli: [4000, 5000, 0, 0],
            flat_energy_milli: [1000, 0, 0, 0],
            peak_req_eff_x1000: [1200, 1000, 1000, 1000],
            hp_ratio_x100: [100; 4],
            shield_bucket: [0; 4],
            team_buff_area: 0.5,
            enemy_debuff_area: 0.25,
            combo_precedence: super::ComboPrecedence::default(),
        }
    }

    #[test]
    fn dominance_compares_each_slots_energy_sp_debuffs_and_charge_requirement() {
        let earlier = sample_dom();
        let mut table = DominanceTable::default();
        assert!(!is_dominated_by(&table, 1, &earlier));
        record_dominance(&mut table, 1, earlier);

        let later = DomEntry {
            elapsed_ms: 2100,
            total_damage: 790.0,
            ..earlier
        };
        assert!(is_dominated_by(&table, 1, &later));

        // Higher SP state must NEVER be evicted by a lower SP state (H5).
        assert!(!is_dominated_by(
            &table,
            1,
            &DomEntry {
                sp_milli: 55_000,
                convertible_sp_milli: 55_000,
                ..later
            }
        ));
        // Higher convertible SP (less refunded SP) must NEVER be evicted (H5).
        let mut refund_table = DominanceTable::default();
        record_dominance(
            &mut refund_table,
            1,
            DomEntry {
                convertible_sp_milli: 25_000,
                ..earlier
            },
        );
        assert!(!is_dominated_by(&refund_table, 1, &later));

        // Different base vs flat energy split with identical effective energy cannot dominate.
        assert!(!is_dominated_by(
            &table,
            1,
            &DomEntry {
                base_energy_milli: [4500, 5000, 0, 0],
                flat_energy_milli: [500, 0, 0, 0],
                ..later
            }
        ));
        assert!(!is_dominated_by(
            &table,
            1,
            &DomEntry {
                energy_milli: [4000, 6000, 0, 0],
                base_energy_milli: [4000, 6000, 0, 0],
                ..later
            }
        ));
        assert!(!is_dominated_by(
            &table,
            1,
            &DomEntry {
                peak_req_eff_x1000: [1100, 1100, 1000, 1000],
                ..later
            }
        ));
        // Higher enemy debuff area must not be evicted by lower enemy debuff area.
        assert!(!is_dominated_by(
            &table,
            1,
            &DomEntry {
                enemy_debuff_area: 0.4,
                ..later
            }
        ));
    }

    #[test]
    fn sp_wait_budget_expands_for_setup_refund_and_uncast_ults_while_bounded() {
        let plain = BattleWaitProfile::default();
        let setup_refund = BattleWaitProfile {
            refund_sp_milli: 50_000,
            has_setup_effect: true,
        };
        let plain_budget = battle_sp_wait_budget_ms(plain, false, false, false);
        let setup_pre_ult_budget = battle_sp_wait_budget_ms(setup_refund, true, false, false);
        assert!((4_000..=5_000).contains(&plain_budget));
        assert!((8_500..=9_500).contains(&setup_pre_ult_budget));
        assert!(setup_pre_ult_budget > plain_budget);
    }

    fn test_squad(ops: &[&str], roles: &[super::ResolvedRole]) -> Vec<super::SquadSlotStatic> {
        use crate::api::{RoleIntent, SlotLoadoutInput};
        use crate::build::panel::compute_squad_panels;
        use crate::catalog::CATALOG;
        use crate::engine::world::compile_squad_static;

        let inputs: Vec<SlotLoadoutInput> = ops
            .iter()
            .map(|key| {
                let op = CATALOG.resolve_operator(key).expect("operator in catalog");
                SlotLoadoutInput {
                    operator_id: op.id.clone(),
                    level: 90,
                    elite: 4,
                    potential: 0,
                    skill_levels: [12; 4],
                    weapon_id: op.default_weapon_id.clone(),
                    weapon_level: 90,
                    weapon_ranks: [1; 3],
                    weapon_pool: None,
                    equip_ids: Default::default(),
                    equip_forge: 0,
                    role_intent: RoleIntent::Auto,
                    weapon_locked: false,
                    equip_locked: [false; 4],
                    locked_suit_id: None,
                    tactical_item_id: None,
                    tactical_item_locked: false,
                    prebattle_potion_id: None,
                    prebattle_potion_locked: false,
                    extra_atk_pct: 0.0,
                    extra_elem_dmg: 0.0,
                    extra_crit_rate: 0.0,
                    extra_crit_dmg: 0.0,
                    extra_ult_charge: 0.0,
                    extra_arts_intensity: 0.0,
                }
            })
            .collect();
        let panels = compute_squad_panels(&inputs);
        compile_squad_static(&inputs, &panels, roles)
    }

    fn test_target() -> super::TargetInput {
        super::TargetInput {
            enemy_id: "dummy_standard".into(),
            poise: 10_000.0,
            ..Default::default()
        }
    }

    fn test_beam_ctx<'a>(
        squad: &'a [super::SquadSlotStatic],
        target: &'a super::TargetInput,
        scenario: super::ScenarioMode,
        envelopes: &'a [super::SlotChargeEnvelope; 4],
    ) -> super::BeamCtx<'a> {
        let n_slots = squad.len().min(4);
        let full_mask = (1u8 << n_slots) - 1;
        super::BeamCtx {
            squad,
            target,
            scenario,
            horizon_ms: None,
            ctrl_slot: 0,
            tier: super::TierKey::Standard,
            envelopes,
            max_effs: [1.5; 4],
            ult_profiles: Default::default(),
            calib: crate::plan::beam::state::SquadPotentialCalibration {
                ref_dps: 50_000.0,
                burst_total_dmg: 100_000.0,
                slot_ult_value: [0.0; 4],
                sp_unit_value_per_milli: 0.0,
            },
            policy_map: Default::default(),
            opening_priorities: [None; 4],
            include_plunge: false,
            n_slots,
            full_mask,
            core_mask: full_mask,
        }
    }

    #[test]
    fn optimistic_score_credits_damage_pool_accumulated_without_double_rate() {
        use crate::engine::world::DamagePoolInstance;

        let squad = test_squad(&["si"], &[super::ResolvedRole::PrimaryCore]);
        let target = test_target();
        let envelopes = [super::SlotChargeEnvelope::default(); 4];
        let beam = test_beam_ctx(&squad, &target, super::ScenarioMode::HotBurst, &envelopes);
        let rctx = super::RolloutCtx {
            beam: &beam,
            beam_width: 8,
            max_burst_steps: 12,
            allowed_ult_mask: 0,
            allow_inflight_combo_ult: false,
        };
        let mut st =
            super::SimStepper::new(&squad, &target, super::ScenarioMode::HotBurst, None, 0);
        st.world.clock.elapsed_ms = 10_000;
        let base = super::optimistic_score(&st, &rctx, 0);
        st.world.target.damage_pools.push(DamagePoolInstance {
            expiry_hit_key: "pool_settle",
            expiry_poise: 0.0,
            owner_slot: 0,
            key: "test_pool",
            rate: 0.13,
            accumulated: 13_000.0,
            opened_combat_ms: 0,
            expires_combat_ms: 10_000,
        });
        let with_pool = super::optimistic_score(&st, &rctx, 0);
        let delta = with_pool - base;
        assert!(
            (delta - 13_000.0).abs() < 1e-6,
            "expected full accumulated 13_000.0 (not 13_000 * 0.13 = 1_690), got {delta}"
        );
    }

    #[test]
    fn canonical_state_hash_distinguishes_long_duration_buffs_over_15s() {
        use crate::api::{BuffTarget, ElemFilter};
        use crate::engine::world::BuffEntry;
        use crate::operators::{BuffConsumeOn, BuffStackMode, BuffStat};

        let squad = test_squad(&["endministrator"], &[super::ResolvedRole::PrimaryCore]);
        let target = test_target();
        let mut st_without =
            super::SimStepper::new(&squad, &target, super::ScenarioMode::Sustained, None, 0);
        let mut st_with = st_without.clone();
        st_with.world.buffs.push(BuffEntry {
            key: "long_weapon_buff_20s",
            owner_slot: 0,
            target: BuffTarget::AllAllies,
            stat: BuffStat::AtkPct,
            elem_filter: ElemFilter::All,
            value: 0.25,
            stacks: 1,
            stack_mode: BuffStackMode::OwnerRefresh,
            consume_on: BuffConsumeOn::Never,
            duration_combat_ms: 20_000,
            expires_combat_ms: 20_000,
        });
        let mut moves = super::SimMoveList::default();
        let sp0 = super::ActionSpace::at(&st_without, &mut moves);
        let sp1 = super::ActionSpace::at(&st_with, &mut moves);
        let h0 = super::canonical_state_hash(&st_without, sp0, &[], &[], &mut moves);
        let h1 = super::canonical_state_hash(&st_with, sp1, &[], &[], &mut moves);
        assert_ne!(
            h0, h1,
            "active buffs longer than 15s must not be dropped from canonical_state_hash"
        );
        st_without.flush_now();
    }

    #[test]
    fn primary_ult_requirement_requires_all_allowed_primaries_in_sustained() {
        let squad = test_squad(
            &["endministrator", "rossi"],
            &[
                super::ResolvedRole::PrimaryCore,
                super::ResolvedRole::PrimaryCore,
            ],
        );
        let target = test_target();
        let envelopes = [super::SlotChargeEnvelope::default(); 4];
        let beam = test_beam_ctx(&squad, &target, super::ScenarioMode::Sustained, &envelopes);
        let rctx = super::RolloutCtx {
            beam: &beam,
            beam_width: 8,
            max_burst_steps: 12,
            allowed_ult_mask: 0b11,
            allow_inflight_combo_ult: false,
        };
        let mut st =
            super::SimStepper::new(&squad, &target, super::ScenarioMode::Sustained, None, 0);
        assert!(!super::primary_ult_requirement_met(
            &rctx, &squad, &st.world
        ));

        st.world.active_slots_mut()[0].stats.ult_casts = 1;
        assert!(
            !super::primary_ult_requirement_met(&rctx, &squad, &st.world),
            "casting only 1 of 2 allowed PrimaryCore ults must NOT satisfy Sustained contract"
        );

        st.world.active_slots_mut()[1].stats.ult_casts = 1;
        assert!(super::primary_ult_requirement_met(&rctx, &squad, &st.world));
    }

    #[test]
    fn precise_subwindow_allows_stop_clock_ult_interleaving_and_rejects_overrun() {
        use crate::api::ComboTriggerKind;
        use crate::plan::beam::rollout::{
            PendingPreciseWindow, can_interleave_precise, collect_pending_precise_windows,
            preserves_precise_windows,
        };
        use smallvec::SmallVec;

        let squad = test_squad(
            &["rossi", "gilberta", "si"],
            &[
                super::ResolvedRole::PrimaryCore,
                super::ResolvedRole::PureSupport,
                super::ResolvedRole::SubCore,
            ],
        );
        let target = test_target();
        let mut st =
            super::SimStepper::new(&squad, &target, super::ScenarioMode::HotBurst, None, 0);
        // Seed break + infliction + combo prompt so Rossi can fire Combo stage 1.
        st.world.target.break_stacks = 1;
        st.world
            .target
            .primary
            .apply_inflict(crate::api::Elem::Fire, 0);
        st.world.open_prompt_for_slot(
            0,
            None,
            ComboTriggerKind::TargetBreakAndArtsInflict,
            4_000,
            1,
            Some(crate::api::Elem::Fire),
        );
        let mut exec_moves = super::MoveList::default();
        let mut moves = super::SimMoveList::default();
        let mut probe_list = super::SimMoveList::default();
        let combo1 = super::RawActionStep {
            slot_idx: 0,
            action: super::InstructionActionKind::Combo,
            form_id: None,
            cue: super::CueConditionKind::OnReady,
            cue_value: 0,
            press_combat_ms: 0,
            section: super::SectionKind::BurstPayoff,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        assert!(st.step_request(0, &combo1.request(), &mut exec_moves));
        st.flush_now();

        let mut impacts_buf = [None, None, None];
        let impacts = super::impact_states(&st, &mut impacts_buf);
        let mut pending: SmallVec<[PendingPreciseWindow; 2]> = SmallVec::new();
        collect_pending_precise_windows(
            &st,
            impacts,
            Some(&combo1),
            super::SectionKind::BurstPayoff,
            &Default::default(),
            &mut moves,
            &mut probe_list,
            &mut pending,
        );
        assert_eq!(
            pending.len(),
            1,
            "Rossi precise combo P2 window should be detected"
        );

        // Stop-clock off-field ally ultimate (Gilberta) MUST be allowed to interleave.
        st.describe_slot_moves(1, false, &mut moves);
        let gilberta_ult = *moves
            .iter()
            .find(|m| m.form == super::FormId::ULTIMATE)
            .expect("gilberta ult");
        assert!(
            can_interleave_precise(&st, impacts, 1, &gilberta_ult, &pending),
            "stop-clock off-field ult must be allowed inside Rossi's precise subwindow"
        );

        // Rossi's own ultimate occupies Rossi past the precise deadline and must be rejected.
        st.describe_slot_moves(0, false, &mut moves);
        let rossi_ult = *moves
            .iter()
            .find(|m| m.form == super::FormId::ULTIMATE)
            .expect("rossi ult");
        assert!(
            !can_interleave_precise(&st, impacts, 0, &rossi_ult, &pending),
            "same-slot ult occupying Rossi past precise deadline must be rejected"
        );

        // Execute Gilberta ult -> Si ult -> Rossi combo P2 and verify precision preserved!
        let g_step = super::RawActionStep {
            slot_idx: 1,
            action: super::InstructionActionKind::Ultimate,
            form_id: None,
            cue: super::CueConditionKind::OnReady,
            cue_value: 0,
            press_combat_ms: st.world.clock.combat_ms,
            section: super::SectionKind::BurstPayoff,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        assert!(st.step_request(1, &g_step.request(), &mut exec_moves));
        assert!(preserves_precise_windows(
            &st,
            &pending,
            &g_step,
            gilberta_ult.input_lock_ms,
            &mut moves
        ));

        let s_step = super::RawActionStep {
            slot_idx: 2,
            action: super::InstructionActionKind::Ultimate,
            form_id: None,
            cue: super::CueConditionKind::OnReady,
            cue_value: 0,
            press_combat_ms: st.world.clock.combat_ms,
            section: super::SectionKind::BurstPayoff,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        assert!(st.step_request(2, &s_step.request(), &mut exec_moves));
        assert!(preserves_precise_windows(
            &st, &pending, &s_step, 180, &mut moves
        ));

        // Now land Rossi combo P2 and confirm it pressed within the precise deadline.
        let p2_step = pending[0].step.clone();
        assert!(st.step_request(3, &p2_step.request(), &mut exec_moves));
        assert!(
            preserves_precise_windows(
                &st,
                &pending,
                &p2_step,
                pending[0].input_lock_ms,
                &mut moves
            ),
            "Rossi combo P2 after Gilberta + Si ults must still land as precise"
        );
    }
}
