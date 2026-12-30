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
    BlockDisposition, MoveBlock, MoveFlags, MoveList, SimMove, SimMoveList, StartView, StateTags,
    UnlockEvent,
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
    pub ult_cast_counts: [u8; 4],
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
    pub ready_forms_mask: u64,
    pub tags: StateTags,
    pub slot_tags: [StateTags; 4],
    /// Per-slot combo readiness stage (2 bits per slot):
    /// 0 = blocked by prerequisite/long cooldown, 1 = prerequisites met / armed awaiting trigger
    /// or final strikes, 2 = prompt active or combo immediately ready.
    pub combo_stages: u8,
}

impl ActionSpace {
    const BASE_BATTLE_MASK: u64 = FormId::BATTLE.mask_bit(0)
        | FormId::BATTLE.mask_bit(1)
        | FormId::BATTLE.mask_bit(2)
        | FormId::BATTLE.mask_bit(3);

    pub fn at(st: &SimStepper<'_>, moves: &mut SimMoveList) -> Self {
        let mut space = Self {
            tags: st.world.control_tags(),
            ..Self::default()
        };
        let n = st.squad().len().min(4);
        for slot in 0..n {
            let stags = st.state_tags(slot);
            space.slot_tags[slot] = stags;
            space.tags |= stags;
            let mut combo_stage: u8 = if st.world.active_prompt_for_slot(slot as u8).is_some() {
                2
            } else {
                0
            };
            st.describe_slot_moves(slot, st.world.has_plunge_field(), moves);
            for mv in moves.iter() {
                let bit = mv.form.mask_bit(slot as u8);
                match mv.disposition() {
                    BlockDisposition::Ready => {
                        space.reachable_forms_mask |= bit;
                        space.ready_forms_mask |= bit;
                    }
                    BlockDisposition::Waitable(_) => {
                        space.reachable_forms_mask |= bit;
                        if matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) {
                            space.ready_forms_mask |= bit;
                        }
                    }
                    BlockDisposition::External => {}
                }
                if mv.form == FormId::COMBO {
                    if matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. })) {
                        combo_stage = 2;
                    } else if st.world.combo_cd_remain_ms(slot) <= 2_500
                        && !matches!(
                            mv.block,
                            Some(
                                MoveBlock::NeedsPriorState { .. }
                                    | MoveBlock::NeedsField { .. }
                                    | MoveBlock::NeedsDamagePool
                                    | MoveBlock::AlreadyInStance { .. }
                                    | MoveBlock::DummyUnsupportedTrigger { .. }
                            )
                        )
                    {
                        combo_stage = combo_stage.max(1);
                    }
                }
            }
            space.combo_stages |= (combo_stage & 0b11) << (slot * 2);
        }
        space
    }

    pub fn union_with(self, other: Self) -> Self {
        let mut slot_tags = self.slot_tags;
        let mut combo_stages = 0u8;
        for s in 0..4 {
            slot_tags[s] |= other.slot_tags[s];
            let a = (self.combo_stages >> (s * 2)) & 0b11;
            let b = (other.combo_stages >> (s * 2)) & 0b11;
            combo_stages |= a.max(b) << (s * 2);
        }
        Self {
            reachable_forms_mask: self.reachable_forms_mask | other.reachable_forms_mask,
            ready_forms_mask: self.ready_forms_mask | other.ready_forms_mask,
            tags: self.tags | other.tags,
            slot_tags,
            combo_stages,
        }
    }

    pub fn unlocked_since(self, parent: Self) -> Self {
        let new_reachable = self.reachable_forms_mask & !parent.reachable_forms_mask;
        // Exclude SP-regen-only transitions on already-reachable base `FormId::BATTLE`
        // so ordinary SP ticks do not flood unlock diversity slots.
        let new_ready = (self.ready_forms_mask & !parent.ready_forms_mask)
            & !(Self::BASE_BATTLE_MASK & parent.reachable_forms_mask);
        let mut slot_tags = [StateTags::empty(); 4];
        let mut combo_stages = 0u8;
        for s in 0..4 {
            slot_tags[s] = self.slot_tags[s] - parent.slot_tags[s];
            let cur = (self.combo_stages >> (s * 2)) & 0b11;
            let prev = (parent.combo_stages >> (s * 2)) & 0b11;
            if cur > prev {
                combo_stages |= cur << (s * 2);
            }
        }
        Self {
            reachable_forms_mask: new_reachable,
            ready_forms_mask: new_ready,
            tags: self.tags - parent.tags,
            slot_tags,
            combo_stages,
        }
    }

    pub fn has_unlock(self) -> bool {
        self.reachable_forms_mask != 0
            || self.ready_forms_mask != 0
            || !self.tags.is_empty()
            || self.slot_tags.iter().any(|t| !t.is_empty())
            || self.combo_stages != 0
    }
}

