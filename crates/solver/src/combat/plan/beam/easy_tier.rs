use crate::combat::operators::{ActionButton, FormId};
use rustc_hash::FxHashMap;

use crate::combat::api::{
    ComboTriggerKind, CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole,
    SectionKind, TierKey,
};
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::operators::{
    BuffTarget, MoveBlock, MoveFlags, MoveList, StateTags, TeamStaticView,
};

use super::burst::run_rollout_burst_beam;
use super::charge_loop::{evaluate_charge_node, evaluate_settled_charge_node};
use super::state::{
    ChargeBeamNode, CompletedTrajectory, EasyTierCtx, RawActionStep, RolloutCtx,
    any_primary_core_ready, available_link_window, controller_final_strike_unlocks_combo,
    find_immediate_precise_followup, impact_states, include_impact_unlocks,
    missing_opening_setup_with_priority, once_policy, prune_pareto_trajectories,
    slot_has_active_non_pool_chain_continuation, squad_opening_setup_priorities,
    squad_participation_counts, step_wasted_link_penalty,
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
            move_scratch: MoveList::default(),
            probe_list: MoveList::default(),
            exec_scratch: MoveList::default(),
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
        if root.step_request(pidx, &step.request(), &mut scratch.exec_scratch) && !root.any_blocked
        {
            step.press_combat_ms = root.world.clock.combat_ms;
            prelude_steps.push(step);
        } else {
            break;
        }
    }
    prelude_steps
}

type CandidateTemplate = (usize, bool, f64, f64, Vec<RawActionStep>);

