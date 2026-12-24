use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, HoldKind,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind,
    TargetInput, TierKey,
};
pub use crate::combat::build::domain::SlotChargeEnvelope;
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::{NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic};
use crate::combat::operators::{MoveBlock, MoveDescriptor, MoveList, MoveTacticalRole, StartView};
use crate::combat::plan::ultimate_can_cycle_in_charge_loop;

pub(in crate::combat::plan) const BURST_LEAD_IN_MIN_PRIMARY_PROGRESS: f64 = 0.45;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SynthesizedProgram {
    pub eval_score: f64,
    pub program: Vec<ProgramInstruction>,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub has_zero_sp_cancel: bool,
    pub preferred_count: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SquadPotentialCalibration {
    pub ref_dps: f64,
    pub burst_total_dmg: f64,
    pub slot_ult_value: [f64; 4],
    pub sp_unit_value_per_milli: f64,
}

#[derive(Clone)]
pub(super) struct RawActionStep {
    pub slot_idx: u8,
    pub action: InstructionActionKind,
    pub form_id: Option<&'static str>,
    pub cue: CueConditionKind,
    pub cue_value: u8,
    pub hold_kind: Option<HoldKind>,
    pub hold_ms: Option<u32>,
    pub press_combat_ms: u64,
    pub section: SectionKind,
    pub once_policy: Option<&'static str>,
    pub template_round: u8,
    pub preferred_policy: Option<&'static str>,
}

#[derive(Clone)]
pub(super) struct BurstBeamNode<'a> {
    pub stepper: SimStepper<'a>,
    pub steps: Vec<RawActionStep>,
    pub rollout_score: f64,
    pub terminal_dmg: f64,
    pub last_zero_sp_ms: [u64; 4],
    pub ally_takeover_combo_mask: u8,
}

#[derive(Clone)]
pub(super) struct CompletedTrajectory {
    pub steps: Vec<RawActionStep>,
    pub eval_score: f64,
    pub charge_profile_bucket: u16,
    pub ult_cast_count: u8,
}

#[derive(Clone)]
pub(super) struct ChargeBeamNode<'a> {
    pub stepper: SimStepper<'a>,
    pub steps: Vec<RawActionStep>,
    pub potential_score: f64,
    pub progress_bucket: u8,
    pub low_charge_viable: bool,
    pub participation_score: u8,
    pub combo_active_count: u8,
    pub last_zero_sp_ms: [u64; 4],
}

pub(super) struct BeamCtx<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub tier: TierKey,
    pub envelopes: &'a [SlotChargeEnvelope; 4],
    pub calib: SquadPotentialCalibration,
    pub policy_map: FxHashMap<&'a str, DerivedMovePolicyMode>,
    pub opening_priorities: [Option<u8>; 4],
    pub include_plunge: bool,
    pub zsp_forms: [&'static str; 4],
    pub n_slots: usize,
    pub full_mask: u8,
    pub core_mask: u8,
}

pub(super) struct RolloutCtx<'a> {
    pub scenario: ScenarioMode,
    pub tier: TierKey,
    pub beam_width: usize,
    pub max_burst_steps: usize,
    pub allowed_ult_mask: u8,
    pub envelopes: &'a [SlotChargeEnvelope; 4],
    pub calib: &'a SquadPotentialCalibration,
    pub policy_map: &'a FxHashMap<&'a str, DerivedMovePolicyMode>,
}

pub(super) struct EasyTierCtx<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub envelopes: &'a [SlotChargeEnvelope; 4],
    pub calib: &'a SquadPotentialCalibration,
    pub policy_map: &'a FxHashMap<&'a str, DerivedMovePolicyMode>,
    pub include_plunge: bool,
    pub n_slots: usize,
    pub max_effs: [f64; 4],
}

pub(super) fn make_program_instruction(
    squad: &[SquadSlotStatic],
    raw: &RawActionStep,
    loop_round: u8,
) -> ProgramInstruction {
    let s = &squad[raw.slot_idx as usize];
    ProgramInstruction {
        slot: s.slot,
        operator_id: s.operator_id.to_string(),
        action: raw.action,
        form_id: raw.form_id.map(str::to_string),
        cue: raw.cue,
        cue_value: raw.cue_value,
        hold_kind: raw.hold_kind,
        hold_ms: raw.hold_ms,
        section: raw.section,
        loop_round,
    }
}

