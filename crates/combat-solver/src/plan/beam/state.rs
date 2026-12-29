use crate::operators::{ActionButton, FormId};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, InstructionActionKind,
    ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind, TargetInput, TierKey,
};
pub use crate::build::domain::SlotChargeEnvelope;
use crate::build::domain::UltimateChargeProfile;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic};
use crate::operators::{
    BlockDisposition, MoveBlock, MoveFlags, MoveList, SimMove, StartView, StateTags, UnlockEvent,
};

pub(in crate::plan) const BURST_LEAD_IN_MIN_PRIMARY_PROGRESS: f64 = 0.50;
pub(in crate::plan) const MAX_INFLIGHT_PROBE_MS: u64 = 3_500;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SynthesizedProgram {
    pub eval_score: f64,
    pub program: Vec<ProgramInstruction>,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub peak_requirements: [f64; 4],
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
pub(in crate::plan) struct RawActionStep {
    pub slot_idx: u8,
    pub action: InstructionActionKind,
    pub form_id: Option<FormId>,
    pub cue: CueConditionKind,
    pub cue_value: u8,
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
    pub pv_tail: Vec<RawActionStep>,
    pub space: ActionSpace,
    pub delta: ActionSpace,
}

#[derive(Clone)]
pub(super) struct CompletedTrajectory {
    pub steps: Vec<RawActionStep>,
    pub eval_score: f64,
    pub charge_profile_bucket: u16,
    pub peak_requirements: [f64; 4],
    pub form_signature: u64,
    pub ult_cast_count: u8,
}

#[derive(Clone)]
pub(super) struct ChargeBeamNode<'a> {
    pub stepper: SimStepper<'a>,
    pub steps: Vec<RawActionStep>,
    pub potential_score: f64,
    pub link_waste_penalty: f64,
    pub progress_bucket: u8,
    pub low_charge_viable: bool,
    pub participation_score: u8,
    pub combo_active_count: u8,
    pub space: ActionSpace,
    pub delta: ActionSpace,
}

pub(super) struct BeamCtx<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub tier: TierKey,
    pub envelopes: &'a [SlotChargeEnvelope; 4],
    pub max_effs: [f64; 4],
    pub ult_profiles: [UltimateChargeProfile; 4],
    pub calib: SquadPotentialCalibration,
    pub policy_map: FxHashMap<&'a str, DerivedMovePolicyMode>,
    pub opening_priorities: [Option<u8>; 4],
    pub include_plunge: bool,
    pub n_slots: usize,
    pub full_mask: u8,
    pub core_mask: u8,
}

pub(super) struct RolloutCtx<'a> {
    pub beam: &'a BeamCtx<'a>,
    pub beam_width: usize,
    pub max_burst_steps: usize,
    pub allowed_ult_mask: u8,
    pub allow_inflight_combo_ult: bool,
}

pub(in crate::plan) fn make_program_instruction(
    squad: &[SquadSlotStatic],
    raw: &RawActionStep,
    loop_round: u8,
) -> ProgramInstruction {
    let s = &squad[raw.slot_idx as usize];
    ProgramInstruction {
        slot: s.slot,
        operator_id: s.operator_id.to_string(),
        action: raw.action,
        form_id: raw.form_id.map(|id| s.kit.form_key(id).to_owned()),
        cue: raw.cue,
        cue_value: raw.cue_value,
        hold_kind: None,
        hold_ms: None,
        section: raw.section,
        loop_round,
    }
}

impl RawActionStep {
    pub(super) fn is_base_ult(&self) -> bool {
        self.action == InstructionActionKind::Ultimate && self.form_id.is_none()
    }

    pub(super) fn request(&self) -> crate::engine::scheduler::StepRequest {
        crate::engine::scheduler::StepRequest {
            command: self.action.command(self.slot_idx, self.form_id, None, None),
            cue: self.cue,
            cue_value: self.cue_value,
        }
    }
}

pub(in crate::plan) fn build_policy_map(
    entries: &[DerivedPolicyEntry],
) -> FxHashMap<&str, DerivedMovePolicyMode> {
    let mut map = FxHashMap::default();
    for e in entries {
        map.insert(e.key.as_str(), e.mode);
    }
    map
}

