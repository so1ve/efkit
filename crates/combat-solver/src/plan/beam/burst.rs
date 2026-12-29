use crate::operators::{ActionButton, FormId, StateTags};
use arrayvec::ArrayVec;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::api::{
    BuffTarget, CueConditionKind, DerivedPolicyEntry, InstructionActionKind, ProgramInstruction,
    ResolvedRole, ScenarioMode, SectionKind, TargetInput, TierKey,
};
use crate::build::domain::UltimateChargeProfile;
use crate::engine::observers::NoopSink;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{ComboPrecedence, SquadSlotStatic};
use crate::operators::{BlockDisposition, BuffStat, MoveFlags, MoveList, UnlockEvent};

use super::rollout::{RolloutScratch, calibrate_squad_potential, rollout_burst_completion};
use super::state::{
    ActionSpace, BeamCtx, BeamProbeScratch, BurstBeamNode, CompletedTrajectory, RawActionStep,
    RolloutCtx, SlotChargeEnvelope, allows_burst_ultimate, append_sustained_controller_closure,
    cast_edge, charge_borrow_cost_damage, compute_charge_profile_bucket, copy_stepper,
    enumerate_legal_edges, has_unclosed_energy_locked_followup, impact_states,
    make_program_instruction, preferred_controller_switch_targets, preferred_steps_bonus,
    prune_pareto_trajectories, pure_support_wastes_link, should_defer_support_derived_ult,
    squad_opening_setup_priorities, squad_supports_plunge, sustained_controller_closed,
    used_in_burst,
};

#[derive(Clone, Copy, Debug)]
struct DomEntry {
    elapsed_ms: u64,
    total_damage: f64,
    energy_milli: [i32; 4],
    peak_req_eff_x100: [u16; 4],
    buff_area: f32,
    combo_precedence: ComboPrecedence,
}

impl DomEntry {
    fn new(st: &SimStepper<'_>) -> Self {
        let mut energy_milli = [0; 4];
        let mut peak_req_eff_x100 = [0; 4];
        for i in 0..st.squad().len() {
            energy_milli[i] = st.world.effective_energy_milli(i) as i32;
            peak_req_eff_x100[i] = (st.world.slot_peak_required_eff(i) * 100.0).ceil() as u16;
        }
        Self {
            elapsed_ms: st.world.clock.elapsed_ms,
            total_damage: st.world.total_damage,
            energy_milli,
            peak_req_eff_x100,
            buff_area: short_window_team_buff_area(st) as f32,
            combo_precedence: st.world.combo_precedence,
        }
    }

    fn dominates(&self, other: &Self) -> bool {
        self.elapsed_ms <= other.elapsed_ms
            && self.total_damage >= other.total_damage
            && self.buff_area >= other.buff_area
            && self.combo_precedence.dominates(&other.combo_precedence)
            && (0..4).all(|i| {
                self.energy_milli[i] >= other.energy_milli[i]
                    && self.peak_req_eff_x100[i] <= other.peak_req_eff_x100[i]
            })
    }
}

type DominanceTable = FxHashMap<u64, ArrayVec<DomEntry, 3>>;

fn dominated(table: &mut DominanceTable, key: u64, entry: DomEntry) -> bool {
    let bucket = table.entry(key).or_default();
    if bucket.iter().any(|old| old.dominates(&entry)) {
        return true;
    }
    bucket.retain(|old| !entry.dominates(old));
    if bucket.is_full() {
        bucket.remove(0);
    }
    bucket.push(entry);
    false
}