impl RawActionStep {
    pub(super) fn request(
        &self,
        squad: &[SquadSlotStatic],
    ) -> crate::combat::engine::scheduler::StepRequest<'static> {
        let slot = &squad[self.slot_idx as usize];
        crate::combat::engine::scheduler::StepRequest {
            slot: slot.slot,
            operator_id: slot.operator_id,
            action: self.action,
            form_id: self.form_id,
            cue: self.cue,
            cue_value: self.cue_value,
            hold_kind: self.hold_kind,
            hold_ms: self.hold_ms,
        }
    }
}

pub(super) fn build_policy_map(
    entries: &[DerivedPolicyEntry],
) -> FxHashMap<&str, DerivedMovePolicyMode> {
    let mut map = FxHashMap::default();
    for e in entries {
        map.insert(e.key.as_str(), e.mode);
    }
    map
}

pub(super) fn squad_zero_sp_cancel_forms(squad: &[SquadSlotStatic]) -> [&'static str; 4] {
    let mut forms = [""; 4];
    if squad.is_empty() {
        return forms;
    }
    let dummy_target = TargetInput {
        enemy_id: String::new(),
        level: 90,
        def: 100.0,
        poise: 280.0,
        res: Default::default(),
        target_count: 1,
        conditions: Default::default(),
    };
    let st = SimStepper::new(squad, &dummy_target, ScenarioMode::Sustained, None, 0);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for (slot_idx, form_slot) in forms.iter_mut().enumerate().take(squad.len().min(4)) {
        st.describe_slot_moves(slot_idx, false, &mut scratch);
        if let Some(mv) = scratch.items.iter().find(|m| {
            m.action == InstructionActionKind::Battle
                && m.sp_cost_milli == 0
                && m.ergonomics_cost >= 18
        }) {
            *form_slot = mv.form_id;
        }
    }
    forms
}

pub fn squad_has_zero_sp_cancel_toggle(squad: &[SquadSlotStatic]) -> bool {
    squad_zero_sp_cancel_forms(squad)
        .iter()
        .any(|f| !f.is_empty())
}

pub(super) fn squad_supports_plunge(
    squad: &[SquadSlotStatic],
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    if policy_map
        .iter()
        .any(|(k, &m)| m == DerivedMovePolicyMode::Forbid && k.ends_with("plunge"))
    {
        return false;
    }
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for (idx, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(idx as u8, slot0_elem);
        scratch.items.clear();
        s.kit.describe_moves(&st, view, &mut scratch);
        if scratch
            .items
            .iter()
            .any(|m| m.tactical_role == MoveTacticalRole::PlungeEnabler)
        {
            return true;
        }
    }
    false
}

pub(super) fn any_primary_core_ready(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    envelopes: &[SlotChargeEnvelope; 4],
) -> bool {
    let n = squad.len().min(4);
    let mut has_primary = false;
    for i in 0..n {
        if squad[i].role == ResolvedRole::PrimaryCore {
            has_primary = true;
            if current_open_interval_req_eff(stepper, i) <= envelopes[i].max_eff {
                return true;
            }
        }
    }
    if has_primary {
        false
    } else {
        current_open_interval_req_eff(stepper, 0) <= envelopes[0].max_eff
    }
}

pub(in crate::combat::plan) fn primary_core_max_progress(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    envelopes: &[SlotChargeEnvelope; 4],
) -> f64 {
    let progress = |i: usize| {
        let sw = &stepper.world.active_slots()[i];
        let energy = sw.spend_acc.start_milli
            + sw.spend_acc.flat_milli
            + (sw.spend_acc.total_base_milli() as f64 * envelopes[i].max_eff).round() as i64;
        (energy as f64 / sw.ult_cost_milli.max(1) as f64).clamp(0.0, 1.0)
    };
    squad
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.role == ResolvedRole::PrimaryCore)
        .map(|(i, _)| progress(i))
        .reduce(f64::max)
        .unwrap_or_else(|| progress(0))
}

