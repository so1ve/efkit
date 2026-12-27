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
use crate::combat::plan::{slot_can_accelerate_mid_charge, slot_dual_purpose_lead_in_ms};

pub(in crate::combat::plan) const BURST_LEAD_IN_MIN_PRIMARY_PROGRESS: f64 = 0.50;
pub(in crate::combat::plan) const MAX_INFLIGHT_PROBE_MS: u64 = 3_500;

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
    pub link_waste_penalty: f64,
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
    pub allow_inflight_combo_ult: bool,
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

pub(super) fn allows_burst_ultimate(stepper: &SimStepper<'_>, slot_idx: usize) -> bool {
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
        (slot_can_accelerate_mid_charge(slot) || slot_dual_purpose_lead_in_ms(slot).is_some())
            && stepper.world.clock.combat_ms >= sw.ult_cd_until_ms
            && open_ok
    }
}

const IMMEDIATE_INFLIGHT_ULT_MS: u64 = 450;

pub(super) fn allows_burst_ultimate_with_probes(
    stepper: &SimStepper<'_>,
    probes: [Option<&SimStepper<'_>>; 3],
    slot_idx: usize,
    immediate_ult_max_3pc_eff: Option<f64>,
) -> bool {
    if allows_burst_ultimate(stepper, slot_idx) {
        return true;
    }
    let Some(max_3pc_eff) = immediate_ult_max_3pc_eff else {
        return false;
    };
    let deadline_ms = stepper
        .world
        .clock
        .combat_ms
        .saturating_add(IMMEDIATE_INFLIGHT_ULT_MS);
    probes
        .into_iter()
        .flatten()
        .filter(|pr| pr.world.clock.combat_ms <= deadline_ms)
        .any(|pr| {
            allows_burst_ultimate(pr, slot_idx)
                && (pr.scenario() != ScenarioMode::Sustained
                    || pr.squad()[slot_idx].role == ResolvedRole::PrimaryCore
                    || current_open_interval_req_eff(pr, slot_idx) <= max_3pc_eff + 1e-4)
        })
}

pub(in crate::combat::plan) fn has_unclosed_energy_locked_p2(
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
        if move_scratch.items.iter().any(|m| {
            m.action == InstructionActionKind::UltimateP2
                && (m.block.is_none()
                    || matches!(m.block, Some(MoveBlock::NeedsFinalStrikes { .. })))
        }) {
            return true;
        }
    }
    false
}

#[inline]
pub(in crate::combat::plan) fn sustained_controller_closed(
    world: &crate::combat::engine::world::WorldState,
) -> bool {
    world.current_controller_slot() == world.initial_controller_slot
        && world.forced_controller.is_none_or(|(fc, until)| {
            fc == world.initial_controller_slot || until <= world.clock.combat_ms
        })
}

