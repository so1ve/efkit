use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole, SectionKind,
    TierKey,
};
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::operators::{MoveBlock, MoveList};

use super::burst::run_rollout_burst_beam;
use super::charge_loop::{evaluate_charge_node, evaluate_settled_charge_node};
use super::state::{
    ChargeBeamNode, CompletedTrajectory, EasyTierCtx, RawActionStep, RolloutCtx,
    any_primary_core_ready, available_link_window, controller_final_strike_unlocks_combo,
    find_immediate_precise_followup, make_inflight_probes, merge_probed_inflight_moves,
    missing_opening_setup_with_priority, once_policy, prune_pareto_trajectories,
    slot_has_active_non_pool_chain_continuation, squad_participation_counts,
    squad_zero_sp_cancel_forms, step_wasted_link_penalty,
};

struct EasyScratch<'a> {
    probes: [Option<SimStepper<'a>>; 3],
    preview: Option<SimStepper<'a>>,
    move_scratch: MoveList,
    probe_list: MoveList,
    exec_scratch: MoveList,
}

impl EasyScratch<'_> {
    fn new() -> Self {
        Self {
            probes: [None, None, None],
            preview: None,
            move_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
            probe_list: MoveList {
                items: Vec::with_capacity(8),
            },
            exec_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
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
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        let pidx = prelude_steps.len();
        if root.step_request(pidx, &step.request(ctx.squad), &mut scratch.exec_scratch)
            && !root.any_blocked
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
    scratch: &mut EasyScratch<'a>,
) -> Vec<(usize, f64, Vec<RawActionStep>)> {
    let (root_sc, root_pb, root_lc) = evaluate_charge_node(&root, ctx.envelopes, ctx.calib);
    let (root_ps, root_cc) = squad_participation_counts(&root);
    let mut beam = vec![ChargeBeamNode {
        stepper: root,
        steps: Vec::new(),
        potential_score: root_sc,
        link_waste_penalty: 0.0,
        progress_bucket: root_pb,
        low_charge_viable: root_lc,
        participation_score: root_ps,
        combo_active_count: root_cc,
        last_zero_sp_ms: [0; 4],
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
            let opener_base_battle = node.steps.first().and_then(|s0| {
                (s0.action == InstructionActionKind::Battle && s0.form_id.is_none())
                    .then_some(s0.slot_idx)
            });
            let probes = make_inflight_probes(&cur_st, &mut scratch.probes);
            let avail_link = available_link_window(&cur_st, probes);

            if let Some(mut raw_step) = find_immediate_precise_followup(
                &cur_st,
                probes,
                node.steps.last(),
                SectionKind::ChargeLoop,
                ctx.policy_map,
                &mut scratch.move_scratch,
                &mut scratch.probe_list,
            ) {
                let mut child_st = cur_st.clone();
                let prog_idx = prelude_len + node.steps.len();
                if child_st.step_request(
                    prog_idx,
                    &raw_step.request(ctx.squad),
                    &mut scratch.exec_scratch,
                ) && !child_st.any_blocked
                {
                    let after_cb = child_st.world.clock.combat_ms;
                    raw_step.press_combat_ms = after_cb;
                    let (sc, pb, lc, sig, settled_links, settled_dmg) =
                        evaluate_settled_charge_node(
                            &child_st,
                            &mut scratch.preview,
                            ctx.envelopes,
                            ctx.calib,
                        );
                    let link_pen = node.link_waste_penalty
                        + step_wasted_link_penalty(
                            &cur_st,
                            avail_link,
                            settled_links,
                            settled_dmg,
                            after_cb,
                            &raw_step,
                            ctx.calib.ref_dps,
                        );
                    let mut child_steps = node.steps.clone();
                    child_steps.push(raw_step);
                    let (ps, cc) = squad_participation_counts(&child_st);
                    let cnode = ChargeBeamNode {
                        stepper: child_st,
                        steps: child_steps,
                        potential_score: sc - link_pen,
                        link_waste_penalty: link_pen,
                        progress_bucket: pb,
                        low_charge_viable: lc,
                        participation_score: ps,
                        combo_active_count: cc,
                        last_zero_sp_ms: [0; 4],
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

            for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
                let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
                    &cur_st,
                    slot_idx,
                    &mut scratch.probe_list,
                    ctx.policy_map,
                );
                cur_st.describe_slot_moves(slot_idx, ctx.include_plunge, &mut scratch.move_scratch);
                merge_probed_inflight_moves(
                    slot_idx,
                    ctx.include_plunge,
                    false,
                    None,
                    &mut scratch.move_scratch,
                    probes,
                    &mut scratch.probe_list,
                );

                for mv in &scratch.move_scratch.items {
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
                    if let Some(key) = once_policy(mv, ctx.policy_map)
                        && node.steps.iter().any(|s| s.once_policy == Some(key))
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
                        InstructionActionKind::Combo => {
                            if has_active_chain_cont && !mv.is_precise_followup {
                                continue;
                            }
                            match mv.block {
                                None | Some(MoveBlock::ActorBusy { .. }) => {
                                    cues_to_try.push((CueConditionKind::OnReady, 0));
                                }
                                Some(
                                    MoveBlock::SkillCooldown {
                                        remain_combat_ms, ..
                                    }
                                    | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                                ) if remain_combat_ms <= 3_500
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
                                blk if controller_final_strike_unlocks_combo(
                                    &cur_st, slot_idx, blk,
                                ) =>
                                {
                                    cues_to_try.push((CueConditionKind::OnReady, 0));
                                }
                                _ => {}
                            }
                        }
                        InstructionActionKind::Battle
                            if mv.block.is_none()
                                || matches!(
                                    mv.block,
                                    Some(
                                        MoveBlock::InsufficientSp { .. }
                                            | MoveBlock::ActorBusy { .. }
                                    )
                                )
                                || matches!(
                                    mv.block,
                                    Some(
                                        MoveBlock::SkillCooldown {
                                            remain_combat_ms,
                                            ..
                                        } | MoveBlock::StanceSwitchCooldown { remain_combat_ms }
                                    ) if cur_st.world.sp_milli < 150_000 || remain_combat_ms <= 4_000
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
                            template_round: 0,
                            once_policy: once_policy(mv, ctx.policy_map),
                            preferred_policy: mv.derived_policy_key.filter(|_| is_pref),
                        };
                        let mut child_st = cur_st.clone();
                        let prog_idx = prelude_len + node.steps.len();
                        if !child_st.step_request(
                            prog_idx,
                            &raw_step.request(ctx.squad),
                            &mut scratch.exec_scratch,
                        ) || child_st.any_blocked
                        {
                            continue;
                        }
                        let after_cb = child_st.world.clock.combat_ms;
                        raw_step.press_combat_ms = after_cb;
                        let (sc, pb, lc, sig, settled_links, settled_dmg) =
                            evaluate_settled_charge_node(
                                &child_st,
                                &mut scratch.preview,
                                ctx.envelopes,
                                ctx.calib,
                            );
                        let link_pen = node.link_waste_penalty
                            + step_wasted_link_penalty(
                                &cur_st,
                                avail_link,
                                settled_links,
                                settled_dmg,
                                after_cb,
                                &raw_step,
                                ctx.calib.ref_dps,
                            );
                        let mut child_steps = node.steps.clone();
                        child_steps.push(raw_step);

                        let (ps, cc) = squad_participation_counts(&child_st);
                        let cnode = ChargeBeamNode {
                            stepper: child_st,
                            steps: child_steps,
                            potential_score: sc - link_pen,
                            link_waste_penalty: link_pen,
                            progress_bucket: pb,
                            low_charge_viable: lc,
                            participation_score: ps,
                            combo_active_count: cc,
                            last_zero_sp_ms: [0; 4],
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
            let has_core = ctx
                .squad
                .iter()
                .any(|s| s.role != ResolvedRole::PureSupport);
            for nd in next_layer.iter().take(4) {
                if nd
                    .steps
                    .iter()
                    .any(|s| s.action == InstructionActionKind::Battle)
                {
                    // Penalize wrapping a repeating template onto a PureSupport Battle when the
                    // end of the round leaves an active/in-flight Link unconsumed.
                    let wraps_onto_support_battle = has_core
                        && nd.steps.first().is_some_and(|s0| {
                            s0.action == InstructionActionKind::Battle
                                && ctx.squad[s0.slot_idx as usize].role == ResolvedRole::PureSupport
                        });
                    let end_probes = make_inflight_probes(&nd.stepper, &mut scratch.probes);
                    let (end_links, _) = available_link_window(&nd.stepper, end_probes);
                    let wrap_pen = if wraps_onto_support_battle && end_links > 0 {
                        f64::from(1 + end_links) * (ctx.calib.ref_dps * 1.25)
                    } else {
                        0.0
                    };
                    one_round_templates.push((
                        depth,
                        nd.potential_score - wrap_pen,
                        nd.steps.clone(),
                    ));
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
) -> Vec<CompletedTrajectory> {
    let full_mask = (1u8 << ctx.n_slots) - 1;
    let max_k: u8 = if ctx.n_slots <= 1 { 12 } else { 5 };
    let max_easy_ms: u64 = if ctx.n_slots <= 1 { 125_000 } else { 65_000 };
    let rollout_ctx = RolloutCtx {
        scenario: ctx.scenario,
        tier: TierKey::Easy,
        beam_width: 7,
        max_burst_steps: 12,
        allowed_ult_mask: full_mask,
        allow_inflight_combo_ult: false,
        envelopes: ctx.envelopes,
        calib: ctx.calib,
        policy_map: ctx.policy_map,
    };

    let mut start = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    start.world.virtual_max_charge_eff = Some(ctx.max_effs);
    let mut moves = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut opening = prelude_steps.to_vec();
    for (idx, step) in opening.iter_mut().enumerate() {
        if !start.step_request(idx, &step.request(ctx.squad), &mut moves) || start.any_blocked {
            return Vec::new();
        }
        step.template_round = 1;
        step.press_combat_ms = start.world.clock.combat_ms;
    }

    // Templates are independent, but each template's rounds build on its
    // previous state. Merge in template order to keep the beam's tie breaks.
    crate::par_map(uniq_tmpls, |tmpl| {
        let mut results = Vec::new();
        let mut moves = MoveList {
            items: Vec::with_capacity(8),
        };
        let mut st = start.clone();
        let mut acc_steps: Vec<RawActionStep> = Vec::with_capacity(opening.len() + tmpl.len() * 4);
        acc_steps.extend_from_slice(&opening);

        'rounds: for k in 1..=max_k {
            for raw in tmpl {
                let mut step_copy = raw.clone();
                step_copy.template_round = k;
                let before_cb = st.world.clock.combat_ms;
                let before_sp = st.world.sp_milli;
                let before_consumed = st.world.sp_consumed_total_milli;
                st.describe_slot_moves(usize::from(step_copy.slot_idx), false, &mut moves);
                let is_non_sp_lockout = moves.items.iter().any(|m| {
                    m.action == step_copy.action
                        && (step_copy.form_id.is_none_or(|f| m.form_id == f)
                            || (step_copy.form_id.is_none()
                                && matches!(m.form_id, "" | "battle" | "combo")))
                        && match m.block {
                            Some(MoveBlock::AlreadyInStance { .. }) => true,
                            Some(
                                MoveBlock::SkillCooldown {
                                    remain_combat_ms, ..
                                }
                                | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                            ) => remain_combat_ms > 4_000,
                            _ => false,
                        }
                });
                if !st.step_request(acc_steps.len(), &step_copy.request(ctx.squad), &mut moves)
                    || st.any_blocked
                {
                    break 'rounds;
                }
                let after_cb = st.world.clock.combat_ms;
                let wait_ms = after_cb.saturating_sub(before_cb);
                let spent_sp = st
                    .world
                    .sp_consumed_total_milli
                    .saturating_sub(before_consumed);
                let pre_press_sp = st.world.sp_milli.saturating_add(spent_sp);
                if is_non_sp_lockout
                    && wait_ms > 4_000
                    && (before_sp >= 150_000 || pre_press_sp >= 150_000)
                {
                    break 'rounds;
                }
                step_copy.press_combat_ms = after_cb;
                acc_steps.push(step_copy);
            }
            if st.world.clock.combat_ms > max_easy_ms {
                break;
            }

            // Only record multi-round repeating Easy rotations (`k >= 2`, falling back to `k == 1`
            // only if `results` stays empty after trying `k >= 2`)!
            if k >= 2 && any_primary_core_ready(&st, ctx.squad, ctx.envelopes) {
                let bursts = run_rollout_burst_beam(st.clone(), acc_steps.clone(), &rollout_ctx);
                results.extend(bursts);
            }
        }
        results
    })
    .into_iter()
    .flatten()
    .collect()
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
        max_burst_steps: 12,
        allowed_ult_mask: full_mask,
        allow_inflight_combo_ult: false,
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
        );
        st.world.virtual_max_charge_eff = Some(ctx.max_effs);
        let mut acc_steps: Vec<RawActionStep> = Vec::new();
        let mut ok = true;
        for raw in prelude_steps.iter().chain(tmpl.iter()) {
            let mut sc = raw.clone();
            sc.template_round = 1;
            let pidx = acc_steps.len();
            if st.step_request(pidx, &sc.request(ctx.squad), &mut scratch.exec_scratch)
                && !st.any_blocked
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

/// Compare repeating loops both with and without a one-time stance prelude.
pub(super) fn search_easy_repeating_trajectories(
    ctx: &EasyTierCtx<'_>,
) -> Vec<CompletedTrajectory> {
    let mut root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    root.world.virtual_max_charge_eff = Some(ctx.max_effs);
    let mut scratch = EasyScratch::new();

    let mut with_stance = root.clone();
    let prelude_steps = run_easy_stance_prelude(ctx, &mut with_stance, &mut scratch);
    let mut evaluate = |start, prelude: &[RawActionStep]| {
        let templates = search_one_round_templates(ctx, start, prelude.len(), &mut scratch);
        let unique = select_diverse_templates(&templates);
        let results = evaluate_repeating_templates(ctx, prelude, &unique);
        if results.is_empty() {
            evaluate_single_round_fallback(ctx, prelude, unique, &mut scratch)
        } else {
            results
        }
    };
    let mut results = evaluate(with_stance, &prelude_steps);
    if !prelude_steps.is_empty() {
        results.extend(evaluate(root, &[]));
    }

    let zsp_forms = squad_zero_sp_cancel_forms(ctx.squad);
    prune_pareto_trajectories(results, 6, &zsp_forms)
}