pub(super) fn allows_burst_ultimate(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    mv: &MoveDescriptor,
) -> bool {
    let slot = &stepper.squad()[slot_idx];
    stepper.scenario() != ScenarioMode::Sustained
        || slot.role == ResolvedRole::PrimaryCore
        || stepper.world.active_slots()[slot_idx].stats.ult_casts == 0
        || ultimate_can_cycle_in_charge_loop(slot, mv)
}

pub(super) fn squad_opening_setup_priorities(squad: &[SquadSlotStatic]) -> [Option<u8>; 4] {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut out = [None; 4];
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for (idx, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(idx as u8, slot0_elem);
        scratch.items.clear();
        s.kit.describe_moves(&st, view, &mut scratch);
        out[idx] = scratch.items.iter().find_map(|m| match m.tactical_role {
            MoveTacticalRole::OpeningSetup { priority, .. } => Some(priority),
            _ => None,
        });
    }
    out
}

pub(super) fn missing_opening_setup_with_priority(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    pred: impl Fn(u8) -> bool,
) -> Option<(usize, InstructionActionKind, &'static str)> {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    let mut best: Option<(u8, usize, InstructionActionKind, &'static str)> = None;
    for (idx, _s) in squad.iter().enumerate().take(4) {
        stepper.describe_slot_moves(idx, false, &mut scratch);
        for mv in &scratch.items {
            let MoveTacticalRole::OpeningSetup { priority, active } = mv.tactical_role else {
                continue;
            };
            if active || !pred(priority) {
                continue;
            }
            let ready = if priority == 1 {
                mv.block.is_none()
                    && stepper
                        .world
                        .slot(idx)
                        .is_none_or(|sw| sw.actor_busy_until_ms <= now)
            } else {
                mv.block.is_none() || matches!(mv.block, Some(MoveBlock::InsufficientSp { .. }))
            };
            if ready && best.is_none_or(|(bp, _, _, _)| priority < bp) {
                best = Some((priority, idx, mv.action, mv.form_id));
            }
        }
    }
    best.map(|(_, idx, action, form_id)| (idx, action, form_id))
}

pub(super) fn once_policy(
    mv: &MoveDescriptor,
    policies: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> Option<&'static str> {
    mv.policy_start()
        .filter(|key| policies.get(key) == Some(&DerivedMovePolicyMode::OncePerRound))
}

pub(super) fn used_in_burst(steps: &[RawActionStep], key: &'static str) -> bool {
    steps
        .iter()
        .rev()
        .take_while(|s| s.section == SectionKind::BurstPayoff)
        .any(|s| s.once_policy == Some(key))
}

pub(super) fn count_active_opening_setups_without_pool(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
) -> usize {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    let mut count = 0usize;
    for (idx, s) in squad.iter().enumerate().take(4) {
        let has_pool = stepper
            .world
            .target
            .damage_pools
            .iter()
            .any(|p| p.owner_slot == s.slot && p.expires_combat_ms > now);
        if has_pool {
            continue;
        }
        stepper.describe_slot_moves(idx, false, &mut scratch);
        if scratch.items.iter().any(|m| {
            matches!(
                m.tactical_role,
                MoveTacticalRole::OpeningSetup { active: true, .. }
            )
        }) {
            count += 1;
        }
    }
    count
}

pub(super) fn estimate_controller_sp_per_sec(squad: &[SquadSlotStatic], ctrl_slot: u8) -> f64 {
    let idx = (ctrl_slot as usize).min(squad.len().saturating_sub(1));
    let Some(s) = squad.get(idx) else {
        return (NATURAL_SP_PER_COMBAT_MS * 1000) as f64;
    };
    let st = s.kit.initial_state(StartView { hot_start: false });
    let chain = s.kit.attack_chain_spec(&st, 0);
    let n = chain.stage_count.clamp(1, 6) as usize;
    let dur_ms: u32 = chain.stages[..n].iter().map(|x| x.duration_combat_ms).sum();
    let sp_milli: i64 = chain.stages[..n].iter().map(|x| x.sp_gain_milli).sum();
    let chain_rate = (sp_milli as f64) / ((dur_ms.max(1000) as f64) / 1000.0);
    ((NATURAL_SP_PER_COMBAT_MS * 1000) as f64) + chain_rate
}

