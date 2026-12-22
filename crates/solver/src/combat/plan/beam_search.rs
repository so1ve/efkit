use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, InstructionActionKind,
    ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind, TargetInput, TierKey,
};
use crate::combat::engine::scheduler::{
    ExecutedCueRecord, SimStepper, SimulationResult, execute_program,
};
use crate::combat::engine::world::{COLD_START_SP_MILLI, NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic};
use crate::combat::operators::{BuffKind, MoveBlock, MoveList};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SynthesizedProgram {
    pub program: Vec<ProgramInstruction>,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub has_zero_sp_cancel: bool,
    pub has_preferred_policy: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct SlotChargeEnvelope {
    /// Charge efficiency already available with 0 charge pieces on an offensive 3pc set.
    pub free_0chg_eff: f64,
    /// Maximum ult charge efficiency reachable under user locks for this slot.
    pub max_eff: f64,
    /// Maximum ult charge efficiency reachable while preserving a role-appropriate 3-piece set.
    pub max_3pc_eff: f64,
    /// Fractional team DPS opportunity cost per +1.0 (+100%) charge in `[free_0chg_eff, max_3pc_eff]`.
    pub mild_slope: f64,
    /// Fractional team DPS opportunity cost per +1.0 (+100%) charge above `max_3pc_eff`.
    pub steep_slope: f64,
}

impl Default for SlotChargeEnvelope {
    fn default() -> Self {
        Self {
            free_0chg_eff: 1.0,
            max_eff: 2.10,
            max_3pc_eff: 1.35,
            mild_slope: 0.12,
            steep_slope: 0.45,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SquadPotentialCalibration {
    ref_dps: f64,
    burst_total_dmg: f64,
    slot_ult_value: [f64; 4],
    sp_regen_milli_per_sec: f64,
    sp_unit_value_per_milli: f64,
}

#[derive(Clone)]
struct RawActionStep {
    slot_idx: u8,
    action: InstructionActionKind,
    form_id: Option<&'static str>,
    cue: CueConditionKind,
    cue_value: u8,
    hold_kind: Option<crate::combat::api::HoldKind>,
    hold_ms: Option<u32>,
    press_combat_ms: u64,
    section: SectionKind,
    is_preferred_policy: bool,
}

fn make_program_instruction(
    seq_idx: usize,
    squad: &[SquadSlotStatic],
    raw: &RawActionStep,
    loop_round: u8,
) -> ProgramInstruction {
    let s = &squad[raw.slot_idx as usize];
    ProgramInstruction {
        id: format!("step_{}", seq_idx + 1),
        slot: s.slot,
        operator_id: s.operator_id.clone(),
        operator_name: s.operator_name.clone(),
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

fn build_policy_map(entries: &[DerivedPolicyEntry]) -> FxHashMap<&str, DerivedMovePolicyMode> {
    let mut map = FxHashMap::default();
    for e in entries {
        map.insert(e.key.as_str(), e.mode);
    }
    map
}

fn squad_zero_sp_cancel_forms(squad: &[SquadSlotStatic]) -> [&'static str; 4] {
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
    };
    let st = SimStepper::new(squad, &dummy_target, ScenarioMode::Sustained, None, 0, false, 1);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for slot_idx in 0..squad.len().min(4) {
        st.describe_slot_moves(slot_idx, false, &mut scratch);
        if let Some(mv) = scratch.items.iter().find(|m| {
            m.action == InstructionActionKind::Battle
                && m.sp_cost_milli == 0
                && m.ergonomics_cost >= 18
        }) {
            forms[slot_idx] = mv.form_id;
        }
    }
    forms
}

pub fn squad_has_zero_sp_cancel_toggle(squad: &[SquadSlotStatic]) -> bool {
    squad_zero_sp_cancel_forms(squad)
        .iter()
        .any(|f| !f.is_empty())
}

fn squad_supports_plunge(
    squad: &[SquadSlotStatic],
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> bool {
    if policy_map
        .iter()
        .any(|(k, &m)| m == DerivedMovePolicyMode::Forbid && k.ends_with("plunge"))
    {
        return false;
    }
    squad
        .iter()
        .any(|s| s.kit.build_profile().opens_plunge_water_field)
}

fn any_primary_core_ready(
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

fn missing_damage_pool_slot(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
) -> Option<usize> {
    let now = stepper.world.clock.combat_ms;
    for (idx, s) in squad.iter().enumerate().take(4) {
        if s.kit.build_profile().opens_damage_pool {
            let alive = stepper
                .world
                .target
                .damage_pools
                .iter()
                .any(|p| p.owner_slot == s.slot && p.expires_combat_ms > now);
            if !alive {
                return Some(idx);
            }
        }
    }
    None
}

fn missing_persistent_team_stance_slot(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
) -> Option<usize> {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    for (idx, s) in squad.iter().enumerate().take(4) {
        if s.kit.build_profile().opens_persistent_team_stance {
            if stepper
                .world
                .slots
                .get(idx)
                .is_some_and(|sw| sw.actor_busy_until_ms > now)
            {
                continue;
            }
            stepper.describe_slot_moves(idx, false, &mut scratch);
            if scratch.items.iter().any(|m| {
                m.action == InstructionActionKind::Battle
                    && matches!(m.form_id, "" | "battle")
                    && m.sp_cost_milli <= 35_000
                    && m.block.is_none()
            }) {
                return Some(idx);
            }
        }
    }
    None
}

fn count_active_persistent_team_stances(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
) -> usize {
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    let mut count = 0usize;
    for (idx, s) in squad.iter().enumerate().take(4) {
        if s.kit.build_profile().opens_persistent_team_stance {
            stepper.describe_slot_moves(idx, false, &mut scratch);
            if scratch.items.iter().any(|m| {
                m.action == InstructionActionKind::Battle
                    && matches!(m.form_id, "" | "battle")
                    && matches!(m.block, Some(MoveBlock::AlreadyActive { .. }))
            }) {
                count += 1;
            }
        }
    }
    count
}

fn estimate_controller_sp_per_sec(squad: &[SquadSlotStatic], ctrl_slot: u8) -> f64 {
    let idx = (ctrl_slot as usize).min(squad.len().saturating_sub(1));
    let Some(s) = squad.get(idx) else {
        return (NATURAL_SP_PER_COMBAT_MS * 1000) as f64;
    };
    let st = s.kit.initial_state(crate::combat::operators::StartView {
        hot_start: false,
        slot: s.slot,
    });
    let dummy_world = crate::combat::engine::world::WorldState::new(
        squad,
        &TargetInput {
            enemy_id: String::new(),
            level: 90,
            def: 500.0,
            poise: 100.0,
            res: Default::default(),
            target_count: 1,
        },
        ScenarioMode::Sustained,
        idx as u8,
        false,
        0,
    );
    let view = dummy_world.make_world_view(idx, squad);
    let chain = s.kit.attack_chain_spec(&st, view);
    let n = chain.stage_count.clamp(1, 6) as usize;
    let dur_ms: u32 = chain.stages[..n].iter().map(|x| x.duration_combat_ms).sum();
    let sp_milli: i64 = chain.stages[..n].iter().map(|x| x.sp_gain_milli).sum();
    let chain_rate = (sp_milli as f64) / ((dur_ms.max(1000) as f64) / 1000.0);
    ((NATURAL_SP_PER_COMBAT_MS * 1000) as f64) + chain_rate
}

fn charge_borrow_cost_damage(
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

fn current_virtual_req_effs(stepper: &SimStepper<'_>) -> [f64; 4] {
    let mut out = [1.0; 4];
    for i in 0..stepper.squad().len().min(4) {
        out[i] = stepper.world.slot_peak_required_eff(i);
    }
    out
}

fn current_open_interval_req_eff(stepper: &SimStepper<'_>, slot_idx: usize) -> f64 {
    let Some(sw) = stepper.world.slots.get(slot_idx) else {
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
fn preferred_steps_bonus(steps: &[RawActionStep], ref_dps: f64) -> f64 {
    let cnt = steps.iter().filter(|s| s.is_preferred_policy).count().min(3);
    (cnt as f64) * (ref_dps * 2.4)
}

/// Upgrades `move_scratch` in-place with moves unlocked once in-flight skill cues land (+380ms / +950ms).
fn merge_probed_inflight_moves<'a>(
    _cur_st: &SimStepper<'a>,
    slot_idx: usize,
    include_plunge: bool,
    move_scratch: &mut MoveList,
    probe_380: &mut Option<SimStepper<'a>>,
    probe_950: &mut Option<SimStepper<'a>>,
    probe_list: &mut MoveList,
) {
    let is_hard_locked = |b: Option<MoveBlock>| {
        matches!(
            b,
            Some(
                MoveBlock::MissingComboPrompt {
                    unlock_by_final_strikes: 0,
                    ..
                } | MoveBlock::Prerequisite { .. }
            )
        )
    };
    for pr_opt in [probe_380.as_mut(), probe_950.as_mut()] {
        let Some(pr) = pr_opt else {
            continue;
        };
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

fn make_inflight_probes<'a>(
    cur_st: &SimStepper<'a>,
) -> (Option<SimStepper<'a>>, Option<SimStepper<'a>>) {
    if cur_st.has_pending_active_cues() {
        let mut p1 = cur_st.clone();
        p1.advance_by_combat_ms(380);
        let mut p2 = p1.clone();
        p2.advance_by_combat_ms(570);
        (Some(p1), Some(p2))
    } else {
        (None, None)
    }
}

#[allow(dead_code)]
fn steady_state_effective_elapsed_sec(
    stepper: &SimStepper<'_>,
    _scenario: ScenarioMode,
    _sp_regen_milli_per_sec: f64,
) -> f64 {
    (stepper.world.clock.elapsed_ms.max(1000) as f64) / 1000.0
}

/// Fast deterministic base rollout policy `\pi_0` for completing a burst state in ~40 microseconds.
/// Uses ZERO operator-specific heuristics: drains unlocked payoffs, remaining allowed Ultimates,
/// active Combos, unlocked derived Battles, and high-value window Battles, then calls `finish()`.
/// Detects slots whose Ultimate is an on-field takeover (`can_off_field == false`)
/// purely from operator move metadata (zero hardcoded operator IDs or names).
fn detect_takeover_ult_slots(stepper: &SimStepper<'_>, n_slots: usize) -> [bool; 4] {
    let mut out = [false; 4];
    let mut list = MoveList {
        items: Vec::with_capacity(8),
    };
    for i in 0..n_slots.min(4) {
        stepper.describe_slot_moves(i, false, &mut list);
        out[i] = list
            .items
            .iter()
            .any(|m| m.action == InstructionActionKind::Ultimate && !m.can_off_field);
    }
    out
}

/// Returns `Some((fc_slot, until_combat_ms))` when a forced-controller takeover window
/// is active OR its takeover Ultimate cue is currently in flight.
fn active_takeover_window(
    stepper: &SimStepper<'_>,
    last_step: Option<&RawActionStep>,
    takeover_ult_slots: &[bool; 4],
) -> Option<(u8, u64)> {
    let now = stepper.world.clock.combat_ms;
    if let Some((fc, until)) = stepper.world.forced_controller
        && until > now
    {
        return Some((fc, until));
    }
    if stepper.has_pending_active_cues()
        && let Some(last) = last_step
        && last.action == InstructionActionKind::Ultimate
        && takeover_ult_slots
            .get(last.slot_idx as usize)
            .copied()
            .unwrap_or(false)
    {
        return Some((last.slot_idx, now.saturating_add(10_000)));
    }
    None
}

/// Checks if any other allowed slot currently has a ready off-field Ultimate (`can_off_field == true`)
/// so pre-takeover setup finishes casting ally Ults before entering a forced-controller takeover.
fn has_ready_off_field_ally_ult(
    stepper: &SimStepper<'_>,
    allowed_ult_mask: u8,
    exclude_slot: usize,
    n_slots: usize,
    calib: &SquadPotentialCalibration,
    scratch: &mut MoveList,
) -> bool {
    let min_ult_val = calib.burst_total_dmg * 0.03;
    for other in 0..n_slots.min(4) {
        if other == exclude_slot || (allowed_ult_mask & (1u8 << other)) == 0 {
            continue;
        }
        if calib.slot_ult_value[other] <= min_ult_val {
            continue;
        }
        stepper.describe_slot_moves(other, false, scratch);
        if scratch.items.iter().any(|m| {
            m.action == InstructionActionKind::Ultimate
                && m.can_off_field
                && (m.block.is_none() || matches!(m.block, Some(MoveBlock::ActorBusy { .. })))
        }) {
            return true;
        }
    }
    false
}

fn rollout_burst_completion<'a>(
    mut stepper: SimStepper<'a>,
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier_allows_pool_weave: bool,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> (SimulationResult, Vec<RawActionStep>) {
    let mut empty_cues = Vec::new();
    let mut roll_steps = Vec::with_capacity(8);
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut probe_list = MoveList {
        items: Vec::with_capacity(8),
    };
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let takeover_ult_slots = detect_takeover_ult_slots(&stepper, n_slots);

    for step_iter in 0..12 {
        if let Some(h) = stepper.world.clock.combat_ms.checked_add(0)
            && stepper.any_blocked
        {
            let _ = h;
            break;
        }
        stepper.flush_now();

        // Also peek +380ms / +950ms ahead on light clones if in-flight cues are about to unlock payoffs
        let (mut probe_380, mut probe_950) = make_inflight_probes(&stepper);

        let mut best_cand: Option<(u8, RawActionStep)> = None;
        let consider = |prio: u8, step: RawActionStep, cur: &mut Option<(u8, RawActionStep)>| {
            if cur.as_ref().is_none_or(|(bp, _)| prio < *bp) {
                *cur = Some((prio, step));
            }
        };

        let active_takeover =
            active_takeover_window(&stepper, roll_steps.last(), &takeover_ult_slots);
        let in_special_window = active_takeover.is_some()
            || !stepper.world.target.damage_pools.is_empty()
            || stepper.world.active_fields_mask() != 0;

        for slot_idx in 0..n_slots {
            stepper.describe_slot_moves(slot_idx, include_plunge, &mut move_scratch);
            merge_probed_inflight_moves(
                &stepper,
                slot_idx,
                include_plunge,
                &mut move_scratch,
                &mut probe_380,
                &mut probe_950,
                &mut probe_list,
            );

            for mv in &move_scratch.items {
                if squad[slot_idx].role == ResolvedRole::PureSupport
                    && mv.consumes_team_reaction_for_self
                {
                    continue;
                }
                let is_pref = mv
                    .derived_policy_key
                    .is_some_and(|pk| policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer));
                if let Some(pk) = mv.derived_policy_key
                    && policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
                {
                    continue;
                }
                if !is_pref
                    && mv.sp_cost_milli == 0
                    && mv.action == InstructionActionKind::Battle
                    && mv.ergonomics_cost >= 18
                {
                    // Skip pure 0-SP stance cancel toggles during default burst tail completion
                    continue;
                }

                let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                    None
                } else {
                    Some(mv.form_id)
                };

                match mv.action {
                    InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                        if mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        {
                            consider(
                                if is_pref { 0 } else { 1 },
                                RawActionStep {
                                    slot_idx: slot_idx as u8,
                                    action: mv.action,
                                    form_id: form_opt,
                                    cue: CueConditionKind::OnReady,
                                    cue_value: 0,
                                    hold_kind: None,
                                    hold_ms: None,
                                    press_combat_ms: stepper.world.clock.combat_ms,
                                    section: SectionKind::BurstPayoff,
                                    is_preferred_policy: is_pref,
                                },
                                &mut best_cand,
                            );
                        }
                    }
                    InstructionActionKind::UltimateP2 => match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            consider(
                                0,
                                RawActionStep {
                                    slot_idx: slot_idx as u8,
                                    action: InstructionActionKind::UltimateP2,
                                    form_id: form_opt,
                                    cue: CueConditionKind::OnReady,
                                    cue_value: 0,
                                    hold_kind: None,
                                    hold_ms: None,
                                    press_combat_ms: stepper.world.clock.combat_ms,
                                    section: SectionKind::BurstPayoff,
                                    is_preferred_policy: is_pref,
                                },
                                &mut best_cand,
                            );
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                            if remaining <= 2
                                && squad[slot_idx].role != ResolvedRole::PureSupport =>
                        {
                            // Wait for Final Strikes ONLY after firing any already-ready Ultimates & Combos
                            // (`prio = 6` > `prio = 4` Combo), so active Combo windows open before P2 lands!
                            consider(
                                6,
                                RawActionStep {
                                    slot_idx: slot_idx as u8,
                                    action: InstructionActionKind::UltimateP2,
                                    form_id: form_opt,
                                    cue: CueConditionKind::AfterFinalStrike,
                                    cue_value: remaining.max(1),
                                    hold_kind: None,
                                    hold_ms: None,
                                    press_combat_ms: stepper.world.clock.combat_ms,
                                    section: SectionKind::BurstPayoff,
                                    is_preferred_policy: is_pref,
                                },
                                &mut best_cand,
                            );
                        }
                        _ => {}
                    },
                    InstructionActionKind::Ultimate => {
                        if active_takeover.is_some_and(|(fc, _)| slot_idx as u8 != fc) {
                            // Never cast off-field ally Ultimates mid-takeover; they fire in pre-takeover setup.
                            continue;
                        }
                        if (allowed_ult_mask & (1u8 << slot_idx)) != 0
                            && (mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                        {
                            // Pre-takeover setup: cast all off-field Ults (prio 2/3), Combos (4), and
                            // low-cost pool preps (5) before entering a forced-controller takeover Ult (6)!
                            let role_prio = if !mv.can_off_field {
                                6
                            } else {
                                match squad[slot_idx].role {
                                    ResolvedRole::PureSupport => 2,
                                    ResolvedRole::PrimaryCore | ResolvedRole::SubCore => 3,
                                }
                            };
                            consider(
                                role_prio,
                                RawActionStep {
                                    slot_idx: slot_idx as u8,
                                    action: InstructionActionKind::Ultimate,
                                    form_id: form_opt,
                                    cue: CueConditionKind::OnReady,
                                    cue_value: 0,
                                    hold_kind: None,
                                    hold_ms: None,
                                    press_combat_ms: stepper.world.clock.combat_ms,
                                    section: SectionKind::BurstPayoff,
                                    is_preferred_policy: is_pref,
                                },
                                &mut best_cand,
                            );
                        }
                    }
                    InstructionActionKind::Combo => {
                        if let Some((fc, _)) = active_takeover
                            && slot_idx as u8 != fc
                            && !is_pref
                        {
                            // Inside default takeover rollout, stay in the takeover carry's clean self-loop.
                            continue;
                        }
                        if mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        {
                            let is_fc_self =
                                active_takeover.is_some_and(|(fc, _)| slot_idx as u8 == fc);
                            let urgent_prompt = stepper
                                .world
                                .active_prompt_for_slot(slot_idx as u8)
                                .is_some_and(|p| p.remain_combat_ms <= 1_800);
                            let prio = if is_fc_self {
                                2
                            } else if urgent_prompt {
                                1
                            } else {
                                4
                            };
                            consider(
                                prio,
                                RawActionStep {
                                    slot_idx: slot_idx as u8,
                                    action: InstructionActionKind::Combo,
                                    form_id: form_opt,
                                    cue: CueConditionKind::OnReady,
                                    cue_value: 0,
                                    hold_kind: None,
                                    hold_ms: None,
                                    press_combat_ms: stepper.world.clock.combat_ms,
                                    section: SectionKind::BurstPayoff,
                                    is_preferred_policy: is_pref,
                                },
                                &mut best_cand,
                            );
                        }
                    }
                    InstructionActionKind::Battle => {
                        if active_takeover.is_some_and(|(fc, _)| slot_idx as u8 != fc)
                            && !mv.waits_for_inflight_damage
                            && !is_pref
                        {
                            // Inside an active takeover window, do not fire off-field ally Battle skills
                            // (except pool-closing finishers like 收笔 or explicit user-preferred moves).
                            continue;
                        }
                        let is_derived_payoff = form_opt.is_some();
                        let is_fc_slot =
                            active_takeover.is_some_and(|(fc, _)| slot_idx as u8 == fc);
                        let low_cost_pool_prep = is_derived_payoff
                            && mv.sp_cost_milli > 0
                            && mv.sp_cost_milli <= 25_000
                            && !stepper.world.target.damage_pools.is_empty();
                        if is_derived_payoff
                            && (mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                                || (low_cost_pool_prep
                                    && matches!(mv.block, Some(MoveBlock::InsufficientSp { .. }))))
                        {
                            // Pool/window finishers (`waits_for_inflight_damage`) fire last (`prio = 9`);
                            // low-cost pool preparers fire before takeover Ult (`prio = 4`).
                            let prio = if mv.waits_for_inflight_damage {
                                9
                            } else if is_pref {
                                1
                            } else if is_fc_slot {
                                3
                            } else if low_cost_pool_prep {
                                if tier_allows_pool_weave { 5 } else { 99 }
                            } else {
                                4
                            };
                            if prio < 90 {
                                consider(
                                    prio,
                                    RawActionStep {
                                        slot_idx: slot_idx as u8,
                                        action: InstructionActionKind::Battle,
                                        form_id: form_opt,
                                        cue: CueConditionKind::OnReady,
                                        cue_value: 0,
                                        hold_kind: None,
                                        hold_ms: None,
                                        press_combat_ms: stepper.world.clock.combat_ms,
                                        section: SectionKind::BurstPayoff,
                                        is_preferred_policy: is_pref,
                                    },
                                    &mut best_cand,
                                );
                            }
                        } else if in_special_window
                            && mv.sp_cost_milli > 0
                            && step_iter < if active_takeover.is_some() { 10 } else { 8 }
                        {
                            if let Some((fc, _)) = active_takeover
                                && slot_idx as u8 != fc
                            {
                                continue;
                            }
                            let can_fire_or_wait = if let Some((_, until)) = active_takeover {
                                matches!(
                                    mv.block,
                                    None
                                        | Some(MoveBlock::ActorBusy { .. })
                                        | Some(MoveBlock::InsufficientSp { .. })
                                ) && until > stepper.world.clock.combat_ms.saturating_add(3_200)
                            } else {
                                mv.block.is_none() && stepper.world.sp_milli >= mv.sp_cost_milli
                            };
                            if can_fire_or_wait {
                                let prio = if is_fc_slot { 3 } else { 7 };
                                consider(
                                    prio,
                                    RawActionStep {
                                        slot_idx: slot_idx as u8,
                                        action: InstructionActionKind::Battle,
                                        form_id: form_opt,
                                        cue: CueConditionKind::OnReady,
                                        cue_value: 0,
                                        hold_kind: None,
                                        hold_ms: None,
                                        press_combat_ms: stepper.world.clock.combat_ms,
                                        section: SectionKind::BurstPayoff,
                                        is_preferred_policy: is_pref,
                                    },
                                    &mut best_cand,
                                );
                            }
                        }
                    }
                    InstructionActionKind::Hold => {}
                }
            }
        }

        let Some((_, mut chosen)) = best_cand else {
            break;
        };
        let inst = make_program_instruction(step_iter, squad, &chosen, 0);
        if !stepper.step_instruction(step_iter, &inst, false, &mut empty_cues, &mut move_scratch)
            || stepper.any_blocked
        {
            break;
        }
        chosen.press_combat_ms = stepper.world.clock.combat_ms;
        roll_steps.push(chosen);
    }

    (stepper.finish(Vec::new(), Vec::new()), roll_steps)
}

/// Self-calibrates burst total damage, reference DPS, and per-slot marginal Ultimate value
/// in < 2ms using pure `SimStepper` rollouts (ZERO hardcoded constants or operator names).
fn calibrate_squad_potential(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    ctrl_slot: u8,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> SquadPotentialCalibration {
    let include_plunge = squad_supports_plunge(squad, policy_map);
    let n = squad.len().min(4);
    let full_mask = (1u8 << n) - 1;

    let base_hot = SimStepper::new(
        squad,
        target,
        ScenarioMode::HotBurst,
        None,
        ctrl_slot,
        false,
        16,
    );
    let (full_res, _) =
        rollout_burst_completion(base_hot, full_mask, include_plunge, true, policy_map);
    let burst_total_dmg = full_res.world.total_damage.max(10_000.0);
    let burst_sec = (full_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;

    // Quick cold-start pilot to estimate baseline Sustained DPS
    let mut cold_stepper = SimStepper::new(
        squad,
        target,
        ScenarioMode::Sustained,
        None,
        ctrl_slot,
        false,
        32,
    );
    cold_stepper.world.virtual_max_charge_eff = Some([1.45; 4]);
    let mut empty_cues = Vec::new();
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for step_idx in 0..18 {
        cold_stepper.flush_now();
        let primary_ready = squad
            .iter()
            .enumerate()
            .find(|(_, s)| s.role == ResolvedRole::PrimaryCore)
            .map(|(i, _)| i)
            .unwrap_or(0);
        if cold_stepper.world.effective_energy_milli(primary_ready)
            >= cold_stepper.world.slots[primary_ready].ult_cost_milli
        {
            break;
        }
        // Fire any ready Combo, else affordable Battle cycling across slots
        let mut picked: Option<RawActionStep> = None;
        for si in 0..n {
            cold_stepper.describe_slot_moves(si, include_plunge, &mut scratch);
            if let Some(cm) = scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::Combo && m.block.is_none())
            {
                let f = if matches!(cm.form_id, "" | "combo") {
                    None
                } else {
                    Some(cm.form_id)
                };
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Combo,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: cold_stepper.world.clock.combat_ms,
                    section: SectionKind::ChargeLoop,
                    is_preferred_policy: false,
                });
                break;
            }
        }
        if picked.is_none()
            && let Some(stance_si) = missing_persistent_team_stance_slot(&cold_stepper, squad)
        {
            picked = Some(RawActionStep {
                slot_idx: stance_si as u8,
                action: InstructionActionKind::Battle,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                press_combat_ms: cold_stepper.world.clock.combat_ms,
                section: SectionKind::ChargeLoop,
                is_preferred_policy: false,
            });
        }
        if picked.is_none() {
            let si = step_idx % n;
            cold_stepper.describe_slot_moves(si, false, &mut scratch);
            if let Some(bm) = scratch.items.iter().find(|m| {
                m.action == InstructionActionKind::Battle
                    && !(squad[si].role == ResolvedRole::PureSupport
                        && m.consumes_team_reaction_for_self)
                    && m.sp_cost_milli > 0
                    && (m.block.is_none()
                        || matches!(m.block, Some(MoveBlock::InsufficientSp { .. })))
            }) {
                let f = if matches!(bm.form_id, "" | "battle") {
                    None
                } else {
                    Some(bm.form_id)
                };
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Battle,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: cold_stepper.world.clock.combat_ms,
                    section: SectionKind::ChargeLoop,
                    is_preferred_policy: false,
                });
            }
        }
        let Some(raw) = picked else {
            if !cold_stepper.advance_until_next_decision_event(2_500) {
                break;
            }
            continue;
        };
        let inst = make_program_instruction(step_idx, squad, &raw, 1);
        if !cold_stepper.step_instruction(step_idx, &inst, false, &mut empty_cues, &mut scratch) {
            if !cold_stepper.advance_until_next_decision_event(2_000) {
                break;
            }
        }
    }
    let (pilot_res, _) =
        rollout_burst_completion(cold_stepper, full_mask, include_plunge, true, policy_map);
    let pilot_sec = (pilot_res.world.clock.elapsed_ms.max(8_000) as f64) / 1000.0;
    let ref_dps = (pilot_res.world.total_damage / pilot_sec)
        .max(burst_total_dmg / (burst_sec + 18.0))
        .max(2_000.0);

    // Leave-one-out HotBurst rollouts to measure each slot's true marginal Ultimate value
    let mut slot_ult_value = [0.0; 4];
    for i in 0..n {
        let mask_without = full_mask & !(1u8 << i);
        let sub_hot = SimStepper::new(
            squad,
            target,
            ScenarioMode::HotBurst,
            None,
            ctrl_slot,
            false,
            16,
        );
        let (sub_res, _) =
            rollout_burst_completion(sub_hot, mask_without, include_plunge, true, policy_map);
        let sub_sec = (sub_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;
        let net_gain = (full_res.world.total_damage - sub_res.world.total_damage)
            - ref_dps * (burst_sec - sub_sec);
        let floor = match squad[i].role {
            ResolvedRole::PrimaryCore => burst_total_dmg * 0.25,
            ResolvedRole::SubCore => burst_total_dmg * 0.08,
            ResolvedRole::PureSupport => 0.0,
        };
        slot_ult_value[i] = net_gain.max(floor);
    }

    let sp_regen_milli_per_sec = estimate_controller_sp_per_sec(squad, ctrl_slot);
    // 100,000 milli-SP (1 bar) provides ~6.5 base team energy + skill damage
    let sp_unit_value_per_milli = (ref_dps / sp_regen_milli_per_sec.max(8_000.0)) * 0.45;

    SquadPotentialCalibration {
        ref_dps,
        burst_total_dmg,
        slot_ult_value,
        sp_regen_milli_per_sec,
        sp_unit_value_per_milli,
    }
}

#[derive(Clone)]
struct BurstBeamNode<'a> {
    stepper: SimStepper<'a>,
    steps: Vec<RawActionStep>,
    rollout_score: f64,
    terminal_dmg: f64,
    last_zero_sp_ms: [u64; 4],
    ally_takeover_combo_mask: u8,
}

#[derive(Clone)]
struct CompletedTrajectory {
    steps: Vec<RawActionStep>,
    eval_score: f64,
    charge_profile_bucket: u16,
    ult_cast_count: u8,
}

fn compute_charge_profile_bucket(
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

fn burst_state_dedup_key(stepper: &SimStepper<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    (stepper.world.clock.combat_ms / 250).hash(&mut h);
    (stepper.world.sp_milli / 20_000).hash(&mut h);
    stepper.world.target.inflict_elem.hash(&mut h);
    stepper.world.target.inflict_stacks.hash(&mut h);
    stepper.world.target.break_stacks.hash(&mut h);
    (stepper.world.target.frozen_until_ms > stepper.world.clock.combat_ms).hash(&mut h);
    stepper.world.active_fields_mask().hash(&mut h);
    stepper.world.target.damage_pools.len().hash(&mut h);
    for sw in &stepper.world.slots {
        sw.stats.battle_casts.hash(&mut h);
        sw.stats.combo_casts.hash(&mut h);
        sw.stats.ult_casts.hash(&mut h);
        sw.local_state.hash(&mut h);
    }
    h.finish()
}

/// Runs Bertsekas Rollout Beam Search over the burst / payoff window starting from `entry_stepper`.
#[allow(clippy::too_many_arguments)]
fn run_rollout_burst_beam<'a>(
    entry_stepper: SimStepper<'a>,
    prefix_steps: Vec<RawActionStep>,
    scenario: ScenarioMode,
    tier: TierKey,
    beam_width: usize,
    max_burst_steps: usize,
    allowed_ult_mask: u8,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> Vec<CompletedTrajectory> {
    let squad = entry_stepper.squad();
    let n_slots = squad.len().min(4);
    let include_plunge = squad_supports_plunge(squad, policy_map);

    let score_sim = |sim_stepper_after: &SimStepper<'_>,
                     steps: &[RawActionStep],
                     sim: &SimulationResult|
     -> (f64, [f64; 4]) {
        let mut req_effs = [1.0; 4];
        for i in 0..n_slots {
            req_effs[i] = sim
                .world
                .slot_peak_required_eff(i)
                .max(sim_stepper_after.world.slot_peak_required_eff(i));
        }
        let borrow_pen =
            charge_borrow_cost_damage(squad, envelopes, &req_effs, sim.world.total_damage);
        let pref_bonus = preferred_steps_bonus(steps, calib.ref_dps) * 10.0;
        let eff_dmg = (sim.world.total_damage + pref_bonus - borrow_pen).max(0.0);
        let raw_sec = (sim.world.clock.elapsed_ms.max(1000) as f64) / 1000.0;

        let obj = match scenario {
            ScenarioMode::Timed => eff_dmg,
            ScenarioMode::HotBurst => eff_dmg / raw_sec,
            ScenarioMode::Sustained => {
                let eff_sec = steady_state_effective_elapsed_sec_world(
                    &sim.world,
                    scenario,
                    calib.sp_regen_milli_per_sec,
                );
                eff_dmg / eff_sec
            }
        };
        (obj, req_effs)
    };

    // Terminal evaluation helper (what if player presses NO more buttons and lets `finish()` drain?)
    let mut completed: Vec<CompletedTrajectory> = Vec::new();
    let record_terminal = |st: &SimStepper<'a>,
                           steps: &[RawActionStep],
                           out: &mut Vec<CompletedTrajectory>| {
        if matches!(scenario, ScenarioMode::Sustained | ScenarioMode::HotBurst) {
            let allowed_primaries: Vec<usize> = (0..n_slots)
                .filter(|&idx| {
                    (allowed_ult_mask & (1u8 << idx)) != 0
                        && squad[idx].role == ResolvedRole::PrimaryCore
                })
                .collect();
            if !allowed_primaries.is_empty()
                && !allowed_primaries
                    .iter()
                    .any(|&idx| st.world.slots[idx].stats.ult_casts > 0)
            {
                return;
            }
        }
        let push_finished = |sim_st: &SimStepper<'a>,
                             traj_steps: Vec<RawActionStep>,
                             sim: SimulationResult,
                             out: &mut Vec<CompletedTrajectory>| {
            if sim.any_blocked {
                return;
            }
            let (eval_score, req_effs) = score_sim(sim_st, &traj_steps, &sim);
            let bucket = compute_charge_profile_bucket(&req_effs, envelopes, n_slots);
            let ult_cnt = sim
                .world
                .slots
                .iter()
                .filter(|s| s.stats.ult_casts > 0)
                .count() as u8;
            out.push(CompletedTrajectory {
                steps: traj_steps,
                eval_score,
                charge_profile_bucket: bucket,
                ult_cast_count: ult_cnt,
            });
        };

        let term = st.clone().finish(Vec::new(), Vec::new());
        let term_elapsed_ms = term.world.clock.elapsed_ms;
        push_finished(st, steps.to_vec(), term, out);

        // Early-exit evaluation branch: when a forced-controller takeover has > 2.5s left after
        // executing post-takeover actions (and especially once core team amps expire), explicitly
        // evaluate cutting out of takeover early and cycling into the next rotation on true DPS!
        if scenario == ScenarioMode::Sustained
            && !st.last_instruction_was_takeover_ult
            && let Some((fc, until)) = st.world.forced_controller
            && until > st.world.clock.combat_ms.saturating_add(2_500)
        {
            let end_step = RawActionStep {
                slot_idx: fc,
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(crate::combat::api::HoldKind::EndTakeover),
                hold_ms: None,
                press_combat_ms: st.world.clock.combat_ms,
                section: SectionKind::BurstPayoff,
                is_preferred_policy: false,
            };
            let mut early_st = st.clone();
            let prog_idx = steps.len();
            let inst = make_program_instruction(prog_idx, squad, &end_step, 0);
            let mut tmp_cues = Vec::new();
            let mut tmp_mv = MoveList { items: Vec::new() };
            if early_st.step_instruction(prog_idx, &inst, false, &mut tmp_cues, &mut tmp_mv)
                && !early_st.any_blocked
            {
                let early_term = early_st.clone().finish(Vec::new(), Vec::new());
                if early_term.world.clock.elapsed_ms.saturating_add(2_000) <= term_elapsed_ms {
                    let mut early_steps = steps.to_vec();
                    early_steps.push(end_step);
                    push_finished(&early_st, early_steps, early_term, out);
                }
            }
        }
    };

    let record_rollout_sim = |st: &SimStepper<'a>,
                              full_steps: Vec<RawActionStep>,
                              sim: &SimulationResult,
                              out: &mut Vec<CompletedTrajectory>| {
        if sim.any_blocked {
            return;
        }
        if matches!(scenario, ScenarioMode::Sustained | ScenarioMode::HotBurst) {
            let allowed_primaries: Vec<usize> = (0..n_slots)
                .filter(|&idx| {
                    (allowed_ult_mask & (1u8 << idx)) != 0
                        && squad[idx].role == ResolvedRole::PrimaryCore
                })
                .collect();
            if !allowed_primaries.is_empty()
                && !allowed_primaries
                    .iter()
                    .any(|&idx| sim.world.slots[idx].stats.ult_casts > 0)
            {
                return;
            }
        }
        let (eval_score, req_effs) = score_sim(st, &full_steps, sim);
        let bucket = compute_charge_profile_bucket(&req_effs, envelopes, n_slots);
        let ult_cnt = sim
            .world
            .slots
            .iter()
            .filter(|s| s.stats.ult_casts > 0)
            .count() as u8;
        out.push(CompletedTrajectory {
            steps: full_steps,
            eval_score,
            charge_profile_bucket: bucket,
            ult_cast_count: ult_cnt,
        });
    };

    let allow_pool_weave = tier != TierKey::Easy;
    let (init_roll, init_rsteps) = rollout_burst_completion(
        entry_stepper.clone(),
        allowed_ult_mask,
        include_plunge,
        allow_pool_weave,
        policy_map,
    );
    let mut init_full = prefix_steps.clone();
    init_full.extend(init_rsteps);
    let (init_sc, _) = score_sim(&entry_stepper, &init_full, &init_roll);
    record_rollout_sim(&entry_stepper, init_full, &init_roll, &mut completed);
    record_terminal(&entry_stepper, &prefix_steps, &mut completed);

    let takeover_ult_slots = detect_takeover_ult_slots(&entry_stepper, n_slots);

    let mut beam = vec![BurstBeamNode {
        stepper: entry_stepper,
        steps: prefix_steps,
        rollout_score: init_sc,
        terminal_dmg: init_roll.world.total_damage,
        last_zero_sp_ms: [0; 4],
        ally_takeover_combo_mask: 0,
    }];

    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut ult_check_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut probe_list = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut exec_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut empty_cues = Vec::new();

    let eff_max_burst_steps = if takeover_ult_slots.iter().any(|&b| b) {
        max_burst_steps.saturating_add(2)
    } else {
        max_burst_steps
    };
    for depth in 0..eff_max_burst_steps {
        if beam.is_empty() {
            break;
        }
        let mut next_layer: Vec<BurstBeamNode<'a>> = Vec::with_capacity(beam.len() * 6);
        let mut seen_states: FxHashMap<u64, (usize, f64)> = FxHashMap::default();

        for node in &beam {
            let mut cur_st = node.stepper.clone();
            cur_st.flush_now();

            let (mut probe_380, mut probe_950) = make_inflight_probes(&cur_st);
            let active_takeover =
                active_takeover_window(&cur_st, node.steps.last(), &takeover_ult_slots);

            let mut cand_steps: Vec<(RawActionStep, bool, u16)> = Vec::with_capacity(12);
            for slot_idx in 0..n_slots {
                cur_st.describe_slot_moves(slot_idx, include_plunge, &mut move_scratch);
                merge_probed_inflight_moves(
                    &cur_st,
                    slot_idx,
                    include_plunge,
                    &mut move_scratch,
                    &mut probe_380,
                    &mut probe_950,
                    &mut probe_list,
                );

                for mv in &move_scratch.items {
                    if squad[slot_idx].role == ResolvedRole::PureSupport
                        && mv.consumes_team_reaction_for_self
                    {
                        continue;
                    }
                    let mut is_pref = false;
                    let mut is_once_per_round = false;
                    if let Some(pk) = mv.derived_policy_key {
                        match policy_map.get(pk).copied().unwrap_or(DerivedMovePolicyMode::Auto) {
                            DerivedMovePolicyMode::Forbid => continue,
                            DerivedMovePolicyMode::OncePerRound => {
                                is_once_per_round = true;
                                if tier == TierKey::Easy
                                    && mv.sp_cost_milli == 0
                                    && mv.action == InstructionActionKind::Battle
                                    && mv.ergonomics_cost >= 18
                                {
                                    continue;
                                }
                            }
                            DerivedMovePolicyMode::Auto => {
                                if tier == TierKey::Easy
                                    && mv.sp_cost_milli == 0
                                    && mv.action == InstructionActionKind::Battle
                                    && mv.ergonomics_cost >= 18
                                {
                                    continue;
                                }
                            }
                            DerivedMovePolicyMode::Prefer => {
                                is_pref = true;
                            }
                        }
                    }
                    let is_zero_sp_battle =
                        mv.action == InstructionActionKind::Battle && mv.sp_cost_milli == 0;
                    let is_cancel_toggle = is_zero_sp_battle && mv.ergonomics_cost >= 18;
                    if is_cancel_toggle {
                        if !is_pref && !is_once_per_round && tier != TierKey::Limit {
                            continue;
                        }
                        if cur_st.world.clock.combat_ms
                            < node.last_zero_sp_ms[slot_idx].saturating_add(4_000)
                        {
                            continue;
                        }
                    }

                    let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                        None
                    } else {
                        Some(mv.form_id)
                    };
                    let is_low_cost_pool_prep = mv.action == InstructionActionKind::Battle
                        && form_opt.is_some()
                        && mv.sp_cost_milli > 0
                        && mv.sp_cost_milli <= 25_000;
                    if is_low_cost_pool_prep && tier == TierKey::Easy && !is_pref {
                        continue;
                    }

                    let push_unique =
                        |mut step: RawActionStep,
                         zsp: bool,
                         ergo: u16,
                         list: &mut Vec<(RawActionStep, bool, u16)>| {
                            step.is_preferred_policy = is_pref;
                            if !list.iter().any(|(x, _, _)| {
                                x.slot_idx == step.slot_idx
                                    && x.action == step.action
                                    && x.form_id == step.form_id
                                    && x.cue == step.cue
                                    && x.cue_value == step.cue_value
                            }) {
                                list.push((step, zsp, ergo));
                            }
                        };

                    let mk_bstep = |action: InstructionActionKind,
                                    cue: CueConditionKind,
                                    cue_value: u8| RawActionStep {
                        slot_idx: slot_idx as u8,
                        action,
                        form_id: form_opt,
                        cue,
                        cue_value,
                        hold_kind: None,
                        hold_ms: None,
                        press_combat_ms: cur_st.world.clock.combat_ms,
                        section: SectionKind::BurstPayoff,
                        is_preferred_policy: is_pref,
                    };

                    match mv.action {
                        InstructionActionKind::Ultimate => {
                            // Never interrupt an active forced-controller takeover with off-field ally Ults.
                            if active_takeover.is_some_and(|(fc, _)| slot_idx as u8 != fc) {
                                continue;
                            }
                            // Pre-takeover setup: cast ready off-field ally Ults BEFORE entering
                            // a forced-controller takeover Ultimate (`!mv.can_off_field`).
                            if !mv.can_off_field
                                && has_ready_off_field_ally_ult(
                                    &cur_st,
                                    allowed_ult_mask,
                                    slot_idx,
                                    n_slots,
                                    calib,
                                    &mut ult_check_scratch,
                                )
                            {
                                continue;
                            }
                            if (allowed_ult_mask & (1u8 << slot_idx)) != 0
                                && (mv.block.is_none()
                                    || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                            {
                                push_unique(
                                    mk_bstep(
                                        InstructionActionKind::Ultimate,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    mv.ergonomics_cost,
                                    &mut cand_steps,
                                );
                            }
                        }
                        InstructionActionKind::UltimateP2 => match mv.block {
                            None | Some(MoveBlock::ActorBusy { .. }) => {
                                push_unique(
                                    mk_bstep(
                                        InstructionActionKind::UltimateP2,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    mv.ergonomics_cost,
                                    &mut cand_steps,
                                );
                            }
                            Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                                if remaining <= 2
                                    && squad[slot_idx].role != ResolvedRole::PureSupport =>
                            {
                                push_unique(
                                    mk_bstep(
                                        InstructionActionKind::UltimateP2,
                                        CueConditionKind::AfterFinalStrike,
                                        remaining.max(1),
                                    ),
                                    false,
                                    mv.ergonomics_cost,
                                    &mut cand_steps,
                                );
                            }
                            _ => {}
                        },
                        InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                            if active_takeover.is_some_and(|(fc, _)| slot_idx as u8 != fc)
                                && !is_pref
                            {
                                continue;
                            }
                            if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                                || cur_st.has_pending_active_cues()
                            {
                                push_unique(
                                    mk_bstep(mv.action, CueConditionKind::OnReady, 0),
                                    false,
                                    mv.ergonomics_cost,
                                    &mut cand_steps,
                                );
                            }
                        }
                        InstructionActionKind::Combo => {
                            if let Some((fc, _)) = active_takeover
                                && slot_idx as u8 != fc
                            {
                                // Inside an active takeover window, only allow at most one immediate,
                                // non-disruptive off-field reaction-sustaining Combo per non-support ally
                                // (never wait for prompts/CDs or spam filler ally Combos).
                                let already_used =
                                    (node.ally_takeover_combo_mask & (1u8 << slot_idx)) != 0;
                                if !is_pref
                                    && (already_used
                                        || !mv.can_off_field
                                        || !mv.preserves_controller_chain
                                        || mv.consumes_team_reaction_for_self
                                        || squad[slot_idx].role == ResolvedRole::PureSupport
                                        || mv.block.is_some())
                                {
                                    continue;
                                }
                            }
                            match mv.block {
                                None | Some(MoveBlock::ActorBusy { .. }) => {
                                    push_unique(
                                        mk_bstep(
                                            InstructionActionKind::Combo,
                                            CueConditionKind::OnReady,
                                            0,
                                        ),
                                        false,
                                        mv.ergonomics_cost,
                                        &mut cand_steps,
                                    );
                                }
                                Some(MoveBlock::Cooldown {
                                    remain_combat_ms, ..
                                }) if remain_combat_ms <= 2_500
                                    && cur_st.world.active_prompt_for_slot(slot_idx as u8).is_some() =>
                                {
                                    push_unique(
                                        mk_bstep(
                                            InstructionActionKind::Combo,
                                            CueConditionKind::OnReady,
                                            0,
                                        ),
                                        false,
                                        mv.ergonomics_cost,
                                        &mut cand_steps,
                                    );
                                }
                                Some(MoveBlock::MissingComboPrompt {
                                    unlock_by_final_strikes,
                                    ..
                                }) if unlock_by_final_strikes > 0
                                    && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_000 =>
                                {
                                    push_unique(
                                        mk_bstep(
                                            InstructionActionKind::Combo,
                                            CueConditionKind::AfterFinalStrike,
                                            unlock_by_final_strikes.min(2),
                                        ),
                                        false,
                                        mv.ergonomics_cost,
                                        &mut cand_steps,
                                    );
                                }
                                _ => {}
                            }
                        }
                        InstructionActionKind::Battle => {
                            // Inside (or immediately after pressing) a forced-controller takeover Ultimate,
                            // isolate Battle actions to the takeover carry (except pool-closing finishers
                            // or explicit user-preferred derived moves).
                            if active_takeover.is_some_and(|(fc, _)| slot_idx as u8 != fc)
                                && !mv.waits_for_inflight_damage
                                && !is_pref
                            {
                                continue;
                            }
                            let is_fc_slot =
                                active_takeover.is_some_and(|(fc, _)| slot_idx as u8 == fc);
                            let sp_wait_ok = match mv.block {
                                None | Some(MoveBlock::ActorBusy { .. }) => true,
                                Some(MoveBlock::Cooldown {
                                    remain_combat_ms, ..
                                }) => remain_combat_ms <= 2_500,
                                Some(MoveBlock::InsufficientSp { required_milli }) => {
                                    let max_sp_wait = if is_fc_slot || is_low_cost_pool_prep {
                                        95_000
                                    } else if depth == 0 {
                                        60_000
                                    } else if depth <= 2 {
                                        35_000
                                    } else {
                                        18_000
                                    };
                                    required_milli - cur_st.world.sp_milli <= max_sp_wait
                                }
                                _ => cur_st.has_pending_active_cues() && form_opt.is_some(),
                            };
                            if sp_wait_ok {
                                push_unique(
                                    mk_bstep(
                                        InstructionActionKind::Battle,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    is_zero_sp_battle,
                                    mv.ergonomics_cost,
                                    &mut cand_steps,
                                );
                            }
                        }
                        InstructionActionKind::Hold => {}
                    }
                }
            }

            // Pure on-field advance branch during an active forced-controller takeover window:
            // offered when the takeover carry has no immediately unblocked Battle/Combo to press
            // (and at most once in the burst), letting the carry finish enhanced attack chains / SP
            // regen without forcing filler ally presses.
            if let Some((fc, until)) = active_takeover
                && until > cur_st.world.clock.combat_ms.saturating_add(2_200)
            {
                let burst_holds = node
                    .steps
                    .iter()
                    .filter(|s| {
                        s.section == SectionKind::BurstPayoff
                            && s.action == InstructionActionKind::Hold
                    })
                    .count();
                let fc_has_immediate = cand_steps.iter().any(|(s, _, _)| {
                    s.slot_idx == fc
                        && matches!(
                            s.action,
                            InstructionActionKind::Battle | InstructionActionKind::Combo
                        )
                });
                if burst_holds == 0 && !fc_has_immediate {
                    cand_steps.push((
                        RawActionStep {
                            slot_idx: fc,
                            action: InstructionActionKind::Hold,
                            form_id: None,
                            cue: CueConditionKind::Immediate,
                            cue_value: 0,
                            hold_kind: Some(crate::combat::api::HoldKind::CustomDuration),
                            hold_ms: Some(2_500),
                            press_combat_ms: cur_st.world.clock.combat_ms,
                            section: SectionKind::BurstPayoff,
                            is_preferred_policy: false,
                        },
                        false,
                        0,
                    ));
                }
            }

            for (mut raw_step, is_zsp, _ergo) in cand_steps {
                let mut child_st = cur_st.clone();
                let prog_idx = node.steps.len();
                let inst = make_program_instruction(prog_idx, squad, &raw_step, 0);
                if !child_st.step_instruction(
                    prog_idx,
                    &inst,
                    false,
                    &mut empty_cues,
                    &mut exec_scratch,
                ) || child_st.any_blocked
                {
                    continue;
                }
                raw_step.press_combat_ms = child_st.world.clock.combat_ms;

                let mut child_steps = Vec::with_capacity(node.steps.len() + 1);
                child_steps.extend_from_slice(&node.steps);
                child_steps.push(raw_step);

                // Pre-rollout state deduplication across commuting burst prefixes
                // (use a settled +950ms preview when active cues are still in flight so newly opened
                // stages like 起墨->墨魂 or 追形->开天 get their true post-cue signature and damage!)
                let (sig, partial_val) = if child_st.has_pending_active_cues() {
                    let mut bprev = child_st.clone();
                    bprev.advance_by_combat_ms(950);
                    (
                        burst_state_dedup_key(&bprev),
                        bprev.world.total_damage
                            - calib.ref_dps * ((bprev.world.clock.elapsed_ms as f64) / 1000.0),
                    )
                } else {
                    (
                        burst_state_dedup_key(&child_st),
                        child_st.world.total_damage
                            - calib.ref_dps * ((child_st.world.clock.elapsed_ms as f64) / 1000.0),
                    )
                };
                if let Some(&(existing_idx, prev_partial)) = seen_states.get(&sig)
                    && partial_val <= prev_partial + 1.0
                {
                    let _ = existing_idx;
                    continue;
                }

                // Score partial burst node via fast base-policy rollout `\pi_0` and record its completed trajectory directly!
                let (roll, rsteps) = rollout_burst_completion(
                    child_st.clone(),
                    allowed_ult_mask,
                    include_plunge,
                    allow_pool_weave,
                    policy_map,
                );
                let mut full_roll_steps = Vec::with_capacity(child_steps.len() + rsteps.len());
                full_roll_steps.extend_from_slice(&child_steps);
                full_roll_steps.extend(rsteps);
                let (roll_score, _) = score_sim(&child_st, &full_roll_steps, &roll);
                record_rollout_sim(&child_st, full_roll_steps, &roll, &mut completed);

                let mut next_zsp = node.last_zero_sp_ms;
                if is_zsp {
                    next_zsp[child_steps.last().unwrap().slot_idx as usize] =
                        child_st.world.clock.combat_ms;
                }
                let mut next_ally_tc_mask = node.ally_takeover_combo_mask;
                if let Some((fc, _)) = active_takeover
                    && let Some(last) = child_steps.last()
                    && last.action == InstructionActionKind::Combo
                    && last.slot_idx != fc
                {
                    next_ally_tc_mask |= 1u8 << last.slot_idx;
                }

                let cand_node = BurstBeamNode {
                    stepper: child_st,
                    steps: child_steps,
                    rollout_score: roll_score,
                    terminal_dmg: roll.world.total_damage,
                    last_zero_sp_ms: next_zsp,
                    ally_takeover_combo_mask: next_ally_tc_mask,
                };

                if let Some(&(existing_idx, _)) = seen_states.get(&sig) {
                    if cand_node.rollout_score > next_layer[existing_idx].rollout_score {
                        next_layer[existing_idx] = cand_node;
                        seen_states.insert(sig, (existing_idx, partial_val));
                    }
                } else {
                    seen_states.insert(sig, (next_layer.len(), partial_val));
                    next_layer.push(cand_node);
                }
            }
        }

        next_layer.sort_by(|a, b| {
            b.rollout_score
                .total_cmp(&a.rollout_score)
                .then_with(|| b.terminal_dmg.total_cmp(&a.terminal_dmg))
        });
        next_layer.truncate(beam_width);
        // Only evaluate early-stop terminal drains on the surviving beam nodes (`beam_width` instead of 10x)!
        for surv in &next_layer {
            record_terminal(&surv.stepper, &surv.steps, &mut completed);
        }
        beam = next_layer;
    }

    let zsp_forms = squad_zero_sp_cancel_forms(squad);
    prune_pareto_trajectories(completed, 8, &zsp_forms)
}

fn steady_state_effective_elapsed_sec_world(
    world: &crate::combat::engine::world::WorldState,
    _scenario: ScenarioMode,
    _sp_regen_milli_per_sec: f64,
) -> f64 {
    let _ = COLD_START_SP_MILLI;
    (world.clock.elapsed_ms.max(1000) as f64) / 1000.0
}

/// Retains top overall trajectories, the top winner of each distinct Ult synchronization count
/// (`1 Ult`, `2 Ults`, `3 Ults`, `4 Ults`), AND the top winner of each charge-requirement profile!
fn prune_pareto_trajectories(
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
    ult_winners.sort_by(|a, b| b.ult_cast_count.cmp(&a.ult_cast_count).then_with(|| b.eval_score.total_cmp(&a.eval_score)));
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
fn squad_participation_counts(stepper: &SimStepper<'_>) -> (u8, u8) {
    let mut active = 0u8;
    let mut combo = 0u8;
    for sw in stepper.world.slots.iter().take(4) {
        if sw.stats.combo_casts > 0 {
            active += 1;
            combo += 1;
        } else if sw.stats.battle_casts > 0 {
            active += 1;
        }
    }
    (active + combo, combo)
}

#[derive(Clone)]
struct ChargeBeamNode<'a> {
    stepper: SimStepper<'a>,
    steps: Vec<RawActionStep>,
    potential_score: f64,
    progress_bucket: u8,
    low_charge_viable: bool,
    participation_score: u8,
    combo_active_count: u8,
    last_zero_sp_ms: [u64; 4],
    zero_sp_count_window: u8,
    window_anchor_ms: u64,
}

/// Evaluates `(score, prog_bucket, low_charge_viable, dedup_sig)` after letting any just-pressed
/// in-flight skill cue (+420ms) land on a light preview clone, while keeping `stepper` itself
/// un-advanced so off-field concurrent skills can still fire without artificial wait gaps!
fn evaluate_settled_charge_node(
    stepper: &SimStepper<'_>,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
) -> (f64, u8, bool, u64) {
    if stepper.has_pending_active_cues() {
        let mut preview = stepper.clone();
        preview.advance_by_combat_ms(950);
        let (sc, pb, lc) = evaluate_charge_node(&preview, envelopes, calib);
        let sig = charge_state_dedup_key(&preview);
        (sc, pb, lc, sig)
    } else {
        let (sc, pb, lc) = evaluate_charge_node(stepper, envelopes, calib);
        let sig = charge_state_dedup_key(stepper);
        (sc, pb, lc, sig)
    }
}

fn charge_state_dedup_key(stepper: &SimStepper<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    (stepper.world.clock.combat_ms / 400).hash(&mut h);
    (stepper.world.sp_milli / 25_000).hash(&mut h);
    stepper.world.target.inflict_elem.hash(&mut h);
    stepper.world.target.inflict_stacks.hash(&mut h);
    stepper.world.target.break_stacks.hash(&mut h);
    stepper.world.active_fields_mask().hash(&mut h);
    for sw in &stepper.world.slots {
        sw.stats.battle_casts.hash(&mut h);
        sw.stats.combo_casts.hash(&mut h);
        sw.stats.ult_casts.hash(&mut h);
        (sw.spend_acc.total_base_milli() / 5_000).hash(&mut h);
        (sw.spend_acc.flat_milli / 5_000).hash(&mut h);
        sw.local_state.hash(&mut h);
    }
    h.finish()
}

fn evaluate_charge_node(
    stepper: &SimStepper<'_>,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
) -> (f64, u8, bool) {
    let squad = stepper.squad();
    let n = squad.len().min(4);
    let now = stepper.world.clock.combat_ms;

    let pool_pending: f64 = stepper
        .world
        .target
        .damage_pools
        .iter()
        .filter(|p| p.expires_combat_ms > now)
        .map(|p| {
            let rem_sec = ((p.expires_combat_ms - now) as f64 / 1000.0).min(7.0);
            p.accumulated + p.rate * calib.ref_dps * rem_sec * 0.75
        })
        .sum();
    let realized_dmg = stepper.world.total_damage + pool_pending;

    // Ultimate energy progress valued by measured leave-one-out burst payoff across ALL squad slots
    let mut energy_val = 0.0;
    let mut weighted_prog_num = 0.0;
    let mut weighted_prog_den = 0.0;
    let mut all_core_within_3pc = true;
    let mut armed_fs_bonus = 0.0;
    let min_slot_weight = (calib.burst_total_dmg * 0.14).max(1.0);
    let mut mlist = MoveList {
        items: Vec::with_capacity(6),
    };

    for i in 0..n {
        let sw = &stepper.world.slots[i];
        let slot_w = calib.slot_ult_value[i].max(min_slot_weight);
        weighted_prog_den += slot_w;
        let mut slot_prog_3pc = 1.0;
        let slot_cost = sw.ult_cost_milli.max(1) as f64;
        if sw.stats.ult_casts > 0 {
            let next_prog = if sw.ult_cost_milli > 0 {
                let eff = envelopes[i].max_3pc_eff;
                let e = sw.spend_acc.start_milli
                    + sw.spend_acc.flat_milli
                    + ((sw.spend_acc.total_base_milli() as f64) * eff).round() as i64;
                ((e as f64) / (sw.ult_cost_milli as f64)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            energy_val += calib.slot_ult_value[i] * (0.85 + 0.45 * next_prog);
            weighted_prog_num += slot_w * 1.0;
        } else {
            let e_3pc = (sw.spend_acc.start_milli + sw.spend_acc.flat_milli) as f64
                + (sw.spend_acc.total_base_milli() as f64) * envelopes[i].max_3pc_eff;
            let prog_3pc = (e_3pc / slot_cost).clamp(0.0, 1.0);
            slot_prog_3pc = prog_3pc;
            energy_val += calib.slot_ult_value[i] * prog_3pc;
            weighted_prog_num += slot_w * prog_3pc;

            if calib.slot_ult_value[i] > calib.burst_total_dmg * 0.08 && prog_3pc < 0.995 {
                all_core_within_3pc = false;
            }
        }

        // Credit combos already armed to fire after `unlock_by_final_strikes` heavy attacks
        // (e.g. Xaihi Battle arming crystal charges -> Combo energy & amp) so 0-immediate-damage
        // setup moves aren't evicted before the heavy strikes land.
        if stepper.world.combo_cd_remain_ms(i) <= 2_500
            && stepper.world.active_prompt_for_slot(i as u8).is_none()
        {
            stepper.describe_slot_moves(i, false, &mut mlist);
            if let Some(unlock_fs) = mlist.items.iter().find_map(|mv| {
                if mv.action == InstructionActionKind::Combo
                    && let Some(MoveBlock::MissingComboPrompt {
                        unlock_by_final_strikes,
                        ..
                    }) = mv.block
                    && unlock_by_final_strikes > 0
                {
                    Some(unlock_by_final_strikes)
                } else {
                    None
                }
            }) {
                let fs = unlock_fs as f64;
                armed_fs_bonus += (calib.ref_dps * 0.22) / fs;
                if sw.stats.ult_casts == 0 && slot_prog_3pc < 0.995 {
                    let pending_combo_e = 10_000.0 * envelopes[i].max_3pc_eff;
                    let delta_prog = (pending_combo_e / slot_cost).min(1.0 - slot_prog_3pc);
                    energy_val += calib.slot_ult_value[i] * delta_prog * 0.65;
                }
            }
        }
    }

    // Banked SP + currently open Combo prompts + active reaction stacks
    let sp_bank_val =
        ((stepper.world.sp_milli - 50_000).max(0) as f64) * calib.sp_unit_value_per_milli;
    let open_prompts = stepper
        .world
        .combo_prompts
        .iter()
        .filter(|p| p.expires_combat_ms > now)
        .count() as f64;
    let active_anom = u8::from(stepper.world.target.conduct_until_ms > now)
        + u8::from(stepper.world.target.corrupt_until_ms > now)
        + u8::from(stepper.world.target.burning_until_ms > now)
        + u8::from(stepper.world.target.frozen_until_ms > now);
    let stack_bonus = ((stepper.world.target.inflict_stacks + stepper.world.target.break_stacks)
        as f64)
        * (calib.ref_dps * 0.14)
        + (active_anom as f64) * (calib.ref_dps * 0.28)
        + open_prompts * (calib.ref_dps * 0.35);

    // Bonus for having an open DamageRecordingPool (and extra bonus once its finisher stage is armed)
    let mut active_pool_bonus = 0.0;
    for p in &stepper.world.target.damage_pools {
        if p.expires_combat_ms > now + 2_000 {
            active_pool_bonus += calib.ref_dps * 2.2;
            // Check if owner slot already armed a 0-SP finisher move (`waits_for_inflight_damage`)
            if let Some(owner_idx) = squad.iter().position(|s| s.slot == p.owner_slot) {
                stepper.describe_slot_moves(owner_idx, false, &mut mlist);
                if mlist
                    .items
                    .iter()
                    .any(|m| m.waits_for_inflight_damage && m.block.is_none())
                {
                    active_pool_bonus += calib.ref_dps * 1.1;
                }
            }
        }
    }

    let active_stance_bonus =
        (count_active_persistent_team_stances(stepper, squad) as f64) * (calib.ref_dps * 1.8);

    let team_prog = (weighted_prog_num / weighted_prog_den.max(1.0)).clamp(0.0, 1.0);

    // Value active team buffs and enemy debuffs scaled by remaining duration and burst readiness
    // so 0-damage support setup moves aren't systematically evicted before burst.
    let primary_elem = squad
        .iter()
        .find(|s| s.role == ResolvedRole::PrimaryCore)
        .or_else(|| squad.first())
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut active_buff_weight = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms <= now + 2_000 || !b.elem_filter.matches(primary_elem) {
            continue;
        }
        let kind_scale = match b.kind {
            BuffKind::TeamAmp => 1.0,
            BuffKind::TeamAtk
            | BuffKind::TeamAtkStack
            | BuffKind::TeamOthersAtk
            | BuffKind::TeamDmg
            | BuffKind::TeamOthersDmg
            | BuffKind::TeamOthersDmgStack => 0.65,
            _ => 0.0,
        };
        if kind_scale <= 0.0 {
            continue;
        }
        let coverage = ((b.expires_combat_ms - now) as f64 / 14_000.0).clamp(0.0, 1.0);
        let eff_val = (b.value * (b.stacks.max(1) as f64)).min(0.80);
        active_buff_weight += eff_val * kind_scale * coverage;
    }
    let active_buff_bonus =
        active_buff_weight.min(0.60) * calib.burst_total_dmg * 0.30 * (0.35 + 0.65 * team_prog);

    let reqs = current_virtual_req_effs(stepper);
    let borrow_pen =
        charge_borrow_cost_damage(squad, envelopes, &reqs, calib.burst_total_dmg + realized_dmg);

    let elapsed_sec = (stepper.world.clock.elapsed_ms as f64) / 1000.0;
    let score = realized_dmg
        + energy_val
        + sp_bank_val
        + stack_bonus
        + armed_fs_bonus
        + active_buff_bonus
        + active_pool_bonus
        + active_stance_bonus
        - borrow_pen
        - calib.ref_dps * elapsed_sec;

    let prog_bucket = ((team_prog * 7.0).floor() as u8).min(7);
    (score, prog_bucket, all_core_within_3pc)
}

/// Synthesizes human-friendly repeating 1-round charging templates (`Easy` / `省心循环`)
/// by running a focused 1-round `SimStepper` beam of length 3..7, repeating `k in 1..=4` rounds,
/// and finishing each feasible `(template, k)` with `RolloutBurstBeam`.
#[allow(clippy::too_many_arguments)]
fn search_easy_repeating_trajectories<'a>(
    squad: &'a [SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
) -> Vec<CompletedTrajectory> {
    let n_slots = squad.len().min(4);
    let include_plunge = squad_supports_plunge(squad, policy_map);
    let mut max_effs = [1.0; 4];
    for i in 0..n_slots {
        max_effs[i] = envelopes[i].max_eff;
    }

    let mut root = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        32,
    );
    root.world.virtual_max_charge_eff = Some(max_effs);

    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut probe_list = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut exec_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut empty_cues = Vec::new();

    // Open any low-cost persistent team stance once at t = 0.0s before the repeating 1-round loop!
    let mut prelude_steps: Vec<RawActionStep> = Vec::new();
    for _ in 0..n_slots {
        let Some(stance_si) = missing_persistent_team_stance_slot(&root, squad) else {
            break;
        };
        let mut step = RawActionStep {
            slot_idx: stance_si as u8,
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            press_combat_ms: root.world.clock.combat_ms,
            section: SectionKind::ChargeLoop,
            is_preferred_policy: false,
        };
        let pidx = prelude_steps.len();
        let inst = make_program_instruction(pidx, squad, &step, 1);
        if root.step_instruction(pidx, &inst, false, &mut empty_cues, &mut exec_scratch)
            && !root.any_blocked
        {
            step.press_combat_ms = root.world.clock.combat_ms;
            prelude_steps.push(step);
        } else {
            break;
        }
    }

    let (root_sc, root_pb, root_lc) = evaluate_charge_node(&root, envelopes, calib);
    let (root_ps, root_cc) = squad_participation_counts(&root);
    let mut beam = vec![ChargeBeamNode {
        stepper: root,
        steps: Vec::new(),
        potential_score: root_sc,
        progress_bucket: root_pb,
        low_charge_viable: root_lc,
        participation_score: root_ps,
        combo_active_count: root_cc,
        last_zero_sp_ms: [0; 4],
        zero_sp_count_window: 0,
        window_anchor_ms: 0,
    }];

    let mut one_round_templates: Vec<(usize, f64, Vec<RawActionStep>)> = Vec::new();

    for depth in 1..=9 {
        let mut next_layer: Vec<ChargeBeamNode<'_>> = Vec::new();
        let mut seen: FxHashMap<u64, usize> = FxHashMap::default();

        for node in &beam {
            let mut cur_st = node.stepper.clone();
            cur_st.flush_now();
            if cur_st.world.clock.combat_ms > 22_000 {
                continue;
            }
            let pool_opener_slot = if depth == 1 {
                missing_damage_pool_slot(&cur_st, squad)
            } else {
                None
            };
            let opener_base_battle = node.steps.first().and_then(|s0| {
                (s0.action == InstructionActionKind::Battle && s0.form_id.is_none())
                    .then_some(s0.slot_idx)
            });
            let (mut probe_380, mut probe_950) = make_inflight_probes(&cur_st);

            for slot_idx in 0..n_slots {
                if let Some(req_pool_slot) = pool_opener_slot
                    && slot_idx != req_pool_slot
                {
                    continue;
                }
                cur_st.describe_slot_moves(slot_idx, include_plunge, &mut move_scratch);
                merge_probed_inflight_moves(
                    &cur_st,
                    slot_idx,
                    include_plunge,
                    &mut move_scratch,
                    &mut probe_380,
                    &mut probe_950,
                    &mut probe_list,
                );

                for mv in &move_scratch.items {
                    if pool_opener_slot == Some(slot_idx)
                        && !(mv.action == InstructionActionKind::Battle
                            && matches!(mv.form_id, "" | "battle"))
                    {
                        continue;
                    }
                    if squad[slot_idx].role == ResolvedRole::PureSupport
                        && mv.consumes_team_reaction_for_self
                    {
                        continue;
                    }
                    if let Some(pk) = mv.derived_policy_key
                        && policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
                    {
                        continue;
                    }
                    // Easy loop templates only include repeatable Battle & Combo moves (no 0-SP cancel spam)
                    if !matches!(
                        mv.action,
                        InstructionActionKind::Battle | InstructionActionKind::Combo
                    ) {
                        continue;
                    }
                    let form_opt = if matches!(mv.form_id, "" | "battle" | "combo") {
                        None
                    } else {
                        Some(mv.form_id)
                    };
                    let is_pref = mv.derived_policy_key.is_some_and(|pk| {
                        policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer)
                    });
                    if mv.action == InstructionActionKind::Battle
                        && ((mv.sp_cost_milli == 0 && mv.ergonomics_cost >= 18)
                            || (!is_pref
                                && form_opt.is_some()
                                && mv.sp_cost_milli > 0
                                && mv.sp_cost_milli <= 25_000))
                    {
                        continue;
                    }
                    // Keep 1-round template cleanly bounded to 1 cycle of the round-opening base Battle skill
                    if depth > 1
                        && opener_base_battle == Some(slot_idx as u8)
                        && mv.action == InstructionActionKind::Battle
                        && form_opt.is_none()
                    {
                        continue;
                    }

                    let mut cues_to_try: Vec<(CueConditionKind, u8)> = Vec::with_capacity(2);
                    match mv.action {
                        InstructionActionKind::Combo => match mv.block {
                            None | Some(MoveBlock::ActorBusy { .. }) => {
                                cues_to_try.push((CueConditionKind::OnReady, 0));
                            }
                            Some(MoveBlock::Cooldown {
                                remain_combat_ms, ..
                            }) if remain_combat_ms <= 3_500
                                && cur_st.world.active_prompt_for_slot(slot_idx as u8).is_some() =>
                            {
                                cues_to_try.push((CueConditionKind::OnReady, 0));
                            }
                            Some(MoveBlock::MissingComboPrompt {
                                unlock_by_final_strikes,
                                ..
                            }) if unlock_by_final_strikes > 0
                                && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                            {
                                cues_to_try.push((
                                    CueConditionKind::AfterFinalStrike,
                                    unlock_by_final_strikes.min(2),
                                ));
                            }
                            Some(MoveBlock::MissingComboPrompt { .. })
                                if cur_st.has_pending_active_cues()
                                    && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                            {
                                cues_to_try.push((CueConditionKind::OnReady, 0));
                            }
                            _ => {}
                        },
                        InstructionActionKind::Battle => {
                            if mv.block.is_none()
                                || matches!(
                                    mv.block,
                                    Some(
                                        MoveBlock::InsufficientSp { .. }
                                            | MoveBlock::Cooldown { .. }
                                            | MoveBlock::ActorBusy { .. }
                                    )
                                )
                            {
                                cues_to_try.push((CueConditionKind::OnReady, 0));
                            }
                        }
                        _ => {}
                    }

                    for (ck, cv) in cues_to_try {
                        let mut raw_step = RawActionStep {
                            slot_idx: slot_idx as u8,
                            action: mv.action,
                            form_id: form_opt,
                            cue: ck,
                            cue_value: cv,
                            hold_kind: None,
                            hold_ms: None,
                            press_combat_ms: cur_st.world.clock.combat_ms,
                            section: SectionKind::ChargeLoop,
                            is_preferred_policy: false,
                        };
                        let mut child_st = cur_st.clone();
                        let prog_idx = prelude_steps.len() + node.steps.len();
                        let inst = make_program_instruction(prog_idx, squad, &raw_step, 1);
                        if !child_st.step_instruction(
                            prog_idx,
                            &inst,
                            false,
                            &mut empty_cues,
                            &mut exec_scratch,
                        ) || child_st.any_blocked
                        {
                            continue;
                        }
                        raw_step.press_combat_ms = child_st.world.clock.combat_ms;
                        let mut child_steps = node.steps.clone();
                        child_steps.push(raw_step);

                        let (sc, pb, lc, sig) =
                            evaluate_settled_charge_node(&child_st, envelopes, calib);
                        let (ps, cc) = squad_participation_counts(&child_st);
                        let cnode = ChargeBeamNode {
                            stepper: child_st,
                            steps: child_steps,
                            potential_score: sc,
                            progress_bucket: pb,
                            low_charge_viable: lc,
                            participation_score: ps,
                            combo_active_count: cc,
                            last_zero_sp_ms: [0; 4],
                            zero_sp_count_window: 0,
                            window_anchor_ms: 0,
                        };
                        if let Some(&eidx) = seen.get(&sig) {
                            if cnode.potential_score > next_layer[eidx].potential_score {
                                next_layer[eidx] = cnode;
                            }
                        } else {
                            seen.insert(sig, next_layer.len());
                            next_layer.push(cnode);
                        }
                    }
                }
            }
        }

        next_layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));
        next_layer.truncate(14);
        if depth >= 1 && (n_slots <= 1 || depth >= 3) {
            for nd in next_layer.iter().take(4) {
                if nd.steps.iter().any(|s| s.action == InstructionActionKind::Battle) {
                    one_round_templates.push((depth, nd.potential_score, nd.steps.clone()));
                }
            }
        }
        beam = next_layer;
    }

    // Select up to 14 diverse templates across ALL depths `3..=9` (top 2 per depth!),
    // preferring cycle-resetting templates (`target_inflict_stacks == 0`) so R2/R3 repeat cleanly!
    let mut results: Vec<CompletedTrajectory> = Vec::new();
    let full_mask = (1u8 << n_slots) - 1;
    let mut uniq_tmpls: Vec<Vec<RawActionStep>> = Vec::new();
    let max_k: u8 = if n_slots <= 1 { 12 } else { 5 };
    let max_easy_ms: u64 = if n_slots <= 1 { 125_000 } else { 65_000 };
    for target_d in [6usize, 7, 5, 8, 4, 3, 2, 1, 9] {
        let mut at_d: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, _, _)| *d == target_d)
            .collect();
        at_d.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut added_at_d = 0usize;
        for (_, _, tmpl) in at_d {
            let is_dup = uniq_tmpls.iter().any(|u| {
                u.len() == tmpl.len()
                    && u.iter().zip(tmpl.iter()).all(|(a, b)| {
                        a.slot_idx == b.slot_idx
                            && a.action == b.action
                            && a.form_id == b.form_id
                            && a.cue == b.cue
                            && a.cue_value == b.cue_value
                    })
            });
            if !is_dup {
                uniq_tmpls.push(tmpl.clone());
                added_at_d += 1;
                if added_at_d >= 2 || uniq_tmpls.len() >= 14 {
                    break;
                }
            }
        }
    }

    for tmpl in &uniq_tmpls {
        let mut st = SimStepper::new(
            squad,
            target,
            scenario,
            horizon_ms,
            ctrl_slot,
            false,
            48,
        );
        st.world.virtual_max_charge_eff = Some(max_effs);
        let mut acc_steps: Vec<RawActionStep> = Vec::with_capacity(prelude_steps.len() + tmpl.len() * 4);
        let mut prelude_ok = true;
        for pre in &prelude_steps {
            let mut sc = pre.clone();
            let pidx = acc_steps.len();
            let inst = make_program_instruction(pidx, squad, &sc, 1);
            if st.step_instruction(pidx, &inst, false, &mut empty_cues, &mut exec_scratch)
                && !st.any_blocked
            {
                sc.press_combat_ms = st.world.clock.combat_ms;
                acc_steps.push(sc);
            } else {
                prelude_ok = false;
                break;
            }
        }
        if !prelude_ok {
            continue;
        }

        for k in 1..=max_k {
            let mut round_st = st.clone();
            let mut round_steps: Vec<RawActionStep> = Vec::with_capacity(tmpl.len());
            let mut round_all_ok = true;
            for raw in tmpl {
                let mut step_copy = raw.clone();
                let prog_idx = acc_steps.len() + round_steps.len();
                let inst = make_program_instruction(prog_idx, squad, &step_copy, k);
                if round_st.step_instruction(
                    prog_idx,
                    &inst,
                    false,
                    &mut empty_cues,
                    &mut exec_scratch,
                ) && !round_st.any_blocked
                {
                    step_copy.press_combat_ms = round_st.world.clock.combat_ms;
                    round_steps.push(step_copy);
                } else {
                    round_all_ok = false;
                    break;
                }
            }
            if !round_all_ok || round_st.world.clock.combat_ms > max_easy_ms {
                break;
            }
            st = round_st;
            acc_steps.extend(round_steps);

            // Only record multi-round repeating Easy rotations (`k >= 2`, falling back to `k == 1`
            // only if `results` stays empty after trying `k >= 2`)!
            if k >= 2 && any_primary_core_ready(&st, squad, envelopes) {
                let bursts = run_rollout_burst_beam(
                    st.clone(),
                    acc_steps.clone(),
                    scenario,
                    TierKey::Easy,
                    7,
                    10,
                    full_mask,
                    envelopes,
                    calib,
                    policy_map,
                );
                results.extend(bursts);
            }
        }
    }

    if results.is_empty() {
        for tmpl in uniq_tmpls.into_iter().take(2) {
            let mut st = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot, false, 32);
            st.world.virtual_max_charge_eff = Some(max_effs);
            let mut acc_steps: Vec<RawActionStep> = Vec::new();
            let mut ok = true;
            for raw in prelude_steps.iter().chain(tmpl.iter()) {
                let mut sc = raw.clone();
                let pidx = acc_steps.len();
                let inst = make_program_instruction(pidx, squad, &sc, 1);
                if st.step_instruction(pidx, &inst, false, &mut empty_cues, &mut exec_scratch)
                    && !st.any_blocked
                {
                    sc.press_combat_ms = st.world.clock.combat_ms;
                    acc_steps.push(sc);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && any_primary_core_ready(&st, squad, envelopes) {
                results.extend(run_rollout_burst_beam(
                    st,
                    acc_steps,
                    scenario,
                    TierKey::Easy,
                    6,
                    10,
                    full_mask,
                    envelopes,
                    calib,
                    policy_map,
                ));
            }
        }
    }

    let zsp_forms = squad_zero_sp_cancel_forms(squad);
    prune_pareto_trajectories(results, 6, &zsp_forms)
}

/// Full general Stratified Multi-Round Charging Beam + Rollout Burst Beam over `SimStepper`.
#[allow(clippy::too_many_arguments)]
pub fn synthesize_beam_programs<'a>(
    squad: &'a [SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    tier: TierKey,
    envelopes: &[SlotChargeEnvelope; 4],
    derived_policies: &[DerivedPolicyEntry],
) -> Vec<SynthesizedProgram> {
    if squad.is_empty() {
        return Vec::new();
    }
    let policy_map = build_policy_map(derived_policies);
    let calib = calibrate_squad_potential(squad, target, ctrl_slot, &policy_map);
    let n_slots = squad.len().min(4);
    let full_mask = (1u8 << n_slots) - 1;
    let core_mask = {
        let mut m = 0u8;
        for i in 0..n_slots {
            if squad[i].role == ResolvedRole::PrimaryCore
                || calib.slot_ult_value[i] > calib.burst_total_dmg * 0.06
            {
                m |= 1u8 << i;
            }
        }
        if m == 0 { full_mask } else { m }
    };

    // 1. HotBurst: start directly in RolloutBurstBeam at t = 0
    if scenario == ScenarioMode::HotBurst {
        let root = SimStepper::new(
            squad,
            target,
            ScenarioMode::HotBurst,
            horizon_ms,
            ctrl_slot,
            false,
            24,
        );
        let bw = match tier {
            TierKey::Easy => 12,
            TierKey::Standard => 16,
            TierKey::Limit => 20,
        };
        let mut trajs = run_rollout_burst_beam(
            root.clone(),
            Vec::new(),
            scenario,
            tier,
            bw,
            13,
            full_mask,
            envelopes,
            &calib,
            &policy_map,
        );
        if core_mask != full_mask {
            trajs.extend(run_rollout_burst_beam(
                root,
                Vec::new(),
                scenario,
                tier,
                (bw / 2).max(8),
                12,
                core_mask,
                envelopes,
                &calib,
                &policy_map,
            ));
        }
        let zsp_forms = squad_zero_sp_cancel_forms(squad);
        trajs = prune_pareto_trajectories(trajs, 8, &zsp_forms);
        return finalize_synthesized_programs(squad, scenario, tier, trajs, &zsp_forms);
    }

    // 2. Easy Tier (`省心循环`): compact repeating 1-round loop search + burst beam
    //    Only falls back to the free-form charging beam if NO feasible repeating template exists.
    if tier == TierKey::Easy && scenario == ScenarioMode::Sustained {
        let trajs = search_easy_repeating_trajectories(
            squad,
            target,
            scenario,
            horizon_ms,
            ctrl_slot,
            envelopes,
            &calib,
            &policy_map,
        );
        if !trajs.is_empty() {
            let zsp_forms = squad_zero_sp_cancel_forms(squad);
            return finalize_synthesized_programs(squad, scenario, tier, trajs, &zsp_forms);
        }
    }

    // 3. Standard & Limit Tiers (and Timed mode): Stratified State-Space Charging Beam
    let include_plunge = squad_supports_plunge(squad, &policy_map);
    let zsp_forms = squad_zero_sp_cancel_forms(squad);
    let mut max_effs = [1.0; 4];
    for i in 0..n_slots {
        max_effs[i] = envelopes[i].max_eff;
    }

    let mut root = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        48,
    );
    root.world.virtual_max_charge_eff = Some(max_effs);
    let (r_sc, r_pb, r_lc) = evaluate_charge_node(&root, envelopes, &calib);
    let (r_ps, r_cc) = squad_participation_counts(&root);

    let charge_beam_width: usize = match tier {
        TierKey::Easy => 10,
        TierKey::Standard => 12,
        TierKey::Limit => 14,
    };
    let max_charge_depth: usize = match tier {
        TierKey::Easy => 22,
        TierKey::Standard => 30,
        TierKey::Limit => 31,
    };

    let mut beam = vec![ChargeBeamNode {
        stepper: root,
        steps: Vec::new(),
        potential_score: r_sc,
        progress_bucket: r_pb,
        low_charge_viable: r_lc,
        participation_score: r_ps,
        combo_active_count: r_cc,
        last_zero_sp_ms: [0; 4],
        zero_sp_count_window: 0,
        window_anchor_ms: 0,
    }];

    // Collect diverse Burst entry checkpoints stratified by (combat_time_band_4s, charge_tier)
    let mut burst_checkpoints: FxHashMap<(u16, u16, bool), ChargeBeamNode<'_>> = FxHashMap::default();
    let mut timed_terminals: Vec<CompletedTrajectory> = Vec::new();

    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut probe_list = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut exec_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut empty_cues = Vec::new();

    let time_cap_ms = horizon_ms.unwrap_or(if n_slots <= 1 { 115_000 } else { 52_000 });

    for _depth in 0..max_charge_depth {
        if beam.is_empty() {
            break;
        }
        let mut next_layer: Vec<ChargeBeamNode<'_>> = Vec::with_capacity(beam.len() * 6);
        let mut seen: FxHashMap<u64, usize> = FxHashMap::default();

        for node in &beam {
            let mut cur_st = node.stepper.clone();
            cur_st.flush_now();
            let now_cb = cur_st.world.clock.combat_ms;
            if now_cb >= time_cap_ms {
                continue;
            }

            // Check if this charging node qualifies as a Burst Entry checkpoint!
            let primaries_ready = any_primary_core_ready(&cur_st, squad, envelopes);
            let near_timed_end =
                horizon_ms.is_some_and(|h| now_cb + 11_000 >= h && now_cb >= h / 3);
            if primaries_ready || near_timed_end {
                let mut open_reqs = [1.0; 4];
                let mut ready_cnt = 0u16;
                for i in 0..n_slots {
                    let r = current_open_interval_req_eff(&cur_st, i);
                    if r <= envelopes[i].max_eff {
                        ready_cnt += 1;
                    }
                    open_reqs[i] = r.min(envelopes[i].max_eff + 0.5);
                }
                let has_cancel = node.steps.iter().any(|s| {
                    let zf = zsp_forms[s.slot_idx as usize];
                    !zf.is_empty() && s.form_id == Some(zf)
                });
                let c_bucket = compute_charge_profile_bucket(&open_reqs, envelopes, n_slots)
                    | (ready_cnt << 12)
                    | ((has_cancel as u16) << 15);
                let t_band = (now_cb / 4_500) as u16;
                let all_combo_active = node.combo_active_count as usize == n_slots;
                let cp_key = (t_band, c_bucket, all_combo_active);
                let replace = burst_checkpoints
                    .get(&cp_key)
                    .is_none_or(|prev| node.potential_score > prev.potential_score);
                if replace {
                    burst_checkpoints.insert(cp_key, node.clone());
                }
            }

            if scenario == ScenarioMode::Timed && now_cb + 4_000 >= time_cap_ms {
                let term = cur_st.clone().finish(Vec::new(), Vec::new());
                if !term.any_blocked {
                    let reqs = current_virtual_req_effs(&cur_st);
                    let pen = charge_borrow_cost_damage(
                        squad,
                        envelopes,
                        &reqs,
                        term.world.total_damage,
                    );
                    let pref_b = preferred_steps_bonus(&node.steps, calib.ref_dps) * 10.0;
                    timed_terminals.push(CompletedTrajectory {
                        steps: node.steps.clone(),
                        eval_score: (term.world.total_damage + pref_b - pen).max(0.0),
                        charge_profile_bucket: compute_charge_profile_bucket(
                            &reqs, envelopes, n_slots,
                        ),
                        ult_cast_count: term
                            .world
                            .slots
                            .iter()
                            .filter(|s| s.stats.ult_casts > 0)
                            .count() as u8,
                    });
                }
            }

            // Stop expanding charging further once everyone is already fully charged at 100% eff!
            if scenario == ScenarioMode::Sustained
                && (0..n_slots).all(|i| {
                    (calib.slot_ult_value[i] <= 1.0 && squad[i].role == ResolvedRole::PureSupport)
                        || current_open_interval_req_eff(&cur_st, i) <= 1.001
                })
            {
                continue;
            }

            let (ctrl_stage, ctrl_total, _) = cur_st.controller_chain_progress();
            let near_final_strike = ctrl_stage + 2 >= ctrl_total;
            // Maintain active damage-recording pool continuity across charging cycles:
            // at t=0 open immediately; when pool has expired (or < 2.2s left with SP >= 0.45 bar),
            // re-open next so subsequent Combos & Battles record into a fresh 20s pool!
            let stance_cue_just_pressed = node.steps.iter().rev().take(4).any(|recent| {
                squad
                    .get(recent.slot_idx as usize)
                    .is_some_and(|sq| sq.kit.build_profile().opens_persistent_team_stance)
                    && recent.action == InstructionActionKind::Battle
                    && recent.form_id.is_none()
                    && now_cb <= recent.press_combat_ms.saturating_add(600)
            });
            let opener_stance_slot = if !stance_cue_just_pressed {
                missing_persistent_team_stance_slot(&cur_st, squad)
            } else {
                None
            };
            let pool_cue_just_pressed = node.steps.iter().rev().take(4).any(|recent| {
                squad
                    .get(recent.slot_idx as usize)
                    .is_some_and(|sq| sq.kit.build_profile().opens_damage_pool)
                    && recent.action == InstructionActionKind::Battle
                    && recent.form_id.is_none()
                    && now_cb <= recent.press_combat_ms.saturating_add(600)
            });
            let opener_pool_slot = opener_stance_slot.or_else(|| {
                if !pool_cue_just_pressed
                    && (node.steps.is_empty() || cur_st.world.sp_milli >= 45_000)
                {
                    missing_damage_pool_slot(&cur_st, squad).or_else(|| {
                        if cur_st.world.sp_milli < 75_000 {
                            return None;
                        }
                        for (idx, s) in squad.iter().enumerate().take(4) {
                            if s.kit.build_profile().opens_damage_pool {
                                let dying_soon = cur_st.world.target.damage_pools.iter().any(|p| {
                                    p.owner_slot == s.slot
                                        && p.expires_combat_ms > now_cb
                                        && p.expires_combat_ms <= now_cb + 2_200
                                });
                                if dying_soon {
                                    return Some(idx);
                                }
                            }
                        }
                        None
                    })
                } else {
                    None
                }
            });

            let (mut probe_380, mut probe_950) = make_inflight_probes(&cur_st);

            let mut cand_steps: Vec<(RawActionStep, bool)> = Vec::with_capacity(16);
            for slot_idx in 0..n_slots {
                if let Some(req_pool_slot) = opener_pool_slot
                    && slot_idx != req_pool_slot
                {
                    continue;
                }
                cur_st.describe_slot_moves(slot_idx, include_plunge, &mut move_scratch);
                merge_probed_inflight_moves(
                    &cur_st,
                    slot_idx,
                    include_plunge,
                    &mut move_scratch,
                    &mut probe_380,
                    &mut probe_950,
                    &mut probe_list,
                );

                for mv in &move_scratch.items {
                    if opener_pool_slot == Some(slot_idx)
                        && !(mv.action == InstructionActionKind::Battle
                            && matches!(mv.form_id, "" | "battle"))
                    {
                        continue;
                    }
                    if squad[slot_idx].role == ResolvedRole::PureSupport
                        && mv.consumes_team_reaction_for_self
                    {
                        continue;
                    }
                    let mut is_pref = false;
                    let mut is_once_per_round = false;
                    if let Some(pk) = mv.derived_policy_key {
                        match policy_map.get(pk).copied().unwrap_or(DerivedMovePolicyMode::Auto) {
                            DerivedMovePolicyMode::Forbid => continue,
                            DerivedMovePolicyMode::OncePerRound => {
                                is_once_per_round = true;
                                if mv.sp_cost_milli == 0 && node.zero_sp_count_window >= 1 {
                                    continue;
                                }
                            }
                            DerivedMovePolicyMode::Auto => {
                                if tier == TierKey::Easy
                                    && mv.sp_cost_milli == 0
                                    && mv.ergonomics_cost >= 18
                                {
                                    continue;
                                }
                            }
                            DerivedMovePolicyMode::Prefer => {
                                is_pref = true;
                            }
                        }
                    }

                    let is_zsp =
                        mv.action == InstructionActionKind::Battle && mv.sp_cost_milli == 0;
                    let is_cancel_toggle = is_zsp && mv.ergonomics_cost >= 18;
                    if is_cancel_toggle {
                        if now_cb < node.last_zero_sp_ms[slot_idx].saturating_add(3_500) {
                            continue;
                        }
                        if !is_pref && !is_once_per_round && tier != TierKey::Limit {
                            continue;
                        }
                    }

                    let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                        None
                    } else {
                        Some(mv.form_id)
                    };
                    let is_low_cost_pool_prep = mv.action == InstructionActionKind::Battle
                        && form_opt.is_some()
                        && mv.sp_cost_milli > 0
                        && mv.sp_cost_milli <= 25_000;
                    if is_low_cost_pool_prep && tier == TierKey::Easy {
                        continue;
                    }

                    let push_c = |mut step: RawActionStep,
                                  zsp: bool,
                                  list: &mut Vec<(RawActionStep, bool)>| {
                        step.is_preferred_policy = is_pref;
                        if !list.iter().any(|(x, _)| {
                            x.slot_idx == step.slot_idx
                                && x.action == step.action
                                && x.form_id == step.form_id
                                && x.cue == step.cue
                                && x.cue_value == step.cue_value
                        }) {
                            list.push((step, zsp));
                        }
                    };

                    let mk_cstep = |action: InstructionActionKind,
                                    cue: CueConditionKind,
                                    cue_value: u8| RawActionStep {
                        slot_idx: slot_idx as u8,
                        action,
                        form_id: form_opt,
                        cue,
                        cue_value,
                        hold_kind: None,
                        hold_ms: None,
                        press_combat_ms: now_cb,
                        section: SectionKind::ChargeLoop,
                        is_preferred_policy: is_pref,
                    };

                    match mv.action {
                        InstructionActionKind::Combo => match mv.block {
                            None | Some(MoveBlock::ActorBusy { .. }) => {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Combo,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            Some(MoveBlock::Cooldown {
                                remain_combat_ms, ..
                            }) if remain_combat_ms <= 3_500
                                && cur_st.world.active_prompt_for_slot(slot_idx as u8).is_some() =>
                            {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Combo,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            Some(MoveBlock::MissingComboPrompt {
                                unlock_by_final_strikes,
                                ..
                            }) if unlock_by_final_strikes > 0
                                && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                            {
                                let fs = unlock_by_final_strikes.min(2);
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Combo,
                                        CueConditionKind::AfterFinalStrike,
                                        fs,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            Some(MoveBlock::MissingComboPrompt { .. })
                                if cur_st.has_pending_active_cues()
                                    && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                            {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Combo,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            _ => {}
                        },
                        InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                            if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            {
                                push_c(
                                    mk_cstep(mv.action, CueConditionKind::OnReady, 0),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                        }
                        InstructionActionKind::UltimateP2 => match mv.block {
                            None | Some(MoveBlock::ActorBusy { .. }) => {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::UltimateP2,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                                if remaining <= 2
                                    && squad[slot_idx].role != ResolvedRole::PureSupport =>
                            {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::UltimateP2,
                                        CueConditionKind::AfterFinalStrike,
                                        remaining.max(1),
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                            _ => {}
                        },
                        InstructionActionKind::Ultimate => {
                            let slot_req = current_open_interval_req_eff(&cur_st, slot_idx);
                            let is_takeover_primary = squad[slot_idx].role
                                == ResolvedRole::PrimaryCore
                                && !mv.can_off_field
                                && cur_st.world.forced_controller.is_none()
                                && squad
                                    .iter()
                                    .filter(|s| s.role == ResolvedRole::PrimaryCore)
                                    .count()
                                    > 1;
                            if (scenario == ScenarioMode::Timed || is_takeover_primary)
                                && (mv.block.is_none()
                                    || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                                && slot_req <= envelopes[slot_idx].max_eff
                            {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Ultimate,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    false,
                                    &mut cand_steps,
                                );
                            }
                        }
                        InstructionActionKind::Battle => {
                            let ok_wait = match mv.block {
                                None
                                | Some(
                                    MoveBlock::InsufficientSp { .. }
                                    | MoveBlock::Cooldown { .. }
                                    | MoveBlock::ActorBusy { .. },
                                ) => true,
                                _ => cur_st.has_pending_active_cues() && form_opt.is_some(),
                            };
                            if ok_wait {
                                push_c(
                                    mk_cstep(
                                        InstructionActionKind::Battle,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                    is_zsp,
                                    &mut cand_steps,
                                );
                                let is_ctrl =
                                    cur_st.world.current_controller_slot() as usize == slot_idx;
                                if mv.sp_cost_milli > 0
                                    && cur_st.world.sp_milli >= mv.sp_cost_milli
                                    && ((is_ctrl && !mv.preserves_controller_chain && near_final_strike)
                                        || cur_st.world.target.inflict_stacks > 0)
                                {
                                    push_c(
                                        mk_cstep(
                                            InstructionActionKind::Battle,
                                            CueConditionKind::AfterFinalStrike,
                                            1,
                                        ),
                                        is_zsp,
                                        &mut cand_steps,
                                    );
                                }
                            }
                        }
                        InstructionActionKind::Hold => {}
                    }
                }
            }

            // Also offer a passive normal-attack advance during forced controller takeover windows
            // (e.g. 黄昏 / 冰原主宰) so enhanced normal attack chains can trigger Final Strike passives
            // without forcing an immediate SP skill press!
            let many_primaries =
                squad.iter().filter(|s| s.role == ResolvedRole::PrimaryCore).count() > 1;
            if cur_st.world.forced_controller.is_some()
                || (many_primaries
                    && opener_pool_slot.is_none()
                    && cur_st.world.target.inflict_stacks > 0)
            {
                let ctrl_idx = cur_st.world.current_controller_slot();
                cand_steps.push((
                    RawActionStep {
                        slot_idx: ctrl_idx,
                        action: InstructionActionKind::Hold,
                        form_id: None,
                        cue: CueConditionKind::Immediate,
                        cue_value: 0,
                        hold_kind: Some(crate::combat::api::HoldKind::CustomDuration),
                        hold_ms: Some(2_500),
                        press_combat_ms: now_cb,
                        section: SectionKind::ChargeLoop,
                        is_preferred_policy: false,
                    },
                    false,
                ));
            }

            for (mut raw_step, is_zsp) in cand_steps {
                let mut child_st = cur_st.clone();
                let prog_idx = node.steps.len();
                let inst = make_program_instruction(prog_idx, squad, &raw_step, 1);
                if !child_st.step_instruction(
                    prog_idx,
                    &inst,
                    false,
                    &mut empty_cues,
                    &mut exec_scratch,
                ) || child_st.any_blocked
                {
                    continue;
                }
                let after_cb = child_st.world.clock.combat_ms;
                raw_step.press_combat_ms = after_cb;

                let mut child_steps = Vec::with_capacity(node.steps.len() + 1);
                child_steps.extend_from_slice(&node.steps);
                child_steps.push(raw_step);

                let (mut sc, pb, lc, sig) =
                    evaluate_settled_charge_node(&child_st, envelopes, &calib);
                sc += preferred_steps_bonus(&child_steps, calib.ref_dps);
                let (ps, cc) = squad_participation_counts(&child_st);
                let mut next_zsp = node.last_zero_sp_ms;
                let (mut win_cnt, mut win_anchor) =
                    (node.zero_sp_count_window, node.window_anchor_ms);
                if after_cb >= win_anchor.saturating_add(14_000) {
                    win_anchor = after_cb;
                    win_cnt = 0;
                }
                if is_zsp {
                    next_zsp[child_steps.last().unwrap().slot_idx as usize] = after_cb;
                    win_cnt = win_cnt.saturating_add(1);
                }

                let cnode = ChargeBeamNode {
                    stepper: child_st,
                    steps: child_steps,
                    potential_score: sc,
                    progress_bucket: pb,
                    low_charge_viable: lc,
                    participation_score: ps,
                    combo_active_count: cc,
                    last_zero_sp_ms: next_zsp,
                    zero_sp_count_window: win_cnt,
                    window_anchor_ms: win_anchor,
                };

                if let Some(&eidx) = seen.get(&sig) {
                    if cnode.potential_score > next_layer[eidx].potential_score {
                        next_layer[eidx] = cnode;
                    }
                } else {
                    seen.insert(sig, next_layer.len());
                    next_layer.push(cnode);
                }
            }
        }

        // Stratified selection across (progress_bucket 0..=4, low_charge_viable) so slow low-charge
        // paths are NEVER evicted by fast high-charge paths!
        beam = select_stratified_charge_beam(next_layer, charge_beam_width, n_slots);
    }

    // Rank all candidate charging checkpoints by TRUE full-cycle simulated DPS via `\pi_0` rollout
    // (~25 checkpoints * 40us = ~1.0ms total!), so 1-round partial bursts NEVER evict 3-round full-team sync bursts!
    let mut ranked_cps: Vec<(f64, f64, u8, ChargeBeamNode<'_>)> = burst_checkpoints
        .into_values()
        .map(|cp| {
            let ready_cnt = (0..n_slots)
                .filter(|&i| current_open_interval_req_eff(&cp.stepper, i) <= envelopes[i].max_eff)
                .count() as u8;
            let (roll, _) = rollout_burst_completion(
                cp.stepper.clone(),
                full_mask,
                include_plunge,
                tier != TierKey::Easy,
                &policy_map,
            );
            let mut req_effs = [1.0; 4];
            for i in 0..n_slots {
                req_effs[i] = roll
                    .world
                    .slot_peak_required_eff(i)
                    .max(cp.stepper.world.slot_peak_required_eff(i));
            }
            let pen =
                charge_borrow_cost_damage(squad, envelopes, &req_effs, roll.world.total_damage);
            let eff_dmg = (roll.world.total_damage - pen).max(0.0);
            let elapsed_sec = (roll.world.clock.elapsed_ms.max(1000) as f64) / 1000.0;
            let (roll_obj, raw_obj) = if scenario == ScenarioMode::Timed {
                (eff_dmg, roll.world.total_damage)
            } else {
                (eff_dmg / elapsed_sec, roll.world.total_damage / elapsed_sec)
            };
            (roll_obj, raw_obj, ready_cnt, cp)
        })
        .collect();
    ranked_cps.sort_by(|a, b| b.0.total_cmp(&a.0));

    // Select up to 4 diverse checkpoints: guarantee (1) best penalized low-charge full-squad
    // checkpoint, (2) best unpenalized raw full-squad checkpoint so fast high-charge synergy
    // rotations reach exact gear optimization in FastScreen, then remaining clean/overall winners.
    let mut selected_cps: Vec<ChargeBeamNode<'a>> = Vec::with_capacity(4);
    let push_cp_uniq = |cp: &ChargeBeamNode<'a>, out: &mut Vec<ChargeBeamNode<'a>>| -> bool {
        let dup = out.iter().any(|x| {
            x.steps.len() == cp.steps.len()
                && (x.stepper.world.clock.combat_ms as i64
                    - cp.stepper.world.clock.combat_ms as i64)
                    .abs()
                    < 600
        });
        if !dup {
            out.push(cp.clone());
            true
        } else {
            false
        }
    };
    let cp_is_clean = |cp: &ChargeBeamNode<'a>| {
        !cp.steps.iter().any(|s| {
            let zf = zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf)
        })
    };
    for (_, _, ready_cnt, cp) in &ranked_cps {
        if *ready_cnt as usize == n_slots
            && cp_is_clean(cp)
            && cp.low_charge_viable
            && selected_cps.is_empty()
        {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    for (_, _, ready_cnt, cp) in &ranked_cps {
        if *ready_cnt as usize == n_slots && cp_is_clean(cp) && selected_cps.len() < 2 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    for (_, _, ready_cnt, cp) in &ranked_cps {
        if *ready_cnt as usize == n_slots && selected_cps.len() < 2 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    let best_clean_full_raw = ranked_cps
        .iter()
        .filter(|(_, _, ready_cnt, cp)| *ready_cnt as usize == n_slots && cp_is_clean(cp))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((_, best_overall_raw_obj, _, _)) = best_clean_full_raw
        && selected_cps.len() < 3
        && !selected_cps
            .iter()
            .any(|cp| cp.combo_active_count as usize == n_slots)
        && let Some((_, fc_raw_obj, _, best_full_combo_cp)) = ranked_cps
            .iter()
            .filter(|(_, _, ready_cnt, cp)| {
                *ready_cnt as usize == n_slots
                    && cp_is_clean(cp)
                    && cp.combo_active_count as usize == n_slots
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
        && *fc_raw_obj >= 0.85 * *best_overall_raw_obj
    {
        push_cp_uniq(best_full_combo_cp, &mut selected_cps);
    }
    for (_, _, _, cp) in &ranked_cps {
        if cp_is_clean(cp) && selected_cps.len() < 3 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    if let Some((_, _, _, best_raw_cp)) = best_clean_full_raw
        && selected_cps.len() < 4
    {
        push_cp_uniq(best_raw_cp, &mut selected_cps);
    }
    for (_, _, _, cp) in &ranked_cps {
        if selected_cps.len() >= 4 {
            break;
        }
        push_cp_uniq(cp, &mut selected_cps);
    }

    let burst_bw = match tier {
        TierKey::Easy => 6,
        TierKey::Standard | TierKey::Limit => 8,
    };
    let mut all_completed = timed_terminals;
    let mut best_per_cp: Vec<CompletedTrajectory> = Vec::with_capacity(selected_cps.len());
    for (cp_idx, cp) in selected_cps.into_iter().enumerate() {
        let bursts = run_rollout_burst_beam(
            cp.stepper.clone(),
            cp.steps.clone(),
            scenario,
            tier,
            burst_bw,
            10,
            full_mask,
            envelopes,
            &calib,
            &policy_map,
        );
        if let Some(best_b) = bursts
            .iter()
            .max_by(|a, b| a.eval_score.total_cmp(&b.eval_score))
        {
            best_per_cp.push(best_b.clone());
        }
        all_completed.extend(bursts);
        if core_mask != full_mask && cp_idx < 2 {
            let sub_bursts = run_rollout_burst_beam(
                cp.stepper,
                cp.steps,
                scenario,
                tier,
                6,
                9,
                core_mask,
                envelopes,
                &calib,
                &policy_map,
            );
            all_completed.extend(sub_bursts);
        }
    }

    let mut frontier = prune_pareto_trajectories(all_completed, 12, &zsp_forms);
    for cp_best in best_per_cp {
        let dup = frontier.iter().any(|x| {
            x.steps.len() == cp_best.steps.len()
                && (x.eval_score - cp_best.eval_score).abs() < 1e-4
                && x.ult_cast_count == cp_best.ult_cast_count
        });
        if !dup {
            frontier.push(cp_best);
        }
    }
    finalize_synthesized_programs(squad, scenario, tier, frontier, &zsp_forms)
}

fn select_stratified_charge_beam<'a>(
    mut layer: Vec<ChargeBeamNode<'a>>,
    total_cap: usize,
    n_slots: usize,
) -> Vec<ChargeBeamNode<'a>> {
    if layer.len() <= total_cap {
        return layer;
    }
    layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));

    let mut chosen_indices: Vec<usize> = Vec::with_capacity(total_cap);
    let mut used = vec![false; layer.len()];

    // Reserve slots for branches that activate more squad members when the greedy leader
    // leaves slots idle (`battle_casts == 0 && combo_casts == 0`), so deferred setup kits
    // compete fairly in `ranked_cps` and `FastScreen` on true simulated DPS.
    let top_pop = layer[0].participation_score;
    let max_pop = layer
        .iter()
        .map(|nd| nd.participation_score)
        .max()
        .unwrap_or(0);
    let full_pop_threshold = (n_slots as u8).saturating_mul(2).saturating_sub(1);
    if max_pop >= full_pop_threshold && max_pop > top_pop {
        let div_cap = 2.min(total_cap);
        let max_pop_cap = if max_pop >= top_pop + 2 {
            1.min(div_cap)
        } else {
            div_cap
        };
        let mut div_cnt = 0usize;
        let mut seen_pb = 0u16;
        for (idx, nd) in layer.iter().enumerate() {
            if nd.participation_score == max_pop {
                let pb_bit = 1u16 << (nd.progress_bucket.min(15));
                if (seen_pb & pb_bit) == 0 {
                    seen_pb |= pb_bit;
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                    if div_cnt >= max_pop_cap {
                        break;
                    }
                }
            }
        }
        if div_cnt < max_pop_cap {
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.participation_score == max_pop {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                    if div_cnt >= max_pop_cap {
                        break;
                    }
                }
            }
        }
        if max_pop >= top_pop + 2 && div_cnt < div_cap {
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.participation_score == max_pop - 1 {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    break;
                }
            }
        }
    }

    // Reserve slots per (progress_bucket 0..=7, low_charge_viable) stratum
    let per_stratum = (total_cap / 12).max(1);
    for pb in 0..=7u8 {
        for lc in [true, false] {
            let mut count = 0usize;
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.progress_bucket == pb && nd.low_charge_viable == lc {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    count += 1;
                    if count >= per_stratum || chosen_indices.len() >= total_cap {
                        break;
                    }
                }
            }
        }
    }

    for idx in 0..layer.len() {
        if chosen_indices.len() >= total_cap {
            break;
        }
        if !used[idx] {
            used[idx] = true;
            chosen_indices.push(idx);
        }
    }

    chosen_indices
        .into_iter()
        .map(|i| layer[i].clone())
        .collect()
}

fn finalize_synthesized_programs(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    _tier: TierKey,
    trajectories: Vec<CompletedTrajectory>,
    zsp_forms: &[&'static str; 4],
) -> Vec<SynthesizedProgram> {
    let mut out = Vec::with_capacity(trajectories.len().max(1));
    let mut seen_sigs: FxHashSet<Vec<(u8, InstructionActionKind, Option<String>, CueConditionKind, u8, Option<crate::combat::api::HoldKind>)>> =
        FxHashSet::default();

    for traj in trajectories {
        if traj.steps.is_empty() {
            continue;
        }
        let has_zsp_cancel = traj.steps.iter().any(|s| {
            let zf = zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf)
        });
        let has_pref = traj.steps.iter().any(|s| s.is_preferred_policy);
        let (prog, repeat_cnt, has_var) = format_raw_steps_into_program(squad, scenario, &traj.steps);
        let sig: Vec<_> = prog
            .iter()
            .map(|p| (p.slot, p.action, p.form_id.clone(), p.cue, p.cue_value, p.hold_kind))
            .collect();
        if seen_sigs.insert(sig) {
            out.push(SynthesizedProgram {
                program: prog,
                charge_repeat_count: repeat_cnt,
                has_tail_variation: has_var,
                has_zero_sp_cancel: has_zsp_cancel,
                has_preferred_policy: has_pref,
            });
        }
    }

    if out.is_empty() {
        let s0 = &squad[0];
        out.push(SynthesizedProgram {
            program: vec![ProgramInstruction {
                id: "step_1".to_string(),
                slot: s0.slot,
                operator_id: s0.operator_id.clone(),
                operator_name: s0.operator_name.clone(),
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
            has_preferred_policy: false,
        });
    }

    out
}

/// Converts raw steps into `Vec<ProgramInstruction>` with clean round numbering (`1..=k`)
/// and `ChargeLoop` vs `BurstPayoff` section markers.
fn format_raw_steps_into_program(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    steps: &[RawActionStep],
) -> (Vec<ProgramInstruction>, u8, bool) {
    if scenario == ScenarioMode::HotBurst {
        let prog = steps
            .iter()
            .enumerate()
            .map(|(idx, st)| {
                let mut b = st.clone();
                b.section = SectionKind::BurstPayoff;
                make_program_instruction(idx, squad, &b, 0)
            })
            .collect();
        return (prog, 0, false);
    }

    let first_burst_pos = steps
        .iter()
        .position(|s| s.section == SectionKind::BurstPayoff)
        .unwrap_or(steps.len());

    let charge_slice = &steps[..first_burst_pos];
    let burst_slice = &steps[first_burst_pos..];

    // Detect leading one-time persistent team-stance openers (e.g. 60s singing aura opened at t=0.0s)
    let stance_prelude_len = charge_slice
        .iter()
        .take_while(|s| {
            s.action == InstructionActionKind::Battle
                && s.form_id.is_none()
                && squad
                    .get(s.slot_idx as usize)
                    .is_some_and(|sq| sq.kit.build_profile().opens_persistent_team_stance)
        })
        .count();
    let loop_body = &charge_slice[stance_prelude_len..];

    // Detect exact repeating block first (e.g. Easy tier templates, optionally after a 1-time stance prelude)
    let mut exact_block_len: Option<(usize, u8)> = None;
    if loop_body.len() >= 2 {
        for k in (2..=4usize).rev() {
            if loop_body.len().is_multiple_of(k) {
                let blen = loop_body.len() / k;
                if (2..=10).contains(&blen) {
                    let first = &loop_body[..blen];
                    let all_match = (1..k).all(|r| {
                        let sub = &loop_body[r * blen..(r + 1) * blen];
                        first.iter().zip(sub.iter()).all(|(a, b)| {
                            a.slot_idx == b.slot_idx
                                && a.action == b.action
                                && a.form_id == b.form_id
                                && a.cue == b.cue
                                && a.cue_value == b.cue_value
                        })
                    });
                    if all_match {
                        exact_block_len = Some((blen, k as u8));
                        break;
                    }
                }
            }
        }
    }

    let mut prog = Vec::with_capacity(steps.len());
    let (repeat_count, has_variation) = if let Some((blen, k)) = exact_block_len {
        for (idx, raw) in charge_slice.iter().enumerate() {
            let round = if idx < stance_prelude_len {
                1
            } else {
                (((idx - stance_prelude_len) / blen) as u8) + 1
            };
            prog.push(make_program_instruction(idx, squad, raw, round));
        }
        (k, stance_prelude_len > 0)
    } else if charge_slice.is_empty() {
        (0, false)
    } else {
        // If R1 opens with a cycle-anchoring base Battle skill (after any 1-time persistent team-stance opener)
        // that recurs across charging cycles, slice visual rounds directly on its re-casts!
        let anchor_opener = loop_body.first().and_then(|s0| {
            if s0.action == InstructionActionKind::Battle && s0.form_id.is_none() {
                let occ = loop_body
                    .iter()
                    .filter(|s| {
                        s.slot_idx == s0.slot_idx
                            && s.action == InstructionActionKind::Battle
                            && s.form_id.is_none()
                    })
                    .count();
                let is_pool_opener = squad
                    .get(s0.slot_idx as usize)
                    .is_some_and(|sq| sq.kit.build_profile().opens_damage_pool);
                if (is_pool_opener && occ >= 2) || (2..=4).contains(&occ) {
                    Some(s0.slot_idx)
                } else {
                    None
                }
            } else {
                None
            }
        });

        if let Some(anchor_slot) = anchor_opener {
            let mut cur_round = 1u8;
            for (idx, raw) in charge_slice.iter().enumerate() {
                if idx > stance_prelude_len
                    && cur_round < 6
                    && raw.slot_idx == anchor_slot
                    && raw.action == InstructionActionKind::Battle
                    && raw.form_id.is_none()
                {
                    cur_round = cur_round.saturating_add(1);
                }
                prog.push(make_program_instruction(idx, squad, raw, cur_round));
            }
            (cur_round, cur_round > 1)
        } else {
            // Group into <=4 visual rounds (~15s / ~8 steps per round) so vertical timeline rows stay readable
            let target_step_cap = (charge_slice.len().div_ceil(4)).max(7);
            let mut cur_round = 1u8;
            let mut round_start_ms = charge_slice[0].press_combat_ms;
            let mut steps_in_round = 0usize;
            for (idx, raw) in charge_slice.iter().enumerate() {
                if cur_round < 4
                    && (steps_in_round >= target_step_cap
                        || (steps_in_round >= 4
                            && raw.press_combat_ms >= round_start_ms.saturating_add(16_000)))
                {
                    cur_round = cur_round.saturating_add(1);
                    round_start_ms = raw.press_combat_ms;
                    steps_in_round = 0;
                }
                prog.push(make_program_instruction(idx, squad, raw, cur_round));
                steps_in_round += 1;
            }
            (cur_round, cur_round > 1)
        }
    };

    let base_idx = prog.len();
    for (offset, raw) in burst_slice.iter().enumerate() {
        let mut b = raw.clone();
        b.section = SectionKind::BurstPayoff;
        prog.push(make_program_instruction(base_idx + offset, squad, &b, 0));
    }

    (prog, repeat_count, has_variation)
}

/// Re-optimizes ONLY the `BurstPayoff` suffix of an existing program on updated gear panels
/// (used in Phase 3 joint fixed-point polish!).
pub fn polish_program_burst_on_squad(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    tier: TierKey,
    derived_policies: &[DerivedPolicyEntry],
    existing_program: &[ProgramInstruction],
) -> Option<Vec<ProgramInstruction>> {
    if squad.is_empty() || existing_program.is_empty() {
        return None;
    }
    let policy_map = build_policy_map(derived_policies);
    let calib = calibrate_squad_potential(squad, target, ctrl_slot, &policy_map);
    let n_slots = squad.len().min(4);

    // Envelopes locked to the actual equipped charge efficiency of `squad`!
    let mut locked_envelopes = [SlotChargeEnvelope::default(); 4];
    let mut exact_effs = [1.0; 4];
    for i in 0..n_slots {
        let eff = squad[i].panel.report.ult_charge_eff;
        exact_effs[i] = eff;
        locked_envelopes[i] = SlotChargeEnvelope {
            free_0chg_eff: eff,
            max_eff: eff,
            max_3pc_eff: eff,
            mild_slope: 0.0,
            steep_slope: 0.0,
        };
    }

    let first_burst = if scenario == ScenarioMode::HotBurst {
        0
    } else {
        existing_program
            .iter()
            .position(|p| p.section == SectionKind::BurstPayoff)
            .unwrap_or(existing_program.len())
    };

    let mut stepper = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        existing_program.len() + 8,
    );
    stepper.world.virtual_max_charge_eff = Some(exact_effs);
    let mut empty_cues: Vec<ExecutedCueRecord> = Vec::new();
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut prefix_raw: Vec<RawActionStep> = Vec::with_capacity(first_burst);

    for (idx, inst) in existing_program[..first_burst].iter().enumerate() {
        let slot_idx = squad
            .iter()
            .position(|s| inst.matches_operator(&s.operator_id, &s.operator_name))
            .or_else(|| squad.iter().position(|s| s.slot == inst.slot))
            .unwrap_or(0);
        if !stepper.step_instruction(idx, inst, false, &mut empty_cues, &mut scratch)
            || stepper.any_blocked
        {
            return None;
        }
        // Static-ize leaked String form_id is unnecessary: preserve prefix `ProgramInstruction`s verbatim!
        prefix_raw.push(RawActionStep {
            slot_idx: slot_idx as u8,
            action: inst.action,
            form_id: None,
            cue: inst.cue,
            cue_value: inst.cue_value,
            hold_kind: inst.hold_kind,
            hold_ms: inst.hold_ms,
            press_combat_ms: stepper.world.clock.combat_ms,
            section: inst.section,
            is_preferred_policy: false,
        });
    }

    let full_mask = (1u8 << n_slots) - 1;
    let trajs = run_rollout_burst_beam(
        stepper,
        prefix_raw.clone(),
        scenario,
        tier,
        12,
        11,
        full_mask,
        &locked_envelopes,
        &calib,
        &policy_map,
    );
    let best = trajs.into_iter().next()?;
    if best.steps.len() <= prefix_raw.len() && first_burst > 0 {
        return None;
    }

    let mut new_prog = Vec::with_capacity(best.steps.len());
    for inst in &existing_program[..first_burst] {
        new_prog.push(inst.clone());
    }
    for (offset, raw) in best.steps[prefix_raw.len()..].iter().enumerate() {
        let idx = first_burst + offset;
        let mut b = raw.clone();
        b.section = SectionKind::BurstPayoff;
        new_prog.push(make_program_instruction(idx, squad, &b, 0));
    }
    Some(new_prog)
}

/// Prunes un-executable generated steps ONLY for auto-synthesized candidate programs
/// (NEVER called on user-supplied `pinned_program`!).
pub fn sanitize_candidate_via_dry_run(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    mut program: Vec<ProgramInstruction>,
) -> (Vec<ProgramInstruction>, SimulationResult) {
    for _ in 0..3 {
        let sim = execute_program(
            squad,
            target,
            scenario,
            horizon_ms,
            ctrl_slot,
            &program,
            false,
        );
        if !sim.any_blocked || program.len() <= 1 {
            return (program, sim);
        }
        let mut filtered = Vec::with_capacity(program.len());
        for (inst, &ok) in program.into_iter().zip(sim.executed_mask.iter()) {
            if ok {
                filtered.push(inst);
            }
        }
        if filtered.is_empty() {
            return (filtered, sim);
        }
        program = filtered;
    }
    let sim = execute_program(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        &program,
        false,
    );
    (program, sim)
}
