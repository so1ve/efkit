use crate::operators::{ActionButton, FormId};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::api::{
    BuffTarget, ComboTriggerKind, CueConditionKind, DerivedMovePolicyMode, InstructionActionKind,
    ResolvedRole, SectionKind,
};
use crate::engine::scheduler::SimStepper;
use crate::operators::{
    BlockDisposition, MoveBlock, MoveFlags, MoveList, SimMove, SimMoveList, StartView, StateTags,
    TeamStaticView, UnlockEvent,
};

use super::burst::{BurstScratch, run_rollout_burst_beam, run_rollout_burst_beam_with_scratch};
use super::charge_loop::{
    evaluate_charge_node, evaluate_settled_charge_node, select_stratified_charge_beam,
};
use super::pool_settlement_policy_keys;
use super::state::{
    ActionSpace, BeamCtx, BeamProbeScratch, ChargeBeamNode, CompletedTrajectory, RawActionStep,
    RolloutCtx, StepperSlot, any_primary_core_ready, apply_executed_derived_policy,
    available_link_window, cast_edge, controller_final_strike_unlocks_combo, enumerate_legal_edges,
    find_immediate_precise_followup, impact_states, missing_opening_setup_with_priority,
    once_policy, primary_ready_after_inflight_cues, prune_pareto_trajectories,
    slot_has_active_non_pool_chain_continuation, squad_combo_setup_mask,
    squad_opening_setup_priorities, squad_participation_counts, step_wasted_link_penalty,
};
use crate::engine::world::SquadSlotStatic;

/// Opens any low-cost persistent team stance once at t = 0.0s before the repeating 1-round loop.
fn run_easy_stance_prelude(
    ctx: &BeamCtx<'_>,
    root: &mut SimStepper<'_>,
    scratch: &mut BeamProbeScratch<'_>,
) -> Vec<RawActionStep> {
    let mut prelude_steps: Vec<RawActionStep> = Vec::new();
    for _ in 0..ctx.n_slots {
        let Some((stance_si, stance_act, stance_fid)) =
            missing_opening_setup_with_priority(root, ctx.squad, |p| p == 1)
        else {
            break;
        };
        let form_opt = stance_fid.explicit();
        let mut step = RawActionStep {
            slot_idx: stance_si as u8,
            action: stance_act,
            form_id: form_opt,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            press_combat_ms: root.world.clock.combat_ms,
            section: SectionKind::Opener,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        };
        let pidx = prelude_steps.len();
        if root.step_request(pidx, &step.request(), &mut scratch.exec) && !root.any_blocked {
            step.press_combat_ms = root.world.clock.combat_ms;
            prelude_steps.push(step);
        } else {
            break;
        }
    }
    prelude_steps
}

type CandidateTemplate = (usize, bool, bool, f64, f64, Vec<RawActionStep>);