pub(super) fn slot_ult_cast_counts(world: &crate::engine::world::WorldState) -> [u8; 4] {
    let mut counts = [0u8; 4];
    for (dst, sw) in counts.iter_mut().zip(world.active_slots().iter()) {
        *dst = sw.stats.ult_casts.min(u32::from(u8::MAX)) as u8;
    }
    counts
}

pub(super) fn spent_derived_forms_mask(steps: &[RawActionStep]) -> u64 {
    steps
        .iter()
        .filter_map(|s| s.form_id.map(|f| f.mask_bit(s.slot_idx)))
        .fold(0u64, |acc, bit| acc | bit)
}

#[inline]
pub(super) fn slot0_elem(squad: &[SquadSlotStatic]) -> Elem {
    squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element)
}

/// Returns a 4-bit mask of dense slots whose initial-state `FormId::COMBO` is gated by
/// a prerequisite (`NeedsPriorState` or `NeedsField`), so charge heuristics can credit
/// setup actions that arm non-final-strike combos without operator-specific checks.
pub(super) fn squad_combo_setup_mask(squad: &[SquadSlotStatic]) -> u8 {
    let s0_elem = slot0_elem(squad);
    let mut mask = 0u8;
    let mut scratch = SimMoveList::default();
    for (idx, slot) in squad.iter().enumerate().take(4) {
        let st = slot.kit.initial_state(StartView { hot_start: false });
        let view = slot.probe_world_view(idx as u8, s0_elem);
        slot.kit.describe_moves_only(&st, view, &mut scratch);
        if scratch.iter().any(|m| {
            m.form == FormId::COMBO
                && matches!(
                    m.block,
                    Some(MoveBlock::NeedsPriorState { .. } | MoveBlock::NeedsField { .. })
                )
        }) {
            mask |= 1u8 << idx;
        }
    }
    mask
}

/// Reconciles a step's derived-policy metadata against `child_st.last_derived_policy`
/// resolved at the exact press moment. Returns `false` if the resolved policy is `Forbid`.
pub(super) fn apply_executed_derived_policy(
    raw_step: &mut RawActionStep,
    child_st: &SimStepper<'_>,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    let Some((key, starts_chain)) = child_st.last_derived_policy else {
        raw_step.once_policy = None;
        raw_step.preferred_policy = None;
        return true;
    };
    let mode = policy_map.get(key).copied().unwrap_or_default();
    if mode == DerivedMovePolicyMode::Forbid {
        return false;
    }
    raw_step.once_policy =
        (starts_chain && mode == DerivedMovePolicyMode::OncePerRound).then_some(key);
    raw_step.preferred_policy = (mode == DerivedMovePolicyMode::Prefer).then_some(key);
    true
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

#[inline]
fn slot_within_inflight_energy_margin(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    max_eff: f64,
) -> bool {
    let Some(sw) = stepper.world.slot(slot_idx) else {
        return false;
    };
    let potential = i64::from(sw.spend_acc.start_milli)
        + i64::from(sw.spend_acc.flat_milli)
        + ((sw.spend_acc.total_base_milli() + 30_000) as f64 * max_eff).round() as i64;
    potential >= sw.ult_cost_milli
}