fn canonical_state_hash(st: &SimStepper<'_>, space: ActionSpace) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    let w = &st.world;
    let now = w.clock.combat_ms;
    let remain = |end: u64| end.saturating_sub(now).div_ceil(250);
    (
        now / 250,
        w.current_controller_slot(),
        w.sp_milli / 20_000,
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
        (f.owner_slot, f.key, remain(f.expires_combat_ms)).hash(&mut h);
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
    for b in &w.buffs {
        if b.duration_combat_ms <= 15_000 && b.expires_combat_ms > now {
            (
                b.owner_slot,
                b.key,
                b.stacks,
                b.value.to_bits(),
                remain(b.expires_combat_ms),
            )
                .hash(&mut h);
        }
    }
    for (i, s) in w.active_slots().iter().enumerate() {
        (
            st.state_tags(i),
            w.combo_cd_remain_ms(i) / 250,
            remain(s.ult_cd_until_ms),
            remain(s.actor_busy_until_ms),
            remain(s.energy_lock_until_ms),
            s.stats.ult_casts,
            s.combo_hit_pending,
            w.active_prompt_for_slot(i as u8)
                .map(|p| p.remain_combat_ms / 250),
        )
            .hash(&mut h);
        st.squad()[i]
            .kit
            .state_dedup_hash(&s.local_state, now, &mut h);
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
    }
    st.controller_chain_progress().hash(&mut h);
    st.pending_active_cue_offsets_ms(super::state::MAX_INFLIGHT_PROBE_MS)
        .hash(&mut h);
    h.finish()
}

fn short_window_team_buff_area(stepper: &SimStepper<'_>) -> f64 {
    let now_ms = stepper.world.clock.combat_ms;
    let mut area = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms > now_ms
            && b.duration_combat_ms > 0
            && b.duration_combat_ms <= 8_000
            && matches!(
                b.target,
                BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
            )
            && matches!(
                b.stat,
                BuffStat::Amp | BuffStat::Vuln | BuffStat::IgnoreRes | BuffStat::BurstTaken
            )
        {
            area += b.value.abs() * ((b.expires_combat_ms - now_ms) as f64 / 1000.0);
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
    let mut has_allowed_primary = false;
    for (idx, s) in squad.iter().enumerate().take(n_slots) {
        if (ctx.allowed_ult_mask & (1u8 << idx)) != 0 && s.role == ResolvedRole::PrimaryCore {
            has_allowed_primary = true;
            if world.active_slots()[idx].stats.ult_casts > 0 {
                return true;
            }
        }
    }
    !has_allowed_primary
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
    let ult_cnt = sim
        .world
        .active_slots()
        .iter()
        .filter(|s| s.stats.ult_casts > 0)
        .count() as u8;
    // Standard buttons recur as cooldowns expire. Partition on unlocked kit
    // forms and on the forms actually spent along this trajectory.
    let mut reachable = ActionSpace::at(sim, &mut MoveList::default()).reachable_forms_mask;
    for slot in 0..n_slots as u8 {
        let base = FormId::DERIVED_0.mask_bit(slot) - FormId::BATTLE.mask_bit(slot);
        reachable &= !base;
    }
    out.push(CompletedTrajectory {
        form_signature: traj_steps
            .iter()
            .filter_map(|s| s.form_id.map(|f| f.mask_bit(s.slot_idx)))
            .fold(reachable, |a, b| a | b),
        peak_requirements: req_effs,
        steps: traj_steps,
        eval_score,
        charge_profile_bucket: bucket,
        ult_cast_count: ult_cnt,
    });
}

fn record_burst_terminal<'a>(
    ctx: &RolloutCtx<'_>,
    st: &SimStepper<'a>,
    steps: &[RawActionStep],
    out: &mut Vec<CompletedTrajectory>,
    scratch: &mut Option<SimStepper<'a>>,
) {
    let squad = st.squad();
    if !primary_ult_requirement_met(ctx, squad, &st.world) {
        return;
    }
    let term = copy_stepper(scratch, st);
    let mut closed_steps = steps.to_vec();
    if ctx.beam.scenario == ScenarioMode::Sustained {
        let mut mscratch = MoveList::default();
        if has_unclosed_energy_locked_followup(st, &mut mscratch) {
            return;
        }
        if !append_sustained_controller_closure(
            term,
            closed_steps.len(),
            |s| closed_steps.push(s),
            &mut mscratch,
        ) {
            return;
        }
    }
    term.finish_in_place(&mut NoopSink);
    if !term.any_blocked
        && !term.world.combo_precedence.has_conflict()
        && (ctx.beam.scenario != ScenarioMode::Sustained
            || sustained_controller_closed(&term.world))
    {
        let score = score_burst_sim(ctx, st, &closed_steps, term);
        push_finished_trajectory(ctx, closed_steps, term, score, out);
    }
}

fn record_burst_rollout(
    ctx: &RolloutCtx<'_>,
    full_steps: Vec<RawActionStep>,
    sim: &SimStepper<'_>,
    mut score: (f64, [f64; 4]),
    out: &mut Vec<CompletedTrajectory>,
) {
    if sim.any_blocked
        || sim.world.combo_precedence.has_conflict()
        || !primary_ult_requirement_met(ctx, sim.squad(), &sim.world)
        || (ctx.beam.scenario == ScenarioMode::Sustained
            && !sustained_controller_closed(&sim.world))
    {
        return;
    }
    if ctx.beam.scenario == ScenarioMode::Sustained {
        let mut mscratch = MoveList::default();
        if has_unclosed_energy_locked_followup(sim, &mut mscratch) {
            score.0 *= 0.65;
        }
    }
    push_finished_trajectory(ctx, full_steps, sim, score, out);
}

#[derive(Default)]
struct BurstScratch<'a> {
    dominance: DominanceTable,
    rollout: RolloutScratch<'a>,
    probe: BeamProbeScratch<'a>,
    candidates: Vec<RawActionStep>,
    sim_steps: usize,
}

