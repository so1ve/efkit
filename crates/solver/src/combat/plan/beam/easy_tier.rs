use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole, SectionKind,
    TierKey,
};
use crate::combat::engine::scheduler::{ExecutedCueRecord, SimStepper};
use crate::combat::operators::{MoveBlock, MoveList};

use super::burst::run_rollout_burst_beam;
use super::charge_loop::{evaluate_charge_node, evaluate_settled_charge_node};
use super::state::{
    ChargeBeamNode, CompletedTrajectory, EasyTierCtx, RawActionStep, RolloutCtx,
    any_primary_core_ready, make_inflight_probes, make_program_instruction,
    merge_probed_inflight_moves, missing_opening_setup_with_priority, prune_pareto_trajectories,
    squad_participation_counts, squad_zero_sp_cancel_forms,
};

struct EasyScratch {
    move_scratch: MoveList,
    probe_list: MoveList,
    exec_scratch: MoveList,
    empty_cues: Vec<ExecutedCueRecord>,
}

impl EasyScratch {
    fn new() -> Self {
        Self {
            move_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
            probe_list: MoveList {
                items: Vec::with_capacity(8),
            },
            exec_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
            empty_cues: Vec::new(),
        }
    }
}

/// Opens any low-cost persistent team stance once at t = 0.0s before the repeating 1-round loop.
fn run_easy_stance_prelude(
    ctx: &EasyTierCtx<'_>,
    root: &mut SimStepper<'_>,
    scratch: &mut EasyScratch,
) -> Vec<RawActionStep> {
    let mut prelude_steps: Vec<RawActionStep> = Vec::new();
    for _ in 0..ctx.n_slots {
        let Some((stance_si, stance_act, stance_fid)) =
            missing_opening_setup_with_priority(root, ctx.squad, |p| p == 1)
        else {
            break;
        };
        let form_opt = if matches!(stance_fid, "" | "battle" | "combo" | "ult") {
            None
        } else {
            Some(stance_fid)
        };
        let mut step = RawActionStep {
            slot_idx: stance_si as u8,
            action: stance_act,
            form_id: form_opt,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            press_combat_ms: root.world.clock.combat_ms,
            section: SectionKind::ChargeLoop,
            is_preferred_policy: false,
        };
        let pidx = prelude_steps.len();
        let inst = make_program_instruction(ctx.squad, &step, 1);
        if root.step_instruction(
            pidx,
            &inst,
            false,
            &mut scratch.empty_cues,
            &mut scratch.exec_scratch,
        ) && !root.any_blocked
        {
            step.press_combat_ms = root.world.clock.combat_ms;
            prelude_steps.push(step);
        } else {
            break;
        }
    }
    prelude_steps
}