pub(super) fn charge_borrow_cost_damage(
    squad: &[SquadSlotStatic],
    envelopes: &[SlotChargeEnvelope; 4],
    req_effs: &[f64; 4],
    total_ref_damage: f64,
) -> f64 {
    let mut frac_loss = 0.0;
    for i in 0..squad.len().min(4) {
        let env = envelopes[i];
        let req = req_effs[i];
        if req <= env.free_0chg_eff + 1e-4 {
            continue;
        }
        let mild_ceil = env.max_3pc_eff.max(env.free_0chg_eff);
        let mild_part = (req.min(mild_ceil) - env.free_0chg_eff).max(0.0);
        let steep_part = (req - mild_ceil).max(0.0);
        frac_loss += mild_part * env.mild_slope + steep_part * env.steep_slope;
    }
    total_ref_damage * frac_loss.min(0.85)
}

pub(super) fn current_virtual_req_effs(stepper: &SimStepper<'_>) -> [f64; 4] {
    let mut out = [1.0; 4];
    for (i, slot_req) in out
        .iter_mut()
        .enumerate()
        .take(stepper.squad().len().min(4))
    {
        *slot_req = stepper.world.slot_peak_required_eff(i);
    }
    out
}

pub(super) fn current_open_interval_req_eff(stepper: &SimStepper<'_>, slot_idx: usize) -> f64 {
    let Some(sw) = stepper.world.slot(slot_idx) else {
        return 9.99;
    };
    let needed = (sw.ult_cost_milli - sw.spend_acc.start_milli - sw.spend_acc.flat_milli).max(0);
    let base = sw.spend_acc.total_base_milli();
    if needed == 0 {
        1.0
    } else if base > 0 {
        ((needed as f64) / (base as f64)).max(1.0)
    } else {
        9.99
    }
}

#[inline]
pub(super) fn preferred_steps_bonus(steps: &[RawActionStep], ref_dps: f64) -> f64 {
    let cnt = steps
        .iter()
        .filter(|s| s.preferred_policy.is_some())
        .count()
        .min(3);
    (cnt as f64) * (ref_dps * 2.4)
}

/// Upgrades `move_scratch` in-place with moves unlocked once in-flight skill cues land (+380ms / +950ms).
pub(super) fn merge_probed_inflight_moves(
    slot_idx: usize,
    include_plunge: bool,
    move_scratch: &mut MoveList,
    probes: Option<[&SimStepper<'_>; 2]>,
    probe_list: &mut MoveList,
) {
    let is_hard_locked = |b: Option<MoveBlock>| {
        b.is_some_and(|blk| {
            blk.is_prerequisite()
                || matches!(
                    blk,
                    MoveBlock::MissingComboPrompt {
                        unlock_by_final_strikes: 0,
                        ..
                    }
                )
        })
    };
    for pr in probes.into_iter().flatten() {
        pr.describe_slot_moves(slot_idx, include_plunge, probe_list);
        for pm in &probe_list.items {
            if is_hard_locked(pm.block) {
                continue;
            }
            if let Some(existing) = move_scratch
                .items
                .iter_mut()
                .find(|m| m.action == pm.action && m.form_id == pm.form_id)
            {
                if is_hard_locked(existing.block) {
                    existing.block = pm.block;
                }
            } else {
                move_scratch.items.push(*pm);
            }
        }
    }
}

pub(super) fn make_inflight_probes<'s, 'a>(
    cur_st: &SimStepper<'a>,
    scratch: &'s mut [Option<SimStepper<'a>>; 2],
) -> Option<[&'s SimStepper<'a>; 2]> {
    if !cur_st.has_pending_active_cues() {
        return None;
    }
    let [first, second] = scratch;
    let first = copy_stepper(first, cur_st);
    first.advance_by_combat_ms(380);
    let second = copy_stepper(second, first);
    second.advance_by_combat_ms(570);
    Some([first, second])
}

pub(super) fn copy_stepper<'s, 'a>(
    scratch: &'s mut Option<SimStepper<'a>>,
    source: &SimStepper<'a>,
) -> &'s mut SimStepper<'a> {
    match scratch {
        Some(stepper) => {
            stepper.clone_from(source);
            stepper
        }
        None => scratch.insert(source.clone()),
    }
}