fn template_sustains_rounds(
    after: &SimStepper<'_>,
    start_prog_idx: usize,
    tmpl: &[RawActionStep],
    extra_rounds: usize,
    moves: &mut MoveList,
) -> bool {
    let mut st = after.clone();
    let mut prog_idx = start_prog_idx;
    for r in 0..extra_rounds {
        for raw in tmpl {
            let mut step_copy = raw.clone();
            step_copy.template_round = (2 + r) as u8;
            let before_cb = st.world.clock.combat_ms;
            let before_sp = st.world.sp_milli;
            let before_consumed = st.world.sp_consumed_total_milli;
            st.describe_slot_moves(usize::from(step_copy.slot_idx), false, moves);
            let is_non_sp_lockout = moves.iter().any(|m| {
                m.action() == step_copy.action
                    && step_copy.form_id.is_none_or(|f| m.form == f)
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
            if !st.step_request(prog_idx, &step_copy.request(), moves) || st.any_blocked {
                return false;
            }
            prog_idx += 1;
            let wait_ms = st.world.clock.combat_ms.saturating_sub(before_cb);
            let spent_sp = st
                .world
                .sp_consumed_total_milli
                .saturating_sub(before_consumed);
            let pre_press_sp = st.world.sp_milli.saturating_add(spent_sp);
            if is_non_sp_lockout
                && wait_ms > 4_000
                && (before_sp >= 150_000 || pre_press_sp >= 150_000)
            {
                return false;
            }
        }
    }
    true
}

fn template_repeats_cleanly(
    after_r1: &SimStepper<'_>,
    start_prog_idx: usize,
    tmpl: &[RawActionStep],
    moves: &mut MoveList,
) -> bool {
    template_sustains_rounds(after_r1, start_prog_idx, tmpl, 1, moves)
}

fn search_one_round_templates<'a>(
    ctx: &EasyTierCtx<'a>,
    root: SimStepper<'a>,
    prelude_len: usize,
    scratch: &mut EasyScratch<'a>,
) -> Vec<CandidateTemplate> {
    let opener_priorities = squad_opening_setup_priorities(ctx.squad);
    let has_any_primary = ctx
        .squad
        .iter()
        .take(ctx.n_slots)
        .any(|s| s.role == ResolvedRole::PrimaryCore);
    let round_opener_slot = missing_opening_setup_with_priority(&root, ctx.squad, |p| p >= 2)
        .and_then(|(si, action, _)| {
            if !has_any_primary {
                return Some(si);
            }
            root.describe_slot_moves(si, false, &mut scratch.move_scratch);
            let elem_matches_primary = scratch
                .move_scratch
                .iter()
                .find(|m| m.action() == action && m.flags.contains(MoveFlags::OPENS_DAMAGE_POOL))
                .and_then(|m| {
                    ctx.squad[si]
                        .kit
                        .describe_move_presentation(
                            &root.world.active_slots()[si].local_state,
                            root.world.make_world_view(si, ctx.squad),
                            m.form,
                        )
                        .elem_hint
                })
                .is_none_or(|eh| {
                    ctx.squad.iter().take(ctx.n_slots).any(|s| {
                        s.role == ResolvedRole::PrimaryCore && s.panel.report.element == eh
                    })
                });
            elem_matches_primary.then_some(si)
        });
    let max_round_ms: u64 = if root.world.sp_milli < 100_000 {
        32_000
    } else {
        23_000
    };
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
        space: Default::default(),
        delta: Default::default(),
    }];

    let mut one_round_templates: Vec<CandidateTemplate> = Vec::new();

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
            let probes = impact_states(&cur_st, &mut scratch.probes);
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
                if child_st.step_request(prog_idx, &raw_step.request(), &mut scratch.exec_scratch)
                    && !child_st.any_blocked
                {
                    let after_cb = child_st.world.clock.combat_ms;
                    raw_step.press_combat_ms = after_cb;
                    let (sc, pb, lc, sig, settled_links, settled_dmg) =
                        evaluate_settled_charge_node(
                            &child_st,
                            &mut scratch.preview,
                            950,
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
                        space: Default::default(),
                        delta: Default::default(),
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
                if depth == 1
                    && let Some(op_si) = round_opener_slot
                    && slot_idx != op_si
                {
                    continue;
                }
                let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
                    &cur_st,
                    slot_idx,
                    &mut scratch.probe_list,
                    ctx.policy_map,
                );
                cur_st.describe_slot_moves(slot_idx, ctx.include_plunge, &mut scratch.move_scratch);
                include_impact_unlocks(
                    slot_idx,
                    ctx.include_plunge,
                    &mut scratch.move_scratch,
                    probes,
                    &mut scratch.probe_list,
                );

                for mv in scratch.move_scratch.iter() {
                    let policy_key = cur_st.form_policy(slot_idx, mv.form).map(|p| p.key);
                    if let Some(pk) = policy_key
                        && ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
                    {
                        continue;
                    }
                    if let Some(key) = once_policy(&cur_st, slot_idx, mv, ctx.policy_map)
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
                            .any(|s| s.slot_idx == slot_idx as u8 && s.action == mv.action())
                    {
                        continue;
                    }
                    let is_pref = policy_key.is_some_and(|pk| {
                        ctx.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer)
                    });
                    let form_opt = mv.form.explicit();
                    if !is_pref
                        && mv.button == ActionButton::Battle
                        && form_opt.is_some()
                        && mv.tags.contains(StateTags::PRESERVE_CHAIN)
                    {
                        // A toggle that undoes the one-time opener breaks the periodic template.
                        if opener_priorities[slot_idx] == Some(1) {
                            continue;
                        }
                    }
                    // Keep priority-2 pool openers strictly 1-per-round; allow non-pool round
                    // openers a 2nd fuel Battle only before their own Combo (for PrimaryCore
                    // multi-stack openers) or after every PrimaryCore slot has already battled in
                    // the round (preventing a SubCore opener from restarting Round 2 early).
                    let all_primaries_battled = (0..ctx.n_slots)
                        .filter(|&i| ctx.squad[i].role == ResolvedRole::PrimaryCore)
                        .all(|i| {
                            node.steps.iter().any(|s| {
                                usize::from(s.slot_idx) == i
                                    && s.action == InstructionActionKind::Battle
                            })
                        });
                    let any_primary_acted = node.steps.iter().any(|s| {
                        ctx.squad[usize::from(s.slot_idx)].role == ResolvedRole::PrimaryCore
                    });
                    let slot_has_timed_battle_variant = scratch.move_scratch.iter().any(|m| {
                        m.button == ActionButton::Battle
                            && m.sp_cost_milli >= 50_000
                            && m.form.explicit().is_some()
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
                    let max_opener_casts = if round_opener_slot == Some(slot_idx)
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
                    };
                    if depth > 1
                        && opener_base_battle == Some(slot_idx as u8)
                        && mv.button == ActionButton::Battle
                        && form_opt.is_none()
                        && opener_base_casts >= max_opener_casts
                    {
                        continue;
                    }

                    let available = match mv.button {
                        ActionButton::Combo => {
                            if has_active_chain_cont && !mv.precise_subwindow_ms.is_some() {
                                continue;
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
                                blk if controller_final_strike_unlocks_combo(
                                    &cur_st, slot_idx, blk,
                                ) =>
                                {
                                    true
                                }
                                _ => false,
                            }
                        }
                        ActionButton::Battle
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
                            true
                        }
                        ActionButton::Context
                            if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) =>
                        {
                            true
                        }
                        _ => false,
                    };
                    if !available {
                        continue;
                    }
                    let mut raw_step = RawActionStep {
                        slot_idx: slot_idx as u8,
                        action: mv.action(),
                        form_id: form_opt,
                        cue: CueConditionKind::OnReady,
                        cue_value: 0,
                        press_combat_ms: cur_st.world.clock.combat_ms,
                        section: SectionKind::ChargeLoop,
                        template_round: 0,
                        once_policy: once_policy(&cur_st, slot_idx, mv, ctx.policy_map),
                        preferred_policy: policy_key.filter(|_| is_pref),
                    };
                    let mut child_st = cur_st.clone();
                    let prog_idx = prelude_len + node.steps.len();
                    if !child_st.step_request(
                        prog_idx,
                        &raw_step.request(),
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
                            950,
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
                        space: Default::default(),
                        delta: Default::default(),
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

        next_layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));
        next_layer.truncate(18);
        if depth >= 1 && (ctx.n_slots <= 1 || depth >= 3) {
            let has_core = ctx
                .squad
                .iter()
                .any(|s| s.role != ResolvedRole::PureSupport);
            let scan_cap = if depth >= 4 { 12 } else { 6 };
            let mut verified_cnt = 0usize;
            for (checked, nd) in next_layer.iter().take(scan_cap).enumerate() {
                if checked >= 6 && verified_cnt >= 3 {
                    break;
                }
                let is_self_repeat = (1..=nd.steps.len() / 2).any(|p| {
                    nd.steps.len().is_multiple_of(p)
                        && nd.steps[p..]
                            .iter()
                            .zip(&nd.steps)
                            .all(|(a, b)| a.same_move(b))
                });
                if !is_self_repeat
                    && nd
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
                    let end_probes = impact_states(&nd.stepper, &mut scratch.probes);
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
                            &mut scratch.exec_scratch,
                        );
                    if checked >= 6 && !repeats_k2 {
                        continue;
                    }
                    if repeats_k2 {
                        verified_cnt += 1;
                    }
                    let adj_score = nd.potential_score - wrap_pen;
                    let elapsed_sec = nd.stepper.world.clock.elapsed_ms as f64 / 1000.0;
                    let rate_score = adj_score / (elapsed_sec + 10.0);
                    one_round_templates.push((
                        depth,
                        repeats_k2,
                        adj_score,
                        rate_score,
                        nd.steps.clone(),
                    ));
                }
            }
        }
        beam = next_layer;
    }

    one_round_templates
}