fn step_template_action_checked(
    st: &mut SimStepper<'_>,
    prog_idx: usize,
    step: &RawActionStep,
    probe_moves: &mut SimMoveList,
    exec_moves: &mut MoveList,
) -> Option<u64> {
    let before_cb = st.world.clock.combat_ms;
    let before_sp = st.world.sp_milli;
    let before_consumed = st.world.sp_consumed_total_milli;
    st.describe_slot_moves(usize::from(step.slot_idx), false, probe_moves);
    let is_non_sp_lockout = probe_moves.iter().any(|m| {
        m.action() == step.action
            && step.form_id.is_none_or(|f| m.form == f)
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
    if !st.step_request(prog_idx, &step.request(), exec_moves)
        || st.any_blocked
        || st.world.combo_precedence.has_conflict()
    {
        return None;
    }
    let after_cb = st.world.clock.combat_ms;
    let wait_ms = after_cb.saturating_sub(before_cb);
    let spent_sp = st
        .world
        .sp_consumed_total_milli
        .saturating_sub(before_consumed);
    let pre_press_sp = st.world.sp_milli.saturating_add(spent_sp);
    if is_non_sp_lockout && wait_ms > 4_000 && (before_sp >= 150_000 || pre_press_sp >= 150_000) {
        return None;
    }
    Some(after_cb)
}

fn template_sustains_rounds(
    after: &SimStepper<'_>,
    start_prog_idx: usize,
    tmpl: &[RawActionStep],
    extra_rounds: usize,
    probe_moves: &mut SimMoveList,
    exec_moves: &mut MoveList,
) -> bool {
    let mut st = after.clone();
    let mut prog_idx = start_prog_idx;
    for r in 0..extra_rounds {
        for raw in tmpl {
            let mut step_copy = raw.clone();
            step_copy.template_round = (2 + r) as u8;
            if step_template_action_checked(&mut st, prog_idx, &step_copy, probe_moves, exec_moves)
                .is_none()
            {
                return false;
            }
            prog_idx += 1;
        }
    }
    true
}

fn template_repeats_cleanly(
    after_r1: &SimStepper<'_>,
    start_prog_idx: usize,
    tmpl: &[RawActionStep],
    probe_moves: &mut SimMoveList,
    exec_moves: &mut MoveList,
) -> bool {
    template_sustains_rounds(after_r1, start_prog_idx, tmpl, 1, probe_moves, exec_moves)
}

fn detect_round_opener_slot(
    ctx: &BeamCtx<'_>,
    root: &SimStepper<'_>,
    move_scratch: &mut SimMoveList,
) -> Option<usize> {
    let has_any_primary = ctx
        .squad
        .iter()
        .take(ctx.n_slots)
        .any(|s| s.role == ResolvedRole::PrimaryCore);
    let s0_elem = SquadSlotStatic::slot0_elem(ctx.squad);
    missing_opening_setup_with_priority(root, ctx.squad, |p| p >= 2).and_then(|(si, action, _)| {
        if !has_any_primary {
            return Some(si);
        }
        root.describe_slot_moves(si, false, move_scratch);
        let elem_matches_primary = move_scratch
            .iter()
            .any(|m| m.action() == action && m.flags.contains(MoveFlags::OPENS_DAMAGE_POOL))
            .then(|| ctx.squad[si].kit.build_profile().damage_pool_elem(s0_elem))
            .flatten()
            .is_none_or(|eh| {
                ctx.squad
                    .iter()
                    .take(ctx.n_slots)
                    .any(|s| s.role == ResolvedRole::PrimaryCore && s.panel.report.element == eh)
            });
        elem_matches_primary.then_some(si)
    })
}

fn easy_move_is_available(
    cur_st: &SimStepper<'_>,
    slot_idx: usize,
    mv: &SimMove,
    has_active_chain_cont: bool,
) -> bool {
    match mv.button {
        ActionButton::Combo => {
            if has_active_chain_cont && mv.precise_subwindow_ms.is_none() {
                return false;
            }
            if matches!(
                mv.disposition(),
                BlockDisposition::Waitable(UnlockEvent::EnemyAttack | UnlockEvent::EnemyTelegraph)
            ) && cur_st.world.target.conditions.enemy_attacks
            {
                return true;
            }
            match mv.block {
                None | Some(MoveBlock::ActorBusy { .. }) => true,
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
                    true
                }
                Some(MoveBlock::MissingComboPrompt {
                    unlock_by_final_strikes,
                    ..
                }) if unlock_by_final_strikes > 0
                    && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                {
                    true
                }
                Some(MoveBlock::MissingComboPrompt { .. })
                    if cur_st.has_pending_active_cues()
                        && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                {
                    true
                }
                blk => controller_final_strike_unlocks_combo(cur_st, slot_idx, blk),
            }
        }
        ActionButton::Battle => {
            if matches!(
                mv.disposition(),
                BlockDisposition::Waitable(UnlockEvent::EnemyAttack | UnlockEvent::EnemyTelegraph)
            ) && cur_st.world.target.conditions.enemy_attacks
            {
                return true;
            }
            mv.block.is_none()
                || matches!(
                    mv.block,
                    Some(MoveBlock::InsufficientSp { .. } | MoveBlock::ActorBusy { .. })
                )
                || matches!(
                    mv.block,
                    Some(
                        MoveBlock::SkillCooldown {
                            remain_combat_ms, ..
                        }
                        | MoveBlock::StanceSwitchCooldown { remain_combat_ms }
                    ) if cur_st.world.sp_milli < 150_000 || remain_combat_ms <= 4_000
                )
        }
        ActionButton::Context => {
            mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
        }
        ActionButton::Ultimate => false,
    }
}

fn max_opener_battle_casts(
    ctx: &BeamCtx<'_>,
    node: &ChargeBeamNode<'_>,
    slot_idx: usize,
    round_opener_slot: Option<usize>,
    opener_priorities: &[Option<u8>; 4],
    moves: &SimMoveList,
) -> usize {
    let slot_static = &ctx.squad[slot_idx];
    let all_primaries_battled = (0..ctx.n_slots)
        .filter(|&i| ctx.squad[i].role == ResolvedRole::PrimaryCore)
        .all(|i| {
            node.steps
                .iter()
                .any(|s| usize::from(s.slot_idx) == i && s.action == InstructionActionKind::Battle)
        });
    let any_primary_acted = node
        .steps
        .iter()
        .any(|s| ctx.squad[usize::from(s.slot_idx)].role == ResolvedRole::PrimaryCore);
    let slot_has_timed_battle_variant = moves.iter().any(|m| {
        m.button == ActionButton::Battle && m.sp_cost_milli >= 50_000 && m.form.explicit().is_some()
    });
    let used_special_form = slot_has_timed_battle_variant
        || node
            .steps
            .iter()
            .any(|s| s.slot_idx == slot_idx as u8 && s.form_id.is_some());
    let has_subcore = ctx
        .squad
        .iter()
        .take(ctx.n_slots)
        .any(|s| s.role == ResolvedRole::SubCore);
    if round_opener_slot == Some(slot_idx)
        || opener_priorities[slot_idx].is_some_and(|p| p >= 2)
        || (slot_static.role != ResolvedRole::PrimaryCore
            && !all_primaries_battled
            && !(any_primary_acted && opener_priorities[slot_idx].is_none())
            && !used_special_form)
    {
        1
    } else if (slot_static.role == ResolvedRole::PrimaryCore && !has_subcore)
        || slot_has_timed_battle_variant
    {
        3
    } else {
        2
    }
}

/// Classifies pool-settlement chain usage in a repeating round template:
/// returns `None` if the round opens a pool-settlement derived chain without closing it
/// (orphaned opener), or `Some(uses_pool_settle)` if clean.
fn classify_template_pool_settlement(
    ctx: &BeamCtx<'_>,
    steps: &[RawActionStep],
    pool_keys: &FxHashSet<&'static str>,
) -> Option<bool> {
    if pool_keys.is_empty() {
        return Some(false);
    }
    let mut opened = 0usize;
    let mut closed = 0usize;
    for step in steps {
        let Some(fid) = step.form_id else {
            continue;
        };
        let slot = &ctx.squad[usize::from(step.slot_idx)];
        let init_state = slot.kit.initial_state(StartView { hot_start: false });
        if let Some(meta) = slot.kit.form_policy(&init_state, 0, fid)
            && pool_keys.contains(meta.key)
        {
            if meta.starts_chain {
                opened += 1;
            } else {
                closed += 1;
            }
        }
    }
    if opened > 0 && closed == 0 {
        None
    } else {
        Some(closed > 0)
    }
}

#[allow(clippy::too_many_arguments)]
fn try_push_easy_child<'a>(
    ctx: &BeamCtx<'a>,
    cur_st: &SimStepper<'a>,
    node: &ChargeBeamNode<'a>,
    prelude_len: usize,
    avail_link: (u8, u64),
    combo_setup_mask: u8,
    mut raw_step: RawActionStep,
    preview: &mut StepperSlot<'a>,
    move_scratch: &mut SimMoveList,
    exec_scratch: &mut MoveList,
    seen: &mut FxHashMap<u64, usize>,
    next_layer: &mut Vec<ChargeBeamNode<'a>>,
) {
    let mut child_st = cur_st.clone();
    let prog_idx = prelude_len + node.steps.len();
    if !child_st.step_request(prog_idx, &raw_step.request(), exec_scratch)
        || child_st.any_blocked
        || child_st.world.combo_precedence.has_conflict()
    {
        return;
    }
    if !apply_executed_derived_policy(&mut raw_step, &child_st, &ctx.policy_map) {
        return;
    }
    if let Some(key) = raw_step.once_policy
        && node.steps.iter().any(|s| s.once_policy == Some(key))
    {
        return;
    }
    let after_cb = child_st.world.clock.combat_ms;
    raw_step.press_combat_ms = after_cb;
    let eval = evaluate_settled_charge_node(
        &child_st,
        preview,
        move_scratch,
        950,
        ctx.envelopes,
        &ctx.calib,
        &ctx.ult_profiles,
        combo_setup_mask,
    );
    let link_pen = node.link_waste_penalty
        + step_wasted_link_penalty(
            cur_st,
            avail_link,
            eval.settled_links,
            eval.settled_dmg,
            after_cb,
            &raw_step,
            ctx.calib.ref_dps,
        );
    let mut child_steps = node.steps.clone();
    child_steps.push(raw_step);
    let (ps, cc) = squad_participation_counts(&child_st);
    let space = eval.settled_space;
    let delta = space.unlocked_since(node.space);
    let cnode = ChargeBeamNode {
        stepper: child_st,
        steps: child_steps,
        potential_score: eval.score - link_pen,
        link_waste_penalty: link_pen,
        progress_bucket: eval.progress_bucket,
        low_charge_viable: eval.low_charge_viable,
        participation_score: ps,
        combo_active_count: cc,
        space,
        delta,
    };
    if let Some(&eidx) = seen.get(&eval.dedup_key) {
        if cnode.potential_score > next_layer[eidx].potential_score {
            next_layer[eidx] = cnode;
        }
    } else {
        seen.insert(eval.dedup_key, next_layer.len());
        next_layer.push(cnode);
    }
}