pub(in crate::plan) fn squad_supports_plunge(
    ult_profiles: &[UltimateChargeProfile; 4],
    n_slots: usize,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    ult_profiles.iter().take(n_slots).any(|p| {
        p.plunge_field
            && p.plunge_policy_key
                .is_none_or(|key| policy_map.get(key) != Some(&DerivedMovePolicyMode::Forbid))
    })
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(in crate::plan) struct ActionSpace {
    pub reachable_forms_mask: u64,
    pub tags: StateTags,
}

impl ActionSpace {
    pub fn at(st: &SimStepper<'_>, moves: &mut MoveList) -> Self {
        let mut space = Self {
            tags: st.world.control_tags(),
            ..Self::default()
        };
        for slot in 0..st.squad().len() {
            space.tags |= st.state_tags(slot);
            st.describe_slot_moves(slot, st.world.has_plunge_field(), moves);
            for mv in moves.iter() {
                if matches!(
                    mv.disposition(),
                    BlockDisposition::Ready | BlockDisposition::Waitable(_)
                ) {
                    space.reachable_forms_mask |= mv.form.mask_bit(slot as u8);
                }
            }
        }
        space
    }

    pub fn unlocked_since(self, parent: Self) -> Self {
        Self {
            reachable_forms_mask: self.reachable_forms_mask & !parent.reachable_forms_mask,
            tags: self.tags - parent.tags,
        }
    }

    pub fn has_unlock(self) -> bool {
        self.reachable_forms_mask != 0 || !self.tags.is_empty()
    }
}

// The scheduler resolves OnReady at the first legal event, including the
// first precise frame. A final-strike count is relative to the current prefix.
pub(in crate::plan) fn cast_edge(
    st: &SimStepper<'_>,
    slot: usize,
    mv: &SimMove,
    section: SectionKind,
    policies: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> Option<RawActionStep> {
    let (cue, cue_value) = match mv.disposition() {
        BlockDisposition::External => return None,
        BlockDisposition::Waitable(UnlockEvent::EnemyAttack | UnlockEvent::EnemyTelegraph)
            if !st.world.target.conditions.enemy_attacks =>
        {
            return None;
        }
        BlockDisposition::Waitable(UnlockEvent::FinalStrikes(n))
            if matches!(mv.block, Some(MoveBlock::NeedsFinalStrikes { .. })) =>
        {
            (CueConditionKind::AfterFinalStrike, n)
        }
        BlockDisposition::Ready | BlockDisposition::Waitable(_) => (CueConditionKind::OnReady, 0),
    };
    let policy = st.form_policy(slot, mv.form);
    let mode = policy
        .and_then(|p| policies.get(p.key))
        .copied()
        .unwrap_or_default();
    if mode == DerivedMovePolicyMode::Forbid {
        return None;
    }
    Some(RawActionStep {
        slot_idx: slot as u8,
        action: mv.action(),
        form_id: mv.form.explicit(),
        cue,
        cue_value,
        press_combat_ms: st.world.clock.combat_ms,
        section,
        template_round: 0,
        once_policy: policy
            .filter(|p| p.starts_chain && mode == DerivedMovePolicyMode::OncePerRound)
            .map(|p| p.key),
        preferred_policy: policy
            .filter(|_| mode == DerivedMovePolicyMode::Prefer)
            .map(|p| p.key),
    })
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

pub(in crate::plan) fn primary_core_max_progress(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    envelopes: &[SlotChargeEnvelope; 4],
) -> f64 {
    let progress = |i: usize| {
        let sw = &stepper.world.active_slots()[i];
        let energy = i64::from(sw.spend_acc.start_milli)
            + i64::from(sw.spend_acc.flat_milli)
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

pub(in crate::plan) fn allows_burst_ultimate(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    ult_profile: &UltimateChargeProfile,
) -> bool {
    let slot = &stepper.squad()[slot_idx];
    if stepper.scenario() != ScenarioMode::Sustained || slot.role == ResolvedRole::PrimaryCore {
        return true;
    }
    let sw = &stepper.world.active_slots()[slot_idx];
    let max_eff = stepper
        .world
        .virtual_max_charge_eff
        .map_or(slot.panel.report.ult_charge_eff, |arr| arr[slot_idx]);
    let open_ok = current_open_interval_req_eff(stepper, slot_idx) <= max_eff + 1e-4;
    if sw.stats.ult_casts == 0 {
        open_ok
    } else {
        (ult_profile.can_accelerate_mid_charge()
            || ult_profile.dual_purpose_lead_in_window_ms().is_some())
            && stepper.world.clock.combat_ms >= sw.ult_cd_until_ms
            && open_ok
    }
}

pub(in crate::plan) fn has_unclosed_energy_locked_followup(
    stepper: &SimStepper<'_>,
    move_scratch: &mut MoveList,
) -> bool {
    let now = stepper.world.clock.combat_ms;
    let n = stepper.squad().len().min(4);
    for i in 0..n {
        if stepper.world.active_slots()[i].energy_lock_until_ms <= now {
            continue;
        }
        stepper.describe_slot_moves(i, false, move_scratch);
        if move_scratch.iter().any(|m| {
            m.is_derived_ult()
                && (m.block.is_none()
                    || matches!(m.block, Some(MoveBlock::NeedsFinalStrikes { .. })))
        }) {
            return true;
        }
    }
    false
}

#[inline]
pub(in crate::plan) fn sustained_controller_closed(
    world: &crate::engine::world::WorldState,
) -> bool {
    world.current_controller_slot() == world.initial_controller_slot
}

pub(super) fn append_sustained_controller_closure<'a>(
    stepper: &mut SimStepper<'a>,
    next_prog_idx: usize,
    mut on_step: impl FnMut(RawActionStep),
    move_scratch: &mut MoveList,
) -> bool {
    if stepper.scenario() != ScenarioMode::Sustained {
        return true;
    }
    stepper.flush_now();
    let init_ctrl = stepper.world.initial_controller_slot;
    let squad = stepper.squad();
    if usize::from(init_ctrl) >= squad.len() {
        return true;
    }
    if stepper.world.current_controller_slot() == init_ctrl
        && !stepper
            .world
            .control_tags()
            .contains(StateTags::LOCK_SWITCH)
        && !stepper.has_pending_active_cues()
    {
        return true;
    }

    let mut probe = stepper.clone();
    if probe.has_pending_active_cues() {
        probe.advance_by_combat_ms(500);
    }
    let probe_ctrl = probe.world.current_controller_slot();
    if probe_ctrl == init_ctrl {
        return true;
    }

    let mut sw_step = RawActionStep {
        slot_idx: init_ctrl,
        action: InstructionActionKind::SwitchController,
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        press_combat_ms: stepper.world.clock.combat_ms,
        section: SectionKind::BurstPayoff,
        template_round: 0,
        once_policy: None,
        preferred_policy: None,
    };
    if !stepper.step_request(next_prog_idx, &sw_step.request(), move_scratch) || stepper.any_blocked
    {
        return false;
    }
    sw_step.press_combat_ms = stepper.world.clock.combat_ms;
    on_step(sw_step);

    !stepper.any_blocked && stepper.world.current_controller_slot() == init_ctrl
}

pub(super) fn slot_has_active_non_pool_chain_continuation(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    move_scratch: &mut MoveList,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    stepper.describe_slot_moves(slot_idx, false, move_scratch);
    move_scratch.iter().any(|m| {
        !m.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
            && !matches!(m.disposition(), BlockDisposition::External)
            && stepper.form_policy(slot_idx, m.form).is_some_and(|p| {
                !p.starts_chain && policy_map.get(p.key) != Some(&DerivedMovePolicyMode::Forbid)
            })
    })
}

pub(super) fn find_immediate_precise_followup(
    cur_st: &SimStepper<'_>,
    probes: [Option<&SimStepper<'_>>; 3],
    last_step: Option<&RawActionStep>,
    section: SectionKind,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    move_scratch: &mut MoveList,
    probe_list: &mut MoveList,
) -> Option<RawActionStep> {
    let n = cur_st.squad().len().min(4);
    let now_cb = cur_st.world.clock.combat_ms;
    let preferred_slot = last_step.map(|s| usize::from(s.slot_idx));
    let check_slot = |slot_idx: usize,
                      move_scratch: &mut MoveList,
                      probe_list: &mut MoveList|
     -> Option<RawActionStep> {
        cur_st.describe_slot_moves(slot_idx, false, move_scratch);
        include_impact_unlocks(slot_idx, false, move_scratch, probes, probe_list);
        for mv in move_scratch.iter() {
            if !mv.precise_subwindow_ms.is_some()
                || mv.sp_cost_milli != 0
                || !matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
            {
                continue;
            }
            let form_opt = mv.form.explicit();
            // Never double-queue a derived follow-up whose own consuming cue is still in flight.
            if last_step.is_some_and(|prev| {
                usize::from(prev.slot_idx) == slot_idx
                    && prev.action == mv.action()
                    && prev.form_id == form_opt
            }) {
                continue;
            }
            if probes.iter().flatten().next().is_some()
                && probes.iter().flatten().all(|pr| {
                    pr.describe_slot_moves(slot_idx, false, probe_list);
                    probe_list
                        .iter()
                        .find(|pm| pm.form == mv.form)
                        .is_none_or(|pm| pm.block.is_some_and(MoveBlock::is_prerequisite))
                })
            {
                continue;
            }
            let mode = cur_st
                .form_policy(slot_idx, mv.form)
                .map(|p| p.key)
                .and_then(|k| policy_map.get(k))
                .copied()
                .unwrap_or_default();
            if mode == DerivedMovePolicyMode::Forbid {
                continue;
            }
            return Some(RawActionStep {
                slot_idx: slot_idx as u8,
                action: mv.action(),
                form_id: form_opt,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: now_cb,
                section,
                template_round: 0,
                once_policy: once_policy(cur_st, slot_idx, mv, policy_map),
                preferred_policy: cur_st
                    .form_policy(slot_idx, mv.form)
                    .map(|p| p.key)
                    .filter(|_| mode == DerivedMovePolicyMode::Prefer),
            });
        }
        None
    };

    if let Some(pref) = preferred_slot.filter(|&i| i < n) {
        if section == SectionKind::BurstPayoff
            && cur_st.squad()[pref].role == ResolvedRole::PrimaryCore
            && cur_st.world.active_slots()[pref].stats.ult_casts == 0
            && cur_st.world.effective_energy_milli(pref)
                >= cur_st.world.active_slots()[pref].ult_cost_milli
        {
            return None;
        }
        if let Some(step) = check_slot(pref, move_scratch, probe_list) {
            return Some(step);
        }
    }
    if section == SectionKind::BurstPayoff {
        return None;
    }
    for i in 0..n {
        if Some(i) == preferred_slot {
            continue;
        }
        if let Some(step) = check_slot(i, move_scratch, probe_list) {
            return Some(step);
        }
    }
    None
}

pub(super) fn slot_charge_checkpoint_fulfilled(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    max_eff: f64,
    ult_profile: &UltimateChargeProfile,
) -> bool {
    if current_open_interval_req_eff(stepper, slot_idx) <= max_eff + 1e-4 {
        return true;
    }
    let Some(sw) = stepper.world.slot(slot_idx) else {
        return false;
    };
    if sw.stats.ult_casts == 0 || stepper.world.slot_peak_required_eff(slot_idx) > max_eff + 1e-4 {
        return false;
    }
    let slot = &stepper.squad()[slot_idx];
    if ult_profile.can_accelerate_mid_charge() || slot.role == ResolvedRole::PrimaryCore {
        return true;
    }
    let now = stepper.world.clock.combat_ms;
    ult_profile.dual_purpose_lead_in_window_ms().is_some()
        && stepper
            .world
            .buffs
            .iter()
            .any(|b| usize::from(b.owner_slot) == slot_idx && b.expires_combat_ms > now + 3_500)
}

pub(super) fn controller_final_strike_unlocks_combo(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    block: Option<MoveBlock>,
) -> bool {
    if stepper.world.combo_cd_remain_ms(slot_idx) > 2_500 {
        return false;
    }
    let trigger = match block {
        Some(MoveBlock::MissingComboPrompt {
            unlock_by_final_strikes: 0,
            trigger,
        }) => trigger,
        Some(MoveBlock::NeedsTargetState { .. }) => stepper.squad()[slot_idx].kit.combo_trigger(),
        _ => return false,
    };
    if trigger == crate::api::ComboTriggerKind::TargetStaggered {
        let t = &stepper.world.target;
        if t.stagger_until_ms <= stepper.world.clock.combat_ms
            && (t.poise_max <= 0.0 || t.poise_current + 28.0 < t.poise_max)
        {
            return false;
        }
    }
    stepper.controller_final_strike_can_trigger(trigger)
}

pub(super) fn preferred_controller_switch_targets(
    stepper: &SimStepper<'_>,
    probes: [Option<&SimStepper<'_>>; 3],
    steps: &[RawActionStep],
) -> smallvec::SmallVec<[u8; 2]> {
    let mut out = smallvec::SmallVec::new();
    let squad = stepper.squad();
    let n = squad.len().min(4);
    if n <= 1
        || stepper
            .world
            .control_tags()
            .contains(StateTags::LOCK_SWITCH)
    {
        return out;
    }
    let now = stepper.world.clock.combat_ms;
    let cur_ctrl = stepper.world.current_controller_slot() as usize;
    if stepper
        .world
        .active_stance_until_ms(cur_ctrl, squad)
        .is_some_and(|until| until > now.saturating_add(1_200))
    {
        return out;
    }

    // 1. Immediate switch to an off-controller operator who activated (or has an in-flight cue
    //    activating) an enhanced-basic stance without forced control.
    let stance_target = stepper
        .off_controller_enhanced_stance_slot()
        .filter(|&idx| {
            stepper
                .world
                .active_stance_until_ms(idx as usize, squad)
                .is_some_and(|until| until > now.saturating_add(1_500))
        })
        .or_else(|| {
            probes.into_iter().flatten().find_map(|pr| {
                pr.off_controller_enhanced_stance_slot().filter(|&idx| {
                    usize::from(idx) != cur_ctrl
                        && pr
                            .world
                            .active_stance_until_ms(idx as usize, squad)
                            .is_some_and(|until| {
                                !pr.world
                                    .slot_state_tags(idx as usize, squad)
                                    .contains(StateTags::LOCK_SWITCH)
                                    && until > pr.world.clock.combat_ms.saturating_add(1_500)
                            })
                })
            })
        });
    if let Some(target) = stance_target {
        if usize::from(target) != cur_ctrl && stepper.can_switch_controller_to(target as usize) {
            out.push(target);
        }
        return out;
    }

    // 2. After a forced takeover or temporary switch expires, allow switching back to the
    //    initial basic-attack controller or an ally with active Final Strike synergy.
    let init_ctrl = stepper.world.initial_controller_slot;
    if cur_ctrl == usize::from(init_ctrl) {
        return out;
    }
    let recent_switch = steps.iter().rev().take(6).any(|s| {
        s.action == InstructionActionKind::SwitchController
            && now < s.press_combat_ms.saturating_add(3_500)
    });
    if recent_switch {
        return out;
    }
    if usize::from(init_ctrl) < n && stepper.can_switch_controller_to(init_ctrl as usize) {
        out.push(init_ctrl);
    }
    let cur_fs_caps = stepper.world.controller_final_strike_effects(squad);
    let cur_kit_fs =
        squad
            .get(cur_ctrl)
            .map_or(crate::operators::FinalStrikeCapability::empty(), |s| {
                s.kit.controller_final_strike_effects(
                    &stepper.world.active_slots()[cur_ctrl].local_state,
                    stepper.world.make_world_view(cur_ctrl, squad),
                )
            });
    for (i, s) in squad.iter().enumerate().take(n) {
        if i == cur_ctrl || out.contains(&(i as u8)) || !stepper.can_switch_controller_to(i) {
            continue;
        }
        let view = stepper.world.make_world_view(i, squad);
        let caps = s
            .kit
            .controller_final_strike_effects(&stepper.world.active_slots()[i].local_state, view);
        let unlocks_ally_combo = !caps.is_empty()
            && cur_kit_fs.is_empty()
            && (0..n).any(|ally| {
                stepper.world.combo_cd_remain_ms(ally) <= 2_500
                    && caps.can_satisfy_combo_trigger(squad[ally].kit.combo_trigger(), &view)
                    && !cur_fs_caps
                        .can_satisfy_combo_trigger(squad[ally].kit.combo_trigger(), &view)
            });
        let restores_primary = cur_ctrl != usize::from(init_ctrl)
            && s.role == ResolvedRole::PrimaryCore
            && squad[cur_ctrl].role != ResolvedRole::PrimaryCore;
        if unlocks_ally_combo || restores_primary {
            out.push(i as u8);
            if out.len() >= 2 {
                break;
            }
        }
    }
    out
}

#[inline]
pub(super) fn available_link_window(
    stepper: &SimStepper<'_>,
    probes: [Option<&SimStepper<'_>>; 3],
) -> (u8, u64) {
    let mut best_links = stepper.world.link_stacks;
    let mut best_exp = if best_links > 0 {
        stepper
            .world
            .link_expiries
            .get(usize::from(best_links - 1))
            .copied()
            .map(u64::from)
            .unwrap_or(0)
    } else {
        0
    };
    for pr in probes.into_iter().flatten() {
        let l = pr.world.link_stacks;
        if l > best_links {
            best_links = l;
            best_exp = pr
                .world
                .link_expiries
                .get(usize::from(l - 1))
                .copied()
                .map(u64::from)
                .unwrap_or(0);
        }
    }
    (best_links, best_exp)
}

fn slot_ult_has_auto_finisher(stepper: &SimStepper<'_>, slot_idx: usize) -> bool {
    stepper.squad()[slot_idx]
        .kit
        .build_profile()
        .ult_stance_has_auto_finisher
}

#[inline]
pub(in crate::plan) fn pure_support_wastes_link(
    squad: &[SquadSlotStatic],
    slot_idx: usize,
    link_stacks: u8,
    form: FormId,
) -> bool {
    link_stacks > 0
        && matches!(form, FormId::BATTLE | FormId::ULTIMATE)
        && squad
            .get(slot_idx)
            .is_some_and(|s| s.role == ResolvedRole::PureSupport)
        && squad.iter().any(|s| s.role != ResolvedRole::PureSupport)
}

#[inline]
pub(super) fn derived_ult_expiring_soon(stepper: &SimStepper<'_>, slot_idx: usize) -> bool {
    stepper.world.active_slots()[slot_idx]
        .energy_lock_until_ms
        .checked_sub(stepper.world.clock.combat_ms)
        .is_some_and(|rem| rem <= 3_800)
}

#[inline]
pub(super) fn should_defer_support_derived_ult(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    blocking_owner: Option<u8>,
    any_uncast_primary_ult: bool,
) -> bool {
    if stepper.squad()[slot_idx].role != ResolvedRole::PureSupport {
        return false;
    }
    let blocked_by_other = blocking_owner.is_some_and(|owner| usize::from(owner) != slot_idx);
    (any_uncast_primary_ult || blocked_by_other) && !derived_ult_expiring_soon(stepper, slot_idx)
}

pub(super) fn step_wasted_link_penalty(
    before: &SimStepper<'_>,
    avail_link: (u8, u64),
    settled_after_links: u8,
    settled_completed_dmg: Option<f64>,
    after_press_cb: u64,
    step: &RawActionStep,
    ref_dps: f64,
) -> f64 {
    let (prev_links, link_exp_ms) = avail_link;
    if prev_links == 0
        || settled_after_links >= prev_links
        || after_press_cb >= link_exp_ms
        || !(step.action == InstructionActionKind::Battle || step.is_base_ult())
    {
        return 0.0;
    }
    let squad = before.squad();
    let slot_idx = usize::from(step.slot_idx);
    let is_pure_support = squad
        .get(slot_idx)
        .is_some_and(|s| s.role == ResolvedRole::PureSupport);
    let is_zero_dmg_cast = settled_completed_dmg
        .is_some_and(|dmg| dmg <= before.world.total_damage + 1e-6)
        && !(step.is_base_ult() && slot_ult_has_auto_finisher(before, slot_idx));
    if !is_pure_support && !is_zero_dmg_cast {
        return 0.0;
    }
    let now = before.world.clock.combat_ms;
    let link_rem_ms = link_exp_ms.saturating_sub(now);
    if link_rem_ms <= 650 {
        return 0.0;
    }
    let core_can_cash_in = squad.iter().enumerate().any(|(i, s)| {
        s.role != ResolvedRole::PureSupport
            && (i != slot_idx || (is_zero_dmg_cast && step.is_base_ult()))
            && (before.world.sp_milli >= 75_000
                || link_rem_ms >= 3_500
                || (i != slot_idx
                    && before.world.effective_energy_milli(i)
                        >= before.world.active_slots()[i].ult_cost_milli))
    });
    if core_can_cash_in {
        f64::from(1 + prev_links) * (ref_dps * 0.80)
    } else {
        0.0
    }
}

pub(in crate::plan) fn staged_combo_mask(squad: &[SquadSlotStatic]) -> u8 {
    let mut mask = 0;
    let mut scratch = MoveList::default();
    for (i, slot) in squad.iter().enumerate() {
        let state = slot.kit.initial_state(StartView { hot_start: false });
        let view = slot.probe_world_view(i as u8, squad[0].panel.report.element);
        slot.kit.describe_moves(&state, view, &mut scratch);
        if scratch
            .iter()
            .any(|m| m.button == ActionButton::Combo && m.form.explicit().is_some())
        {
            mask |= 1 << i;
        }
    }
    mask
}

pub(in crate::plan) fn squad_opening_setup_priorities(
    squad: &[SquadSlotStatic],
) -> [Option<u8>; 4] {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut out = [None; 4];
    let mut scratch = MoveList::default();
    for (idx, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(idx as u8, slot0_elem);

        s.kit.describe_moves(&st, view, &mut scratch);
        out[idx] = setup_priority(&scratch);
    }
    out
}

fn setup_priority(moves: &MoveList) -> Option<u8> {
    if moves
        .iter()
        .any(|m| m.flags.contains(MoveFlags::OPENS_DAMAGE_POOL))
    {
        Some(2)
    } else if moves.iter().any(|m| {
        m.button == ActionButton::Battle
            && m.sp_cost_milli == 0
            && m.tags.contains(StateTags::PRESERVE_CHAIN)
    }) {
        Some(1)
    } else {
        None
    }
}

pub(super) fn missing_opening_setup_with_priority(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    pred: impl Fn(u8) -> bool,
) -> Option<(usize, InstructionActionKind, FormId)> {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = MoveList::default();
    let mut best: Option<(u8, usize, InstructionActionKind, FormId)> = None;
    for (idx, _s) in squad.iter().enumerate().take(4) {
        stepper.describe_slot_moves(idx, false, &mut scratch);
        for mv in scratch.iter() {
            let Some(priority) = setup_priority(&scratch) else {
                continue;
            };
            if mv.form != FormId::BATTLE || !pred(priority) {
                continue;
            }
            let ready = if priority == 1 {
                mv.block.is_none()
                    && stepper
                        .world
                        .slot(idx)
                        .is_none_or(|sw| sw.actor_busy_until_ms <= now)
            } else {
                mv.block.is_none()
                    || matches!(
                        mv.block,
                        Some(MoveBlock::InsufficientSp { .. } | MoveBlock::ActorBusy { .. })
                    )
            };
            if ready && best.is_none_or(|(bp, _, _, _)| priority < bp) {
                best = Some((priority, idx, mv.action(), mv.form));
            }
        }
    }
    best.map(|(_, idx, action, form_id)| (idx, action, form_id))
}

pub(super) fn once_policy(
    st: &SimStepper<'_>,
    slot: usize,
    mv: &SimMove,
    policies: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> Option<&'static str> {
    st.form_policy(slot, mv.form)
        .filter(|p| p.starts_chain)
        .map(|p| p.key)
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
    let mut scratch = MoveList::default();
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
        if setup_priority(&scratch) == Some(1)
            && scratch.iter().any(|m| {
                m.form == FormId::BATTLE
                    && matches!(m.block, Some(MoveBlock::AlreadyInStance { .. }))
            })
        {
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
    sw.spend_acc.required_eff(sw.ult_cost_milli).unwrap_or(9.99)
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

#[derive(Default)]
pub(super) struct BeamProbeScratch<'a> {
    pub(super) impacts: [Option<SimStepper<'a>>; 3],
    pub(super) preview: Option<SimStepper<'a>>,
    pub(super) child: Option<SimStepper<'a>>,
    pub(super) moves: MoveList,
    pub(super) probe_list: MoveList,
    pub(super) exec: MoveList,
}

pub(super) fn enumerate_legal_edges(
    st: &SimStepper<'_>,
    slot_idx: usize,
    include_plunge: bool,
    impacts: [Option<&SimStepper<'_>>; 3],
    moves: &mut MoveList,
    probe_list: &mut MoveList,
) {
    st.describe_slot_moves(slot_idx, include_plunge, moves);
    include_impact_unlocks(slot_idx, include_plunge, moves, impacts, probe_list);
}

// Sample the scheduled impacts themselves. Keep the unadvanced parent for
// execution so off-field actions can still overlap an in-flight attack.
pub(super) fn impact_states<'s, 'a>(
    st: &SimStepper<'a>,
    scratch: &'s mut [Option<SimStepper<'a>>; 3],
) -> [Option<&'s SimStepper<'a>>; 3] {
    if !st.has_pending_active_cues() {
        return [None; 3];
    }
    let mut states = [None; 3];
    let mut remaining = MAX_INFLIGHT_PROBE_MS;
    for (i, buf) in scratch.iter_mut().enumerate() {
        let source = if i == 0 { st } else { states[i - 1].unwrap() };
        let Some(&at) = source.pending_active_cue_offsets_ms(remaining).first() else {
            break;
        };
        let next = copy_stepper(buf, source);
        next.advance_by_combat_ms(at);
        remaining -= at;
        states[i] = Some(&*next);
    }
    states
}

pub(super) fn include_impact_unlocks(
    slot: usize,
    plunge: bool,
    moves: &mut MoveList,
    impacts: [Option<&SimStepper<'_>>; 3],
    scratch: &mut MoveList,
) {
    for st in impacts.into_iter().flatten() {
        st.describe_slot_moves(slot, plunge, scratch);
        for entry in &scratch.items {
            let mv = &entry.mv;
            if matches!(mv.disposition(), BlockDisposition::External) {
                continue;
            }
            if let Some(current) = moves.items.iter_mut().find(|e| e.mv.form == mv.form) {
                if matches!(
                    current.mv.disposition(),
                    BlockDisposition::External
                        | BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                ) && !matches!(
                    mv.disposition(),
                    BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                ) {
                    current.clone_from(entry);
                }
            } else {
                moves.items.push(entry.clone());
            }
        }
    }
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

/// Keep the highest scoring feasible tradeoffs within each charge and form partition.
pub(super) fn prune_pareto_trajectories(
    mut list: Vec<CompletedTrajectory>,
    cap: usize,
) -> Vec<CompletedTrajectory> {
    list.sort_by(|a, b| {
        b.eval_score
            .total_cmp(&a.eval_score)
            .then_with(|| a.steps.len().cmp(&b.steps.len()))
    });
    let mut out: Vec<CompletedTrajectory> = Vec::new();
    let mut extra = Vec::new();
    for item in list {
        let same = |x: &CompletedTrajectory| {
            x.steps.iter().map(|s| s.template_round).max()
                == item.steps.iter().map(|s| s.template_round).max()
                && x.form_signature == item.form_signature
                && x.charge_profile_bucket == item.charge_profile_bucket
                && x.ult_cast_count == item.ult_cast_count
        };
        if out.iter().chain(&extra).any(|x| {
            same(x)
                && x.steps.len() <= item.steps.len()
                && x.peak_requirements
                    .iter()
                    .zip(item.peak_requirements)
                    .all(|(a, b)| *a <= b)
        }) {
            continue;
        }
        if out.len() < 3 || !out.iter().any(same) {
            out.push(item);
        } else {
            extra.push(item);
        }
        if out.len() == cap {
            break;
        }
    }
    out.extend(extra.into_iter().take(cap - out.len()));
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
) -> Vec<SynthesizedProgram> {
    let mut out = Vec::with_capacity(trajectories.len().max(1));
    let mut seen_sigs = FxHashSet::default();

    for traj in trajectories {
        if traj.steps.is_empty() {
            continue;
        }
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
                peak_requirements: traj.peak_requirements,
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
            peak_requirements: [1.0; 4],
            preferred_count: 0,
        });
    }

    out
}

/// Keep template rounds and split free-form charge only at recurring moves.
fn charge_rounds(steps: &[RawActionStep], priorities: &[Option<u8>; 4]) -> (usize, Vec<u8>) {
    if steps.is_empty() {
        return (0, Vec::new());
    }
    let base = |s: &RawActionStep| s.action == InstructionActionKind::Battle && s.form_id.is_none();
    let explicit_opener = steps
        .iter()
        .take_while(|s| s.section == SectionKind::Opener)
        .count();
    if explicit_opener > 0 || steps.last().is_some_and(|s| s.template_round != 0) {
        let rounds = steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if i < explicit_opener {
                    0
                } else {
                    s.template_round.max(1)
                }
            })
            .collect();
        return (explicit_opener, rounds);
    }
    let raw_prelude = steps
        .iter()
        .take_while(|s| base(s) && priorities[s.slot_idx as usize] == Some(1))
        .count();
    // Treat persistent priority-1 stance openers as a one-time pre-loop Opener
    // whenever those slots do not recast their base Battle later in the charge body.
    let opener_len = (0..raw_prelude)
        .rev()
        .map(|idx| idx + 1)
        .find(|&len| {
            steps[..len].iter().all(|op| {
                !steps[len..]
                    .iter()
                    .any(|later| base(later) && later.slot_idx == op.slot_idx)
            })
        })
        .unwrap_or(0);
    let prelude = raw_prelude;
    let body = &steps[prelude..];
    let mut rounds = vec![1; steps.len()];
    for r in &mut rounds[..opener_len] {
        *r = 0;
    }
    for len in 1..=body.len() / 2 {
        if body.len().is_multiple_of(len)
            && body[len..].iter().zip(body).all(|(a, b)| a.same_move(b))
        {
            for (i, round) in rounds[prelude..].iter_mut().enumerate() {
                *round = (i / len + 1) as u8;
            }
            return (opener_len, rounds);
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
    } else if body.len() >= 10
        && let Some(first_high) = body
            .iter()
            .find(|s| base(s) && base_casts[s.slot_idx as usize] >= 5)
    {
        let anchor_slot = first_high.slot_idx;
        let stride = (base_casts[anchor_slot as usize] as usize)
            .div_ceil(3)
            .max(2);
        let mut anchor_seen = 0usize;
        let mut start = prelude;
        let mut round = 1u8;
        for (i, s) in steps.iter().enumerate().skip(prelude) {
            if base(s) && s.slot_idx == anchor_slot {
                if anchor_seen > 0
                    && anchor_seen.is_multiple_of(stride)
                    && i - start >= 4
                    && steps.len() - i >= 3
                {
                    round = round.saturating_add(1);
                    start = i;
                }
                anchor_seen += 1;
            }
            rounds[i] = round;
        }
    }
    (opener_len, rounds)
}

pub(in crate::plan) fn resegment_unsplit_sustained_charge(
    charge_slice: &mut [ProgramInstruction],
    squad: &[SquadSlotStatic],
) {
    // A burst edit can move the seam into the last round. Keep a lone
    // remaining step with the preceding round, preserving one-step repeats.
    if let [.., a, b, tail] = charge_slice
        && a.section == SectionKind::ChargeLoop
        && b.section == SectionKind::ChargeLoop
        && tail.section == SectionKind::ChargeLoop
        && a.loop_round == b.loop_round
        && b.loop_round != tail.loop_round
    {
        tail.loop_round = b.loop_round;
    }
    if charge_slice.len() < 10
        || squad.is_empty()
        || charge_slice
            .iter()
            .any(|p| p.section == SectionKind::ChargeTail || p.loop_round >= 2)
    {
        return;
    }
    let existing_opener = charge_slice
        .iter()
        .take_while(|p| p.section == SectionKind::Opener)
        .count();
    let priorities = squad_opening_setup_priorities(squad);
    let raw_steps: Vec<RawActionStep> = charge_slice
        .iter()
        .map(|inst| {
            let slot_idx = crate::operators::resolve_instruction_slot(
                squad,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
            .unwrap_or(0) as u8;
            let form_opt = inst
                .form_id
                .as_deref()
                .and_then(|key| squad[slot_idx as usize].kit.derived_form(key));
            RawActionStep {
                slot_idx,
                action: inst.action,
                form_id: form_opt,
                cue: inst.cue,
                cue_value: inst.cue_value,
                press_combat_ms: 0,
                section: SectionKind::ChargeLoop,
                once_policy: None,
                template_round: 0,
                preferred_policy: None,
            }
        })
        .collect();
    let (inferred_opener, rounds) = charge_rounds(&raw_steps, &priorities);
    let opener_len = existing_opener.max(inferred_opener);
    let max_round = rounds.iter().copied().max().unwrap_or(1);
    if max_round <= 1 && opener_len == existing_opener {
        return;
    }
    for (idx, (inst, r)) in charge_slice.iter_mut().zip(rounds).enumerate() {
        if idx < opener_len {
            inst.section = SectionKind::Opener;
            inst.loop_round = 0;
        } else {
            inst.section = SectionKind::ChargeLoop;
            inst.loop_round = r.max(1);
        }
    }
}

impl RawActionStep {
    pub(super) fn same_move(&self, other: &Self) -> bool {
        self.slot_idx == other.slot_idx
            && self.action == other.action
            && self.form_id == other.form_id
            && self.cue == other.cue
            && self.cue_value == other.cue_value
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
    let (_, rounds) = if scenario == ScenarioMode::Sustained {
        charge_rounds(steps, priorities)
    } else {
        (0, vec![1; steps.len()])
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
        steps.partition_point(|s| s.section != SectionKind::BurstPayoff)
    };
    let charge = &steps[..end];
    let (opener_len, rounds) = if scenario == ScenarioMode::Sustained {
        charge_rounds(charge, &squad_opening_setup_priorities(squad))
    } else {
        (0, vec![1; charge.len()])
    };
    let loop_charge = &charge[opener_len..];
    let loop_rounds = &rounds[opener_len..];
    let count = loop_rounds.last().copied().unwrap_or(0);
    let first_len = loop_rounds.partition_point(|&r| r == 1);
    let varied = count > 1
        && (first_len * count as usize != loop_charge.len()
            || loop_charge.iter().enumerate().any(|(i, a)| {
                usize::from(loop_rounds[i]) != i / first_len + 1
                    || !a.same_move(&loop_charge[i % first_len])
            }));
    let program = steps
        .iter()
        .enumerate()
        .zip(rounds.into_iter().chain(std::iter::repeat(0)))
        .map(|((idx, s), r)| {
            let mut inst = make_program_instruction(squad, s, r);
            if scenario == ScenarioMode::HotBurst {
                inst.section = SectionKind::BurstPayoff;
            } else if idx < opener_len {
                inst.section = SectionKind::Opener;
                inst.loop_round = 0;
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
        assert_eq!(charge_rounds(&steps, &[None; 4]).1, [1; 8]);

        // A recast alone at the end does not establish a second round.
        steps[7] = charge_step(Battle, 0);
        assert_eq!(charge_rounds(&steps, &[None; 4]).1, [1; 8]);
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
        assert_eq!(charge_rounds(&steps, &[None; 4]).1, [1, 1, 1, 1, 2, 2, 2]);
    }
}