fn collect_burst_candidates<'a>(
    ctx: &RolloutCtx<'_>,
    node: &BurstBeamNode<'a>,
    plunge: bool,
    scratch: &mut BurstScratch<'a>,
) {
    let st = &node.stepper;
    let w = &st.world;
    let impacts = impact_states(st, &mut scratch.probe.impacts);
    let edges = &mut scratch.candidates;
    edges.clear();
    let prev = node.steps.last();
    let settled = ctx.beam.scenario == ScenarioMode::Sustained
        && !needs_completion(st, ctx, node.space)
        && node.steps.iter().any(RawActionStep::is_base_ult);
    if let Some(step) = super::state::find_immediate_precise_followup(
        st,
        impacts,
        prev,
        SectionKind::BurstPayoff,
        &ctx.beam.policy_map,
        &mut scratch.probe.moves,
        &mut scratch.probe.probe_list,
    ) {
        edges.push(step);
        return;
    }
    // Always offer the exact next decision, including its wait target.
    if let Some(first) = node.pv_tail.first() {
        edges.push(first.clone());
    }
    for i in 0..st.squad().len() {
        enumerate_legal_edges(
            st,
            i,
            plunge,
            impacts,
            &mut scratch.probe.moves,
            &mut scratch.probe.probe_list,
        );
        for mv in scratch.probe.moves.iter() {
            let Some(step) = cast_edge(st, i, mv, SectionKind::BurstPayoff, &ctx.beam.policy_map)
            else {
                continue;
            };
            if step
                .once_policy
                .is_some_and(|key| used_in_burst(&node.steps, key))
                || edges.first().is_some_and(|a| a.same_move(&step))
            {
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
            if step.preferred_policy.is_none()
                && pure_support_wastes_link(st.squad(), i, w.link_stacks, mv.form)
            {
                continue;
            }
            if mv.form == FormId::ULTIMATE {
                if ctx.allowed_ult_mask & (1 << i) == 0
                    || (ctx.beam.scenario == ScenarioMode::Sustained
                        && w.active_slots()[i].stats.ult_casts > 0
                        && !allows_burst_ultimate(st, i, &ctx.beam.ult_profiles[i]))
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
            if mv.button == ActionButton::Battle {
                if settled && mv.form == FormId::BATTLE && step.preferred_policy.is_none() {
                    continue;
                }
                if w.has_plunge_field()
                    && plunge
                    && mv.form == FormId::BATTLE
                    && i64::from(mv.sp_cost_milli) > w.sp_milli
                {
                    continue;
                }
                if let BlockDisposition::Waitable(UnlockEvent::SpMilli(cost)) = mv.disposition()
                    && i64::from(cost) - w.sp_milli > 55_000
                    && mv.form == FormId::BATTLE
                    && ctx.beam.scenario == ScenarioMode::Sustained
                    && w.active_stance_until_ms(i, st.squad()).is_none()
                {
                    continue;
                }
                if mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL) && st.has_pending_active_cues()
                {
                    edges.push(RawActionStep {
                        cue: CueConditionKind::Immediate,
                        ..step.clone()
                    });
                }
            }
            if mv.precise_subwindow_ms.is_some() {
                edges.insert(0, step);
            } else {
                edges.push(step);
            }
        }
    }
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
        if !edges.iter().any(|a| a.same_move(&switch)) {
            edges.push(switch);
        }
    }
}