fn collect_depth_templates<'a>(
    ctx: &BeamCtx<'a>,
    depth: usize,
    prelude_len: usize,
    pool_keys: &FxHashSet<&'static str>,
    next_layer: &[ChargeBeamNode<'a>],
    scratch: &mut BeamProbeScratch<'a>,
    out: &mut Vec<CandidateTemplate>,
) {
    if ctx.n_slots > 1 && depth < 2 {
        return;
    }
    let has_core = ctx
        .squad
        .iter()
        .any(|s| s.role != ResolvedRole::PureSupport);
    let scan_cap = next_layer.len().min(if depth >= 4 { 14 } else { 8 });
    for (checked, nd) in next_layer.iter().take(scan_cap).enumerate() {
        let is_self_repeat = (1..=nd.steps.len() / 2).any(|p| {
            nd.steps.len().is_multiple_of(p)
                && nd.steps[p..]
                    .iter()
                    .zip(&nd.steps)
                    .all(|(a, b)| a.same_move(b))
        });
        if is_self_repeat
            || !nd
                .steps
                .iter()
                .any(|s| s.action == InstructionActionKind::Battle)
        {
            continue;
        }
        let Some(uses_pool_settle) = classify_template_pool_settlement(ctx, &nd.steps, pool_keys)
        else {
            continue;
        };
        // Penalize wrapping a repeating template onto a PureSupport Battle when the
        // end of the round leaves an active/in-flight Link unconsumed.
        let wraps_onto_support_battle = has_core
            && nd.steps.first().is_some_and(|s0| {
                s0.action == InstructionActionKind::Battle
                    && ctx.squad[s0.slot_idx as usize].role == ResolvedRole::PureSupport
            });
        let end_probes = impact_states(&nd.stepper, &mut scratch.impacts);
        let (end_links, _) = available_link_window(&nd.stepper, end_probes);
        let wrap_pen = if wraps_onto_support_battle && end_links > 0 {
            f64::from(1 + end_links) * (ctx.calib.ref_dps * 1.25)
        } else {
            0.0
        };
        let repeats_k2 = depth >= 4
            && template_repeats_cleanly(
                &nd.stepper,
                prelude_len + nd.steps.len(),
                &nd.steps,
                &mut scratch.moves,
                &mut scratch.exec,
            );
        if checked >= 8 && !repeats_k2 {
            continue;
        }
        let adj_score = nd.potential_score - wrap_pen;
        let elapsed_sec = nd.stepper.world.clock.elapsed_ms as f64 / 1000.0;
        let rate_score = adj_score / (elapsed_sec + 10.0);
        out.push((
            depth,
            repeats_k2,
            uses_pool_settle,
            adj_score,
            rate_score,
            nd.steps.clone(),
        ));
    }
}

fn search_one_round_templates<'a>(
    ctx: &BeamCtx<'a>,
    root: SimStepper<'a>,
    prelude_len: usize,
    combo_setup_mask: u8,
    pool_keys: &FxHashSet<&'static str>,
    scratch: &mut BeamProbeScratch<'a>,
) -> Vec<CandidateTemplate> {
    let opener_priorities = squad_opening_setup_priorities(ctx.squad);
    let round_opener_slot = detect_round_opener_slot(ctx, &root, &mut scratch.moves);
    let max_round_ms: u64 = if root.world.sp_milli < 100_000 {
        32_000
    } else {
        23_000
    };
    let (root_sc, root_pb, root_lc) = evaluate_charge_node(
        &root,
        ctx.envelopes,
        &ctx.calib,
        &ctx.ult_profiles,
        combo_setup_mask,
    );
    let (root_ps, root_cc) = squad_participation_counts(&root);
    let root_space = ActionSpace::at(&root, &mut scratch.moves);
    let mut beam = vec![ChargeBeamNode {
        stepper: root,
        steps: Vec::new(),
        potential_score: root_sc,
        link_waste_penalty: 0.0,
        progress_bucket: root_pb,
        low_charge_viable: root_lc,
        participation_score: root_ps,
        combo_active_count: root_cc,
        space: root_space,
        delta: Default::default(),
    }];

    let mut one_round_templates: Vec<CandidateTemplate> = Vec::new();
    let mut child_moves = SimMoveList::default();

    for depth in 1..=12 {
        let mut next_layer: Vec<ChargeBeamNode<'a>> = Vec::new();
        let mut seen: FxHashMap<u64, usize> = FxHashMap::default();

        for node in &beam {
            let mut cur_st = node.stepper.clone();
            cur_st.flush_now();
            if cur_st.world.clock.combat_ms > max_round_ms {
                continue;
            }
            let opener_base_battle = node.steps.first().and_then(|s0| {
                (s0.action == InstructionActionKind::Battle && s0.form_id.is_none())
                    .then_some(s0.slot_idx)
            });
            let opener_base_casts = opener_base_battle.map_or(0, |op_slot| {
                node.steps
                    .iter()
                    .filter(|s| {
                        s.slot_idx == op_slot
                            && s.action == InstructionActionKind::Battle
                            && s.form_id.is_none()
                    })
                    .count()
            });
            let probes = impact_states(&cur_st, &mut scratch.impacts);
            let avail_link = available_link_window(&cur_st, probes);

            if let Some(raw_step) = find_immediate_precise_followup(
                &cur_st,
                probes,
                node.steps.last(),
                SectionKind::ChargeLoop,
                &ctx.policy_map,
                &mut scratch.moves,
                &mut scratch.probe_list,
            ) {
                try_push_easy_child(
                    ctx,
                    &cur_st,
                    node,
                    prelude_len,
                    avail_link,
                    combo_setup_mask,
                    raw_step,
                    &mut scratch.preview,
                    &mut child_moves,
                    &mut scratch.exec,
                    &mut seen,
                    &mut next_layer,
                );
            }

            for slot_idx in 0..ctx.n_slots {
                let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
                    &cur_st,
                    slot_idx,
                    &mut scratch.probe_list,
                    &ctx.policy_map,
                );
                enumerate_legal_edges(
                    &cur_st,
                    slot_idx,
                    ctx.include_plunge,
                    probes,
                    &mut scratch.moves,
                    &mut scratch.probe_list,
                );
                let max_opener_casts = max_opener_battle_casts(
                    ctx,
                    node,
                    slot_idx,
                    round_opener_slot,
                    &opener_priorities,
                    &scratch.moves,
                );

                for mv in scratch.moves.iter() {
                    let policy_key = cur_st.form_policy(slot_idx, mv.form).map(|p| p.key);
                    if let Some(pk) = policy_key
                        && ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
                    {
                        continue;
                    }
                    if let Some(key) = once_policy(&cur_st, slot_idx, mv, &ctx.policy_map)
                        && node.steps.iter().any(|s| s.once_policy == Some(key))
                    {
                        continue;
                    }
                    if mv.button == ActionButton::Ultimate {
                        continue;
                    }
                    if mv.button == ActionButton::Context
                        && node
                            .steps
                            .iter()
                            .filter(|s| s.slot_idx == slot_idx as u8 && s.action == mv.action())
                            .count()
                            >= 2
                    {
                        continue;
                    }
                    let form_opt = mv.form.explicit();
                    if depth > 1
                        && opener_base_battle == Some(slot_idx as u8)
                        && mv.button == ActionButton::Battle
                        && form_opt.is_none()
                        && opener_base_casts >= max_opener_casts
                    {
                        continue;
                    }
                    if !easy_move_is_available(&cur_st, slot_idx, mv, has_active_chain_cont) {
                        continue;
                    }
                    let raw_step = if let Some(edge) = cast_edge(
                        &cur_st,
                        slot_idx,
                        mv,
                        SectionKind::ChargeLoop,
                        &ctx.policy_map,
                    ) {
                        edge
                    } else {
                        let is_pref = policy_key.is_some_and(|pk| {
                            ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer)
                        });
                        RawActionStep {
                            slot_idx: slot_idx as u8,
                            action: mv.action(),
                            form_id: form_opt,
                            cue: CueConditionKind::OnReady,
                            cue_value: 0,
                            press_combat_ms: cur_st.world.clock.combat_ms,
                            section: SectionKind::ChargeLoop,
                            template_round: 0,
                            once_policy: once_policy(&cur_st, slot_idx, mv, &ctx.policy_map),
                            preferred_policy: policy_key.filter(|_| is_pref),
                        }
                    };
                    try_push_easy_child(
                        ctx,
                        &cur_st,
                        node,
                        prelude_len,
                        avail_link,
                        combo_setup_mask,
                        raw_step,
                        &mut scratch.preview,
                        &mut child_moves,
                        &mut scratch.exec,
                        &mut seen,
                        &mut next_layer,
                    );
                }
            }
        }

        // Preserve unlock-bearing, delayed-cue, and higher-participation branches across depths
        // instead of greedily truncating on immediate `potential_score`.
        next_layer = select_stratified_charge_beam(next_layer, 20, ctx.n_slots);
        collect_depth_templates(
            ctx,
            depth,
            prelude_len,
            pool_keys,
            &next_layer,
            scratch,
            &mut one_round_templates,
        );
        beam = next_layer;
    }

    one_round_templates
}