pub(super) fn compute_charge_profile_bucket(
    req_effs: &[f64; 4],
    envelopes: &[SlotChargeEnvelope; 4],
    n_slots: usize,
) -> u16 {
    let mut code = 0u16;
    for i in 0..n_slots.min(4) {
        let r = req_effs[i];
        let tier = if r <= 1.005 {
            0u16
        } else if r <= 1.22 {
            1u16
        } else if r <= envelopes[i].max_3pc_eff + 0.01 {
            2u16
        } else {
            3u16
        };
        code |= tier << (i * 2);
    }
    code
}

/// Retains top overall trajectories, the top winner of each distinct Ult synchronization count
/// (`1 Ult`, `2 Ults`, `3 Ults`, `4 Ults`), AND the top winner of each charge-requirement profile!
pub(super) fn prune_pareto_trajectories(
    mut list: Vec<CompletedTrajectory>,
    cap: usize,
    zsp_forms: &[&'static str; 4],
) -> Vec<CompletedTrajectory> {
    if list.is_empty() {
        return list;
    }
    list.sort_by(|a, b| {
        b.eval_score
            .total_cmp(&a.eval_score)
            .then_with(|| a.steps.len().cmp(&b.steps.len()))
    });

    let is_clean_no_cancel = |t: &CompletedTrajectory| {
        !t.steps.iter().any(|s| {
            let zf = zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf)
        })
    };

    let mut best_by_ult_cnt: FxHashMap<u8, CompletedTrajectory> = FxHashMap::default();
    let mut best_clean_by_ult_cnt: FxHashMap<u8, CompletedTrajectory> = FxHashMap::default();
    let mut best_by_bucket: FxHashMap<(u8, u16), CompletedTrajectory> = FxHashMap::default();
    let mut out: Vec<CompletedTrajectory> = Vec::with_capacity(cap.min(list.len()));
    let mut clean_top: Vec<CompletedTrajectory> = Vec::with_capacity(2);

    for item in list {
        if out.len() < 3 {
            out.push(item.clone());
        }
        if is_clean_no_cancel(&item) {
            if clean_top.len() < 2 {
                clean_top.push(item.clone());
            }
            best_clean_by_ult_cnt
                .entry(item.ult_cast_count)
                .or_insert_with(|| item.clone());
        }
        best_by_ult_cnt
            .entry(item.ult_cast_count)
            .or_insert_with(|| item.clone());
        best_by_bucket
            .entry((item.ult_cast_count, item.charge_profile_bucket))
            .or_insert(item);
    }

    let push_if_new = |cand: CompletedTrajectory, out: &mut Vec<CompletedTrajectory>| {
        let dup = out.iter().any(|x| {
            x.steps.len() == cand.steps.len()
                && (x.eval_score - cand.eval_score).abs() < 1e-4
                && x.charge_profile_bucket == cand.charge_profile_bucket
                && x.ult_cast_count == cand.ult_cast_count
        });
        if !dup {
            out.push(cand);
        }
    };

    for ct in clean_top {
        if out.len() >= cap {
            break;
        }
        push_if_new(ct, &mut out);
    }

    // Always preserve the best trajectory (and best clean non-cancel trajectory for Standard!)
    // at EACH distinct Ult cast count (especially full-squad 3/4-Ult sync!)
    let mut ult_winners: Vec<CompletedTrajectory> = best_by_ult_cnt.into_values().collect();
    ult_winners.sort_by(|a, b| {
        b.ult_cast_count
            .cmp(&a.ult_cast_count)
            .then_with(|| b.eval_score.total_cmp(&a.eval_score))
    });
    for uw in ult_winners {
        if out.len() >= cap {
            break;
        }
        push_if_new(uw, &mut out);
    }
    let mut clean_ult_winners: Vec<CompletedTrajectory> =
        best_clean_by_ult_cnt.into_values().collect();
    clean_ult_winners.sort_by(|a, b| {
        b.ult_cast_count
            .cmp(&a.ult_cast_count)
            .then_with(|| b.eval_score.total_cmp(&a.eval_score))
    });
    for cuw in clean_ult_winners {
        if out.len() >= cap {
            break;
        }
        push_if_new(cuw, &mut out);
    }

    let mut bucket_winners: Vec<CompletedTrajectory> = best_by_bucket.into_values().collect();
    bucket_winners.sort_by(|a, b| b.eval_score.total_cmp(&a.eval_score));
    for bw in bucket_winners {
        if out.len() >= cap {
            break;
        }
        push_if_new(bw, &mut out);
    }
    out
}

