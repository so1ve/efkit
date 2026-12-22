use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, HoldKind,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind,
    TargetInput, TierKey,
};
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::{
    COLD_START_SP_MILLI, NATURAL_SP_PER_COMBAT_MS, SquadSlotStatic, WorldState,
};
use crate::combat::operators::{MoveBlock, MoveList, MoveTacticalRole, StartView};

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
pub(super) struct SquadPotentialCalibration {
    pub ref_dps: f64,
    pub burst_total_dmg: f64,
    pub slot_ult_value: [f64; 4],
    pub sp_regen_milli_per_sec: f64,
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
    pub is_preferred_policy: bool,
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
    pub zero_sp_count_window: u8,
    pub window_anchor_ms: u64,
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

pub(super) type ProgStepSig = (
    u8,
    InstructionActionKind,
    Option<String>,
    CueConditionKind,
    u8,
    Option<HoldKind>,
);

pub(super) fn make_program_instruction(
    squad: &[SquadSlotStatic],
    raw: &RawActionStep,
    loop_round: u8,
) -> ProgramInstruction {
    let s = &squad[raw.slot_idx as usize];
    ProgramInstruction {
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
    };
    let st = SimStepper::new(
        squad,
        &dummy_target,
        ScenarioMode::Sustained,
        None,
        0,
        false,
        1,
    );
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
                        .slots
                        .get(idx)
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

pub(super) fn next_required_opening_setup(
    stepper: &SimStepper<'_>,
    squad: &[SquadSlotStatic],
    steps: &[RawActionStep],
) -> Option<(usize, InstructionActionKind, &'static str)> {
    let now = stepper.world.clock.combat_ms;
    let mut scratch = MoveList {
        items: Vec::with_capacity(6),
    };
    let mut best: Option<(u8, usize, InstructionActionKind, &'static str)> = None;

    for (idx, s) in squad.iter().enumerate().take(4) {
        stepper.describe_slot_moves(idx, false, &mut scratch);
        for mv in &scratch.items {
            let MoveTacticalRole::OpeningSetup { priority, active } = mv.tactical_role else {
                continue;
            };
            let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                None
            } else {
                Some(mv.form_id)
            };
            let just_pressed = steps.iter().rev().take(4).any(|recent| {
                recent.slot_idx as usize == idx
                    && recent.action == mv.action
                    && recent.form_id == form_opt
                    && now <= recent.press_combat_ms.saturating_add(600)
            });
            if just_pressed {
                continue;
            }
            let pool_dying_soon = stepper.world.sp_milli >= 75_000
                && stepper.world.target.damage_pools.iter().any(|p| {
                    p.owner_slot == s.slot
                        && p.expires_combat_ms > now
                        && p.expires_combat_ms <= now + 2_200
                });
            if active && !pool_dying_soon {
                continue;
            }
            let can_open_now = match mv.block {
                None => {
                    stepper
                        .world
                        .slots
                        .get(idx)
                        .is_none_or(|sw| sw.actor_busy_until_ms <= now)
                        || priority >= 2
                }
                Some(MoveBlock::InsufficientSp { .. }) => {
                    priority >= 2 && (steps.is_empty() || stepper.world.sp_milli >= 45_000)
                }
                _ => false,
            };
            if !can_open_now {
                continue;
            }
            if best.is_none_or(|(bp, _, _, _)| priority < bp) {
                best = Some((priority, idx, mv.action, mv.form_id));
            }
        }
    }
    best.map(|(_, idx, action, form_id)| (idx, action, form_id))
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
    let dummy_world = WorldState::new(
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
pub(super) fn preferred_steps_bonus(steps: &[RawActionStep], ref_dps: f64) -> f64 {
    let cnt = steps
        .iter()
        .filter(|s| s.is_preferred_policy)
        .count()
        .min(3);
    (cnt as f64) * (ref_dps * 2.4)
}

/// Upgrades `move_scratch` in-place with moves unlocked once in-flight skill cues land (+380ms / +950ms).
pub(super) fn merge_probed_inflight_moves<'a>(
    slot_idx: usize,
    include_plunge: bool,
    move_scratch: &mut MoveList,
    probes: [&mut Option<SimStepper<'a>>; 2],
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
    for pr_opt in probes {
        let Some(pr) = pr_opt.as_mut() else {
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

pub(super) fn make_inflight_probes<'a>(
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

pub(super) fn steady_state_effective_elapsed_sec_world(
    world: &WorldState,
    _scenario: ScenarioMode,
    _sp_regen_milli_per_sec: f64,
) -> f64 {
    let _ = COLD_START_SP_MILLI;
    (world.clock.elapsed_ms.max(1000) as f64) / 1000.0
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

pub(super) fn finalize_synthesized_programs(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    trajectories: Vec<CompletedTrajectory>,
    zsp_forms: &[&'static str; 4],
) -> Vec<SynthesizedProgram> {
    let mut out = Vec::with_capacity(trajectories.len().max(1));
    let mut seen_sigs: FxHashSet<Vec<ProgStepSig>> = FxHashSet::default();

    for traj in trajectories {
        if traj.steps.is_empty() {
            continue;
        }
        let has_zsp_cancel = traj.steps.iter().any(|s| {
            let zf = zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf)
        });
        let has_pref = traj.steps.iter().any(|s| s.is_preferred_policy);
        let (prog, repeat_cnt, has_var) =
            format_raw_steps_into_program(squad, scenario, &traj.steps);
        let sig: Vec<ProgStepSig> = prog
            .iter()
            .map(|p| {
                (
                    p.slot,
                    p.action,
                    p.form_id.clone(),
                    p.cue,
                    p.cue_value,
                    p.hold_kind,
                )
            })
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
            .map(|st| {
                let mut b = st.clone();
                b.section = SectionKind::BurstPayoff;
                make_program_instruction(squad, &b, 0)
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

    let opener_prios = squad_opening_setup_priorities(squad);
    // Detect leading one-time priority-1 OpeningSetup preludes (e.g. 60s singing aura opened at t=0.0s)
    let stance_prelude_len = charge_slice
        .iter()
        .take_while(|s| {
            s.action == InstructionActionKind::Battle
                && s.form_id.is_none()
                && opener_prios.get(s.slot_idx as usize).copied().flatten() == Some(1)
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
            prog.push(make_program_instruction(squad, raw, round));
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
                let is_pool_opener = opener_prios
                    .get(s0.slot_idx as usize)
                    .copied()
                    .flatten()
                    .is_some_and(|p| p >= 2);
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
                prog.push(make_program_instruction(squad, raw, cur_round));
            }
            (cur_round, cur_round > 1)
        } else {
            // Group into <=4 visual rounds (~15s / ~8 steps per round) so vertical timeline rows stay readable
            let target_step_cap = (charge_slice.len().div_ceil(4)).max(7);
            let mut cur_round = 1u8;
            let mut round_start_ms = charge_slice[0].press_combat_ms;
            let mut steps_in_round = 0usize;
            for raw in charge_slice {
                if cur_round < 4
                    && (steps_in_round >= target_step_cap
                        || (steps_in_round >= 4
                            && raw.press_combat_ms >= round_start_ms.saturating_add(16_000)))
                {
                    cur_round = cur_round.saturating_add(1);
                    round_start_ms = raw.press_combat_ms;
                    steps_in_round = 0;
                }
                prog.push(make_program_instruction(squad, raw, cur_round));
                steps_in_round += 1;
            }
            (cur_round, cur_round > 1)
        }
    };

    for raw in burst_slice {
        let mut b = raw.clone();
        b.section = SectionKind::BurstPayoff;
        prog.push(make_program_instruction(squad, &b, 0));
    }

    (prog, repeat_count, has_variation)
}