fn needs_completion(st: &SimStepper<'_>, ctx: &RolloutCtx<'_>, space: ActionSpace) -> bool {
    let w = &st.world;
    if let Some(h) = st.horizon_combat_ms() {
        return w.clock.combat_ms < h;
    }
    if !w.target.damage_pools.is_empty() || w.has_any_active_field() || !space.tags.is_empty() {
        return true;
    }
    st.squad().iter().enumerate().any(|(i, s)| {
        let sw = &w.active_slots()[i];
        (s.role != ResolvedRole::PureSupport
            && (ctx.allowed_ult_mask & (1 << i)) != 0
            && sw.stats.ult_casts == 0
            && (w.effective_energy_milli(i) >= sw.ult_cost_milli || st.has_pending_active_cues()))
            || w.active_stance_until_ms(i, st.squad()).is_some()
            || sw.energy_lock_until_ms > w.clock.combat_ms
    })
}

// Optimistic estimate: value every remaining core cast at its full calibrated
// damage, credit unspent SP, pending impacts and open windows without charging
// additional animation time. Compare in the same units as terminal scores.
fn optimistic_score(st: &SimStepper<'_>, ctx: &RolloutCtx<'_>, remaining: usize) -> f64 {
    let w = &st.world;
    let mut extra = 0.0;
    for (i, sw) in w.active_slots().iter().enumerate() {
        if ctx.allowed_ult_mask & (1 << i) != 0 && sw.stats.ult_casts == 0 {
            extra += ctx.beam.calib.slot_ult_value[i];
        }
    }
    let pool: f64 = w
        .target
        .damage_pools
        .iter()
        .map(|p| p.accumulated * p.rate)
        .sum();
    let open = st.has_pending_active_cues()
        || w.has_any_active_field()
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
    node.rollout_score = if roll.any_blocked { 0.0 } else { score.0 };
    node.terminal_dmg = roll.world.total_damage;
    node.pv_tail = tail.to_vec();
    record_burst_rollout(ctx, full, roll, score, completed);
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
    let mut screened = Vec::new();
    let mut scored = Vec::new();
    let best = completed.iter().map(|c| c.eval_score).fold(0.0, f64::max);
    for parent in beam {
        if scratch.sim_steps + scratch.rollout.sim_steps >= budget {
            break;
        }
        let st = &parent.stepper;
        if depth >= 4
            && parent.pv_tail.is_empty()
            && !parent.delta.has_unlock()
            && !needs_completion(st, ctx, parent.space)
        {
            continue;
        }
        if !parent.delta.has_unlock()
            && optimistic_score(st, ctx, ctx.max_burst_steps - depth) < 0.98 * best
        {
            continue;
        }
        collect_burst_candidates(ctx, parent, plunge, scratch);
        for mut step in scratch.candidates.drain(..) {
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
            step.press_combat_ms = child.world.clock.combat_ms;
            child.flush_now();
            let mut space = ActionSpace::at(child, &mut scratch.probe.moves);
            let key = canonical_state_hash(child, space);
            let entry = DomEntry::new(child);
            if dominated(&mut scratch.dominance, key, entry) {
                continue;
            }
            let inherited = parent.pv_tail.first().is_some_and(|a| a.same_move(&step));
            let mut partial = entry.total_damage;
            if let Some(&at) = child
                .pending_active_cue_offsets_ms(super::state::MAX_INFLIGHT_PROBE_MS)
                .last()
            {
                let impact = copy_stepper(&mut scratch.probe.preview, child);
                impact.advance_by_combat_ms(at);
                let after = ActionSpace::at(impact, &mut scratch.probe.moves);
                space.reachable_forms_mask |= after.reachable_forms_mask;
                space.tags |= after.tags;
                partial = impact.world.total_damage;
            }
            let delta = space.unlocked_since(parent.space);
            let mut steps = parent.steps.clone();
            steps.push(step);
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
                let value = partial
                    + ctx.beam.calib.ref_dps
                        * (f64::from(entry.buff_area) - entry.elapsed_ms as f64 / 1000.0)
                    + preferred_steps_bonus(&next.steps, ctx.beam.calib.ref_dps);
                screened.push((value, next));
            }
        }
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
        evaluate_rollout(&mut node, ctx, plunge, &mut scratch.rollout, completed);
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
        record_burst_terminal(
            ctx,
            &node.stepper,
            &node.steps,
            completed,
            &mut scratch.probe.preview,
        );
    }
    selected
}