fn search_one_round_templates<'a>(
    ctx: &EasyTierCtx<'a>,
    root: SimStepper<'a>,
    prelude_len: usize,
    scratch: &mut EasyScratch,
) -> Vec<(usize, f64, Vec<RawActionStep>)> {
    let (root_sc, root_pb, root_lc) = evaluate_charge_node(&root, ctx.envelopes, ctx.calib);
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
        let mut next_layer: Vec<ChargeBeamNode<'a>> = Vec::new();
        let mut seen: FxHashMap<u64, usize> = FxHashMap::default();

        for node in &beam {
            let mut cur_st = node.stepper.clone();
            cur_st.flush_now();
            if cur_st.world.clock.combat_ms > 22_000 {
                continue;
            }
            let pool_opener = if depth == 1 {
                missing_opening_setup_with_priority(&cur_st, ctx.squad, |p| p >= 2)
            } else {
                None
            };
            let opener_base_battle = node.steps.first().and_then(|s0| {
                (s0.action == InstructionActionKind::Battle && s0.form_id.is_none())
                    .then_some(s0.slot_idx)
            });
            let (mut probe_380, mut probe_950) = make_inflight_probes(&cur_st);

            for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
                if let Some((req_slot, _, _)) = pool_opener
                    && slot_idx != req_slot
                {
                    continue;
                }
                cur_st.describe_slot_moves(slot_idx, ctx.include_plunge, &mut scratch.move_scratch);
                merge_probed_inflight_moves(
                    slot_idx,
                    ctx.include_plunge,
                    &mut scratch.move_scratch,
                    [&mut probe_380, &mut probe_950],
                    &mut scratch.probe_list,
                );

                for mv in &scratch.move_scratch.items {
                    if let Some((req_slot, req_act, req_fid)) = pool_opener
                        && slot_idx == req_slot
                        && !(mv.action == req_act && mv.form_id == req_fid)
                    {
                        continue;
                    }
                    if slot_static.role == ResolvedRole::PureSupport
                        && mv.consumes_team_reaction_for_self
                    {
                        continue;
                    }
                    if let Some(pk) = mv.derived_policy_key
                        && ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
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
                        ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer)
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
                                && cur_st
                                    .world
                                    .active_prompt_for_slot(slot_idx as u8)
                                    .is_some() =>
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
                        InstructionActionKind::Battle
                            if mv.block.is_none()
                                || matches!(
                                    mv.block,
                                    Some(
                                        MoveBlock::InsufficientSp { .. }
                                            | MoveBlock::Cooldown { .. }
                                            | MoveBlock::ActorBusy { .. }
                                    )
                                ) =>
                        {
                            cues_to_try.push((CueConditionKind::OnReady, 0));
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
                        let prog_idx = prelude_len + node.steps.len();
                        let inst = make_program_instruction(ctx.squad, &raw_step, 1);
                        if !child_st.step_instruction(
                            prog_idx,
                            &inst,
                            false,
                            &mut scratch.empty_cues,
                            &mut scratch.exec_scratch,
                        ) || child_st.any_blocked
                        {
                            continue;
                        }
                        raw_step.press_combat_ms = child_st.world.clock.combat_ms;
                        let mut child_steps = node.steps.clone();
                        child_steps.push(raw_step);

                        let (sc, pb, lc, sig) =
                            evaluate_settled_charge_node(&child_st, ctx.envelopes, ctx.calib);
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
        if depth >= 1 && (ctx.n_slots <= 1 || depth >= 3) {
            for nd in next_layer.iter().take(4) {
                if nd
                    .steps
                    .iter()
                    .any(|s| s.action == InstructionActionKind::Battle)
                {
                    one_round_templates.push((depth, nd.potential_score, nd.steps.clone()));
                }
            }
        }
        beam = next_layer;
    }

    one_round_templates
}

/// Selects up to 14 diverse templates across ALL depths `3..=9` (top 2 per depth!).
fn select_diverse_templates(
    one_round_templates: &[(usize, f64, Vec<RawActionStep>)],
) -> Vec<Vec<RawActionStep>> {
    let mut uniq_tmpls: Vec<Vec<RawActionStep>> = Vec::new();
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
    uniq_tmpls
}

fn evaluate_repeating_templates(
    ctx: &EasyTierCtx<'_>,
    prelude_steps: &[RawActionStep],
    uniq_tmpls: &[Vec<RawActionStep>],
    scratch: &mut EasyScratch,
) -> Vec<CompletedTrajectory> {
    let mut results: Vec<CompletedTrajectory> = Vec::new();
    let full_mask = (1u8 << ctx.n_slots) - 1;
    let max_k: u8 = if ctx.n_slots <= 1 { 12 } else { 5 };
    let max_easy_ms: u64 = if ctx.n_slots <= 1 { 125_000 } else { 65_000 };
    let rollout_ctx = RolloutCtx {
        scenario: ctx.scenario,
        tier: TierKey::Easy,
        beam_width: 7,
        max_burst_steps: 10,
        allowed_ult_mask: full_mask,
        envelopes: ctx.envelopes,
        calib: ctx.calib,
        policy_map: ctx.policy_map,
    };

    for tmpl in uniq_tmpls {
        let mut st = SimStepper::new(
            ctx.squad,
            ctx.target,
            ctx.scenario,
            ctx.horizon_ms,
            ctx.ctrl_slot,
            false,
            48,
        );
        st.world.virtual_max_charge_eff = Some(ctx.max_effs);
        let mut acc_steps: Vec<RawActionStep> =
            Vec::with_capacity(prelude_steps.len() + tmpl.len() * 4);
        let mut prelude_ok = true;
        for pre in prelude_steps {
            let mut sc = pre.clone();
            let pidx = acc_steps.len();
            let inst = make_program_instruction(ctx.squad, &sc, 1);
            if st.step_instruction(
                pidx,
                &inst,
                false,
                &mut scratch.empty_cues,
                &mut scratch.exec_scratch,
            ) && !st.any_blocked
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
                let inst = make_program_instruction(ctx.squad, &step_copy, k);
                if round_st.step_instruction(
                    prog_idx,
                    &inst,
                    false,
                    &mut scratch.empty_cues,
                    &mut scratch.exec_scratch,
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
            if k >= 2 && any_primary_core_ready(&st, ctx.squad, ctx.envelopes) {
                let bursts = run_rollout_burst_beam(st.clone(), acc_steps.clone(), &rollout_ctx);
                results.extend(bursts);
            }
        }
    }

    results
}

fn evaluate_single_round_fallback(
    ctx: &EasyTierCtx<'_>,
    prelude_steps: &[RawActionStep],
    uniq_tmpls: Vec<Vec<RawActionStep>>,
    scratch: &mut EasyScratch,
) -> Vec<CompletedTrajectory> {
    let mut results = Vec::new();
    let full_mask = (1u8 << ctx.n_slots) - 1;
    let rollout_ctx = RolloutCtx {
        scenario: ctx.scenario,
        tier: TierKey::Easy,
        beam_width: 6,
        max_burst_steps: 10,
        allowed_ult_mask: full_mask,
        envelopes: ctx.envelopes,
        calib: ctx.calib,
        policy_map: ctx.policy_map,
    };
    for tmpl in uniq_tmpls.into_iter().take(2) {
        let mut st = SimStepper::new(
            ctx.squad,
            ctx.target,
            ctx.scenario,
            ctx.horizon_ms,
            ctx.ctrl_slot,
            false,
            32,
        );
        st.world.virtual_max_charge_eff = Some(ctx.max_effs);
        let mut acc_steps: Vec<RawActionStep> = Vec::new();
        let mut ok = true;
        for raw in prelude_steps.iter().chain(tmpl.iter()) {
            let mut sc = raw.clone();
            let pidx = acc_steps.len();
            let inst = make_program_instruction(ctx.squad, &sc, 1);
            if st.step_instruction(
                pidx,
                &inst,
                false,
                &mut scratch.empty_cues,
                &mut scratch.exec_scratch,
            ) && !st.any_blocked
            {
                sc.press_combat_ms = st.world.clock.combat_ms;
                acc_steps.push(sc);
            } else {
                ok = false;
                break;
            }
        }
        if ok && any_primary_core_ready(&st, ctx.squad, ctx.envelopes) {
            results.extend(run_rollout_burst_beam(st, acc_steps, &rollout_ctx));
        }
    }
    results
}

/// Synthesizes human-friendly repeating 1-round charging templates (`Easy` / `省心循环`)
/// by running a focused 1-round `SimStepper` beam of length 3..7, repeating `k in 1..=4` rounds,
/// and finishing each feasible `(template, k)` with `RolloutBurstBeam`.
pub(super) fn search_easy_repeating_trajectories(
    ctx: &EasyTierCtx<'_>,
) -> Vec<CompletedTrajectory> {
    let mut root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
        false,
        32,
    );
    root.world.virtual_max_charge_eff = Some(ctx.max_effs);
    let mut scratch = EasyScratch::new();

    let prelude_steps = run_easy_stance_prelude(ctx, &mut root, &mut scratch);
    let one_round_templates =
        search_one_round_templates(ctx, root, prelude_steps.len(), &mut scratch);
    let uniq_tmpls = select_diverse_templates(&one_round_templates);
    let mut results = evaluate_repeating_templates(ctx, &prelude_steps, &uniq_tmpls, &mut scratch);
    if results.is_empty() {
        results = evaluate_single_round_fallback(ctx, &prelude_steps, uniq_tmpls, &mut scratch);
    }

    let zsp_forms = squad_zero_sp_cancel_forms(ctx.squad);
    prune_pareto_trajectories(results, 6, &zsp_forms)
}