/// Checks whether pending in-flight active cues / `pending_sp_convert_milli` (without pressing
/// another button) bring at least one PrimaryCore to burst readiness within `MAX_INFLIGHT_PROBE_MS`.
/// Returns `Some(settled_probe)` when readiness arrives via in-flight settlement, or `None` if
/// already ready right now or still not ready after pending active cues settle.
pub(super) fn primary_ready_after_inflight_cues<'a>(
    stepper: &SimStepper<'a>,
    squad: &[SquadSlotStatic],
    envelopes: &[SlotChargeEnvelope; 4],
) -> Option<SimStepper<'a>> {
    if any_primary_core_ready(stepper, squad, envelopes) || !stepper.has_pending_active_cues() {
        return None;
    }
    let n = squad.len().min(4);
    let mut has_primary = false;
    let mut near_ready = false;
    for i in 0..n {
        if squad[i].role == ResolvedRole::PrimaryCore {
            has_primary = true;
            if slot_within_inflight_energy_margin(stepper, i, envelopes[i].max_eff) {
                near_ready = true;
                break;
            }
        }
    }
    if !has_primary {
        near_ready = slot_within_inflight_energy_margin(stepper, 0, envelopes[0].max_eff);
    }
    if !near_ready {
        return None;
    }
    let mut probe = stepper.clone();
    let max_end = probe
        .world
        .clock
        .combat_ms
        .saturating_add(MAX_INFLIGHT_PROBE_MS);
    for _ in 0..4 {
        if !probe.has_pending_active_cues() {
            break;
        }
        let rem = max_end.saturating_sub(probe.world.clock.combat_ms);
        if rem == 0 {
            break;
        }
        let Some(off) = probe.next_pending_active_cue_offset_ms(rem) else {
            break;
        };
        probe.advance_by_combat_ms(off);
        if any_primary_core_ready(&probe, squad, envelopes) {
            return Some(probe);
        }
    }
    None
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
    _ult_profile: &UltimateChargeProfile,
) -> bool {
    let slot = &stepper.squad()[slot_idx];
    if stepper.scenario() != ScenarioMode::Sustained || slot.role == ResolvedRole::PrimaryCore {
        return true;
    }
    let sw = &stepper.world.active_slots()[slot_idx];
    if sw.stats.ult_casts > 0 && stepper.world.clock.combat_ms < sw.ult_cd_until_ms {
        return false;
    }
    let max_eff = stepper
        .world
        .virtual_max_charge_eff
        .map_or(slot.panel.report.ult_charge_eff, |arr| arr[slot_idx]);
    if current_open_interval_req_eff(stepper, slot_idx) <= max_eff + 1e-4 {
        return true;
    }
    if !stepper.has_pending_active_cues()
        || !slot_within_inflight_energy_margin(stepper, slot_idx, max_eff)
    {
        return false;
    }
    let mut probe = stepper.clone();
    let max_end = probe
        .world
        .clock
        .combat_ms
        .saturating_add(MAX_INFLIGHT_PROBE_MS);
    for _ in 0..4 {
        if !probe.has_pending_active_cues() {
            break;
        }
        let rem = max_end.saturating_sub(probe.world.clock.combat_ms);
        let Some(off) = probe.next_pending_active_cue_offset_ms(rem) else {
            break;
        };
        probe.advance_by_combat_ms(off);
        if current_open_interval_req_eff(&probe, slot_idx) <= max_eff + 1e-4 {
            return true;
        }
    }
    false
}