pub(super) fn run_rollout_burst_beam<'a>(
    mut entry_stepper: SimStepper<'a>,
    prefix_steps: Vec<RawActionStep>,
    ctx: &RolloutCtx<'_>,
) -> Vec<CompletedTrajectory> {
    let mut scratch = BurstScratch::default();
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
    evaluate_rollout(&mut root, ctx, plunge, &mut scratch.rollout, &mut completed);
    record_burst_terminal(
        ctx,
        &root.stepper,
        &root.steps,
        &mut completed,
        &mut scratch.probe.preview,
    );
    // Equipped stance rotations and bounded scenarios need enough steps to
    // evaluate repeated attacks through the end of the damage window.
    let equipped_stance = ctx
        .beam
        .envelopes
        .iter()
        .all(|env| env.max_eff == env.free_0chg_eff)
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
        beam = expand_burst_layer(
            ctx,
            &beam,
            depth,
            plunge,
            &mut scratch,
            &mut completed,
            budget,
        );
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
    let policy_map = super::tier_policy_map(input.squad, input.derived_policies, input.tier);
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
    use super::{DomEntry, DominanceTable, dominated};

    #[test]
    fn dominance_compares_each_slots_energy_and_charge_requirement() {
        let earlier = DomEntry {
            elapsed_ms: 2000,
            total_damage: 800.0,
            energy_milli: [5000, 5000, 0, 0],
            peak_req_eff_x100: [120, 100, 100, 100],
            buff_area: 0.5,
            combo_precedence: super::ComboPrecedence::default(),
        };
        let mut table = DominanceTable::default();
        assert!(!dominated(&mut table, 1, earlier));
        let later = DomEntry {
            elapsed_ms: 2100,
            total_damage: 790.0,
            ..earlier
        };
        assert!(dominated(&mut table, 1, later));
        assert!(!dominated(
            &mut table,
            1,
            DomEntry {
                energy_milli: [4000, 6000, 0, 0],
                ..later
            }
        ));
        assert!(!dominated(
            &mut table,
            1,
            DomEntry {
                peak_req_eff_x100: [110, 110, 100, 100],
                ..later
            }
        ));
    }
}