/// Selects diverse compact templates across depths `1..=8` and extended Round-2-verified
/// templates across depths `4..=12`, without globally excluding non-combo templates or
/// crowding out non-pool-weaving templates.
fn select_diverse_templates(
    one_round_templates: &[CandidateTemplate],
    prefer_k2_verified: bool,
) -> (Vec<Vec<RawActionStep>>, Vec<Vec<RawActionStep>>) {
    let mut compact: Vec<Vec<RawActionStep>> = Vec::new();
    let mut extended: Vec<Vec<RawActionStep>> = Vec::new();
    let same_tmpl = |a: &Vec<RawActionStep>, b: &Vec<RawActionStep>| -> bool {
        a.len() == b.len()
            && a.iter().zip(b.iter()).all(|(x, y)| {
                x.slot_idx == y.slot_idx
                    && x.action == y.action
                    && x.form_id == y.form_id
                    && x.cue == y.cue
                    && x.cue_value == y.cue_value
            })
    };
    let push_unique = |tmpl: &Vec<RawActionStep>, out: &mut Vec<Vec<RawActionStep>>| -> bool {
        if !out.iter().any(|u| same_tmpl(u, tmpl)) {
            out.push(tmpl.clone());
            true
        } else {
            false
        }
    };
    let has_combo =
        |t: &Vec<RawActionStep>| t.iter().any(|s| s.action == InstructionActionKind::Combo);
    let mut non_combo_added = 0usize;
    let any_has_combo = one_round_templates
        .iter()
        .any(|(_, _, _, _, _, t)| has_combo(t));
    let any_no_pool = one_round_templates
        .iter()
        .any(|(_, _, uses_pool, _, _, _)| !*uses_pool);
    let mut no_pool_added = 0usize;

    for target_d in [6usize, 7, 5, 8, 4, 3, 2, 1] {
        if compact.len() >= 12 {
            break;
        }
        let mut by_total: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, _, _, _, _, _)| *d == target_d)
            .collect();
        if by_total.is_empty() {
            continue;
        }
        by_total.sort_by(|a, b| {
            let k2_ord = if prefer_k2_verified && target_d >= 4 {
                b.1.cmp(&a.1)
            } else {
                std::cmp::Ordering::Equal
            };
            k2_ord.then_with(|| b.3.total_cmp(&a.3))
        });
        let mut added_total = 0usize;
        for (_, _, uses_pool, _, _, tmpl) in &by_total {
            if any_has_combo && !has_combo(tmpl) && non_combo_added >= 2 {
                continue;
            }
            if push_unique(tmpl, &mut compact) {
                if !has_combo(tmpl) {
                    non_combo_added += 1;
                }
                if !*uses_pool {
                    no_pool_added += 1;
                }
                added_total += 1;
                if added_total >= 2 || compact.len() >= 12 {
                    break;
                }
            }
        }
        if compact.len() >= 12 {
            break;
        }
        let mut by_rate = by_total;
        by_rate.sort_by(|a, b| {
            let k2_ord = if prefer_k2_verified && target_d >= 4 {
                b.1.cmp(&a.1)
            } else {
                std::cmp::Ordering::Equal
            };
            k2_ord.then_with(|| b.4.total_cmp(&a.4))
        });
        for (_, _, uses_pool, _, _, tmpl) in &by_rate {
            if any_has_combo && !has_combo(tmpl) && non_combo_added >= 2 {
                continue;
            }
            if push_unique(tmpl, &mut compact) {
                if !has_combo(tmpl) {
                    non_combo_added += 1;
                }
                if !*uses_pool {
                    no_pool_added += 1;
                }
                break;
            }
        }
    }
    if any_no_pool && no_pool_added < 3 {
        let mut no_pool_cands: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, _, uses_pool, _, _, _)| *d <= 8 && !*uses_pool)
            .collect();
        no_pool_cands.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.3.total_cmp(&a.3)));
        for (_, _, _, _, _, tmpl) in no_pool_cands {
            if push_unique(tmpl, &mut compact) {
                no_pool_added += 1;
                if no_pool_added >= 3 {
                    break;
                }
            }
        }
    }

    for target_d in [10usize, 9, 11, 12, 8, 7, 6, 5, 4] {
        if extended.len() >= 10 {
            break;
        }
        let mut verified: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, rep, _, _, _, _)| *d == target_d && *rep)
            .collect();
        if verified.is_empty() {
            continue;
        }
        verified.sort_by(|a, b| b.3.total_cmp(&a.3));
        for (_, _, _, _, _, tmpl) in &verified {
            if !compact.iter().any(|u| same_tmpl(u, tmpl)) && push_unique(tmpl, &mut extended) {
                break;
            }
        }
        if extended.len() >= 10 {
            break;
        }
        verified.sort_by(|a, b| b.4.total_cmp(&a.4));
        for (_, _, _, _, _, tmpl) in &verified {
            if !compact.iter().any(|u| same_tmpl(u, tmpl)) && push_unique(tmpl, &mut extended) {
                break;
            }
        }
    }
    (compact, extended)
}