/// Selects up to 12 compact templates across depths `1..=8` (top 2 cumulative + top 1 rate per
/// depth) and up to 6 extended/Round-2-verified templates across depths `5..=10`.
fn select_diverse_templates(
    one_round_templates: &[CandidateTemplate],
    prefer_k2_verified: bool,
) -> (Vec<Vec<RawActionStep>>, Vec<Vec<RawActionStep>>) {
    let any_has_combo = one_round_templates
        .iter()
        .any(|(_, _, _, _, t)| t.iter().any(|s| s.action == InstructionActionKind::Combo));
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
        if any_has_combo
            && !tmpl
                .iter()
                .any(|s| s.action == InstructionActionKind::Combo)
        {
            return false;
        }
        if !out.iter().any(|u| same_tmpl(u, tmpl)) {
            out.push(tmpl.clone());
            true
        } else {
            false
        }
    };
    for target_d in [6usize, 7, 5, 8, 4, 3, 2, 1] {
        if compact.len() >= 12 {
            break;
        }
        let mut by_total: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, _, _, _, _)| *d == target_d)
            .collect();
        if by_total.is_empty() {
            continue;
        }
        if prefer_k2_verified && target_d >= 4 {
            by_total.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.total_cmp(&a.2)));
        } else {
            by_total.sort_by(|a, b| b.2.total_cmp(&a.2));
        }
        let mut added_total = 0usize;
        for (_, _, _, _, tmpl) in &by_total {
            if push_unique(tmpl, &mut compact) {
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
        if prefer_k2_verified && target_d >= 4 {
            by_rate.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.3.total_cmp(&a.3)));
        } else {
            by_rate.sort_by(|a, b| b.3.total_cmp(&a.3));
        }
        for (_, _, _, _, tmpl) in &by_rate {
            if push_unique(tmpl, &mut compact) {
                break;
            }
        }
    }

    for target_d in [10usize, 9, 11, 12, 8, 7, 6, 5, 4] {
        if extended.len() >= 10 {
            break;
        }
        let mut verified: Vec<_> = one_round_templates
            .iter()
            .filter(|(d, rep, _, _, _)| *d == target_d && *rep)
            .collect();
        if verified.is_empty() {
            continue;
        }
        verified.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (_, _, _, _, tmpl) in &verified {
            if !compact.iter().any(|u| same_tmpl(u, tmpl)) && push_unique(tmpl, &mut extended) {
                break;
            }
        }
        if extended.len() >= 10 {
            break;
        }
        verified.sort_by(|a, b| b.3.total_cmp(&a.3));
        for (_, _, _, _, tmpl) in &verified {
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
    ctx: &EasyTierCtx<'_>,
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
                trial.step_request(offset + k, &action.request(), &mut moves) && !trial.any_blocked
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

fn evaluate_repeating_templates(
    ctx: &EasyTierCtx<'_>,
    prelude_steps: &[RawActionStep],
    uniq_tmpls: &[Vec<RawActionStep>],
) -> Vec<CompletedTrajectory> {
    let full_mask = (1u8 << ctx.n_slots) - 1;
    let max_k: u8 = if ctx.n_slots <= 1 { 12 } else { 5 };
    let max_easy_ms: u64 = if ctx.n_slots <= 1 { 125_000 } else { 86_000 };
    let rollout_ctx = RolloutCtx {
        scenario: ctx.scenario,
        tier: TierKey::Easy,
        beam_width: 8,
        max_burst_steps: 24,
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
    let mut moves = MoveList::default();
    let mut opening = prelude_steps.to_vec();
    for (idx, step) in opening.iter_mut().enumerate() {
        if !start.step_request(idx, &step.request(), &mut moves) || start.any_blocked {
            return Vec::new();
        }
        step.section = SectionKind::Opener;
        step.template_round = 0;
        step.press_combat_ms = start.world.clock.combat_ms;
    }

    let mut subcore_mask = 0u8;
    let mut fuel_ult_mask = 0u8;
    let mut primary_stance_ult = false;
    for (slot_idx, slot) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        if slot.role == ResolvedRole::SubCore || slot.kit.build_profile().can_flex_to_core {
            subcore_mask |= 1u8 << slot_idx;
        }
        start.describe_slot_moves(slot_idx, false, &mut moves);
        if slot.ult_charge_profile.can_accelerate_mid_charge() {
            fuel_ult_mask |= 1u8 << slot_idx;
        }
        if slot.role == ResolvedRole::PrimaryCore
            && moves.iter().any(|m| {
                m.form == FormId::ULTIMATE
                    && (m.tags.contains(StateTags::ENHANCED_BASIC)
                        || slot.ult_charge_profile.has_derived_ult_form)
            })
        {
            primary_stance_ult = true;
        }
    }

    let extra = steady_templates(ctx, &start, uniq_tmpls, opening.len());
    let candidates: Vec<_> = uniq_tmpls.iter().chain(&extra).collect();
    // Templates are independent, but each template's rounds build on its
    // previous state. Merge in template order to keep the beam's tie breaks.
    crate::par_map(&candidates, |&tmpl| {
        let mut results = Vec::new();
        let mut moves = MoveList::default();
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
                let is_non_sp_lockout = moves.iter().any(|m| {
                    m.action() == step_copy.action
                        && step_copy.form_id.is_none_or(|f| m.form == f)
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
                if !st.step_request(acc_steps.len(), &step_copy.request(), &mut moves)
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
            // only if `results` stays empty after trying `k >= 2`).
            if k >= 2 && any_primary_core_ready(&st, ctx.squad, ctx.envelopes) {
                let mut bursts =
                    run_rollout_burst_beam(st.clone(), acc_steps.clone(), &rollout_ctx);
                for b in &mut bursts {
                    let mut cast_mask = 0u8;
                    let mut seen_prim_ult = false;
                    let mut late_sup_ults = 0i32;
                    for s in &b.steps {
                        if s.is_base_ult() {
                            cast_mask |= 1u8 << s.slot_idx;
                            let role = ctx.squad[usize::from(s.slot_idx)].role;
                            if role == ResolvedRole::PrimaryCore {
                                seen_prim_ult = true;
                            } else if seen_prim_ult
                                && !primary_stance_ult
                                && role == ResolvedRole::PureSupport
                                && (fuel_ult_mask & (1u8 << s.slot_idx)) == 0
                            {
                                late_sup_ults += 1;
                            }
                        }
                    }
                    let uncast_sub = (subcore_mask & !cast_mask).count_ones() as i32;
                    if uncast_sub > 0 {
                        b.eval_score *= 0.88_f64.powi(uncast_sub);
                    }
                    let uncast_fuel =
                        (fuel_ult_mask & !subcore_mask & !cast_mask).count_ones() as i32;
                    if uncast_fuel > 0 {
                        b.eval_score *= 0.92_f64.powi(uncast_fuel);
                    }
                    if late_sup_ults > 0 {
                        b.eval_score *= 0.88_f64.powi(late_sup_ults);
                    }
                }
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
        beam_width: 8,
        max_burst_steps: 24,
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
        for (p_idx, raw) in prelude_steps.iter().enumerate() {
            let mut sc = raw.clone();
            sc.section = SectionKind::Opener;
            sc.template_round = 0;
            if st.step_request(p_idx, &sc.request(), &mut scratch.exec_scratch) && !st.any_blocked {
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
                if st.step_request(pidx, &sc.request(), &mut scratch.exec_scratch)
                    && !st.any_blocked
                {
                    sc.press_combat_ms = st.world.clock.combat_ms;
                    acc_steps.push(sc);
                } else {
                    ok = false;
                    break;
                }
            }
        }
        if ok && any_primary_core_ready(&st, ctx.squad, ctx.envelopes) {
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
    ctx: &EasyTierCtx<'a>,
    base_st: &SimStepper<'a>,
    base_prelude: &[RawActionStep],
    scratch: &mut EasyScratch<'a>,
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
        base_st.describe_slot_moves(slot_idx, false, &mut scratch.move_scratch);
        let Some(mv) = scratch.move_scratch.iter().find(|m| {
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
            once_policy: once_policy(base_st, slot_idx, mv, ctx.policy_map),
            preferred_policy: None,
        };
        let mut next_st = base_st.clone();
        if !next_st.step_request(
            base_prelude.len(),
            &step.request(),
            &mut scratch.exec_scratch,
        ) || next_st.any_blocked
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
                ctx.policy_map,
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
    ctx: &EasyTierCtx<'a>,
    base_st: &SimStepper<'a>,
    base_prelude: &[RawActionStep],
    scratch: &mut EasyScratch<'a>,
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
        base_st.describe_slot_moves(slot_idx, false, &mut scratch.move_scratch);
        if let Some(mv) = scratch.move_scratch.iter().find(|m| {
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
                once_policy: once_policy(base_st, slot_idx, mv, ctx.policy_map),
                preferred_policy: None,
            };
            let mut next_st = base_st.clone();
            if next_st.step_request(
                base_prelude.len(),
                &step.request(),
                &mut scratch.exec_scratch,
            ) && !next_st.any_blocked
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
            if next_st.step_request(
                base_prelude.len(),
                &c_step.request(),
                &mut scratch.exec_scratch,
            ) && !next_st.any_blocked
            {
                c_step.press_combat_ms = next_st.world.clock.combat_ms;
                if next_st.step_request(
                    base_prelude.len() + 1,
                    &b_step.request(),
                    &mut scratch.exec_scratch,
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
    let has_high_sp_timed_followup = if ctx.n_slots == 0 {
        false
    } else {
        let tv = TeamStaticView {
            slot0_elem: ctx.squad[0].panel.report.element,
        };
        let mut policies = Vec::new();
        (0..ctx.n_slots).any(|si| {
            policies.clear();
            ctx.squad[si].kit.derived_policies(tv, &mut policies);
            if policies.is_empty() {
                return false;
            }
            with_stance.describe_slot_moves(si, false, &mut scratch.move_scratch);
            scratch.move_scratch.iter().any(|m| {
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
    let primed = ctx
        .squad
        .get(usize::from(ctx.ctrl_slot))
        .is_some_and(|s| s.role != ResolvedRole::PureSupport)
        .then(|| try_primary_stack_primed_prelude(ctx, &with_stance, &prelude_steps, &mut scratch))
        .flatten();
    let one_time_setups =
        try_one_time_buff_or_clean_prelude(ctx, &with_stance, &prelude_steps, &mut scratch);
    let mut evaluate = |start, prelude: &[RawActionStep], prefer_k2: bool| {
        let templates = search_one_round_templates(ctx, start, prelude.len(), &mut scratch);
        let (compact, extended) = select_diverse_templates(&templates, prefer_k2);
        let res_compact = evaluate_repeating_templates(ctx, prelude, &compact);
        let res_extended = if extended.is_empty() {
            Vec::new()
        } else {
            evaluate_repeating_templates(ctx, prelude, &extended)
        };
        if res_compact.is_empty() && res_extended.is_empty() {
            (
                evaluate_single_round_fallback(ctx, prelude, compact, &mut scratch),
                Vec::new(),
            )
        } else {
            (res_compact, res_extended)
        }
    };
    let mut primary_bucket_mask = 0u16;
    for (i, s) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        if s.role == ResolvedRole::PrimaryCore {
            primary_bucket_mask |= 0b11u16 << (i * 2);
        }
    }
    let (mut compact_results, mut extended_results) =
        evaluate(with_stance, &prelude_steps, has_high_sp_timed_followup);
    let mut steady_results = Vec::new();
    if let Some(steady_st) = steady_probe {
        let (c, e) = evaluate(steady_st, &prelude_steps, true);
        if has_high_sp_timed_followup {
            compact_results.extend(c);
            extended_results.extend(e);
        } else {
            steady_results.extend(c);
            steady_results.extend(e);
        }
    }
    if let Some((primed_st, primed_prelude)) = primed {
        let mut primed_steady = primed_st.clone();
        primed_steady.world.sp_milli = primed_steady.world.sp_milli.min(40_000);
        let (c, e) = evaluate(primed_st, &primed_prelude, has_high_sp_timed_followup);
        compact_results.extend(c);
        extended_results.extend(e);
        if ctx.n_slots > 1 {
            let (cs, es) = evaluate(primed_steady, &primed_prelude, true);
            compact_results.extend(cs);
            extended_results.extend(es);
        }
    }
    for (setup_st, setup_prelude) in one_time_setups {
        let mut setup_steady = setup_st.clone();
        setup_steady.world.sp_milli = setup_steady.world.sp_milli.min(40_000);
        let (c0, e0) = evaluate(setup_st, &setup_prelude, has_high_sp_timed_followup);
        compact_results.extend(c0);
        extended_results.extend(e0);
        let (c, e) = evaluate(setup_steady, &setup_prelude, true);
        compact_results.extend(c);
        extended_results.extend(e);
    }
    let fixed_charge = ctx
        .envelopes
        .iter()
        .take(ctx.n_slots)
        .all(|e| (e.max_eff - e.free_0chg_eff).abs() < 1e-4);
    if !prelude_steps.is_empty()
        && (fixed_charge || (compact_results.is_empty() && extended_results.is_empty()))
    {
        let (c, e) = evaluate(root, &[], has_high_sp_timed_followup);
        compact_results.extend(c);
        extended_results.extend(e);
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