/// Counts distinct slots that have cast Battle/Combo PLUS distinct slots that have fired
/// their free Combo (`0..=8`), so arming a deferred Combo via Battle (`+1`) and then
/// cashing out that Combo (`+2`) are each protected from short-horizon eviction.
#[inline]
pub(super) fn squad_participation_counts(stepper: &SimStepper<'_>) -> (u8, u8) {
    let mut active = 0u8;
    let mut combo = 0u8;
    for sw in stepper.world.active_slots() {
        if sw.stats.combo_casts > 0 {
            active += 1;
            combo += 1;
        } else if sw.stats.battle_casts > 0 {
            active += 1;
        }
    }
    (active + combo, combo)
}

pub(super) fn finalize_synthesized_programs(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    trajectories: Vec<CompletedTrajectory>,
    zsp_forms: &[&'static str; 4],
) -> Vec<SynthesizedProgram> {
    let mut out = Vec::with_capacity(trajectories.len().max(1));
    let mut seen_sigs = FxHashSet::default();

    for traj in trajectories {
        if traj.steps.is_empty() {
            continue;
        }
        let has_zsp_cancel = traj.steps.iter().any(|s| {
            let zf = zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf) && s.once_policy.is_none()
        });
        // Repeating one preferred action cannot satisfy a second policy.
        let preferred_count = traj
            .steps
            .iter()
            .filter_map(|s| s.preferred_policy)
            .collect::<FxHashSet<_>>()
            .len();
        let (prog, repeat_cnt, has_var) =
            format_raw_steps_into_program(squad, scenario, &traj.steps);
        if seen_sigs.insert(prog.clone()) {
            out.push(SynthesizedProgram {
                eval_score: traj.eval_score,
                program: prog,
                charge_repeat_count: repeat_cnt,
                has_tail_variation: has_var,
                has_zero_sp_cancel: has_zsp_cancel,
                preferred_count,
            });
        }
    }

    if out.is_empty() {
        let s0 = &squad[0];
        out.push(SynthesizedProgram {
            eval_score: 0.0,
            program: vec![ProgramInstruction {
                slot: s0.slot,
                operator_id: s0.operator_id.to_string(),
                action: if scenario == ScenarioMode::HotBurst {
                    InstructionActionKind::Ultimate
                } else {
                    InstructionActionKind::Battle
                },
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            }],
            charge_repeat_count: 0,
            has_tail_variation: false,
            has_zero_sp_cancel: false,
            preferred_count: 0,
        });
    }

    out
}

/// Keep template rounds and split free-form charge only at recurring moves.
fn charge_rounds(steps: &[RawActionStep], priorities: &[Option<u8>; 4]) -> Vec<u8> {
    if steps.is_empty() || steps.last().is_some_and(|s| s.template_round != 0) {
        return steps.iter().map(|s| s.template_round).collect();
    }
    let base = |s: &RawActionStep| s.action == InstructionActionKind::Battle && s.form_id.is_none();
    let prelude = steps
        .iter()
        .take_while(|s| base(s) && priorities[s.slot_idx as usize] == Some(1))
        .count();
    let body = &steps[prelude..];
    let mut rounds = vec![1; steps.len()];
    for len in 1..=body.len() / 2 {
        if body.len().is_multiple_of(len)
            && body[len..].iter().zip(body).all(|(a, b)| a.same_move(b))
        {
            for (i, round) in rounds[prelude..].iter_mut().enumerate() {
                *round = (i / len + 1) as u8;
            }
            return rounds;
        }
    }
    let mut base_casts = [0; 4];
    for step in body.iter().filter(|s| base(s)) {
        base_casts[step.slot_idx as usize] += 1;
    }
    if let Some(first) = body.iter().find(|s| {
        let slot = s.slot_idx as usize;
        let count = base_casts[slot];
        base(s) && count >= 2 && (count <= 4 || priorities[slot].is_some_and(|p| p >= 2))
    }) {
        let mut seen_anchor = false;
        let mut start = 0;
        let mut round = 1;
        for (i, s) in steps.iter().enumerate().skip(prelude) {
            if base(s) && s.slot_idx == first.slot_idx {
                if seen_anchor && i - start >= 2 && steps.len() - i >= 2 {
                    round += 1;
                    start = i;
                }
                seen_anchor = true;
            }
            rounds[i] = round;
        }
    }
    rounds
}