pub(in crate::plan) fn has_unclosed_energy_locked_followup(
    stepper: &SimStepper<'_>,
    move_scratch: &mut SimMoveList,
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

pub(super) type StepperSlot<'a> = Option<Box<SimStepper<'a>>>;

pub(super) fn append_sustained_controller_closure<'a>(
    stepper: &mut SimStepper<'a>,
    next_prog_idx: usize,
    mut on_step: impl FnMut(RawActionStep),
    move_scratch: &mut MoveList,
    probe_scratch: &mut StepperSlot<'a>,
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

    let probe = copy_stepper(probe_scratch, stepper);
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

pub(super) fn moves_have_active_non_pool_chain_continuation(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    moves: &SimMoveList,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    moves.iter().any(|m| {
        m.form != FormId::PLUNGE
            && !m.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
            && !matches!(m.disposition(), BlockDisposition::External)
            && stepper.form_policy(slot_idx, m.form).is_some_and(|p| {
                !p.starts_chain && policy_map.get(p.key) != Some(&DerivedMovePolicyMode::Forbid)
            })
    })
}

pub(super) fn slot_has_active_non_pool_chain_continuation(
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    move_scratch: &mut SimMoveList,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    stepper.describe_slot_moves(slot_idx, false, move_scratch);
    moves_have_active_non_pool_chain_continuation(stepper, slot_idx, move_scratch, policy_map)
}

pub(super) fn find_immediate_precise_followup(
    cur_st: &SimStepper<'_>,
    probes: [Option<&SimStepper<'_>>; 3],
    last_step: Option<&RawActionStep>,
    section: SectionKind,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    move_scratch: &mut SimMoveList,
    probe_list: &mut SimMoveList,
) -> Option<RawActionStep> {
    let n = cur_st.squad().len().min(4);
    let now_cb = cur_st.world.clock.combat_ms;
    let preferred_slot = last_step.map(|s| usize::from(s.slot_idx));
    let check_slot = |slot_idx: usize,
                      move_scratch: &mut SimMoveList,
                      probe_list: &mut SimMoveList|
     -> Option<RawActionStep> {
        if !cur_st.squad()[slot_idx].kit.has_precise_followup() {
            return None;
        }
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
    stepper
        .world
        .buffs
        .iter()
        .any(|b| usize::from(b.owner_slot) == slot_idx && b.expires_combat_ms > now + 2_500)
        || stepper
            .world
            .active_fields
            .iter()
            .any(|f| usize::from(f.owner_slot) == slot_idx && f.expires_combat_ms > now + 2_500)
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

fn controller_final_strike_profile(
    world: &crate::engine::world::WorldState,
    squad: &[SquadSlotStatic],
    ctrl_idx: usize,
) -> (bool, f64, crate::operators::FinalStrikeCapability) {
    let Some(ctrl_static) = squad.get(ctrl_idx) else {
        return (false, 0.0, crate::operators::FinalStrikeCapability::empty());
    };
    let spec = ctrl_static.kit.attack_chain_spec(
        &world.active_slots()[ctrl_idx].local_state,
        world.clock.combat_ms,
    );
    let mut has_fs = false;
    let mut max_fs_poise = 0.0_f64;
    for stage in &spec.stages[..usize::from(spec.stage_count).min(6)] {
        if stage.is_final_strike {
            has_fs = true;
            max_fs_poise = max_fs_poise.max(stage.poise);
        }
    }
    if !has_fs {
        return (false, 0.0, crate::operators::FinalStrikeCapability::empty());
    }
    let mut caps = crate::operators::FinalStrikeCapability::empty();
    for (m, member) in squad.iter().enumerate() {
        if !member.kit.has_controller_final_strike_effects() {
            continue;
        }
        let mut view = world.make_move_world_view(m, squad);
        view.controller_slot = ctrl_idx as u8;
        caps = caps.union(
            member
                .kit
                .controller_final_strike_effects(&world.active_slots()[m].local_state, view),
        );
    }
    if max_fs_poise > 0.0 {
        caps = caps.union(crate::operators::FinalStrikeCapability::DEALS_POISE);
    }
    (true, max_fs_poise, caps)
}

fn fs_profile_can_trigger_ally(
    world: &crate::engine::world::WorldState,
    squad: &[SquadSlotStatic],
    ctrl_idx: usize,
    has_fs: bool,
    max_fs_poise: f64,
    caps: crate::operators::FinalStrikeCapability,
    ally_idx: usize,
) -> bool {
    if !has_fs {
        return false;
    }
    let trigger = squad[ally_idx].kit.combo_trigger();
    if trigger == crate::api::ComboTriggerKind::TargetStaggered {
        let t = &world.target;
        if t.stagger_until_ms <= world.clock.combat_ms
            && (t.poise_max <= 0.0 || t.poise_current + max_fs_poise < t.poise_max)
        {
            return false;
        }
    }
    let mut view = if trigger == crate::api::ComboTriggerKind::FinalStrikePhysVulnOrFracture {
        world.make_world_view(ctrl_idx, squad)
    } else {
        world.make_move_world_view(ctrl_idx, squad)
    };
    view.controller_slot = ctrl_idx as u8;
    caps.can_satisfy_combo_trigger(trigger, &view)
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

    // 2. Allow switching back to the initial controller after a takeover/temporary switch,
    //    or switching to an ally whose Final Strike genuinely unlocks an ally Combo that
    //    the current controller cannot trigger.
    let recent_switch = steps.iter().rev().take(6).any(|s| {
        s.action == InstructionActionKind::SwitchController
            && now < s.press_combat_ms.saturating_add(3_500)
    });
    if recent_switch {
        return out;
    }
    let init_ctrl = stepper.world.initial_controller_slot;
    if cur_ctrl != usize::from(init_ctrl)
        && usize::from(init_ctrl) < n
        && stepper.can_switch_controller_to(init_ctrl as usize)
    {
        out.push(init_ctrl);
    }
    let (cur_has_fs, cur_fs_poise, cur_fs_caps) =
        controller_final_strike_profile(&stepper.world, squad, cur_ctrl);
    for (i, s) in squad.iter().enumerate().take(n) {
        if i == cur_ctrl || out.contains(&(i as u8)) || !stepper.can_switch_controller_to(i) {
            continue;
        }
        let (cand_has_fs, cand_fs_poise, cand_fs_caps) =
            controller_final_strike_profile(&stepper.world, squad, i);
        let unlocks_ally_combo = cand_has_fs
            && (0..n).any(|ally| {
                stepper.world.combo_cd_remain_ms(ally) <= 2_500
                    && stepper.world.active_prompt_for_slot(ally as u8).is_none()
                    && fs_profile_can_trigger_ally(
                        &stepper.world,
                        squad,
                        i,
                        cand_has_fs,
                        cand_fs_poise,
                        cand_fs_caps,
                        ally,
                    )
                    && !fs_profile_can_trigger_ally(
                        &stepper.world,
                        squad,
                        cur_ctrl,
                        cur_has_fs,
                        cur_fs_poise,
                        cur_fs_caps,
                        ally,
                    )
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
    stepper: &SimStepper<'_>,
    slot_idx: usize,
    form: FormId,
) -> bool {
    let link_stacks = stepper.world.link_stacks;
    if link_stacks == 0 || !matches!(form, FormId::BATTLE | FormId::ULTIMATE) {
        return false;
    }
    let squad = stepper.squad();
    if !squad
        .get(slot_idx)
        .is_some_and(|s| s.role == ResolvedRole::PureSupport)
    {
        return false;
    }
    let now = stepper.world.clock.combat_ms;
    let link_exp_ms = stepper
        .world
        .link_expiries
        .get(usize::from(link_stacks - 1))
        .copied()
        .map(u64::from)
        .unwrap_or(0);
    let link_rem_ms = link_exp_ms.saturating_sub(now);
    if link_rem_ms <= 650 {
        return false;
    }
    squad.iter().enumerate().any(|(i, s)| {
        s.role != ResolvedRole::PureSupport
            && (stepper.world.sp_milli >= 75_000
                || link_rem_ms >= 3_500
                || (stepper.world.effective_energy_milli(i)
                    >= stepper.world.active_slots()[i].ult_cost_milli
                    && stepper.world.active_slots()[i].ult_cd_until_ms <= link_exp_ms))
    })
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
    let s0_elem = slot0_elem(squad);
    let mut mask = 0;
    let mut scratch = SimMoveList::default();
    for (i, slot) in squad.iter().enumerate() {
        let state = slot.kit.initial_state(StartView { hot_start: false });
        let view = slot.probe_world_view(i as u8, s0_elem);
        slot.kit.describe_moves_only(&state, view, &mut scratch);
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
    let s0_elem = slot0_elem(squad);
    let mut out = [None; 4];
    let mut scratch = SimMoveList::default();
    for (idx, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(idx as u8, s0_elem);

        s.kit.describe_moves_only(&st, view, &mut scratch);
        out[idx] = setup_priority(&scratch);
    }
    out
}

fn setup_priority_for_move(mv: &SimMove) -> Option<u8> {
    if mv.form != FormId::BATTLE {
        return None;
    }
    if mv.flags.contains(MoveFlags::OPENS_DAMAGE_POOL) {
        Some(2)
    } else if mv.sp_cost_milli <= 50_000 && mv.tags.contains(StateTags::PRESERVE_CHAIN) {
        Some(1)
    } else {
        None
    }
}

fn setup_priority(moves: &SimMoveList) -> Option<u8> {
    moves
        .iter()
        .find(|m| m.form == FormId::BATTLE)
        .and_then(setup_priority_for_move)
}

pub(super) fn missing_opening_setup_with_priority(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    pred: impl Fn(u8) -> bool,
) -> Option<(usize, InstructionActionKind, FormId)> {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = SimMoveList::default();
    let mut best: Option<(u8, usize, InstructionActionKind, FormId)> = None;
    for (idx, _s) in squad.iter().enumerate().take(4) {
        stepper.describe_slot_moves(idx, false, &mut scratch);
        for mv in scratch.iter() {
            let Some(priority) = setup_priority_for_move(mv) else {
                continue;
            };
            if !pred(priority) {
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
    let mut scratch = SimMoveList::default();
    let mut count = 0usize;
    for idx in 0..squad.len().min(4) {
        let has_pool = stepper
            .world
            .target
            .damage_pools
            .iter()
            .any(|p| p.owner_slot == idx as u8 && p.expires_combat_ms > now);
        if has_pool {
            continue;
        }
        stepper.describe_slot_moves(idx, false, &mut scratch);
        if scratch.iter().any(|m| {
            m.form == FormId::BATTLE
                && m.sp_cost_milli <= 50_000
                && m.tags.contains(StateTags::PRESERVE_CHAIN)
                && matches!(m.block, Some(MoveBlock::AlreadyInStance { .. }))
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
    pub(super) impacts: [StepperSlot<'a>; 3],
    pub(super) preview: StepperSlot<'a>,
    pub(super) child: StepperSlot<'a>,
    pub(super) moves: SimMoveList,
    pub(super) probe_list: SimMoveList,
    pub(super) exec: MoveList,
}

pub(super) fn enumerate_legal_edges(
    st: &SimStepper<'_>,
    slot_idx: usize,
    include_plunge: bool,
    impacts: [Option<&SimStepper<'_>>; 3],
    moves: &mut SimMoveList,
    probe_list: &mut SimMoveList,
) {
    st.describe_slot_moves(slot_idx, include_plunge, moves);
    include_impact_unlocks(slot_idx, include_plunge, moves, impacts, probe_list);
}

// Sample the scheduled impacts themselves. Keep the unadvanced parent for
// execution so off-field actions can still overlap an in-flight attack.
pub(super) fn impact_states<'s, 'a>(
    st: &SimStepper<'a>,
    scratch: &'s mut [StepperSlot<'a>; 3],
) -> [Option<&'s SimStepper<'a>>; 3] {
    if !st.has_pending_active_cues() {
        return [None; 3];
    }
    let mut states = [None; 3];
    let mut remaining = MAX_INFLIGHT_PROBE_MS;
    for (i, buf) in scratch.iter_mut().enumerate() {
        let source = if i == 0 { st } else { states[i - 1].unwrap() };
        let Some(at) = (if i == 2 {
            source
                .pending_active_cue_offsets_ms(remaining)
                .last()
                .copied()
        } else {
            source.next_pending_active_cue_offset_ms(remaining)
        }) else {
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
    moves: &mut SimMoveList,
    impacts: [Option<&SimStepper<'_>>; 3],
    scratch: &mut SimMoveList,
) {
    let Some(first) = impacts[0] else {
        return;
    };
    if !first.squad()[slot].kit.has_derived_forms()
        && !moves.iter().any(|m| {
            matches!(
                m.disposition(),
                BlockDisposition::External | BlockDisposition::Waitable(UnlockEvent::InflightDrain)
            )
        })
    {
        return;
    }
    for st in impacts.into_iter().flatten() {
        st.describe_slot_moves(slot, plunge, scratch);
        for &mv in &scratch.items {
            if matches!(mv.disposition(), BlockDisposition::External) {
                continue;
            }
            if let Some(current) = moves.items.iter_mut().find(|e| e.form == mv.form) {
                if matches!(
                    current.disposition(),
                    BlockDisposition::External
                        | BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                ) && !matches!(
                    mv.disposition(),
                    BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                ) {
                    *current = mv;
                }
            } else {
                moves.items.push(mv);
            }
        }
    }
}

pub(super) fn copy_stepper<'s, 'a>(
    scratch: &'s mut StepperSlot<'a>,
    source: &SimStepper<'a>,
) -> &'s mut SimStepper<'a> {
    match scratch {
        Some(stepper) => {
            (**stepper).clone_from(source);
            stepper
        }
        None => scratch.insert(Box::new(source.clone())),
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
                && x.ult_cast_counts == item.ult_cast_counts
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

/// Strict `OncePerRound` check evaluated against the final `charge_rounds` partition
/// (used at checkpoints and terminals).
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

/// Prefix-safe `OncePerRound` check for growing Sustained free-form charge sequences:
/// does not prematurely reject `[A, B, C, A]` before `B, C` can close the second round,
/// while still rejecting back-to-back or already-closed same-round duplicates.
pub(super) fn charge_policies_allow_prefix(
    steps: &[RawActionStep],
    priorities: &[Option<u8>; 4],
    scenario: ScenarioMode,
) -> bool {
    if charge_policies_allow(steps, priorities, scenario) {
        return true;
    }
    if scenario != ScenarioMode::Sustained {
        return false;
    }
    let Some(last) = steps.last() else {
        return true;
    };
    if last.template_round != 0 {
        return false;
    }
    let Some(last_key) = last.once_policy else {
        return false;
    };
    // Only defer when the prefix before `last` itself had no earlier finalized violation
    // and `last` is separated from its prior occurrence by at least 2 intervening actions
    // (enough to begin a new recurring round).
    let prev_pos = steps[..steps.len() - 1]
        .iter()
        .rposition(|s| s.once_policy == Some(last_key));
    let Some(prev_idx) = prev_pos else {
        return false;
    };
    if steps.len() - 1 - prev_idx < 2 {
        return false;
    }
    // Check that all steps before `prev_idx + 1` do not already violate `OncePerRound`
    // in a closed round.
    let (_, rounds) = charge_rounds(steps, priorities);
    let last_round = rounds[steps.len() - 1];
    for (i, step) in steps[..steps.len() - 1].iter().enumerate() {
        if let Some(key) = step.once_policy
            && rounds[i] != last_round
            && steps[..i]
                .iter()
                .zip(&rounds)
                .any(|(s, &r)| r == rounds[i] && s.once_policy == Some(key))
        {
            return false;
        }
    }
    // Ensure there isn't already a 3rd duplicate inside the same tentative trailing round.
    steps[..steps.len() - 1]
        .iter()
        .zip(&rounds)
        .filter(|(s, r)| **r == last_round && s.once_policy == Some(last_key))
        .count()
        <= 1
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

    #[test]
    fn action_space_distinguishes_ready_from_waitable_and_tracks_slot_tags_and_combo_stages() {
        let mut parent = ActionSpace {
            reachable_forms_mask: FormId::BATTLE.mask_bit(0)
                | FormId::COMBO.mask_bit(1)
                | FormId::ULTIMATE.mask_bit(0),
            ready_forms_mask: 0,
            tags: StateTags::ENHANCED_BASIC,
            slot_tags: [
                StateTags::ENHANCED_BASIC,
                StateTags::empty(),
                StateTags::empty(),
                StateTags::empty(),
            ],
            combo_stages: 0b01 << 2, // slot 1 armed, slot 2 blocked
        };

        // Ordinary SP regen turning already-reachable base Battle into Ready must NOT be noise.
        let mut sp_only = parent;
        sp_only.ready_forms_mask |= FormId::BATTLE.mask_bit(0);
        assert!(!sp_only.unlocked_since(parent).has_unlock());

        // Transitioning Waitable Combo -> Ready registers as an unlock.
        let mut combo_ready = parent;
        combo_ready.ready_forms_mask |= FormId::COMBO.mask_bit(1);
        combo_ready.combo_stages = 0b10 << 2;
        let d_combo = combo_ready.unlocked_since(parent);
        assert!(d_combo.has_unlock());
        assert_ne!(d_combo.ready_forms_mask & FormId::COMBO.mask_bit(1), 0);
        assert_eq!((d_combo.combo_stages >> 2) & 0b11, 2);

        // Arming a prerequisite-gated combo (stage 0 -> 1 on slot 2) registers as an unlock.
        let mut armed = parent;
        armed.combo_stages |= 0b01 << 4;
        assert!(armed.unlocked_since(parent).has_unlock());

        // Second slot gaining a tag already present on slot 0 registers via per-slot `slot_tags`.
        let mut second_tag = parent;
        second_tag.slot_tags[1] = StateTags::ENHANCED_BASIC;
        second_tag.tags |= StateTags::ENHANCED_BASIC;
        let d_tag = second_tag.unlocked_since(parent);
        assert!(d_tag.has_unlock());
        assert!(d_tag.slot_tags[1].contains(StateTags::ENHANCED_BASIC));

        // `union_with` takes the per-slot max combo stage and unions masks/tags.
        parent = parent.union_with(combo_ready);
        assert_eq!((parent.combo_stages >> 2) & 0b11, 2);
        assert_ne!(parent.ready_forms_mask & FormId::COMBO.mask_bit(1), 0);
    }

    #[test]
    fn setup_priority_inspects_base_battle_not_zero_sp_cancel_form() {
        let mut moves = SimMoveList::default();
        let mut base = crate::operators::MoveEntry::<()>::new(
            ActionButton::Battle,
            FormId::BATTLE,
            420,
            180,
            None,
        );
        base.mv.sp_cost_milli = 100_000;
        base.mv.tags.insert(StateTags::PRESERVE_CHAIN);
        let mut cancel = crate::operators::MoveEntry::<()>::new(
            ActionButton::Battle,
            FormId::DERIVED_0,
            260,
            0,
            None,
        );
        cancel.mv.sp_cost_milli = 0;
        cancel.mv.tags.insert(StateTags::PRESERVE_CHAIN);
        moves.items.push(base.mv);
        moves.items.push(cancel.mv);

        // A 0-SP derived cancel form must NOT misclassify a standard 100-SP base Battle as priority 1.
        assert_eq!(setup_priority(&moves), None);

        // A low-SP (<= 50 SP) PRESERVE_CHAIN base Battle (persistent toggle stance) is priority 1.
        moves.items[0].sp_cost_milli = 25_000;
        assert_eq!(setup_priority(&moves), Some(1));

        // A base Battle that opens a damage pool is priority 2.
        moves.items[0].sp_cost_milli = 100_000;
        moves.items[0].flags.insert(MoveFlags::OPENS_DAMAGE_POOL);
        assert_eq!(setup_priority(&moves), Some(2));
    }

    #[test]
    fn charge_policies_allow_prefix_defers_trailing_round_start_until_checkpoint() {
        let mut a = charge_step(Battle, 0);
        a.once_policy = Some("demo_once");
        let b = charge_step(Combo, 0);
        let c = charge_step(Battle, 1);

        // Back-to-back duplicate within a multi-step round is rejected immediately.
        assert!(!charge_policies_allow_prefix(
            &[b.clone(), a.clone(), a.clone()],
            &[None; 4],
            ScenarioMode::Sustained
        ));

        // Trailing `[A, B, C, A]` is allowed while growing the prefix,
        // rejected if frozen immediately as a checkpoint, and accepted once `[B, C]` closes round 2.
        let growing = [a.clone(), b.clone(), c.clone(), a.clone()];
        assert!(charge_policies_allow_prefix(
            &growing,
            &[None; 4],
            ScenarioMode::Sustained
        ));
        assert!(!charge_policies_allow(
            &growing,
            &[None; 4],
            ScenarioMode::Sustained
        ));

        let closed = [a.clone(), b.clone(), c.clone(), a, b, c];
        assert!(charge_policies_allow(
            &closed,
            &[None; 4],
            ScenarioMode::Sustained
        ));
    }

    #[test]
    fn prune_pareto_distinguishes_per_slot_ult_counts_and_spent_forms() {
        let mk = |score: f64, ults: [u8; 4], form_sig: u64| CompletedTrajectory {
            steps: vec![charge_step(Battle, 0)],
            eval_score: score,
            charge_profile_bucket: 0,
            peak_requirements: [1.0; 4],
            form_signature: form_sig,
            ult_cast_counts: ults,
        };
        let list = vec![
            mk(100.0, [1, 0, 0, 0], 0),
            mk(95.0, [0, 1, 0, 0], 0),
            mk(90.0, [2, 0, 0, 0], 0),
            mk(85.0, [1, 0, 0, 0], FormId::DERIVED_0.mask_bit(0)),
            // Strictly dominated duplicate with identical ult vector + spent form signature.
            mk(80.0, [1, 0, 0, 0], 0),
        ];
        let kept = prune_pareto_trajectories(list, 8);
        assert_eq!(kept.len(), 4);
        assert!(kept.iter().any(|t| t.ult_cast_counts == [0, 1, 0, 0]));
        assert!(kept.iter().any(|t| t.ult_cast_counts == [2, 0, 0, 0]));
        assert!(
            kept.iter()
                .any(|t| t.form_signature == FormId::DERIVED_0.mask_bit(0))
        );
    }

    #[test]
    fn finalize_synthesized_programs_returns_empty_without_dummy_fallback() {
        let out = finalize_synthesized_programs(&[], ScenarioMode::Sustained, Vec::new());
        assert!(out.is_empty());
    }
}