// The first round starts with a full SP bank. A swap that delays damage in
// that round can prevent a much longer wait every time the template repeats.
fn steady_templates(
    ctx: &BeamCtx<'_>,
    start: &SimStepper<'_>,
    templates: &[Vec<RawActionStep>],
    offset: usize,
) -> Vec<Vec<RawActionStep>> {
    let mut moves = MoveList::default();
    let mut best = Vec::new();
    let mut trial = start.clone();
    let staged = super::state::staged_combo_mask(ctx.squad);
    for template in templates {
        let mut top = None;
        let mut probe = |order: Vec<RawActionStep>| {
            trial.clone_from(start);
            if !order.iter().chain(&order).enumerate().all(|(k, action)| {
                trial.step_request(offset + k, &action.request(), &mut moves)
                    && !trial.any_blocked
                    && !trial.world.combo_precedence.has_conflict()
            }) {
                return;
            }
            let elapsed = trial
                .world
                .clock
                .elapsed_ms
                .saturating_sub(start.world.clock.elapsed_ms);
            let dmg = trial.world.total_damage - start.world.total_damage;
            let score = (dmg + ctx.calib.sp_unit_value_per_milli * trial.world.sp_milli as f64)
                / elapsed.max(1) as f64;
            if top.as_ref().is_none_or(|(v, _)| score > *v) {
                top = Some((score, order));
            }
        };
        for (i, a) in template.iter().enumerate() {
            if a.action != InstructionActionKind::Combo || a.form_id.is_some() {
                continue;
            }
            for j in i + 1..template.len() {
                if staged & (1 << a.slot_idx) != 0
                    || staged & (1 << template[j].slot_idx) != 0
                    || template[j].action != InstructionActionKind::Combo
                    || template[j].slot_idx == a.slot_idx
                    || template[j].form_id.is_some()
                {
                    continue;
                }
                let mut order = template.clone();
                order.swap(i, j);
                probe(order.clone());
                // Check whether the displaced combo can be spent immediately
                // after its own Battle instead of waiting on another trigger.
                for k in i + 1..j {
                    if order[k].action == InstructionActionKind::Battle
                        && order[k].slot_idx == a.slot_idx
                    {
                        let mut variant = order.clone();
                        variant[k + 1..=j].rotate_right(1);
                        variant[k + 1].cue = CueConditionKind::OnReady;
                        variant[k + 1].cue_value = 0;
                        probe(variant);
                    }
                }
            }
        }
        best.extend(top);
    }
    best.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A last free combo can become available while waiting for the SP
    // needed by the next iteration. Charge it to the round that generated it.
    let mut extra = Vec::new();
    for (_, steps) in best.into_iter().take(5) {
        if staged == 0
            && steps
                .last()
                .is_some_and(|s| s.action == InstructionActionKind::Battle)
        {
            let mut best_end = None;
            for (i, combo) in steps.iter().enumerate() {
                if combo.action != InstructionActionKind::Combo
                    || combo.form_id.is_some()
                    || steps[i + 1..].iter().any(|later| {
                        later.slot_idx == combo.slot_idx && later.action == combo.action
                    })
                {
                    continue;
                }
                let mut order = steps.clone();
                let mut end = combo.clone();
                end.cue = CueConditionKind::OnReady;
                end.cue_value = 0;
                order.push(end);
                trial.clone_from(start);
                if !order.iter().chain(&order).enumerate().all(|(k, action)| {
                    let before = trial.world.clock.combat_ms;
                    trial.step_request(offset + k, &action.request(), &mut moves)
                        && !trial.any_blocked
                        && !trial.world.combo_precedence.has_conflict()
                        && ((k + 1) % order.len() != 0
                            || trial.world.clock.combat_ms - before
                                <= super::state::MAX_INFLIGHT_PROBE_MS)
                }) {
                    continue;
                }
                let score = (trial.world.total_damage - start.world.total_damage)
                    / trial
                        .world
                        .clock
                        .elapsed_ms
                        .saturating_sub(start.world.clock.elapsed_ms)
                        .max(1) as f64;
                if best_end.as_ref().is_none_or(|(v, _)| score > *v) {
                    best_end = Some((score, order));
                }
            }
            if let Some((_, order)) = best_end {
                extra.push(order);
            }
        }
        extra.push(steps);
    }
    extra
}

type StepKey = (
    u8,
    InstructionActionKind,
    Option<FormId>,
    CueConditionKind,
    u8,
    Option<&'static str>,
    Option<&'static str>,
);

fn template_key(steps: &[RawActionStep]) -> Vec<StepKey> {
    steps
        .iter()
        .map(|s| {
            (
                s.slot_idx,
                s.action,
                s.form_id,
                s.cue,
                s.cue_value,
                s.once_policy,
                s.preferred_policy,
            )
        })
        .collect()
}

struct EasyBurstScoring {
    subcore_mask: u8,
    fuel_ult_mask: u8,
    primary_stance_ult: bool,
}

impl EasyBurstScoring {
    fn from_squad(ctx: &BeamCtx<'_>, start: &SimStepper<'_>, moves: &mut SimMoveList) -> Self {
        let mut subcore_mask = 0u8;
        let mut fuel_ult_mask = 0u8;
        let mut primary_stance_ult = false;
        for (slot_idx, slot) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
            if slot.role == ResolvedRole::SubCore || slot.kit.build_profile().can_flex_to_core {
                subcore_mask |= 1u8 << slot_idx;
            }
            start.describe_slot_moves(slot_idx, false, moves);
            if ctx.ult_profiles[slot_idx].can_accelerate_mid_charge() {
                fuel_ult_mask |= 1u8 << slot_idx;
            }
            if slot.role == ResolvedRole::PrimaryCore
                && moves.iter().any(|m| {
                    m.form == FormId::ULTIMATE
                        && (m.tags.contains(StateTags::ENHANCED_BASIC)
                            || ctx.ult_profiles[slot_idx].has_derived_ult_form)
                })
            {
                primary_stance_ult = true;
            }
        }
        Self {
            subcore_mask,
            fuel_ult_mask,
            primary_stance_ult,
        }
    }

    fn adjust_score(&self, ctx: &BeamCtx<'_>, steps: &[RawActionStep], score: f64) -> f64 {
        let mut cast_mask = 0u8;
        let mut seen_prim_ult = false;
        let mut late_sup_ults = 0i32;
        for s in steps {
            if s.is_base_ult() {
                cast_mask |= 1u8 << s.slot_idx;
                let role = ctx.squad[usize::from(s.slot_idx)].role;
                if role == ResolvedRole::PrimaryCore {
                    seen_prim_ult = true;
                } else if seen_prim_ult
                    && !self.primary_stance_ult
                    && role == ResolvedRole::PureSupport
                    && (self.fuel_ult_mask & (1u8 << s.slot_idx)) == 0
                {
                    late_sup_ults += 1;
                }
            }
        }
        let mut out = score;
        let uncast_sub = (self.subcore_mask & !cast_mask).count_ones() as i32;
        if uncast_sub > 0 {
            out *= 0.88_f64.powi(uncast_sub);
        }
        let uncast_fuel =
            (self.fuel_ult_mask & !self.subcore_mask & !cast_mask).count_ones() as i32;
        if uncast_fuel > 0 {
            out *= 0.92_f64.powi(uncast_fuel);
        }
        if late_sup_ults > 0 {
            out *= 0.88_f64.powi(late_sup_ults);
        }
        out
    }
}

struct EasyPrelude<'a> {
    start: SimStepper<'a>,
    opening: Vec<RawActionStep>,
}

struct EasyProbeRecord {
    prelude_idx: usize,
    compact_jobs: Vec<usize>,
    extended_jobs: Vec<usize>,
    fallback_compact: Vec<Vec<RawActionStep>>,
    into_steady: bool,
}

#[derive(Default)]
struct EasyTemplateBatch<'a> {
    preludes: Vec<EasyPrelude<'a>>,
    prelude_ids: FxHashMap<Vec<StepKey>, usize>,
    unique_jobs: Vec<(usize, Vec<RawActionStep>)>,
    job_ids: FxHashMap<(usize, Vec<StepKey>), usize>,
    probes: Vec<EasyProbeRecord>,
}