pub(super) fn append_sustained_controller_closure<'a>(
    stepper: &mut SimStepper<'a>,
    mut next_prog_idx: usize,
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
        && stepper.world.forced_controller.is_none()
        && !stepper.has_pending_active_cues()
    {
        return true;
    }

    let mut probe = stepper.clone();
    if probe.has_pending_active_cues() {
        probe.advance_by_combat_ms(500);
    }
    let probe_ctrl = probe.world.current_controller_slot();
    let probe_forced = probe.world.forced_controller;
    if probe_ctrl == init_ctrl && probe_forced.is_none_or(|(fc, _)| fc == init_ctrl) {
        return true;
    }

    let forced_end = probe_forced
        .filter(|&(fc, _)| fc != init_ctrl)
        .map_or(0, |(_, u)| u);
    let stance_end = if probe_ctrl != init_ctrl {
        probe
            .world
            .enhanced_form_until_ms(usize::from(probe_ctrl), squad)
            .unwrap_or(0)
    } else {
        0
    };
    let hold_target_cb = if forced_end > stepper.world.clock.combat_ms {
        forced_end.max(stance_end).saturating_sub(400)
    } else {
        stance_end
    };

    while hold_target_cb > stepper.world.clock.combat_ms.saturating_add(150) {
        let rem = hold_target_cb - stepper.world.clock.combat_ms;
        let chunk = rem.min(20_000) as u32;
        let hold_slot = stepper.world.current_controller_slot();
        let mut hold_step = RawActionStep {
            slot_idx: hold_slot,
            action: InstructionActionKind::Hold,
            form_id: None,
            cue: CueConditionKind::Immediate,
            cue_value: 0,
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(chunk),
            press_combat_ms: stepper.world.clock.combat_ms,
            section: SectionKind::BurstPayoff,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        if !stepper.step_request(next_prog_idx, &hold_step.request(squad), move_scratch)
            || stepper.any_blocked
        {
            return false;
        }
        hold_step.press_combat_ms = stepper.world.clock.combat_ms;
        on_step(hold_step);
        next_prog_idx += 1;
    }

    stepper.flush_now();
    if stepper.world.current_controller_slot() != init_ctrl
        || stepper
            .world
            .forced_controller
            .is_some_and(|(fc, _)| fc != init_ctrl)
    {
        let mut sw_step = RawActionStep {
            slot_idx: init_ctrl,
            action: InstructionActionKind::SwitchController,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            press_combat_ms: stepper.world.clock.combat_ms,
            section: SectionKind::BurstPayoff,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        if !stepper.step_request(next_prog_idx, &sw_step.request(squad), move_scratch)
            || stepper.any_blocked
        {
            return false;
        }
        sw_step.press_combat_ms = stepper.world.clock.combat_ms;
        on_step(sw_step);
    }

    !stepper.any_blocked && stepper.world.current_controller_slot() == init_ctrl
}

pub(super) fn slot_has_active_non_pool_chain_continuation(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    move_scratch: &mut MoveList,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    stepper.describe_slot_moves(slot_idx, false, move_scratch);
    move_scratch.items.iter().any(|m| {
        !m.waits_for_inflight_damage
            && m.tactical_role == MoveTacticalRole::ChainContinuation
            && m.followup_window.is_some()
            && !m.block.is_some_and(MoveBlock::is_prerequisite)
            && m.derived_policy_key
                .is_none_or(|k| policy_map.get(k) != Some(&DerivedMovePolicyMode::Forbid))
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
        merge_probed_inflight_moves(
            slot_idx,
            false,
            false,
            None,
            move_scratch,
            probes,
            probe_list,
        );
        for mv in &move_scratch.items {
            if !mv.is_precise_followup
                || mv.sp_cost_milli != 0
                || !matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
            {
                continue;
            }
            let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                None
            } else {
                Some(mv.form_id)
            };
            // Never double-queue a derived follow-up whose own consuming cue is still in flight.
            if last_step.is_some_and(|prev| {
                usize::from(prev.slot_idx) == slot_idx
                    && prev.action == mv.action
                    && prev.form_id == form_opt
            }) {
                continue;
            }
            if probes.iter().flatten().next().is_some()
                && probes.iter().flatten().all(|pr| {
                    pr.describe_slot_moves(slot_idx, false, probe_list);
                    probe_list
                        .items
                        .iter()
                        .find(|pm| pm.action == mv.action && pm.form_id == mv.form_id)
                        .is_none_or(|pm| pm.block.is_some_and(MoveBlock::is_prerequisite))
                })
            {
                continue;
            }
            let mode = mv
                .derived_policy_key
                .and_then(|k| policy_map.get(k))
                .copied()
                .unwrap_or_default();
            if mode == DerivedMovePolicyMode::Forbid {
                continue;
            }
            return Some(RawActionStep {
                slot_idx: slot_idx as u8,
                action: mv.action,
                form_id: form_opt,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                press_combat_ms: now_cb,
                section,
                template_round: 0,
                once_policy: once_policy(mv, policy_map),
                preferred_policy: mv
                    .derived_policy_key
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
    if slot_can_accelerate_mid_charge(slot) || slot.role == ResolvedRole::PrimaryCore {
        return true;
    }
    let now = stepper.world.clock.combat_ms;
    slot_dual_purpose_lead_in_ms(slot).is_some()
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
    if trigger == crate::combat::api::ComboTriggerKind::TargetStaggered {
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
    if n <= 1 || stepper.world.forced_controller_lock_remain_ms() > 0 {
        return out;
    }
    let now = stepper.world.clock.combat_ms;
    let cur_ctrl = stepper.world.current_controller_slot() as usize;
    if stepper
        .world
        .slot_active_enhanced_stance(cur_ctrl, squad)
        .is_some_and(|(_, until, _)| until > now.saturating_add(1_200))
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
                .slot_active_enhanced_stance(idx as usize, squad)
                .is_some_and(|(_, until, _)| until > now.saturating_add(1_500))
        })
        .or_else(|| {
            probes.into_iter().flatten().find_map(|pr| {
                pr.off_controller_enhanced_stance_slot().filter(|&idx| {
                    usize::from(idx) != cur_ctrl
                        && pr
                            .world
                            .slot_active_enhanced_stance(idx as usize, squad)
                            .is_some_and(|(_, until, forced)| {
                                !forced && until > pr.world.clock.combat_ms.saturating_add(1_500)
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
    let cur_kit_fs = squad.get(cur_ctrl).map_or(0, |s| {
        s.kit
            .controller_final_strike_effects(
                &stepper.world.active_slots()[cur_ctrl].local_state,
                stepper.world.make_world_view(cur_ctrl, squad),
            )
            .0
    });
    for (i, s) in squad.iter().enumerate().take(n) {
        if i == cur_ctrl || out.contains(&(i as u8)) || !stepper.can_switch_controller_to(i) {
            continue;
        }
        let view = stepper.world.make_world_view(i, squad);
        let caps = s
            .kit
            .controller_final_strike_effects(&stepper.world.active_slots()[i].local_state, view);
        let unlocks_ally_combo = caps.0 != 0
            && cur_kit_fs == 0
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
                .unwrap_or(0);
        }
    }
    (best_links, best_exp)
}

fn slot_ult_has_auto_finisher(stepper: &SimStepper<'_>, slot_idx: usize) -> bool {
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    stepper.describe_slot_moves(slot_idx, false, &mut scratch);
    scratch.items.iter().any(|m| {
        m.action == InstructionActionKind::Ultimate
            && m.opens_enhanced_stance
                .is_some_and(|meta| meta.has_auto_finisher)
    })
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
        || !matches!(
            step.action,
            InstructionActionKind::Battle | InstructionActionKind::Ultimate
        )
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
        && !(step.action == InstructionActionKind::Ultimate
            && slot_ult_has_auto_finisher(before, slot_idx));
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
            && (i != slot_idx
                || (is_zero_dmg_cast && step.action == InstructionActionKind::Ultimate))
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

pub(in crate::combat::plan) fn squad_opening_setup_priorities(
    squad: &[SquadSlotStatic],
) -> [Option<u8>; 4] {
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
                mv.block.is_none()
                    || matches!(
                        mv.block,
                        Some(MoveBlock::InsufficientSp { .. } | MoveBlock::ActorBusy { .. })
                    )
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
    let needed = (sw.ult_cost_milli
        - i64::from(sw.spend_acc.start_milli)
        - i64::from(sw.spend_acc.flat_milli))
    .max(0);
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

/// Upgrades `move_scratch` in-place with moves unlocked once in-flight `drains_tail` cues land
/// (event-driven up to `3500ms`: e.g. `1320ms` freezes, `1760ms` detonations, `2120ms` airborne volleys, `3260ms` bombs).
/// When `unlock_inflight_stance` is true (e.g. immediately after a 0-SP stance-closing cue on this slot),
/// also lets the first probe clear `MoveBlock::AlreadyInStance`.
pub(super) fn merge_probed_inflight_moves(
    slot_idx: usize,
    include_plunge: bool,
    unlock_inflight_stance: bool,
    immediate_ult_window: Option<(u64, f64)>,
    move_scratch: &mut MoveList,
    probes: [Option<&SimStepper<'_>>; 3],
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
    for (probe_idx, pr) in probes.into_iter().flatten().enumerate() {
        let allow_stance_exit = unlock_inflight_stance && probe_idx == 0;
        let allow_immediate_ult = immediate_ult_window.is_some_and(|(now_ms, max_3pc_eff)| {
            pr.world.clock.combat_ms <= now_ms.saturating_add(IMMEDIATE_INFLIGHT_ULT_MS)
                && (pr.scenario() != ScenarioMode::Sustained
                    || pr.squad()[slot_idx].role == ResolvedRole::PrimaryCore
                    || current_open_interval_req_eff(pr, slot_idx) <= max_3pc_eff + 1e-4)
        });
        pr.describe_slot_moves(slot_idx, include_plunge, probe_list);
        for pm in &probe_list.items {
            if is_hard_locked(pm.block)
                || matches!(pm.block, Some(MoveBlock::AlreadyInStance { .. }))
            {
                continue;
            }
            let pm_ready = matches!(pm.block, None | Some(MoveBlock::ActorBusy { .. }));
            if let Some(existing) = move_scratch
                .items
                .iter_mut()
                .find(|m| m.action == pm.action && m.form_id == pm.form_id)
            {
                let inflight_ult_unlocked = allow_immediate_ult
                    && pm.action == InstructionActionKind::Ultimate
                    && pm_ready
                    && matches!(existing.block, Some(MoveBlock::InsufficientEnergy { .. }));
                if is_hard_locked(existing.block)
                    || inflight_ult_unlocked
                    || (allow_stance_exit
                        && matches!(existing.block, Some(MoveBlock::AlreadyInStance { .. })))
                {
                    *existing = *pm;
                }
            } else {
                move_scratch.items.push(*pm);
            }
        }
    }
}

pub(super) fn make_inflight_probes<'s, 'a>(
    cur_st: &SimStepper<'a>,
    scratch: &'s mut [Option<SimStepper<'a>>; 3],
) -> [Option<&'s SimStepper<'a>>; 3] {
    if !cur_st.has_pending_active_cues() {
        return [None, None, None];
    }
    let [s0, s1, s2] = scratch;
    let mut total_ms = 0u64;

    let offs0 = cur_st.pending_active_cue_offsets_ms(MAX_INFLIGHT_PROBE_MS);
    let Some(&first0) = offs0.first() else {
        return [None, None, None];
    };
    let step0 = if first0 <= 450 {
        offs0
            .iter()
            .copied()
            .take_while(|&d| d <= (first0 + 180).min(450))
            .last()
            .unwrap_or(first0)
    } else {
        first0
    };
    let p0 = copy_stepper(s0, cur_st);
    p0.advance_by_combat_ms(step0);
    total_ms += step0;

    let rem1 = MAX_INFLIGHT_PROBE_MS.saturating_sub(total_ms);
    let offs1 = p0.pending_active_cue_offsets_ms(rem1);
    let Some(&first1) = offs1.first() else {
        return [Some(&*p0), None, None];
    };
    let p1 = copy_stepper(s1, p0);
    if total_ms + first1 <= 1_350 {
        for _ in 0..6 {
            let rem = 1_350u64.saturating_sub(total_ms);
            if rem == 0 {
                break;
            }
            let next_offs = p1.pending_active_cue_offsets_ms(rem);
            let Some(&d) = next_offs.last() else {
                break;
            };
            p1.advance_by_combat_ms(d);
            total_ms += d;
        }
    } else {
        p1.advance_by_combat_ms(first1);
        total_ms += first1;
    }

    let rem2 = MAX_INFLIGHT_PROBE_MS.saturating_sub(total_ms);
    if rem2 == 0 || p1.pending_active_cue_offsets_ms(rem2).is_empty() {
        return [Some(&*p0), Some(&*p1), None];
    }
    let p2 = copy_stepper(s2, p1);
    for _ in 0..8 {
        let rem = MAX_INFLIGHT_PROBE_MS.saturating_sub(total_ms);
        if rem == 0 {
            break;
        }
        let next_offs = p2.pending_active_cue_offsets_ms(rem);
        let Some(&d) = next_offs.last() else {
            break;
        };
        p2.advance_by_combat_ms(d);
        total_ms += d;
    }
    [Some(&*p0), Some(&*p1), Some(&*p2)]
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

    for item in list {
        if out.len() < 3 {
            push_if_new(item.clone(), &mut out);
        }
        if is_clean_no_cancel(&item) {
            if clean_top.len() < 2 {
                push_if_new(item.clone(), &mut clean_top);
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

pub(in crate::combat::plan) fn resegment_unsplit_sustained_charge(
    charge_slice: &mut [ProgramInstruction],
    squad: &[SquadSlotStatic],
) {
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
            let slot_idx = crate::combat::operators::resolve_instruction_slot(
                squad,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
            .unwrap_or(0) as u8;
            let form_opt = inst.form_id.as_deref().and_then(|f| {
                if matches!(f, "" | "battle" | "combo" | "ult") {
                    None
                } else {
                    Some("derived")
                }
            });
            RawActionStep {
                slot_idx,
                action: inst.action,
                form_id: form_opt,
                cue: inst.cue,
                cue_value: inst.cue_value,
                hold_kind: inst.hold_kind,
                hold_ms: inst.hold_ms,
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