impl RawActionStep {
    fn same_move(&self, other: &Self) -> bool {
        self.slot_idx == other.slot_idx
            && self.action == other.action
            && self.form_id == other.form_id
            && self.cue == other.cue
            && self.cue_value == other.cue_value
            && self.hold_kind == other.hold_kind
            && self.hold_ms == other.hold_ms
    }
}

pub(super) fn charge_policies_allow(
    steps: &[RawActionStep],
    priorities: &[Option<u8>; 4],
    scenario: ScenarioMode,
) -> bool {
    if steps
        .iter()
        .filter(|s| s.once_policy.is_some())
        .nth(1)
        .is_none()
    {
        return true;
    }
    // An additional press can establish a repeated block. Check the same
    // partition that this prefix would receive if selected as a checkpoint.
    let rounds = if scenario == ScenarioMode::Sustained {
        charge_rounds(steps, priorities)
    } else {
        vec![1; steps.len()]
    };
    for (i, step) in steps.iter().enumerate() {
        if let Some(key) = step.once_policy
            && steps[..i]
                .iter()
                .zip(&rounds)
                .any(|(s, &r)| r == rounds[i] && s.once_policy == Some(key))
        {
            return false;
        }
    }
    true
}

fn format_raw_steps_into_program(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    steps: &[RawActionStep],
) -> (Vec<ProgramInstruction>, u8, bool) {
    let end = if scenario == ScenarioMode::HotBurst {
        0
    } else {
        steps.partition_point(|s| s.section == SectionKind::ChargeLoop)
    };
    let charge = &steps[..end];
    let rounds = if scenario == ScenarioMode::Sustained {
        charge_rounds(charge, &squad_opening_setup_priorities(squad))
    } else {
        vec![1; charge.len()]
    };
    let count = rounds.last().copied().unwrap_or(0);
    let first_len = rounds.partition_point(|&r| r == 1);
    let varied = count > 1
        && (first_len * count as usize != end
            || charge.iter().enumerate().any(|(i, a)| {
                usize::from(rounds[i]) != i / first_len + 1 || !a.same_move(&charge[i % first_len])
            }));
    let program = steps
        .iter()
        .zip(rounds.into_iter().chain(std::iter::repeat(0)))
        .map(|(s, r)| {
            let mut inst = make_program_instruction(squad, s, r);
            if scenario == ScenarioMode::HotBurst {
                inst.section = SectionKind::BurstPayoff;
            }
            inst
        })
        .collect();
    (program, count, varied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use InstructionActionKind::{Battle, Combo, Pickup, Plunge};

    fn charge_step(action: InstructionActionKind, slot_idx: u8) -> RawActionStep {
        RawActionStep {
            slot_idx,
            action,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            press_combat_ms: 0,
            section: SectionKind::ChargeLoop,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        }
    }

    #[test]
    fn noncyclic_eight_step_charge_prefix_stays_in_one_round() {
        let mut steps = [
            charge_step(Battle, 0),
            charge_step(Combo, 0),
            charge_step(Battle, 1),
            charge_step(Combo, 1),
            charge_step(Battle, 2),
            charge_step(Combo, 2),
            charge_step(Pickup, 1),
            charge_step(Plunge, 0),
        ];
        for (i, step) in steps.iter_mut().enumerate() {
            step.press_combat_ms = i as u64 * 1_400;
        }
        assert_eq!(charge_rounds(&steps, &[None; 4]), [1; 8]);

        // A recast alone at the end does not establish a second round.
        steps[7] = charge_step(Battle, 0);
        assert_eq!(charge_rounds(&steps, &[None; 4]), [1; 8]);
    }

    #[test]
    fn recurring_charge_anchor_starts_each_round_after_the_first() {
        let steps = [
            charge_step(Battle, 0),
            charge_step(Combo, 0),
            charge_step(Battle, 1),
            charge_step(Combo, 1),
            charge_step(Battle, 1),
            charge_step(Plunge, 0),
            charge_step(Battle, 1),
        ];
        assert_eq!(charge_rounds(&steps, &[None; 4]), [1, 1, 1, 1, 2, 2, 2]);
    }
}