impl<'a> EasyTemplateBatch<'a> {
    fn prepare_prelude(
        &mut self,
        ctx: &BeamCtx<'a>,
        prelude_steps: &[RawActionStep],
    ) -> Option<usize> {
        let pkey = template_key(prelude_steps);
        if let Some(&idx) = self.prelude_ids.get(&pkey) {
            return Some(idx);
        }
        let mut start = SimStepper::new(
            ctx.squad,
            ctx.target,
            ctx.scenario,
            ctx.horizon_ms,
            ctx.ctrl_slot,
        );
        start.world.virtual_max_charge_eff = Some(ctx.max_effs);
        let mut moves = MoveList::default();
        let mut opening = prelude_steps.to_vec();
        for (idx, step) in opening.iter_mut().enumerate() {
            if !start.step_request(idx, &step.request(), &mut moves) || start.any_blocked {
                return None;
            }
            step.section = SectionKind::Opener;
            step.template_round = 0;
            step.press_combat_ms = start.world.clock.combat_ms;
        }
        let idx = self.preludes.len();
        self.preludes.push(EasyPrelude { start, opening });
        self.prelude_ids.insert(pkey, idx);
        Some(idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_probe(
        &mut self,
        ctx: &BeamCtx<'a>,
        start: SimStepper<'a>,
        prelude: &[RawActionStep],
        prefer_k2: bool,
        into_steady: bool,
        combo_setup_mask: u8,
        pool_keys: &FxHashSet<&'static str>,
        scratch: &mut BeamProbeScratch<'a>,
    ) {
        let Some(prelude_idx) = self.prepare_prelude(ctx, prelude) else {
            return;
        };
        let templates = search_one_round_templates(
            ctx,
            start,
            prelude.len(),
            combo_setup_mask,
            pool_keys,
            scratch,
        );
        let (compact, extended) = select_diverse_templates(&templates, prefer_k2);
        let mut register = |tmpls: &[Vec<RawActionStep>]| -> Vec<usize> {
            if tmpls.is_empty() {
                return Vec::new();
            }
            let extra = steady_templates(
                ctx,
                &self.preludes[prelude_idx].start,
                tmpls,
                self.preludes[prelude_idx].opening.len(),
            );
            let mut out = Vec::with_capacity(tmpls.len() + extra.len());
            let mut seen_local = FxHashSet::default();
            for tmpl in tmpls.iter().chain(&extra) {
                let key = (prelude_idx, template_key(tmpl));
                let idx = if let Some(&existing) = self.job_ids.get(&key) {
                    existing
                } else {
                    let idx = self.unique_jobs.len();
                    self.job_ids.insert(key, idx);
                    self.unique_jobs.push((prelude_idx, tmpl.clone()));
                    idx
                };
                if seen_local.insert(idx) {
                    out.push(idx);
                }
            }
            out
        };
        let compact_jobs = register(&compact);
        let extended_jobs = register(&extended);
        self.probes.push(EasyProbeRecord {
            prelude_idx,
            compact_jobs,
            extended_jobs,
            fallback_compact: compact.into_iter().take(6).collect(),
            into_steady,
        });
    }

    fn evaluate_range(
        &self,
        ctx: &BeamCtx<'a>,
        job_start: usize,
        scoring: &EasyBurstScoring,
    ) -> Vec<Vec<CompletedTrajectory>> {
        let full_mask = (1u8 << ctx.n_slots) - 1;
        let max_k: u8 = if ctx.n_slots <= 1 { 12 } else { 5 };
        let max_easy_ms: u64 = if ctx.n_slots <= 1 { 125_000 } else { 86_000 };
        let rollout_ctx = RolloutCtx {
            beam: ctx,
            beam_width: 8,
            max_burst_steps: 24,
            allowed_ult_mask: full_mask,
            allow_inflight_combo_ult: true,
        };

        // Step each unique `(prelude, template)` in parallel, then run all
        // burst beams in one flat parallel pass without cloning checkpoints twice.
        let burst_entries: Vec<(usize, SimStepper<'a>, Vec<RawActionStep>)> = crate::par_map(
            &(job_start..self.unique_jobs.len()).collect::<Vec<_>>(),
            |&job_idx| {
                let rel_idx = job_idx - job_start;
                let (prelude_idx, tmpl) = &self.unique_jobs[job_idx];
                let pre = &self.preludes[*prelude_idx];
                let mut probe_moves = SimMoveList::default();
                let mut exec_moves = MoveList::default();
                let mut st = pre.start.clone();
                let mut acc_steps: Vec<RawActionStep> =
                    Vec::with_capacity(pre.opening.len() + tmpl.len() * 4);
                acc_steps.extend_from_slice(&pre.opening);
                let mut out = Vec::new();

                'rounds: for k in 1..=max_k {
                    for raw in tmpl {
                        let mut step_copy = raw.clone();
                        step_copy.template_round = k;
                        let Some(after_cb) = step_template_action_checked(
                            &mut st,
                            acc_steps.len(),
                            &step_copy,
                            &mut probe_moves,
                            &mut exec_moves,
                        ) else {
                            break 'rounds;
                        };
                        step_copy.press_combat_ms = after_cb;
                        acc_steps.push(step_copy);
                    }
                    if st.world.clock.combat_ms > max_easy_ms {
                        break;
                    }
                    let ready_now = any_primary_core_ready(&st, ctx.squad, ctx.envelopes);
                    let ready_inflight = !ready_now
                        && primary_ready_after_inflight_cues(&st, ctx.squad, ctx.envelopes)
                            .is_some();
                    if k >= 2 && (ready_now || ready_inflight) {
                        out.push((rel_idx, st.clone(), acc_steps.clone()));
                    }
                }
                out
            },
        )
        .into_iter()
        .flatten()
        .collect();

        let burst_outs = crate::par_map_with_init(
            burst_entries,
            || Box::new(BurstScratch::default()),
            |scratch, (rel_idx, st, acc_steps)| {
                let mut bursts =
                    run_rollout_burst_beam_with_scratch(st, acc_steps, &rollout_ctx, scratch);
                for b in &mut bursts {
                    b.eval_score = scoring.adjust_score(ctx, &b.steps, b.eval_score);
                }
                (rel_idx, bursts)
            },
        );

        let mut by_job = vec![Vec::new(); self.unique_jobs.len() - job_start];
        for (rel_idx, bursts) in burst_outs {
            by_job[rel_idx].extend(bursts);
        }
        by_job
    }
}

fn evaluate_single_round_fallback(
    ctx: &BeamCtx<'_>,
    prelude_steps: &[RawActionStep],
    uniq_tmpls: Vec<Vec<RawActionStep>>,
    scratch: &mut BeamProbeScratch<'_>,
) -> Vec<CompletedTrajectory> {
    let mut results = Vec::new();
    let full_mask = (1u8 << ctx.n_slots) - 1;
    let rollout_ctx = RolloutCtx {
        beam: ctx,
        beam_width: 8,
        max_burst_steps: 24,
        allowed_ult_mask: full_mask,
        allow_inflight_combo_ult: true,
    };
    for tmpl in uniq_tmpls.into_iter().take(6) {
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
        for (p_idx, raw) in prelude_steps.iter().enumerate() {
            let mut sc = raw.clone();
            sc.section = SectionKind::Opener;
            sc.template_round = 0;
            if st.step_request(p_idx, &sc.request(), &mut scratch.exec) && !st.any_blocked {
                sc.press_combat_ms = st.world.clock.combat_ms;
                acc_steps.push(sc);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            for raw in &tmpl {
                let mut sc = raw.clone();
                sc.template_round = 1;
                let pidx = acc_steps.len();
                if st.step_request(pidx, &sc.request(), &mut scratch.exec)
                    && !st.any_blocked
                    && !st.world.combo_precedence.has_conflict()
                {
                    sc.press_combat_ms = st.world.clock.combat_ms;
                    acc_steps.push(sc);
                } else {
                    ok = false;
                    break;
                }
            }
        }
        if ok
            && (any_primary_core_ready(&st, ctx.squad, ctx.envelopes)
                || primary_ready_after_inflight_cues(&st, ctx.squad, ctx.envelopes).is_some())
        {
            results.extend(run_rollout_burst_beam(st, acc_steps, &rollout_ctx));
        }
    }
    results
}

/// Probes whether casting a PrimaryCore's base Battle once in `Opener` primes a permanent
/// non-expiring internal stack counter (`hash(t+0.5s) == hash(t+25.5s) != hash(t0)`, without
/// opening a temporary stance, chain continuation, damage pool, field, or target infliction)
/// so the repeating 1-round loop can start directly on its steady-state stack attractor.
fn try_primary_stack_primed_prelude<'a>(
    ctx: &BeamCtx<'a>,
    base_st: &SimStepper<'a>,
    base_prelude: &[RawActionStep],
    scratch: &mut BeamProbeScratch<'a>,
) -> Option<(SimStepper<'a>, Vec<RawActionStep>)> {
    use std::hash::Hasher;

    // Never place a carry priming Battle ahead of a round-opening setup (such as a priority-2
    // damage-recording pool) when no priority-1 persistent stance opener already occupies `#1`.
    if base_prelude.is_empty()
        && missing_opening_setup_with_priority(base_st, ctx.squad, |p| p >= 2).is_some()
    {
        return None;
    }

    let slot_hash = |st: &SimStepper<'a>, slot_idx: usize| -> u64 {
        let mut h = rustc_hash::FxHasher::default();
        ctx.squad[slot_idx].kit.state_dedup_hash(
            &st.world.active_slots()[slot_idx].local_state,
            st.world.clock.combat_ms,
            &mut h,
        );
        h.finish()
    };

    for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        if slot_static.role != ResolvedRole::PrimaryCore {
            continue;
        }
        base_st.describe_slot_moves(slot_idx, false, &mut scratch.moves);
        let Some(mv) = scratch.moves.iter().find(|m| {
            m.button == ActionButton::Battle
                && m.form == FormId::BATTLE
                && m.sp_cost_milli > 0
                && matches!(
                    m.block,
                    None | Some(MoveBlock::ActorBusy { .. } | MoveBlock::InsufficientSp { .. })
                )
        }) else {
            continue;
        };
        if mv.tags.contains(StateTags::ENHANCED_BASIC) {
            continue;
        }

        let hash_0 = slot_hash(base_st, slot_idx);
        let before_pools = base_st.world.target.damage_pools.len();
        let before_fields = base_st.world.active_fields.len();

        let mut step = RawActionStep {
            slot_idx: slot_idx as u8,
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            press_combat_ms: base_st.world.clock.combat_ms,
            section: SectionKind::Opener,
            template_round: 0,
            once_policy: once_policy(base_st, slot_idx, mv, &ctx.policy_map),
            preferred_policy: None,
        };
        let mut next_st = base_st.clone();
        if !next_st.step_request(base_prelude.len(), &step.request(), &mut scratch.exec)
            || next_st.any_blocked
        {
            continue;
        }
        step.press_combat_ms = next_st.world.clock.combat_ms;

        let mut probe_st = next_st.clone();
        probe_st.advance_by_combat_ms(500);
        let hash_1 = slot_hash(&probe_st, slot_idx);
        if hash_1 == hash_0
            || probe_st
                .world
                .active_stance_until_ms(slot_idx, ctx.squad)
                .is_some()
            || slot_has_active_non_pool_chain_continuation(
                &probe_st,
                slot_idx,
                &mut scratch.probe_list,
                &ctx.policy_map,
            )
            || probe_st.world.target.damage_pools.len() > before_pools
            || probe_st.world.active_fields.len() > before_fields
            || probe_st.world.target.primary.inflict_stacks > 0
        {
            continue;
        }

        // Reject timed empowerments/infusions whose state hash decays or expires after 25s;
        // retain only permanent non-expiring stack counters (`hash_25s == hash_1`).
        probe_st.advance_by_combat_ms(25_000);
        if slot_hash(&probe_st, slot_idx) != hash_1 {
            continue;
        }

        let mut primed_prelude = base_prelude.to_vec();
        primed_prelude.push(step);
        return Some((next_st, primed_prelude));
    }
    None
}

/// Probes one-time `Opener` setups that establish a long-duration (`>= 42s`) team/enemy mark
/// via a single `Battle` (e.g. 60s Focus vulnerability) or a clean-target-only
/// (`FinalStrikeCleanTarget`) `Combo -> Battle` (`>= 22s`) team/enemy vulnerability setup
/// before elemental inflictions pollute the target.
fn try_one_time_buff_or_clean_prelude<'a>(
    ctx: &BeamCtx<'a>,
    base_st: &SimStepper<'a>,
    base_prelude: &[RawActionStep],
    scratch: &mut BeamProbeScratch<'a>,
) -> Vec<(SimStepper<'a>, Vec<RawActionStep>)> {
    let mut setups = Vec::new();
    if !base_prelude.is_empty()
        || missing_opening_setup_with_priority(base_st, ctx.squad, |p| p >= 2).is_some()
    {
        return setups;
    }
    let has_long_team_buff = |st: &SimStepper<'a>, slot_idx: usize, min_rem_ms: u64| -> bool {
        let now = st.world.clock.combat_ms;
        st.world.buffs.iter().any(|b| {
            usize::from(b.owner_slot) == slot_idx
                && b.expires_combat_ms >= now.saturating_add(min_rem_ms)
                && matches!(
                    b.target,
                    BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
                )
        })
    };

    for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        base_st.describe_slot_moves(slot_idx, false, &mut scratch.moves);
        if let Some(mv) = scratch.moves.iter().find(|m| {
            m.button == ActionButton::Battle
                && m.form == FormId::BATTLE
                && m.sp_cost_milli > 0
                && !m.flags.contains(MoveFlags::OPENS_DAMAGE_POOL)
                && matches!(
                    m.block,
                    None | Some(MoveBlock::ActorBusy { .. } | MoveBlock::InsufficientSp { .. })
                )
        }) {
            let mut step = RawActionStep {
                slot_idx: slot_idx as u8,
                action: InstructionActionKind::Battle,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: base_st.world.clock.combat_ms,
                section: SectionKind::Opener,
                template_round: 0,
                once_policy: once_policy(base_st, slot_idx, mv, &ctx.policy_map),
                preferred_policy: None,
            };
            let mut next_st = base_st.clone();
            if next_st.step_request(base_prelude.len(), &step.request(), &mut scratch.exec)
                && !next_st.any_blocked
            {
                step.press_combat_ms = next_st.world.clock.combat_ms;
                let mut probe_st = next_st.clone();
                probe_st.advance_by_combat_ms(500);
                if !has_long_team_buff(base_st, slot_idx, 42_000)
                    && has_long_team_buff(&probe_st, slot_idx, 42_000)
                {
                    let mut pre = base_prelude.to_vec();
                    pre.push(step);
                    setups.push((next_st, pre));
                    continue;
                }
            }
        }

        if slot_static.kit.combo_trigger() == ComboTriggerKind::FinalStrikeCleanTarget {
            let mut c_step = RawActionStep {
                slot_idx: slot_idx as u8,
                action: InstructionActionKind::Combo,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: base_st.world.clock.combat_ms,
                section: SectionKind::Opener,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            };
            let mut b_step = RawActionStep {
                slot_idx: slot_idx as u8,
                action: InstructionActionKind::Battle,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: base_st.world.clock.combat_ms,
                section: SectionKind::Opener,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            };
            let mut next_st = base_st.clone();
            if next_st.step_request(base_prelude.len(), &c_step.request(), &mut scratch.exec)
                && !next_st.any_blocked
            {
                c_step.press_combat_ms = next_st.world.clock.combat_ms;
                if next_st.step_request(
                    base_prelude.len() + 1,
                    &b_step.request(),
                    &mut scratch.exec,
                ) && !next_st.any_blocked
                {
                    b_step.press_combat_ms = next_st.world.clock.combat_ms;
                    let mut probe_st = next_st.clone();
                    probe_st.advance_by_combat_ms(500);
                    if has_long_team_buff(&probe_st, slot_idx, 22_000) {
                        let mut pre = base_prelude.to_vec();
                        pre.push(c_step);
                        pre.push(b_step);
                        setups.push((next_st, pre));
                    }
                }
            }
        }
    }
    setups
}

/// Compare repeating loops both with and without a one-time stance/priming prelude.
pub(super) fn search_easy_repeating_trajectories(ctx: &BeamCtx<'_>) -> Vec<CompletedTrajectory> {
    let mut root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    root.world.virtual_max_charge_eff = Some(ctx.max_effs);
    let mut scratch = BeamProbeScratch::default();

    let combo_setup_mask = squad_combo_setup_mask(ctx.squad);
    let pool_keys = pool_settlement_policy_keys(ctx.squad);
    let mut with_stance = root.clone();
    let prelude_steps = run_easy_stance_prelude(ctx, &mut with_stance, &mut scratch);
    let has_high_sp_timed_followup = if ctx.n_slots == 0 {
        false
    } else {
        let tv = TeamStaticView {
            slot0_elem: SquadSlotStatic::slot0_elem(ctx.squad),
        };
        let mut policies = Vec::new();
        (0..ctx.n_slots).any(|si| {
            policies.clear();
            ctx.squad[si].kit.derived_policies(tv, &mut policies);
            if policies.is_empty() {
                return false;
            }
            with_stance.describe_slot_moves(si, false, &mut scratch.moves);
            scratch.moves.iter().any(|m| {
                m.sp_cost_milli >= 50_000
                    && m.form.explicit().is_some()
                    && m.button == ActionButton::Battle
                    && with_stance
                        .form_policy(si, m.form)
                        .map(|p| p.key)
                        .is_some_and(|pk| policies.iter().any(|p| p.key == pk))
            })
        })
    };
    let steady_probe = (ctx.n_slots > 1 || has_high_sp_timed_followup).then(|| {
        let mut st = with_stance.clone();
        st.world.sp_milli = 40_000;
        st
    });
    let ctrl_can_prime = ctx
        .squad
        .get(usize::from(ctx.ctrl_slot))
        .is_some_and(|s| s.role != ResolvedRole::PureSupport);
    let primed = ctrl_can_prime
        .then(|| try_primary_stack_primed_prelude(ctx, &with_stance, &prelude_steps, &mut scratch))
        .flatten();
    let mut one_time_setups =
        try_one_time_buff_or_clean_prelude(ctx, &with_stance, &prelude_steps, &mut scratch);
    if primed.is_none()
        && ctrl_can_prime
        && let Some((setup_st, setup_prelude)) = one_time_setups.first().cloned()
        && let Some(stacked) =
            try_primary_stack_primed_prelude(ctx, &setup_st, &setup_prelude, &mut scratch)
    {
        one_time_setups.push(stacked);
    }
    let mut primary_bucket_mask = 0u16;
    for (i, s) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        if s.role == ResolvedRole::PrimaryCore {
            primary_bucket_mask |= 0b11u16 << (i * 2);
        }
    }
    let scoring = EasyBurstScoring::from_squad(ctx, &root, &mut scratch.moves);
    let mut batch = EasyTemplateBatch::default();
    batch.collect_probe(
        ctx,
        with_stance,
        &prelude_steps,
        has_high_sp_timed_followup,
        false,
        combo_setup_mask,
        &pool_keys,
        &mut scratch,
    );
    if let Some(steady_st) = steady_probe {
        batch.collect_probe(
            ctx,
            steady_st,
            &prelude_steps,
            true,
            !has_high_sp_timed_followup,
            combo_setup_mask,
            &pool_keys,
            &mut scratch,
        );
    }
    if let Some((primed_st, primed_prelude)) = primed {
        let mut primed_steady = primed_st.clone();
        primed_steady.world.sp_milli = primed_steady.world.sp_milli.min(40_000);
        batch.collect_probe(
            ctx,
            primed_st,
            &primed_prelude,
            has_high_sp_timed_followup,
            false,
            combo_setup_mask,
            &pool_keys,
            &mut scratch,
        );
        if ctx.n_slots > 1 {
            batch.collect_probe(
                ctx,
                primed_steady,
                &primed_prelude,
                true,
                false,
                combo_setup_mask,
                &pool_keys,
                &mut scratch,
            );
        }
    }
    for (setup_st, setup_prelude) in one_time_setups {
        let mut setup_steady = setup_st.clone();
        setup_steady.world.sp_milli = setup_steady.world.sp_milli.min(40_000);
        batch.collect_probe(
            ctx,
            setup_st,
            &setup_prelude,
            has_high_sp_timed_followup,
            false,
            combo_setup_mask,
            &pool_keys,
            &mut scratch,
        );
        batch.collect_probe(
            ctx,
            setup_steady,
            &setup_prelude,
            true,
            false,
            combo_setup_mask,
            &pool_keys,
            &mut scratch,
        );
    }
    // Always compare the no-prelude baseline when a prelude exists (M10).
    if !prelude_steps.is_empty() {
        batch.collect_probe(
            ctx,
            root,
            &[],
            has_high_sp_timed_followup,
            false,
            combo_setup_mask,
            &pool_keys,
            &mut scratch,
        );
    }

    let by_job = batch.evaluate_range(ctx, 0, &scoring);
    let mut compact_results = Vec::new();
    let mut extended_results = Vec::new();
    let mut steady_results = Vec::new();
    for probe in &batch.probes {
        let mut c = Vec::new();
        for &idx in &probe.compact_jobs {
            c.extend(by_job[idx].iter().cloned());
        }
        let mut e = Vec::new();
        for &idx in &probe.extended_jobs {
            e.extend(by_job[idx].iter().cloned());
        }
        if c.is_empty() && e.is_empty() && !probe.fallback_compact.is_empty() {
            c = evaluate_single_round_fallback(
                ctx,
                &batch.preludes[probe.prelude_idx].opening,
                probe.fallback_compact.clone(),
                &mut scratch,
            );
        }
        if probe.into_steady {
            steady_results.extend(c);
            steady_results.extend(e);
        } else {
            compact_results.extend(c);
            extended_results.extend(e);
        }
    }

    let mut self_funded = Vec::new();
    let has_borrowed_primary = primary_bucket_mask != 0
        && (compact_results
            .iter()
            .any(|t| (t.charge_profile_bucket & primary_bucket_mask) != 0)
            || extended_results
                .iter()
                .any(|t| (t.charge_profile_bucket & primary_bucket_mask) != 0));
    if has_borrowed_primary {
        let mut retained_compact = Vec::with_capacity(compact_results.len());
        for t in compact_results {
            if (t.charge_profile_bucket & primary_bucket_mask) == 0 {
                self_funded.push(t);
            } else {
                retained_compact.push(t);
            }
        }
        compact_results = retained_compact;
        let mut retained_ext = Vec::with_capacity(extended_results.len());
        for t in extended_results {
            if (t.charge_profile_bucket & primary_bucket_mask) == 0 {
                self_funded.push(t);
            } else {
                retained_ext.push(t);
            }
        }
        extended_results = retained_ext;
    }

    if ctx.n_slots == 1 {
        compact_results.extend(extended_results);
        compact_results.extend(self_funded);
        compact_results.extend(steady_results);
        let period =
            |t: &CompletedTrajectory| t.steps.iter().filter(|s| s.template_round == 1).count();
        if let Some(shortest) = compact_results
            .iter()
            .filter(|t| t.steps.iter().any(|s| s.template_round >= 2))
            .map(period)
            .min()
        {
            compact_results.retain(|t| period(t) == shortest);
        }
        return prune_pareto_trajectories(compact_results, 8);
    }
    let mut out = prune_pareto_trajectories(compact_results, 7);
    if !self_funded.is_empty() {
        out.extend(prune_pareto_trajectories(self_funded, 5));
    }
    if !extended_results.is_empty() {
        out.extend(prune_pareto_trajectories(extended_results, 7));
    }
    if !steady_results.is_empty() {
        out.extend(prune_pareto_trajectories(steady_results, 4));
    }
    out
}
