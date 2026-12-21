use rustc_hash::FxHashSet;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, HoldKind,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind,
    TargetInput, TierKey,
};
use crate::combat::engine::scheduler::{ExecutedCueRecord, SimStepper, SimulationResult, execute_program};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{
    AllyWorldSummary, ArtsAnomalyKind, BuffKind, CombatFact, EffectEmitter, FieldKind,
    MoveBlock, MoveDescriptor, MoveList, PhysAnomalyKind, StartView, TargetEntityKind,
    WorldEffect, WorldView,
};

#[derive(Clone, Debug)]
pub struct SynthesizedProgram {
    pub program: Vec<ProgramInstruction>,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
}

#[derive(Clone, Debug, Default)]
struct ProbedMoveEffects {
    sp_cost_milli: i64,
    sp_refund_or_recover_milli: i64,
    direct_mult_sum: f64,
    has_anchor_hit: bool,
    applies_arts_elem: Option<Elem>,
    copies_arts_elem: bool,
    consumes_arts: bool,
    scales_with_high_arts_stacks: bool,
    applies_phys_break: bool,
    consumes_phys_break: bool,
    opens_damage_pool: bool,
    closes_damage_pool: bool,
    opens_water_field: bool,
    opens_arcane_matrix: bool,
    sets_forced_controller_ms: u64,
    plants_crystal: bool,
    shatters_crystal_bonus: bool,
    team_buff_dur_ms: u64,
    team_buff_weight: f64,
    team_buff_matches_dom: bool,
    enemy_debuff_dur_ms: u64,
    enemy_debuff_weight: f64,
    enemy_debuff_matches_dom: bool,
    reduces_slot0_combo_cd: bool,
    arms_controller_fs: bool,
    armed_fs_charges: u8,
    consumes_team_reaction_for_self: bool,
}

#[derive(Clone, Debug, Default)]
struct SlotCapabilityProfile {
    battle: ProbedMoveEffects,
    combo: ProbedMoveEffects,
    ult: ProbedMoveEffects,
    pool_arm_form: Option<&'static str>,
    pool_arm_policy: Option<&'static str>,
    pool_close_form: Option<&'static str>,
    pool_close_policy: Option<&'static str>,
    stance_cancel_form: Option<&'static str>,
    stance_cancel_policy: Option<&'static str>,
    stance_cancel_reopen_after: bool,
    post_ult_policy: Option<&'static str>,
    combo_triggers_on_consume_or_anomaly: bool,
    consumes_arts_on_fs: bool,
}

#[derive(Clone, Copy, Debug)]
struct SquadSynergyMask {
    reaction_elem: Elem,
    uses_phys_break: bool,
    primary_combo_scales_with_arts: bool,
    squad_wants_cross_spell: bool,
    has_off_elem_battle_primer: bool,
}

fn dummy_probe_view(
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    dom_elem: Elem,
    slot0_elem: Elem,
    inflict_elem: Option<Elem>,
    inflict_stacks: u8,
    break_stacks: u8,
    has_crystal: bool,
) -> WorldView<'_> {
    let s = &squad[slot_idx];
    WorldView {
        my_slot: slot_idx as u8,
        controller_slot: slot_idx as u8,
        slot0_elem,
        elapsed_ms: 1000,
        combat_ms: 1000,
        sp_milli: 300_000,
        my_energy_milli: s.panel.ult_cost_milli,
        my_ult_cost_milli: s.panel.ult_cost_milli,
        my_combo_cd_remain_ms: 0,
        my_ult_cd_remain_ms: 0,
        my_actor_busy_remain_ms: 0,
        runtime_wisd: s.panel.report.wisd_val,
        runtime_will: s.panel.report.will_val,
        runtime_crit_rate: s.panel.report.crit_rate,
        runtime_arts_intensity: s.panel.arts_intensity_f64,
        target_inflict_elem: inflict_elem,
        target_inflict_stacks: inflict_stacks,
        target_last_arts_elem: inflict_elem.or(Some(dom_elem)),
        target_break_stacks: break_stacks,
        target_staggered: false,
        target_burning: dom_elem == Elem::Fire && inflict_stacks >= 2,
        target_conduct_level: if dom_elem == Elem::Pulse && inflict_stacks >= 1 {
            2
        } else {
            0
        },
        target_frozen: dom_elem == Elem::Cryst && inflict_stacks >= 3,
        target_corrupt: dom_elem == Elem::Natural && inflict_stacks >= 2,
        target_fracture: break_stacks >= 2,
        target_immobilized: false,
        target_slowed: false,
        target_has_phys_vuln: break_stacks >= 2 || has_crystal,
        target_entities_mask: if has_crystal {
            TargetEntityKind::OriginiumCrystal.bit()
        } else {
            0
        },
        active_fields_mask: 0,
        allies: [AllyWorldSummary::default(); 4],
        target_has_damage_pool_owned_by_me: false,
        target_damage_pool_remain_ms: 0,
        active_combo_prompt: Some(crate::combat::operators::ComboPromptSummary {
            consumed_stacks: inflict_stacks.max(1),
            elem: inflict_elem.or(Some(dom_elem)),
            remain_combat_ms: 3500,
        }),
        _marker: std::marker::PhantomData,
    }
}

fn summarize_effects(
    effects: &[WorldEffect],
    dom_elem: Elem,
    reaction_elem: Elem,
    out: &mut ProbedMoveEffects,
) {
    for fx in effects {
        match fx {
            WorldEffect::DealHit(h) => {
                out.direct_mult_sum += h.mult;
                if h.is_anchor_payoff {
                    out.has_anchor_hit = true;
                }
            }
            WorldEffect::RefundCastSp { sp_milli } | WorldEffect::RecoverSkillSp { sp_milli } => {
                out.sp_refund_or_recover_milli += *sp_milli;
            }
            WorldEffect::ApplyArtsInfliction { elem, .. } => {
                out.applies_arts_elem = Some(*elem);
            }
            WorldEffect::ConsumeArtsInfliction { .. }
            | WorldEffect::ConsumeArtsInflictionStacks { .. }
            | WorldEffect::ConsumeArtsAnomalies { .. } => {
                out.consumes_arts = true;
            }
            WorldEffect::TriggerForcedArtsAnomaly { kind, .. } => match kind {
                ArtsAnomalyKind::Corrupt => {
                    out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(12_000);
                    out.enemy_debuff_weight += 0.14;
                    out.enemy_debuff_matches_dom = true;
                }
                ArtsAnomalyKind::Burning if reaction_elem == Elem::Fire => {
                    out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(10_000);
                    out.enemy_debuff_weight += 0.14;
                    out.enemy_debuff_matches_dom = true;
                }
                ArtsAnomalyKind::Conduct if reaction_elem.is_spell() => {
                    out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(10_000);
                    out.enemy_debuff_weight += 0.14;
                    out.enemy_debuff_matches_dom = true;
                }
                ArtsAnomalyKind::Frozen => {
                    out.consumes_arts = true;
                }
                _ => {}
            },
            WorldEffect::ApplyPhysAnomaly { kind, .. } => match kind {
                PhysAnomalyKind::Break => out.applies_phys_break = true,
                PhysAnomalyKind::Crush => out.consumes_phys_break = true,
                PhysAnomalyKind::Fracture => {
                    out.consumes_phys_break = true;
                    if dom_elem == Elem::Physical {
                        out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(15_000);
                        out.enemy_debuff_weight += 0.16;
                        out.enemy_debuff_matches_dom = true;
                    }
                }
            },
            WorldEffect::AddBreakStacksDirectly { count } => {
                if *count > 0 {
                    out.applies_phys_break = true;
                }
            }
            WorldEffect::OpenDamageRecordingPool { dur_combat_ms, rate, .. } => {
                out.opens_damage_pool = true;
                out.team_buff_dur_ms = out.team_buff_dur_ms.max(*dur_combat_ms);
                out.team_buff_weight += *rate * 1.5;
                out.team_buff_matches_dom = true;
            }
            WorldEffect::CloseDamageRecordingPool { .. } => {
                out.closes_damage_pool = true;
            }
            WorldEffect::OpenField { kind, dur_combat_ms, .. } => match kind {
                FieldKind::PlungeWaterGraphic => {
                    out.opens_water_field = true;
                    out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(*dur_combat_ms);
                }
                FieldKind::ArcaneMatrix => {
                    out.opens_arcane_matrix = true;
                    out.team_buff_dur_ms = out.team_buff_dur_ms.max(*dur_combat_ms);
                }
            },
            WorldEffect::SetForcedController { until_combat_ms } => {
                out.sets_forced_controller_ms =
                    out.sets_forced_controller_ms.max(until_combat_ms.saturating_sub(1000));
            }
            WorldEffect::SetTargetEntity {
                kind: TargetEntityKind::OriginiumCrystal,
                active: true,
            } => {
                out.plants_crystal = true;
            }
            WorldEffect::ReduceSlotComboCd { target_slot: 0, .. } => {
                out.reduces_slot0_combo_cd = true;
            }
            WorldEffect::ApplyBuff(req) => {
                let matches_dom =
                    req.elem_filter.matches(dom_elem) || req.elem_filter.matches(reaction_elem);
                match req.kind {
                    BuffKind::TeamAtk
                    | BuffKind::TeamAtkStack
                    | BuffKind::TeamOthersAtk
                    | BuffKind::TeamDmg
                    | BuffKind::TeamOthersDmg
                    | BuffKind::TeamOthersDmgStack
                    | BuffKind::TeamAmp => {
                        out.team_buff_dur_ms = out.team_buff_dur_ms.max(req.dur_combat_ms);
                        if matches_dom {
                            out.team_buff_matches_dom = true;
                            let w = if req.kind == BuffKind::TeamAmp {
                                req.value * 1.4
                            } else {
                                req.value
                            };
                            out.team_buff_weight += w;
                        }
                    }
                    BuffKind::EnemyVuln | BuffKind::EnemyResShred | BuffKind::TargetConductOmni => {
                        out.enemy_debuff_dur_ms = out.enemy_debuff_dur_ms.max(req.dur_combat_ms);
                        if matches_dom || req.kind == BuffKind::TargetConductOmni {
                            out.enemy_debuff_matches_dom = true;
                            let w = if req.kind == BuffKind::EnemyResShred {
                                req.value / 100.0
                            } else {
                                req.value.max(0.12)
                            };
                            out.enemy_debuff_weight += w;
                        }
                    }
                    _ => {}
                }
            }
            WorldEffect::ApplyAllAlliesSelfArts { dur_combat_ms, value, .. } => {
                out.team_buff_dur_ms = out.team_buff_dur_ms.max(*dur_combat_ms);
                if dom_elem.is_spell() || reaction_elem.is_spell() {
                    out.team_buff_matches_dom = true;
                    out.team_buff_weight += (*value / 250.0).min(0.25);
                }
            }
            _ => {}
        }
    }
}

fn probe_move_descriptor(
    s: &SquadSlotStatic,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    mv: &MoveDescriptor,
    dom_elem: Elem,
    reaction_elem: Elem,
    slot0_elem: Elem,
    inflict_elem: Option<Elem>,
    inflict_stacks: u8,
    break_stacks: u8,
    has_crystal: bool,
) -> (ProbedMoveEffects, crate::combat::operators::LocalStateEnum) {
    let mut state = s.kit.initial_state(StartView {
        hot_start: true,
        slot: s.slot,
    });
    let view = dummy_probe_view(
        slot_idx,
        squad,
        reaction_elem,
        slot0_elem,
        inflict_elem,
        inflict_stacks,
        break_stacks,
        has_crystal,
    );
    let mut fx_buf = Vec::new();
    for (_, cue) in mv.cues.iter() {
        let mut em = EffectEmitter::new(&mut fx_buf);
        s.kit.resolve_cue(&mut state, cue, view, &mut em);
    }
    let mut summary = ProbedMoveEffects {
        sp_cost_milli: mv.sp_cost_milli,
        consumes_team_reaction_for_self: mv.consumes_team_reaction_for_self,
        ..ProbedMoveEffects::default()
    };
    summarize_effects(&fx_buf, dom_elem, reaction_elem, &mut summary);
    (summary, state)
}

fn analyze_squad_capabilities(
    squad: &[SquadSlotStatic],
) -> (SquadSynergyMask, Vec<SlotCapabilityProfile>) {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let primary_idx = squad
        .iter()
        .position(|s| s.role == ResolvedRole::PrimaryCore)
        .unwrap_or(0);
    let dom_elem = squad
        .get(primary_idx)
        .map(|s| s.panel.report.element)
        .unwrap_or(slot0_elem);

    // Derive hybrid elemental & physical synergy directly from PrimaryCore's OperatorKit effects
    let mut found_spell = if dom_elem.is_spell() {
        Some(dom_elem)
    } else {
        None
    };
    let mut uses_phys_break = dom_elem == Elem::Physical;
    if let Some(ps) = squad.get(primary_idx) {
        let p_init = ps.kit.initial_state(StartView {
            hot_start: true,
            slot: ps.slot,
        });
        let p_view = dummy_probe_view(
            primary_idx,
            squad,
            dom_elem,
            slot0_elem,
            Some(Elem::Fire),
            3,
            3,
            false,
        );
        let mut p_moves = MoveList {
            items: Vec::with_capacity(8),
        };
        ps.kit.describe_moves(&p_init, p_view, &mut p_moves);
        let mut p_fx = Vec::new();
        for mv in p_moves.items.iter() {
            let mut st_tmp = p_init.clone();
            for (_, cue) in mv.cues.iter() {
                let mut em = EffectEmitter::new(&mut p_fx);
                ps.kit.resolve_cue(&mut st_tmp, cue, p_view, &mut em);
            }
        }
        for fx in &p_fx {
            match fx {
                WorldEffect::ApplyArtsInfliction { elem, .. } if elem.is_spell() => {
                    if found_spell.is_none() {
                        found_spell = Some(*elem);
                    }
                }
                WorldEffect::DealHit(h) if h.elem.is_spell() => {
                    if found_spell.is_none() {
                        found_spell = Some(h.elem);
                    }
                }
                WorldEffect::ApplyPhysAnomaly { .. } | WorldEffect::AddBreakStacksDirectly { .. } => {
                    uses_phys_break = true;
                }
                _ => {}
            }
        }
    }
    let reaction_elem = found_spell.unwrap_or(dom_elem);
    let alt_spell = if reaction_elem == Elem::Fire {
        Elem::Cryst
    } else {
        Elem::Fire
    };

    let mut profiles = Vec::with_capacity(squad.len());
    let mut move_list = MoveList {
        items: Vec::with_capacity(8),
    };

    for (idx, s) in squad.iter().enumerate() {
        let mut prof = SlotCapabilityProfile::default();
        let init_state = s.kit.initial_state(StartView {
            hot_start: true,
            slot: s.slot,
        });
        let base_view = dummy_probe_view(
            idx,
            squad,
            reaction_elem,
            slot0_elem,
            if reaction_elem.is_spell() {
                Some(reaction_elem)
            } else {
                Some(Elem::Fire)
            },
            3,
            3,
            false,
        );
        move_list.items.clear();
        s.kit.describe_moves(&init_state, base_view, &mut move_list);

        // Inspect baseline 2x FinalStrikeImpact without Battle arming
        let (mut base_fs_fx1, mut base_fs_fx2) = (Vec::new(), Vec::new());
        {
            let mut st_clean = init_state.clone();
            {
                let mut em = EffectEmitter::new(&mut base_fs_fx1);
                s.kit.on_fact(
                    &mut st_clean,
                    &CombatFact::FinalStrikeImpact {
                        controller_slot: idx as u8,
                        target_was_clean: false,
                    },
                    base_view,
                    &mut em,
                );
            }
            {
                let mut em = EffectEmitter::new(&mut base_fs_fx2);
                s.kit.on_fact(
                    &mut st_clean,
                    &CombatFact::FinalStrikeImpact {
                        controller_slot: idx as u8,
                        target_was_clean: false,
                    },
                    base_view,
                    &mut em,
                );
            }
        }
        prof.consumes_arts_on_fs = base_fs_fx1.iter().any(|fx| {
            matches!(
                fx,
                WorldEffect::ConsumeArtsInfliction { .. }
                    | WorldEffect::ConsumeArtsInflictionStacks { .. }
            )
        });

        // Primary Battle move
        if let Some(bm) = move_list
            .items
            .iter()
            .find(|m| m.action == InstructionActionKind::Battle && m.derived_policy_key.is_none())
            .or_else(|| {
                move_list
                    .items
                    .iter()
                    .find(|m| m.action == InstructionActionKind::Battle)
            })
            .copied()
        {
            let (mut b_eff, post_b_state) = probe_move_descriptor(
                s,
                idx,
                squad,
                &bm,
                dom_elem,
                reaction_elem,
                slot0_elem,
                if reaction_elem.is_spell() {
                    Some(reaction_elem)
                } else {
                    None
                },
                4,
                3,
                false,
            );
            let (b_zero, _) = probe_move_descriptor(
                s,
                idx,
                squad,
                &bm,
                dom_elem,
                reaction_elem,
                slot0_elem,
                None,
                0,
                0,
                false,
            );
            if b_eff.consumes_arts && b_eff.direct_mult_sum > b_zero.direct_mult_sum + 1.0 {
                b_eff.scales_with_high_arts_stacks = true;
            }
            if b_zero.applies_arts_elem.is_some() && b_eff.applies_arts_elem.is_none() {
                b_eff.applies_arts_elem = b_zero.applies_arts_elem;
            }
            if b_zero.enemy_debuff_matches_dom && !b_eff.enemy_debuff_matches_dom {
                b_eff.enemy_debuff_matches_dom = true;
                b_eff.enemy_debuff_dur_ms = b_eff.enemy_debuff_dur_ms.max(b_zero.enemy_debuff_dur_ms);
                b_eff.enemy_debuff_weight = b_eff.enemy_debuff_weight.max(b_zero.enemy_debuff_weight);
            }

            // Check if Battle arms controller's next 1..2 Final Strikes (e.g. 别礼 武装灌注 1FS, 赛希 晶球 2FS!)
            let (mut post_fs_fx1, mut post_fs_fx2) = (Vec::new(), Vec::new());
            {
                let mut st_armed = post_b_state.clone();
                {
                    let mut em = EffectEmitter::new(&mut post_fs_fx1);
                    s.kit.on_fact(
                        &mut st_armed,
                        &CombatFact::FinalStrikeImpact {
                            controller_slot: idx as u8,
                            target_was_clean: false,
                        },
                        base_view,
                        &mut em,
                    );
                }
                {
                    let mut em = EffectEmitter::new(&mut post_fs_fx2);
                    s.kit.on_fact(
                        &mut st_armed,
                        &CombatFact::FinalStrikeImpact {
                            controller_slot: idx as u8,
                            target_was_clean: false,
                        },
                        base_view,
                        &mut em,
                    );
                }
            }
            let fs1_extra = post_fs_fx1.len() > base_fs_fx1.len();
            let fs2_extra = post_fs_fx2.len() > base_fs_fx2.len();
            if fs1_extra || fs2_extra {
                b_eff.arms_controller_fs = true;
                b_eff.armed_fs_charges = if fs2_extra { 2 } else { 1 };
                if fs1_extra {
                    summarize_effects(&post_fs_fx1, dom_elem, reaction_elem, &mut b_eff);
                }
                if fs2_extra {
                    summarize_effects(&post_fs_fx2, dom_elem, reaction_elem, &mut b_eff);
                }
            }

            // Inspect post-Battle derived forms (e.g. 祀 起墨 -> 收笔, 梨诺 姿态中止, 弭弗 追形/开天)
            let mut derived_list = MoveList {
                items: Vec::with_capacity(8),
            };
            let mut pool_view = base_view;
            pool_view.target_has_damage_pool_owned_by_me = b_eff.opens_damage_pool;
            pool_view.target_damage_pool_remain_ms = 18_000;
            s.kit
                .describe_moves(&post_b_state, pool_view, &mut derived_list);
            for dm in derived_list.items.iter().copied() {
                if dm.action != InstructionActionKind::Battle || dm.form_id == bm.form_id {
                    continue;
                }
                let mut st2 = post_b_state.clone();
                let mut fx2 = Vec::new();
                for (_, cue) in dm.cues.iter() {
                    let mut em = EffectEmitter::new(&mut fx2);
                    s.kit.resolve_cue(&mut st2, cue, pool_view, &mut em);
                }
                let mut dm_eff = ProbedMoveEffects::default();
                summarize_effects(&fx2, dom_elem, reaction_elem, &mut dm_eff);
                if dm.form_id.ends_with("_cancel") {
                    prof.stance_cancel_form = Some(dm.form_id);
                    prof.stance_cancel_policy = dm.derived_policy_key;
                    prof.stance_cancel_reopen_after = dm_eff.team_buff_weight == 0.0
                        && !dm_eff.applies_phys_break
                        && dm_eff.applies_arts_elem.is_none();
                } else if dm_eff.closes_damage_pool {
                    prof.pool_close_form = Some(dm.form_id);
                    prof.pool_close_policy = dm.derived_policy_key;
                } else if b_eff.opens_damage_pool && dm.derived_policy_key.is_some() && dm.block.is_none()
                {
                    prof.pool_arm_form = Some(dm.form_id);
                    prof.pool_arm_policy = dm.derived_policy_key;
                    let mut list3 = MoveList {
                        items: Vec::with_capacity(8),
                    };
                    s.kit.describe_moves(&st2, pool_view, &mut list3);
                    for dm3 in list3.items.iter().copied() {
                        if dm3.action == InstructionActionKind::Battle && dm3.block.is_none() {
                            let mut st3 = st2.clone();
                            let mut fx3 = Vec::new();
                            for (_, cue) in dm3.cues.iter() {
                                let mut em = EffectEmitter::new(&mut fx3);
                                s.kit.resolve_cue(&mut st3, cue, pool_view, &mut em);
                            }
                            let mut dm3_eff = ProbedMoveEffects::default();
                            summarize_effects(&fx3, dom_elem, reaction_elem, &mut dm3_eff);
                            if dm3_eff.closes_damage_pool {
                                prof.pool_close_form = Some(dm3.form_id);
                                prof.pool_close_policy = dm3.derived_policy_key;
                            }
                        }
                    }
                }
            }

            prof.battle = b_eff;
        }

        // Combo move
        if let Some(cm) = move_list
            .items
            .iter()
            .find(|m| m.action == InstructionActionKind::Combo && m.derived_policy_key.is_none())
            .or_else(|| {
                move_list
                    .items
                    .iter()
                    .find(|m| m.action == InstructionActionKind::Combo)
            })
            .copied()
        {
            let (mut c_eff, _) = probe_move_descriptor(
                s,
                idx,
                squad,
                &cm,
                dom_elem,
                reaction_elem,
                slot0_elem,
                Some(if reaction_elem.is_spell() {
                    reaction_elem
                } else {
                    Elem::Fire
                }),
                4,
                3,
                false,
            );
            let (c_alt, _) = probe_move_descriptor(
                s,
                idx,
                squad,
                &cm,
                dom_elem,
                reaction_elem,
                slot0_elem,
                Some(alt_spell),
                2,
                2,
                false,
            );
            if c_eff.applies_arts_elem.is_some()
                && c_alt.applies_arts_elem.is_some()
                && c_eff.applies_arts_elem != c_alt.applies_arts_elem
            {
                c_eff.copies_arts_elem = true;
            }
            if c_eff.consumes_arts && c_eff.direct_mult_sum > c_alt.direct_mult_sum + 1.5 {
                c_eff.scales_with_high_arts_stacks = true;
            }
            prof.combo = c_eff;

            // Probe whether this operator's Combo opportunity opens on `ArtsInflictionConsumed` / `ArtsAnomalyApplied`
            // (including while their persistent stance Battle is active, e.g. 梨诺 演唱 or 祀)!
            let mut probe_st = init_state.clone();
            if let Some(bm) = move_list
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::Battle && m.derived_policy_key.is_none())
            {
                let mut dummy_fx = Vec::new();
                for (_, cue) in bm.cues.iter() {
                    let mut em = EffectEmitter::new(&mut dummy_fx);
                    s.kit.resolve_cue(&mut probe_st, cue, base_view, &mut em);
                }
            }
            let mut fact_fx = Vec::new();
            {
                let mut st_c = probe_st.clone();
                let mut em = EffectEmitter::new(&mut fact_fx);
                s.kit.on_fact(
                    &mut st_c,
                    &CombatFact::ArtsInflictionConsumed {
                        source_slot: idx as u8,
                        elem: if reaction_elem.is_spell() {
                            reaction_elem
                        } else {
                            Elem::Cryst
                        },
                        consumed_stacks: 2,
                    },
                    base_view,
                    &mut em,
                );
            }
            {
                let mut st_a = probe_st;
                let mut em = EffectEmitter::new(&mut fact_fx);
                s.kit.on_fact(
                    &mut st_a,
                    &CombatFact::ArtsAnomalyApplied {
                        source_slot: idx as u8,
                        kind: ArtsAnomalyKind::Corrupt,
                        levels: 1,
                    },
                    base_view,
                    &mut em,
                );
            }
            prof.combo_triggers_on_consume_or_anomaly = fact_fx
                .iter()
                .any(|fx| matches!(fx, WorldEffect::OpenComboOpportunity { .. }));
        }

        // Ultimate move
        if let Some(um) = move_list
            .items
            .iter()
            .find(|m| m.action == InstructionActionKind::Ultimate)
            .copied()
        {
            let (mut u_eff, post_u_state) = probe_move_descriptor(
                s,
                idx,
                squad,
                &um,
                dom_elem,
                reaction_elem,
                slot0_elem,
                if reaction_elem.is_spell() {
                    Some(reaction_elem)
                } else {
                    None
                },
                4,
                4,
                false,
            );
            let mut post_u_moves = MoveList {
                items: Vec::with_capacity(8),
            };
            s.kit
                .describe_moves(&post_u_state, base_view, &mut post_u_moves);
            for pum in post_u_moves.items.iter().copied() {
                if pum.derived_policy_key.is_some()
                    && pum.block.is_none()
                    && prof.stance_cancel_form != Some(pum.form_id)
                {
                    prof.post_ult_policy = pum.derived_policy_key;
                }
            }
            let (u_cryst, _) = probe_move_descriptor(
                s,
                idx,
                squad,
                &um,
                dom_elem,
                reaction_elem,
                slot0_elem,
                None,
                0,
                4,
                true,
            );
            if u_cryst.direct_mult_sum > u_eff.direct_mult_sum + 1.0 {
                u_eff.shatters_crystal_bonus = true;
                u_eff.direct_mult_sum = u_cryst.direct_mult_sum;
            }
            // Probe post-Ultimate armed charges triggered by ally Physical Anomalies (isolating `post_u_state` vs `init_state`)
            if post_u_state != init_state {
                let ally_fact = CombatFact::PhysAnomalyApplied {
                    source_slot: (idx as u8) ^ 1,
                    kind: PhysAnomalyKind::Break,
                    new_break_stacks: 2,
                    consumed_break_stacks: 0,
                    applied_cc: false,
                };
                let mut st_base = init_state.clone();
                let mut st_armed = post_u_state.clone();
                let mut base_fx = Vec::new();
                let mut armed_fx = Vec::new();
                for _ in 0..5 {
                    {
                        let mut em = EffectEmitter::new(&mut base_fx);
                        s.kit.on_fact(&mut st_base, &ally_fact, base_view, &mut em);
                    }
                    {
                        let mut em = EffectEmitter::new(&mut armed_fx);
                        s.kit.on_fact(&mut st_armed, &ally_fact, base_view, &mut em);
                    }
                }
                if armed_fx.len() > base_fx.len() {
                    let mut base_delta = ProbedMoveEffects::default();
                    let mut armed_delta = ProbedMoveEffects::default();
                    summarize_effects(&base_fx, dom_elem, reaction_elem, &mut base_delta);
                    summarize_effects(&armed_fx, dom_elem, reaction_elem, &mut armed_delta);
                    u_eff.direct_mult_sum +=
                        (armed_delta.direct_mult_sum - base_delta.direct_mult_sum).max(0.0);
                    u_eff.sp_refund_or_recover_milli += (armed_delta.sp_refund_or_recover_milli
                        - base_delta.sp_refund_or_recover_milli)
                        .max(0);
                    if armed_delta.team_buff_matches_dom && !base_delta.team_buff_matches_dom {
                        u_eff.team_buff_matches_dom = true;
                        u_eff.team_buff_dur_ms =
                            u_eff.team_buff_dur_ms.max(armed_delta.team_buff_dur_ms);
                        u_eff.team_buff_weight += armed_delta.team_buff_weight;
                    }
                }
            }
            prof.ult = u_eff;
        }

        profiles.push(prof);
    }

    let primary_combo_scales_with_arts = profiles
        .get(primary_idx)
        .is_some_and(|p| p.combo.scales_with_high_arts_stacks);
    let has_direct_reaction_applier = profiles.iter().enumerate().any(|(i, p)| {
        p.battle.applies_arts_elem == Some(reaction_elem)
            && !(squad[i].role == ResolvedRole::PureSupport
                && p.battle.consumes_team_reaction_for_self)
    });
    let has_native_arts_consumer = profiles.iter().enumerate().any(|(i, p)| {
        (p.battle.consumes_arts || p.combo.consumes_arts)
            && !(squad[i].role == ResolvedRole::PureSupport
                && (p.battle.consumes_team_reaction_for_self
                    || (p.combo.copies_arts_elem && p.battle.sp_cost_milli >= 90_000)))
    });
    let consume_combo_waiters = profiles
        .iter()
        .filter(|p| p.combo_triggers_on_consume_or_anomaly)
        .count();
    let squad_wants_cross_spell = reaction_elem.is_spell()
        && (!has_direct_reaction_applier
            || (!has_native_arts_consumer && consume_combo_waiters >= 2)
            || (reaction_elem == Elem::Natural
                && squad.iter().any(|s| {
                    s.panel.report.element.is_spell() && s.panel.report.element != Elem::Natural
                })));
    let has_off_elem_battle_primer = reaction_elem.is_spell()
        && profiles.iter().enumerate().any(|(i, p)| {
            squad[i].role != ResolvedRole::PrimaryCore
                && !p.battle.consumes_team_reaction_for_self
                && p.battle
                    .applies_arts_elem
                    .is_some_and(|e| e.is_spell() && e != reaction_elem)
        });

    (
        SquadSynergyMask {
            reaction_elem,
            uses_phys_break,
            primary_combo_scales_with_arts,
            squad_wants_cross_spell,
            has_off_elem_battle_primer,
        },
        profiles,
    )
}

fn policy_mode_for(
    policies: &[DerivedPolicyEntry],
    key: Option<&str>,
) -> DerivedMovePolicyMode {
    let Some(k) = key else {
        return DerivedMovePolicyMode::Auto;
    };
    policies
        .iter()
        .find(|p| p.key == k)
        .map(|p| p.mode)
        .unwrap_or(DerivedMovePolicyMode::Auto)
}

fn make_inst(
    seq_id: &mut u32,
    s: &SquadSlotStatic,
    action: InstructionActionKind,
    form_id: Option<&str>,
    cue: CueConditionKind,
    cue_value: u8,
    section: SectionKind,
    loop_round: u8,
) -> ProgramInstruction {
    *seq_id += 1;
    ProgramInstruction {
        id: format!("step_{seq_id}"),
        slot: s.slot,
        operator_id: s.operator_id.clone(),
        operator_name: s.operator_name.clone(),
        action,
        form_id: form_id.map(String::from),
        cue,
        cue_value,
        hold_kind: None,
        hold_ms: None,
        section,
        loop_round,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChargeRoundStyle {
    SynergyBalanced,
    CompactPreBurstTail,
    Round1ChainLean,
    BatteryFast,
    SimpleLowPress,
}

fn slot_wants_ult_in_burst(
    idx: usize,
    s: &SquadSlotStatic,
    prof: &SlotCapabilityProfile,
    policies: &[DerivedPolicyEntry],
    include_all_sub_ults: bool,
) -> bool {
    if s.role == ResolvedRole::PrimaryCore {
        return true;
    }
    if matches!(
        policy_mode_for(policies, prof.post_ult_policy),
        DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
    ) {
        return true;
    }
    let u = &prof.ult;
    let has_team_synergy = (u.team_buff_matches_dom && u.team_buff_weight >= 0.08)
        || (u.enemy_debuff_matches_dom && u.enemy_debuff_weight >= 0.08)
        || u.opens_water_field
        || u.opens_arcane_matrix
        || u.reduces_slot0_combo_cd
        || u.sp_refund_or_recover_milli >= 20_000;
    if has_team_synergy {
        return true;
    }
    if include_all_sub_ults
        && ((s.role == ResolvedRole::SubCore && u.direct_mult_sum >= 5.5)
            || (u.direct_mult_sum >= 6.5 && s.panel.ult_cost_milli <= 90_000))
    {
        return true;
    }
    let _ = idx;
    false
}

fn is_productive_battle_in_charge(
    idx: usize,
    s: &SquadSlotStatic,
    prof: &SlotCapabilityProfile,
    synergy: SquadSynergyMask,
    style: ChargeRoundStyle,
) -> bool {
    let b = &prof.battle;
    if b.opens_damage_pool {
        return true;
    }
    if s.role == ResolvedRole::PrimaryCore {
        return true;
    }
    if s.role == ResolvedRole::PureSupport {
        if b.consumes_team_reaction_for_self || b.consumes_phys_break {
            return false;
        }
        if b.consumes_arts {
            if synergy.squad_wants_cross_spell && b.applies_arts_elem != Some(synergy.reaction_elem)
            {
                return style != ChargeRoundStyle::SimpleLowPress;
            }
            return b.sp_refund_or_recover_milli >= 15_000
                && !synergy.primary_combo_scales_with_arts
                && synergy.reaction_elem == Elem::Cryst;
        }
        // Net SP batteries (e.g. 秋栗)
        if b.sp_refund_or_recover_milli >= 25_000 {
            return true;
        }
        // Skip PureSupport 100-SP battle if this operator already copies infliction for 0 SP via Combo,
        // unless the squad needs cross-element spell consumption to wake up ally Combos!
        if prof.combo.copies_arts_elem && b.sp_cost_milli >= 90_000 {
            return synergy.squad_wants_cross_spell && style != ChargeRoundStyle::SimpleLowPress;
        }
        // Multi-FS crystal armers (e.g. 赛希 2-charge 晶球) in Standard / Limit
        if b.arms_controller_fs && b.team_buff_matches_dom {
            return style != ChargeRoundStyle::SimpleLowPress;
        }
        if let Some(applied) = b.applies_arts_elem {
            if synergy.squad_wants_cross_spell
                && !synergy.primary_combo_scales_with_arts
                && synergy.has_off_elem_battle_primer
                && applied == synergy.reaction_elem
            {
                // Same-element PureSupport 100-SP Battle must not steal cross-element primers from PrimaryCore!
                return false;
            }
            return applied == synergy.reaction_elem
                || (synergy.squad_wants_cross_spell && applied.is_spell());
        }
        if b.applies_phys_break && synergy.uses_phys_break {
            return true;
        }
        // Long-duration enemy debuff / team amp PureSupport openers (e.g. 安塔尔 20s 聚焦)
        if style != ChargeRoundStyle::SimpleLowPress
            && ((b.enemy_debuff_matches_dom && b.enemy_debuff_weight >= 0.08 && b.enemy_debuff_dur_ms >= 15_000)
                || (b.team_buff_matches_dom
                    && b.team_buff_weight >= 0.08
                    && b.team_buff_dur_ms >= 15_000
                    && b.team_buff_dur_ms < 40_000))
        {
            return true;
        }
        return false;
    }

    // SubCore
    if style == ChargeRoundStyle::BatteryFast
        && b.sp_cost_milli - b.sp_refund_or_recover_milli >= 95_000
        && b.applies_arts_elem.is_some_and(|e| e != synergy.reaction_elem)
        && !synergy.squad_wants_cross_spell
    {
        return false;
    }
    let _ = idx;
    true
}

#[allow(clippy::too_many_arguments)]
fn drain_ready_zero_sp_moves(
    stepper: &mut SimStepper<'_>,
    squad: &[SquadSlotStatic],
    profiles: &[SlotCapabilityProfile],
    synergy: SquadSynergyMask,
    style: ChargeRoundStyle,
    hold_high_stack_combo: bool,
    more_battles_in_round: bool,
    wait_fs_for_first: &mut u8,
    policies: &[DerivedPolicyEntry],
    section: SectionKind,
    loop_round: u8,
    seq_id: &mut u32,
    prog_out: &mut Vec<ProgramInstruction>,
    dummy_records: &mut Vec<ExecutedCueRecord>,
    move_scratch: &mut MoveList,
) {
    let dom_elem = synergy.reaction_elem;
    for _ in 0..8 {
        stepper.flush_now();
        let now = stepper.world.clock.combat_ms;
        let cur_stacks = stepper.world.target.inflict_stacks;
        let cur_elem = stepper.world.target.inflict_elem;

        // First check if a stack-building 0-SP Combo is ready while another high-stack consumer Combo is waiting at <4 stacks
        let mut best_pick: Option<(i32, usize, InstructionActionKind, Option<&'static str>)> = None;

        for (idx, s) in squad.iter().enumerate() {
            stepper.describe_slot_moves(idx, false, move_scratch);
            for mv in move_scratch.items.iter().copied() {
                let p_mode = policy_mode_for(policies, mv.derived_policy_key);
                if p_mode == DerivedMovePolicyMode::Forbid || mv.sp_cost_milli > 0 {
                    continue;
                }
                if style == ChargeRoundStyle::SimpleLowPress
                    && mv.derived_policy_key.is_some()
                    && p_mode == DerivedMovePolicyMode::Auto
                {
                    continue;
                }
                if mv.action == InstructionActionKind::UltimateP2
                    && s.role == ResolvedRole::PureSupport
                {
                    continue;
                }
                let busy_pickup_ok = mv.action == InstructionActionKind::Pickup
                    && matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                    && matches!(
                        p_mode,
                        DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                    );
                let prompt_outlasts_block = mv.action == InstructionActionKind::Combo
                    && matches!(
                        mv.block,
                        Some(
                            MoveBlock::Cooldown {
                                remain_combat_ms,
                                ..
                            }
                            | MoveBlock::ActorBusy { remain_combat_ms }
                        ) if stepper
                            .world
                            .active_prompt_for_slot(idx as u8)
                            .is_some_and(|p| remain_combat_ms + 200 < p.remain_combat_ms)
                    );
                if mv.block.is_some() && !busy_pickup_ok && !prompt_outlasts_block {
                    continue;
                }
                if !matches!(
                    mv.action,
                    InstructionActionKind::Combo
                        | InstructionActionKind::Battle
                        | InstructionActionKind::Pickup
                ) {
                    continue;
                }
                // Do not close damage pool automatically mid-drain!
                if profiles[idx].pool_close_form == Some(mv.form_id)
                    || profiles[idx].stance_cancel_form == Some(mv.form_id)
                {
                    continue;
                }
                if hold_high_stack_combo
                    && mv.action == InstructionActionKind::Combo
                    && profiles[idx].combo.scales_with_high_arts_stacks
                {
                    continue;
                }
                if s.role == ResolvedRole::PureSupport && mv.consumes_team_reaction_for_self {
                    continue;
                }

                let mut prio = 50i32;
                if mv.action == InstructionActionKind::Battle {
                    // 0-SP free enhanced battle (e.g. 庄方宜 免费铸剑!)
                    prio = 110;
                } else if mv.action == InstructionActionKind::Combo {
                    if mv.derived_policy_key.is_some() {
                        // e.g. 洛茜 二段连携
                        prio = 105;
                    } else if profiles[idx].combo.scales_with_high_arts_stacks {
                        // Hold 3-stack consumer for 4th stack when another Battle is coming this round
                        // (or prompt still has >1.2s and SP is nearly ready)!
                        let prompt_rem = stepper
                            .world
                            .active_prompt_for_slot(idx as u8)
                            .map(|p| p.remain_combat_ms)
                            .unwrap_or(0);
                        let state_gated_combo = !mv.consumes_combo_prompt;
                        if cur_stacks < 4
                            && cur_elem == Some(dom_elem)
                            && (state_gated_combo || prompt_rem > 1_200)
                        {
                            prio = 25;
                        } else {
                            prio = 85;
                        }
                    } else if profiles[idx].combo.copies_arts_elem
                        || profiles[idx].combo.applies_arts_elem == Some(dom_elem)
                    {
                        // Stack-building combos fire BEFORE stack-consuming combos so carry hits 4 stacks!
                        prio = 98;
                    } else if profiles[idx].combo.plants_crystal {
                        prio = 92;
                    } else {
                        prio = 75;
                    }
                } else if mv.action == InstructionActionKind::Pickup {
                    prio = 60;
                }
                let _ = now;

                if best_pick.is_none_or(|(bp, _, _, _)| prio > bp) {
                    let fid = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                        None
                    } else {
                        Some(mv.form_id)
                    };
                    best_pick = Some((prio, idx, mv.action, fid));
                }
            }
        }

        let Some((prio, pick_idx, action, form_id)) = best_pick else {
            break;
        };
        // If the ONLY ready 0-SP move is a high-stack consumer at <4 stacks, and another stack-building
        // Battle skill is scheduled in this round (or we already have >=95 SP), let the Battle push to 4 stacks first!
        if prio == 25 && (more_battles_in_round || stepper.world.sp_milli >= 95_000) {
            break;
        }

        // Step in `stepper` with `OnReady` (since `stepper` already advanced past any armed Final Strike!),
        // then stamp `AfterFinalStrike(v)` onto the recorded `ProgramInstruction` for full-replay parity!
        let mut inst = make_inst(
            seq_id,
            &squad[pick_idx],
            action,
            form_id,
            CueConditionKind::OnReady,
            0,
            section,
            loop_round,
        );
        let p_idx = prog_out.len();
        if stepper.step_instruction(p_idx, &inst, false, dummy_records, move_scratch) {
            if *wait_fs_for_first > 0 {
                inst.cue = CueConditionKind::AfterFinalStrike;
                inst.cue_value = *wait_fs_for_first;
                *wait_fs_for_first = 0;
            }
            prog_out.push(inst);
            // Advance slightly so post-combo hit cues (220-340ms) resolve and trigger chained combos!
            stepper.advance_by_combat_ms(380);
        } else {
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn synthesize_single_trajectory(
    probe_squad: &[SquadSlotStatic],
    profiles: &[SlotCapabilityProfile],
    synergy: SquadSynergyMask,
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    tier: TierKey,
    policies: &[DerivedPolicyEntry],
    k_rounds: u8,
    style: ChargeRoundStyle,
    ult_subset_mask: u8,
) -> Option<SynthesizedProgram> {
    let mut stepper = SimStepper::new(
        probe_squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        0,
    );
    let mut prog: Vec<ProgramInstruction> = Vec::with_capacity(32);
    let mut dummy_records: Vec<ExecutedCueRecord> = Vec::new();
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut seq_id = 0u32;
    let squad_consumes_arts_on_fs = profiles.iter().any(|p| p.consumes_arts_on_fs);

    // Optional one-time persistent stance opener (e.g. 梨诺 演唱 60s TeamAtk) in Sustained / Timed
    if scenario != ScenarioMode::HotBurst && style != ChargeRoundStyle::SimpleLowPress {
        for (idx, s) in probe_squad.iter().enumerate() {
            if s.role == ResolvedRole::PureSupport
                && profiles[idx].battle.team_buff_dur_ms >= 40_000
                && !profiles[idx].battle.opens_damage_pool
            {
                let inst = make_inst(
                    &mut seq_id,
                    s,
                    InstructionActionKind::Battle,
                    None,
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::ChargeLoop,
                    1,
                );
                let p_idx = prog.len();
                if stepper.step_instruction(p_idx, &inst, false, &mut dummy_records, &mut move_scratch) {
                    prog.push(inst);
                    stepper.advance_by_combat_ms(350);
                }
            }
        }
    }

    // Phase 1: Live-Stepped Charging Rounds (`1..=k_rounds`)
    if scenario != ScenarioMode::HotBurst && k_rounds > 0 {
        let mut battle_order: Vec<usize> = (0..probe_squad.len())
            .filter(|&idx| {
                is_productive_battle_in_charge(
                    idx,
                    &probe_squad[idx],
                    &profiles[idx],
                    synergy,
                    style,
                )
            })
            .collect();

        let battle_priority_key = |idx: usize| -> (u8, i64) {
            let s = &probe_squad[idx];
            let b = &profiles[idx].battle;
            let net_sp = b.sp_cost_milli - b.sp_refund_or_recover_milli;
            // 0. DamageRecordingPool opener (`祀` 河山共影) ALWAYS #1 so subsequent hits accumulate!
            if b.opens_damage_pool {
                return (0, 0);
            }
            // 1. Persistent field-unit deployers with SP refund (`米米诺` 便携式守备单元) & Final-Strike armers (`别礼`, `赛希`)
            if profiles[idx].stance_cancel_form.is_some() && b.sp_refund_or_recover_milli >= 25_000 {
                return (1, -1);
            }
            if b.arms_controller_fs {
                let role_ord = match s.role {
                    ResolvedRole::PrimaryCore => 0,
                    ResolvedRole::SubCore => 1,
                    ResolvedRole::PureSupport => 2,
                };
                return (1, role_ord);
            }
            // 2. 0-Break Physical Vulnerability opener (`黎风` 荡魔 0破挂物脆) must hit before Break builders!
            if synergy.uses_phys_break
                && b.applies_phys_break
                && !b.consumes_phys_break
                && b.enemy_debuff_matches_dom
            {
                return (2, net_sp);
            }
            // 3. Reaction-element / Physical-Break PRODUCERS that do not consume stacks
            let produces_reaction_elem =
                b.applies_arts_elem == Some(synergy.reaction_elem) && !b.consumes_arts;
            let produces_phys_break =
                synergy.uses_phys_break && b.applies_phys_break && !b.consumes_phys_break;
            if produces_reaction_elem || produces_phys_break {
                let role_ord = match s.role {
                    ResolvedRole::PrimaryCore => 0,
                    ResolvedRole::SubCore => 1,
                    ResolvedRole::PureSupport => 2,
                };
                return (3, role_ord * 1_000_000 + net_sp);
            }
            // 4. Non-Break-consuming PrimaryCore (`弭弗`, `庄方宜`, `莱万汀`, `伊冯`) goes BEFORE Break-consuming SubCore (`骏卫`)!
            if s.role == ResolvedRole::PrimaryCore && !b.consumes_phys_break {
                return (4, net_sp);
            }
            // 5. Physical Break CONSUMERS that apply enemy debuff (`骏卫` 碎甲回技) go after Break builders!
            if synergy.uses_phys_break && b.consumes_phys_break && b.enemy_debuff_matches_dom {
                return (5, net_sp);
            }
            // 6. Break-consuming PrimaryCore (`管理员`, `大潘`)
            if s.role == ResolvedRole::PrimaryCore {
                return (6, net_sp);
            }
            // 7. Remaining SubCores & PureSupports (`佩丽卡`, `弧光`, `阿列什`, `安塔尔`, `秋栗`)
            let non_consumer_first = i64::from(b.consumes_arts || b.consumes_phys_break);
            let sp_ord = if style == ChargeRoundStyle::BatteryFast {
                net_sp
            } else {
                non_consumer_first * 1_000_000 + net_sp
            };
            (7, sp_ord)
        };
        battle_order.sort_by_key(|&idx| battle_priority_key(idx));

        let min_for_primary = battle_order
            .iter()
            .position(|&idx| probe_squad[idx].role == ResolvedRole::PrimaryCore)
            .map(|pos| pos + 1)
            .unwrap_or(1);
        let has_third_sp_battery = battle_order
            .get(2)
            .is_some_and(|&idx3| profiles[idx3].battle.sp_refund_or_recover_milli >= 20_000);
        let base_battles_per_round = if probe_squad.len() == 1 {
            2
        } else {
            match style {
                ChargeRoundStyle::BatteryFast if !has_third_sp_battery => {
                    battle_order.len().clamp(1, 2).max(min_for_primary)
                }
                ChargeRoundStyle::BatteryFast
                | ChargeRoundStyle::SimpleLowPress
                | ChargeRoundStyle::Round1ChainLean
                | ChargeRoundStyle::CompactPreBurstTail
                | ChargeRoundStyle::SynergyBalanced => {
                    battle_order.len().clamp(1, 3).max(min_for_primary)
                }
            }
        };

        let mut pending_after_fs = 0u8;

        for round in 1..=k_rounds {
            if let Some(h) = horizon_ms
                && stepper.world.clock.combat_ms + 3_500 >= h
            {
                break;
            }
            let battles_per_round = if style == ChargeRoundStyle::CompactPreBurstTail
                && probe_squad.len() > 1
                && k_rounds >= 2
                && round == k_rounds
                && base_battles_per_round > min_for_primary
            {
                (base_battles_per_round - 1).max(min_for_primary)
            } else {
                base_battles_per_round
            };

            // From Round 2 onward on cross-element Arts Anomaly teams (after Round 1 cleared starting SP & derived chains),
            // step off-element primer Battles BEFORE PrimaryCore so PrimaryCore is the 2nd element and personally triggers
            // its own elemental Arts Anomaly (`腐蚀` / `导电` / `燃烧` / `冻结`) and pre-primes BurstPayoff!
            let mut round_battle_order = battle_order.clone();
            if round >= 2
                && style != ChargeRoundStyle::SimpleLowPress
                && synergy.squad_wants_cross_spell
                && !synergy.primary_combo_scales_with_arts
                && synergy.has_off_elem_battle_primer
            {
                round_battle_order.sort_by_key(|&idx| {
                    let s = &probe_squad[idx];
                    let b = &profiles[idx].battle;
                    if b.opens_damage_pool {
                        (0u8, 0i64)
                    } else if s.role != ResolvedRole::PrimaryCore
                        && !b.consumes_arts
                        && b.applies_arts_elem
                            .is_some_and(|e| e.is_spell() && e != synergy.reaction_elem)
                    {
                        (1, b.sp_cost_milli - b.sp_refund_or_recover_milli)
                    } else {
                        let (p0, p1) = battle_priority_key(idx);
                        (p0.saturating_add(2), p1)
                    }
                });
            }

            let mut casts_this_round = 0usize;
            for &b_idx in &round_battle_order {
                if casts_this_round >= battles_per_round {
                    break;
                }
                if let Some(h) = horizon_ms
                    && stepper.world.clock.combat_ms + 2_500 >= h
                {
                    break;
                }

                // Skip re-casting DamageRecordingPool inside the same 20s window if >6.5s still remains,
                // or in the final pre-burst round of `CompactPreBurstTail` so `BurstPayoff` opens a fresh 20s pool right before all Ultimates!
                if style != ChargeRoundStyle::SimpleLowPress
                    && profiles[b_idx].battle.opens_damage_pool
                    && battle_order.len() > 1
                {
                    if style == ChargeRoundStyle::CompactPreBurstTail
                        && k_rounds >= 2
                        && round == k_rounds
                    {
                        continue;
                    }
                    let now = stepper.world.clock.combat_ms;
                    let pool_rem = stepper
                        .world
                        .target
                        .damage_pools
                        .iter()
                        .find(|p| p.owner_slot == b_idx as u8 && p.expires_combat_ms > now)
                        .map(|p| p.expires_combat_ms - now)
                        .unwrap_or(0);
                    if pool_rem > 6_500 {
                        continue;
                    }
                }

                // Skip re-casting pure-buff/debuff PureSupport Battle while its aura/mark still has >5s remaining!
                if style != ChargeRoundStyle::SimpleLowPress
                    && probe_squad[b_idx].role == ResolvedRole::PureSupport
                    && profiles[b_idx].battle.applies_arts_elem.is_none()
                    && !profiles[b_idx].battle.applies_phys_break
                    && !profiles[b_idx].battle.arms_controller_fs
                    && !profiles[b_idx].battle.opens_damage_pool
                    && profiles[b_idx].battle.sp_refund_or_recover_milli < 15_000
                {
                    let now = stepper.world.clock.combat_ms;
                    let still_up = stepper.world.buffs.iter().any(|bf| {
                        bf.owner_slot == b_idx as u8
                            && bf.expires_combat_ms > now + 5_000
                            && matches!(
                                bf.kind,
                                BuffKind::TeamAtk
                                    | BuffKind::TeamDmg
                                    | BuffKind::TeamAmp
                                    | BuffKind::EnemyVuln
                            )
                    });
                    if still_up {
                        continue;
                    }
                }

                if casts_this_round > 0 {
                    let hold_detonator =
                        style != ChargeRoundStyle::SimpleLowPress && round == k_rounds;
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        hold_detonator,
                        true,
                        &mut pending_after_fs,
                        policies,
                        SectionKind::ChargeLoop,
                        round,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                    // When SP is < 0.65 bar (so the next 100-SP Battle must wait past the upcoming Final Strike anyway)
                    // and infliction stacks are live on the target, advance 1 Final Strike to catch any Final-Strike-triggered
                    // Combo prompts (e.g. `灼心` absorbing Fire -> `成竹在胸` + `锥心之棘` +20 SP) before their 4s window expires!
                    if style != ChargeRoundStyle::SimpleLowPress
                        && squad_consumes_arts_on_fs
                        && stepper.world.sp_milli < 65_000
                        && stepper.world.target.inflict_stacks > 0
                        && stepper.world.target.inflict_elem == Some(synergy.reaction_elem)
                    {
                        let base_fs = stepper.final_strikes_completed();
                        let mut waited = 0u64;
                        while stepper.final_strikes_completed() <= base_fs
                            && stepper.world.sp_milli < 92_000
                            && waited < 2_600
                        {
                            stepper.advance_by_combat_ms(220);
                            waited += 220;
                        }
                        if stepper.final_strikes_completed() > base_fs {
                            let mut fs_cue =
                                (stepper.final_strikes_completed() - base_fs).min(2) as u8;
                            let prev_len = prog.len();
                            drain_ready_zero_sp_moves(
                                &mut stepper,
                                probe_squad,
                                profiles,
                                synergy,
                                style,
                                hold_detonator,
                                true,
                                &mut fs_cue,
                                policies,
                                SectionKind::ChargeLoop,
                                round,
                                &mut seq_id,
                                &mut prog,
                                &mut dummy_records,
                                &mut move_scratch,
                            );
                            if prog.len() == prev_len {
                                let _ = fs_cue;
                            }
                        }
                    }
                }

                // Check if this slot's base Battle is already active (e.g. `米米诺` active defense unit, `弭弗` stage 2)
                // or has an unlocked derived Battle move (e.g. `智诀` 引爆囹圄, `弭弗` 追形/开天)
                stepper.describe_slot_moves(b_idx, false, &mut move_scratch);
                let base_already_active = move_scratch
                    .items
                    .iter()
                    .find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_none()
                    })
                    .is_some_and(|m| matches!(m.block, Some(MoveBlock::AlreadyActive { .. })));
                let allow_derived_now = style != ChargeRoundStyle::SimpleLowPress
                    || (base_already_active
                        && (probe_squad.len() <= 2
                            || probe_squad[b_idx].role == ResolvedRole::PrimaryCore));
                let derived_battle = if allow_derived_now {
                    move_scratch.items.iter().copied().find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_some()
                            && profiles[b_idx].pool_arm_form != Some(m.form_id)
                            && profiles[b_idx].pool_close_form != Some(m.form_id)
                            && (profiles[b_idx].stance_cancel_form != Some(m.form_id)
                                || probe_squad.len() <= 2)
                            && policy_mode_for(policies, m.derived_policy_key)
                                != DerivedMovePolicyMode::Forbid
                            && !matches!(
                                m.block,
                                Some(
                                    MoveBlock::Prerequisite { .. }
                                        | MoveBlock::AlreadyActive { .. }
                                        | MoveBlock::NeedsTargetState { .. }
                                )
                            )
                    })
                } else {
                    None
                };
                if derived_battle.is_none() && base_already_active {
                    continue;
                }

                let chosen_form = derived_battle.map(|m| m.form_id);
                let mut inst = make_inst(
                    &mut seq_id,
                    &probe_squad[b_idx],
                    InstructionActionKind::Battle,
                    chosen_form,
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::ChargeLoop,
                    round,
                );
                let p_idx = prog.len();
                let mut stepped_ok = stepper.step_instruction(
                    p_idx,
                    &inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                );
                if !stepped_ok && chosen_form.is_some() {
                    // Derived Battle window expired while waiting for SP; fall back to base Battle!
                    inst = make_inst(
                        &mut seq_id,
                        &probe_squad[b_idx],
                        InstructionActionKind::Battle,
                        None,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::ChargeLoop,
                        round,
                    );
                    stepped_ok = stepper.step_instruction(
                        p_idx,
                        &inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                }
                if stepped_ok {
                    if pending_after_fs > 0 {
                        inst.cue = CueConditionKind::AfterFinalStrike;
                        inst.cue_value = pending_after_fs;
                        pending_after_fs = 0;
                    }
                    prog.push(inst);
                    casts_this_round += 1;
                    stepper.advance_by_combat_ms(380);

                    // If this Battle skill armed the on-field controller's Final Strike(s) (e.g. 别礼 武装灌注 1FS, 赛希 晶球 2FS),
                    // let the controller finish those Final Strike chains so the infliction/amp lands & triggers Combos!
                    if profiles[b_idx].battle.arms_controller_fs {
                        let need_fs = if style == ChargeRoundStyle::BatteryFast {
                            1u32
                        } else {
                            profiles[b_idx].battle.armed_fs_charges.clamp(1, 2) as u32
                        };
                        let base_fs = stepper.final_strikes_completed();
                        let target_fs = base_fs + need_fs;
                        let max_wait = (need_fs as u64) * 3_600;
                        let mut waited = 0u64;
                        while stepper.final_strikes_completed() < target_fs && waited < max_wait {
                            stepper.advance_by_combat_ms(220);
                            waited += 220;
                        }
                        pending_after_fs =
                            (stepper.final_strikes_completed() - base_fs).min(2) as u8;
                    }

                    let hold_detonator =
                        style != ChargeRoundStyle::SimpleLowPress && round == k_rounds;
                    let more_battles_coming = casts_this_round < battles_per_round
                        && round_battle_order.last().copied() != Some(b_idx);
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        hold_detonator,
                        more_battles_coming,
                        &mut pending_after_fs,
                        policies,
                        SectionKind::ChargeLoop,
                        round,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );

                    // Check up to 2 chained follow-up derived Battles (e.g. 弭弗 断云 -> 追形 -> 开天, or 智诀 引爆囹圄!)
                    if style == ChargeRoundStyle::SynergyBalanced
                        || (!matches!(
                            style,
                            ChargeRoundStyle::SimpleLowPress | ChargeRoundStyle::BatteryFast
                        ) && round == 1)
                    {
                        for _ in 0..2 {
                            stepper.describe_slot_moves(b_idx, false, &mut move_scratch);
                            let Some(chain_mv) = move_scratch.items.iter().copied().find(|m| {
                                m.action == InstructionActionKind::Battle
                                    && m.derived_policy_key.is_some()
                                    && profiles[b_idx].pool_arm_form != Some(m.form_id)
                                    && profiles[b_idx].pool_close_form != Some(m.form_id)
                                    && profiles[b_idx].stance_cancel_form != Some(m.form_id)
                                    && policy_mode_for(policies, m.derived_policy_key)
                                        != DerivedMovePolicyMode::Forbid
                                    && (m.block.is_none()
                                        || matches!(
                                            m.block,
                                            Some(MoveBlock::InsufficientSp { .. })
                                        ))
                            }) else {
                                break;
                            };
                            let c_inst = make_inst(
                                &mut seq_id,
                                &probe_squad[b_idx],
                                InstructionActionKind::Battle,
                                Some(chain_mv.form_id),
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::ChargeLoop,
                                round,
                            );
                            let cp_idx = prog.len();
                            if stepper.step_instruction(
                                cp_idx,
                                &c_inst,
                                false,
                                &mut dummy_records,
                                &mut move_scratch,
                            ) {
                                prog.push(c_inst);
                                stepper.advance_by_combat_ms(360);
                                let mut no_fs = 0u8;
                                drain_ready_zero_sp_moves(
                                    &mut stepper,
                                    probe_squad,
                                    profiles,
                                    synergy,
                                    style,
                                    hold_detonator,
                                    more_battles_coming,
                                    &mut no_fs,
                                    policies,
                                    SectionKind::ChargeLoop,
                                    round,
                                    &mut seq_id,
                                    &mut prog,
                                    &mut dummy_records,
                                    &mut move_scratch,
                                );
                            } else {
                                break;
                            }
                        }
                    }
                }
            }

            // Weave stance-toggle / deployed-unit-detonate moves (`liino_toggle`, `mimino_unit_detonate`)
            // when explicitly preferred or during Limit-tier fast-battery exploration!
            for (c_idx, cs) in probe_squad.iter().enumerate() {
                let Some(cancel_fid) = profiles[c_idx].stance_cancel_form else {
                    continue;
                };
                let cmode = policy_mode_for(policies, profiles[c_idx].stance_cancel_policy);
                let should_weave = matches!(
                    cmode,
                    DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                ) || (cmode == DerivedMovePolicyMode::Auto
                    && tier == TierKey::Limit
                    && style == ChargeRoundStyle::BatteryFast
                    && round == 1);
                if !should_weave {
                    continue;
                }
                if let Some(h) = horizon_ms
                    && stepper.world.clock.combat_ms + 2_600 >= h
                {
                    break;
                }
                stepper.describe_slot_moves(c_idx, false, &mut move_scratch);
                let needs_open = move_scratch
                    .items
                    .iter()
                    .find(|m| m.form_id == cancel_fid)
                    .is_some_and(|m| matches!(m.block, Some(MoveBlock::Prerequisite { .. })));
                if needs_open {
                    let open_inst = make_inst(
                        &mut seq_id,
                        cs,
                        InstructionActionKind::Battle,
                        None,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::ChargeLoop,
                        round,
                    );
                    let op_idx = prog.len();
                    if stepper.step_instruction(
                        op_idx,
                        &open_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        prog.push(open_inst);
                        stepper.advance_by_combat_ms(320);
                    } else {
                        continue;
                    }
                }
                let cancel_inst = make_inst(
                    &mut seq_id,
                    cs,
                    InstructionActionKind::Battle,
                    Some(cancel_fid),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::ChargeLoop,
                    round,
                );
                let cp_idx = prog.len();
                if stepper.step_instruction(
                    cp_idx,
                    &cancel_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(cancel_inst);
                    casts_this_round += 1;
                    stepper.advance_by_combat_ms(280);
                    if profiles[c_idx].stance_cancel_reopen_after {
                        let reopen_inst = make_inst(
                            &mut seq_id,
                            cs,
                            InstructionActionKind::Battle,
                            None,
                            CueConditionKind::OnReady,
                            0,
                            SectionKind::ChargeLoop,
                            round,
                        );
                        let rp_idx = prog.len();
                        if stepper.step_instruction(
                            rp_idx,
                            &reopen_inst,
                            false,
                            &mut dummy_records,
                            &mut move_scratch,
                        ) {
                            prog.push(reopen_inst);
                            stepper.advance_by_combat_ms(320);
                        }
                    }
                    let hold_detonator =
                        style != ChargeRoundStyle::SimpleLowPress && round == k_rounds;
                    let mut no_fs = 0u8;
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        hold_detonator,
                        false,
                        &mut no_fs,
                        policies,
                        SectionKind::ChargeLoop,
                        round,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                }
            }

            // If only 1 operator had a productive Battle in this round (e.g. 1-carry + 3-PureSupport or solo squad),
            // let PrimaryCore cast a 2nd Battle in this round so SP converts into Ult energy instead of overflowing!
            if casts_this_round == 1
                && (battles_per_round >= 2 || battle_order.len() == 1)
                && let Some(p_idx_slot) = (0..probe_squad.len())
                    .find(|&i| probe_squad[i].role == ResolvedRole::PrimaryCore)
            {
                let hold_detonator =
                    style != ChargeRoundStyle::SimpleLowPress && round == k_rounds;
                let mut no_fs = 0u8;
                drain_ready_zero_sp_moves(
                    &mut stepper,
                    probe_squad,
                    profiles,
                    synergy,
                    style,
                    hold_detonator,
                    true,
                    &mut no_fs,
                    policies,
                    SectionKind::ChargeLoop,
                    round,
                    &mut seq_id,
                    &mut prog,
                    &mut dummy_records,
                    &mut move_scratch,
                );
                stepper.describe_slot_moves(p_idx_slot, false, &mut move_scratch);
                let base_already_active = move_scratch
                    .items
                    .iter()
                    .find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_none()
                    })
                    .is_some_and(|m| matches!(m.block, Some(MoveBlock::AlreadyActive { .. })));
                let second_derived = if style != ChargeRoundStyle::SimpleLowPress || base_already_active {
                    move_scratch.items.iter().copied().find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_some()
                            && profiles[p_idx_slot].pool_arm_form != Some(m.form_id)
                            && profiles[p_idx_slot].pool_close_form != Some(m.form_id)
                            && (profiles[p_idx_slot].stance_cancel_form != Some(m.form_id)
                                || probe_squad.len() <= 2)
                            && policy_mode_for(policies, m.derived_policy_key)
                                != DerivedMovePolicyMode::Forbid
                            && !matches!(
                                m.block,
                                Some(
                                    MoveBlock::Prerequisite { .. }
                                        | MoveBlock::AlreadyActive { .. }
                                        | MoveBlock::NeedsTargetState { .. }
                                )
                            )
                    })
                } else {
                    None
                };
                if !(second_derived.is_none() && base_already_active) {
                    let chosen_2nd_form = second_derived.map(|m| m.form_id);
                    let mut p_inst = make_inst(
                        &mut seq_id,
                        &probe_squad[p_idx_slot],
                        InstructionActionKind::Battle,
                        chosen_2nd_form,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::ChargeLoop,
                        round,
                    );
                    let pp_idx = prog.len();
                    if stepper.step_instruction(
                        pp_idx,
                        &p_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        if pending_after_fs > 0 {
                            p_inst.cue = CueConditionKind::AfterFinalStrike;
                            p_inst.cue_value = pending_after_fs;
                            pending_after_fs = 0;
                        }
                        prog.push(p_inst);
                        casts_this_round += 1;
                        stepper.advance_by_combat_ms(380);
                        if chosen_2nd_form.is_none() && profiles[p_idx_slot].battle.arms_controller_fs {
                            let base_fs = stepper.final_strikes_completed();
                            let mut waited = 0u64;
                            while stepper.final_strikes_completed() <= base_fs && waited < 3_600 {
                                stepper.advance_by_combat_ms(220);
                                waited += 220;
                            }
                            pending_after_fs =
                                (stepper.final_strikes_completed() - base_fs).min(2) as u8;
                        }
                    }
                }
            }

            // Guarantee at least 1 controller Final Strike per round if no skills fired
            if casts_this_round == 0 {
                stepper.advance_by_combat_ms(2_800);
            }
            // End-of-round drain: on the final pre-burst round in Standard/Limit, hold stack-consuming
            // Vulnerability Detonator Combos (`别礼 噬冬`) so 4 stacks + Combo CD align inside BurstPayoff!
            let hold_detonator =
                style != ChargeRoundStyle::SimpleLowPress && round == k_rounds;
            drain_ready_zero_sp_moves(
                &mut stepper,
                probe_squad,
                profiles,
                synergy,
                style,
                hold_detonator,
                false,
                &mut pending_after_fs,
                policies,
                SectionKind::ChargeLoop,
                round,
                &mut seq_id,
                &mut prog,
                &mut dummy_records,
                &mut move_scratch,
            );
            if style != ChargeRoundStyle::SimpleLowPress
                && squad_consumes_arts_on_fs
                && stepper.world.sp_milli < 65_000
                && stepper.world.target.inflict_stacks > 0
                && stepper.world.target.inflict_elem == Some(synergy.reaction_elem)
            {
                let base_fs = stepper.final_strikes_completed();
                let mut waited = 0u64;
                while stepper.final_strikes_completed() <= base_fs
                    && stepper.world.sp_milli < 92_000
                    && waited < 2_600
                {
                    stepper.advance_by_combat_ms(220);
                    waited += 220;
                }
                if stepper.final_strikes_completed() > base_fs {
                    let mut fs_cue = (stepper.final_strikes_completed() - base_fs).min(2) as u8;
                    let prev_len = prog.len();
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        hold_detonator,
                        false,
                        &mut fs_cue,
                        policies,
                        SectionKind::ChargeLoop,
                        round,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                    if prog.len() == prev_len {
                        let _ = fs_cue;
                    }
                }
            }
        }
    }

    // Phase 2: Hit-Window-Aligned Burst Synthesis (`SectionKind::BurstPayoff`)
    // 2.1 Ensure DamageRecordingPool (`祀` 河山共影) is open with >= 13.5s remaining before burst Ultimates!
    let mut armed_pool_closer: Option<(usize, &'static str)> = None;
    for (idx, s) in probe_squad.iter().enumerate() {
        if !profiles[idx].battle.opens_damage_pool {
            continue;
        }
        let now = stepper.world.clock.combat_ms;
        let pool_rem = stepper
            .world
            .target
            .damage_pools
            .iter()
            .find(|p| p.owner_slot == idx as u8 && p.expires_combat_ms > now)
            .map(|p| p.expires_combat_ms - now)
            .unwrap_or(0);
        if pool_rem < 6_200 {
            let open_inst = make_inst(
                &mut seq_id,
                s,
                InstructionActionKind::Battle,
                None,
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            );
            let p_idx = prog.len();
            if stepper.step_instruction(
                p_idx,
                &open_inst,
                false,
                &mut dummy_records,
                &mut move_scratch,
            ) {
                prog.push(open_inst);
                stepper.advance_by_combat_ms(400);
                stepper.flush_now();
            }
        }

        // Arm `起墨` (`si_ink_open`, 15 SP) when policy permits so `收笔` (0 SP) can settle pool right after burst!
        let pol_mode = policy_mode_for(policies, profiles[idx].pool_arm_policy);
        let allow_manual_close = pol_mode != DerivedMovePolicyMode::Forbid
            && (style != ChargeRoundStyle::SimpleLowPress
                && (tier != TierKey::Easy || pol_mode == DerivedMovePolicyMode::Prefer)
                || pol_mode == DerivedMovePolicyMode::Prefer);
        if allow_manual_close
            && let (Some(arm_fid), Some(close_fid)) =
                (profiles[idx].pool_arm_form, profiles[idx].pool_close_form)
        {
            stepper.flush_now();
            stepper.describe_slot_moves(idx, false, &mut move_scratch);
            let already_armed = move_scratch
                .items
                .iter()
                .any(|m| m.form_id == close_fid && m.block.is_none());
            if already_armed {
                armed_pool_closer = Some((idx, close_fid));
            } else {
                let arm_inst = make_inst(
                    &mut seq_id,
                    s,
                    InstructionActionKind::Battle,
                    Some(arm_fid),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                );
                let p_idx = prog.len();
                if stepper.step_instruction(
                    p_idx,
                    &arm_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(arm_inst);
                    armed_pool_closer = Some((idx, close_fid));
                    stepper.advance_by_combat_ms(260);
                }
            }
        }
    }

    // Hold stack-consuming Vulnerability Detonator Combos (`噬冬`) until support Ultimates & water field Plunge
    // have opened, then fire them right before PrimaryCore Ultimate!
    let mut no_fs = 0u8;
    drain_ready_zero_sp_moves(
        &mut stepper,
        probe_squad,
        profiles,
        synergy,
        style,
        true,
        false,
        &mut no_fs,
        policies,
        SectionKind::BurstPayoff,
        0,
        &mut seq_id,
        &mut prog,
        &mut dummy_records,
        &mut move_scratch,
    );

    // 2.2 Order all Ultimates permitted by `ult_subset_mask` by hit-window physics
    //     (evaluate `energy_milli >= ult_cost_milli` dynamically at each slot's stage so pre-Ult Combos
    //      like `噬冬` inside BurstPayoff finish topping up PrimaryCore energy right before Stage 5!):
    let primary_has_long_takeover = probe_squad.iter().enumerate().any(|(idx, s)| {
        s.role == ResolvedRole::PrimaryCore
            && (ult_subset_mask & (1u8 << idx)) != 0
            && profiles[idx].ult.sets_forced_controller_ms >= 10_000
    });
    let primary_opens_arcane_matrix = probe_squad.iter().enumerate().any(|(idx, s)| {
        s.role == ResolvedRole::PrimaryCore
            && (ult_subset_mask & (1u8 << idx)) != 0
            && profiles[idx].ult.opens_arcane_matrix
    });
    let is_ultra_short_support_ult = |idx: usize| -> bool {
        let s = &probe_squad[idx];
        let u = &profiles[idx].ult;
        let max_dur = u.team_buff_dur_ms.max(u.enemy_debuff_dur_ms);
        s.role != ResolvedRole::PrimaryCore
            && !u.opens_water_field
            && !u.opens_arcane_matrix
            && !u.reduces_slot0_combo_cd
            && max_dur > 0
            && max_dur <= 6_000
    };

    let mut deferred_short_ults: Vec<usize> = Vec::new();
    let mut ready_ults: Vec<usize> = Vec::with_capacity(probe_squad.len());
    for idx in 0..probe_squad.len() {
        if (ult_subset_mask & (1u8 << idx)) == 0 {
            continue;
        }
        if (primary_has_long_takeover || primary_opens_arcane_matrix)
            && is_ultra_short_support_ult(idx)
        {
            deferred_short_ults.push(idx);
        } else {
            ready_ults.push(idx);
        }
    }

    let ult_stage_order = |idx: usize| -> (u8, i64) {
        let s = &probe_squad[idx];
        let u = &profiles[idx].ult;
        if s.role == ResolvedRole::PrimaryCore {
            // If PrimaryCore opens ArcaneMatrix (`智诀`), open P1 before short vulns so 2 FS land!
            if u.opens_arcane_matrix {
                return (2, 0);
            }
            return (5, 0);
        }
        // Support `ArcaneMatrix` (`阵诀 意` 10s `破晦阵`) goes right AFTER `PlungeWaterGraphic` (Stage 2 -> Stage 3)
        // so Plunge Cryo infliction triggers `应龙四式` (+18 energy) first and full 10s Vulnerability covers PrimaryCore Ult!
        if u.opens_arcane_matrix {
            return (3, -(u.team_buff_dur_ms as i64));
        }
        if u.opens_water_field {
            return (2, 0);
        }
        let max_dur = u.team_buff_dur_ms.max(u.enemy_debuff_dur_ms);
        if max_dur >= 12_000 || u.reduces_slot0_combo_cd {
            return (1, -(max_dur as i64));
        }
        if max_dur > 0 {
            return (3, -(max_dur as i64));
        }
        (4, 0)
    };
    ready_ults.sort_by_key(|&idx| ult_stage_order(idx));

    let plunge_allowed =
        policy_mode_for(policies, Some("tangtang_plunge")) != DerivedMovePolicyMode::Forbid;
    let mut matrix_owner_idx: Option<usize> = None;

    for u_idx in ready_ults {
        if let Some(h) = horizon_ms
            && stepper.world.clock.combat_ms >= h
        {
            break;
        }
        let s = &probe_squad[u_idx];
        let u_prof = &profiles[u_idx].ult;

        // Pre-Ult setup for PrimaryCore:
        // - Unleash held stack-consuming Vulnerability Detonator Combos (`别礼 噬冬` -> `祀 成竹在胸`)
        //   or Crystal Combos (`管理员 锁闭序列`) right after all support Ultimates & water Plunge are active!
        if s.role == ResolvedRole::PrimaryCore {
            let mut no_fs = 0u8;
            drain_ready_zero_sp_moves(
                &mut stepper,
                probe_squad,
                profiles,
                synergy,
                style,
                false,
                false,
                &mut no_fs,
                policies,
                SectionKind::BurstPayoff,
                0,
                &mut seq_id,
                &mut prog,
                &mut dummy_records,
                &mut move_scratch,
            );
            if u_prof.sets_forced_controller_ms > 0
                && synergy.reaction_elem == Elem::Cryst
                && stepper.world.target.frozen_until_ms <= stepper.world.clock.combat_ms
                && stepper.world.target.inflict_stacks > 0
                && stepper.world.sp_milli >= profiles[u_idx].battle.sp_cost_milli
            {
                let freeze_inst = make_inst(
                    &mut seq_id,
                    s,
                    InstructionActionKind::Battle,
                    None,
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                );
                let fp_idx = prog.len();
                if stepper.step_instruction(
                    fp_idx,
                    &freeze_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(freeze_inst);
                    stepper.advance_by_combat_ms(320);
                }
            }
            if style != ChargeRoundStyle::SimpleLowPress
                && u_prof.shatters_crystal_bonus
                && (stepper.world.target.entities_mask & TargetEntityKind::OriginiumCrystal.bit())
                    == 0
                && let Some(brk_idx) = (0..probe_squad.len()).find(|&bi| {
                    bi != u_idx
                        && profiles[bi].battle.applies_phys_break
                        && !profiles[bi].battle.consumes_phys_break
                })
            {
                let brk_inst = make_inst(
                    &mut seq_id,
                    &probe_squad[brk_idx],
                    InstructionActionKind::Battle,
                    None,
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                );
                let bp_idx = prog.len();
                if stepper.step_instruction(
                    bp_idx,
                    &brk_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(brk_inst);
                    stepper.advance_by_combat_ms(400);
                    let mut no_fs = 0u8;
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        false,
                        false,
                        &mut no_fs,
                        policies,
                        SectionKind::BurstPayoff,
                        0,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                }
            }
        }

        stepper.flush_now();
        if stepper.world.slots[u_idx].energy_milli < stepper.world.slots[u_idx].ult_cost_milli
            || stepper.world.clock.combat_ms < stepper.world.slots[u_idx].ult_cd_until_ms
        {
            continue;
        }

        let u_inst = make_inst(
            &mut seq_id,
            s,
            InstructionActionKind::Ultimate,
            None,
            CueConditionKind::OnReady,
            0,
            SectionKind::BurstPayoff,
            0,
        );
        let p_idx = prog.len();
        if !stepper.step_instruction(p_idx, &u_inst, false, &mut dummy_records, &mut move_scratch) {
            continue;
        }
        prog.push(u_inst);
        stepper.advance_by_combat_ms(300);

        if u_prof.opens_arcane_matrix && s.role != ResolvedRole::PureSupport {
            matrix_owner_idx = Some(u_idx);
        }

        // If Ultimate opened PlungeWaterGraphic (`汤汤` 古老图形), immediately detonate via controller Plunge!
        if u_prof.opens_water_field && plunge_allowed {
            let cur_ctrl = stepper.world.current_controller_slot() as usize;
            if let Some(ctrl_s) = probe_squad.get(cur_ctrl) {
                let pl_inst = make_inst(
                    &mut seq_id,
                    ctrl_s,
                    InstructionActionKind::Plunge,
                    Some("plunge"),
                    CueConditionKind::InsideField,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                );
                let pl_idx = prog.len();
                if stepper.step_instruction(
                    pl_idx,
                    &pl_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(pl_inst);
                    stepper.advance_by_combat_ms(560);
                }
            }
        }

        // Drain any Combos / 0-SP free Battles (`庄方宜` free sword, refreshed slot-0 Combo after `祀` Ult!);
        // keep holding `scales_with_high_arts_stacks` until PrimaryCore Ult is about to fire!
        let hold_until_primary = s.role != ResolvedRole::PrimaryCore;
        let mut no_fs = 0u8;
        drain_ready_zero_sp_moves(
            &mut stepper,
            probe_squad,
            profiles,
            synergy,
            style,
            hold_until_primary,
            false,
            &mut no_fs,
            policies,
            SectionKind::BurstPayoff,
            0,
            &mut seq_id,
            &mut prog,
            &mut dummy_records,
            &mut move_scratch,
        );

        // If PrimaryCore Ultimate entered a long forced-controller takeover (`莱万汀` 黄昏) or enhanced form (`明河` 奔霆),
        // weave enhanced Combos and Battles inside the burst window!
        if s.role == ResolvedRole::PrimaryCore && u_prof.sets_forced_controller_ms >= 10_000 {
            let takeover_end = stepper
                .world
                .forced_controller
                .map(|(_, u)| u)
                .unwrap_or(stepper.world.clock.combat_ms + 12_000);
            for _ in 0..4 {
                if stepper.world.clock.combat_ms + 1_600 >= takeover_end {
                    break;
                }
                if let Some(h) = horizon_ms
                    && stepper.world.clock.combat_ms + 1_600 >= h
                {
                    break;
                }
                // Let controller complete 1 enhanced chain to absorb Molten / trigger Combos
                let base_fs = stepper.final_strikes_completed();
                let mut waited = 0u64;
                while stepper.final_strikes_completed() <= base_fs && waited < 3_200 {
                    stepper.advance_by_combat_ms(220);
                    waited += 220;
                }
                let mut no_fs = 0u8;
                drain_ready_zero_sp_moves(
                    &mut stepper,
                    probe_squad,
                    profiles,
                    synergy,
                    style,
                    false,
                    false,
                    &mut no_fs,
                    policies,
                    SectionKind::BurstPayoff,
                    0,
                    &mut seq_id,
                    &mut prog,
                    &mut dummy_records,
                    &mut move_scratch,
                );
                if stepper.world.sp_milli >= 100_000 {
                    // Open deferred ultra-short (`<= 6s`, e.g. `洁尔佩塔 秘杖 重力场` 5s) support Ultimates
                    // immediately before the enhanced takeover Battle payoff so the 5s window covers every hit!
                    for du_idx in std::mem::take(&mut deferred_short_ults) {
                        stepper.flush_now();
                        if stepper.world.slots[du_idx].energy_milli
                            >= stepper.world.slots[du_idx].ult_cost_milli
                            && stepper.world.clock.combat_ms
                                >= stepper.world.slots[du_idx].ult_cd_until_ms
                        {
                            let du_inst = make_inst(
                                &mut seq_id,
                                &probe_squad[du_idx],
                                InstructionActionKind::Ultimate,
                                None,
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::BurstPayoff,
                                0,
                            );
                            let dp_idx = prog.len();
                            if stepper.step_instruction(
                                dp_idx,
                                &du_inst,
                                false,
                                &mut dummy_records,
                                &mut move_scratch,
                            ) {
                                prog.push(du_inst);
                                stepper.advance_by_combat_ms(260);
                            }
                        }
                    }

                    let b_inst = make_inst(
                        &mut seq_id,
                        s,
                        InstructionActionKind::Battle,
                        None,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    );
                    let bp_idx = prog.len();
                    if stepper.step_instruction(
                        bp_idx,
                        &b_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        prog.push(b_inst);
                        stepper.advance_by_combat_ms(400);
                        let mut no_fs = 0u8;
                        drain_ready_zero_sp_moves(
                            &mut stepper,
                            probe_squad,
                            profiles,
                            synergy,
                            style,
                            false,
                            false,
                            &mut no_fs,
                            policies,
                            SectionKind::BurstPayoff,
                            0,
                            &mut seq_id,
                            &mut prog,
                            &mut dummy_records,
                            &mut move_scratch,
                        );
                    }
                }
            }
            for du_idx in std::mem::take(&mut deferred_short_ults) {
                stepper.flush_now();
                if stepper.world.slots[du_idx].energy_milli
                    >= stepper.world.slots[du_idx].ult_cost_milli
                    && stepper.world.clock.combat_ms >= stepper.world.slots[du_idx].ult_cd_until_ms
                {
                    let du_inst = make_inst(
                        &mut seq_id,
                        &probe_squad[du_idx],
                        InstructionActionKind::Ultimate,
                        None,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    );
                    let dp_idx = prog.len();
                    if stepper.step_instruction(
                        dp_idx,
                        &du_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        prog.push(du_inst);
                        stepper.advance_by_combat_ms(260);
                    }
                }
            }
        }
    }

    // 2.3 If non-PureSupport `诀` opened `ArcaneMatrix` (`破晦阵`), weave reaction/detonation Battle inside the matrix,
    //     advance up to 2 Final Strikes, open deferred ultra-short (`<= 6s`) buffs, and fire `UltimateP2` (`破晦诀明`)!
    if let Some(m_idx) = matrix_owner_idx {
        let mut matrix_primed_off_elem = false;
        let mut matrix_battle_woven = false;
        let mut fs_at_last_matrix_push = stepper.final_strikes_completed();
        for _ in 0..28 {
            if !matrix_battle_woven
                && style != ChargeRoundStyle::SimpleLowPress
                && probe_squad[m_idx].role == ResolvedRole::PrimaryCore
                && (stepper.world.sp_milli >= 100_000 || matrix_primed_off_elem)
            {
                let my_elem = probe_squad[m_idx].panel.report.element;
                let has_off_elem = stepper
                    .world
                    .target
                    .inflict_elem
                    .is_some_and(|e| e != my_elem && stepper.world.target.inflict_stacks > 0);
                if !has_off_elem
                    && !matrix_primed_off_elem
                    && let Some(off_idx) = (0..probe_squad.len()).find(|&oi| {
                        oi != m_idx
                            && profiles[oi]
                                .battle
                                .applies_arts_elem
                                .is_some_and(|e| e != my_elem)
                    })
                {
                    let prime_inst = make_inst(
                        &mut seq_id,
                        &probe_squad[off_idx],
                        InstructionActionKind::Battle,
                        None,
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    );
                    let pp_idx = prog.len();
                    if stepper.step_instruction(
                        pp_idx,
                        &prime_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        prog.push(prime_inst);
                        matrix_primed_off_elem = true;
                        fs_at_last_matrix_push = stepper.final_strikes_completed();
                        stepper.advance_by_combat_ms(480);
                    }
                }

                if stepper.world.sp_milli >= 100_000 || matrix_primed_off_elem {
                    stepper.describe_slot_moves(m_idx, false, &mut move_scratch);
                    let derived_b = move_scratch.items.iter().copied().find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_some()
                            && policy_mode_for(policies, m.derived_policy_key)
                                != DerivedMovePolicyMode::Forbid
                            && !matches!(
                                m.block,
                                Some(
                                    MoveBlock::Prerequisite { .. }
                                        | MoveBlock::AlreadyActive { .. }
                                        | MoveBlock::NeedsTargetState { .. }
                                )
                            )
                    });
                    let base_b = move_scratch.items.iter().copied().find(|m| {
                        m.action == InstructionActionKind::Battle
                            && m.derived_policy_key.is_none()
                            && !matches!(
                                m.block,
                                Some(
                                    MoveBlock::Prerequisite { .. }
                                        | MoveBlock::AlreadyActive { .. }
                                        | MoveBlock::NeedsTargetState { .. }
                                )
                            )
                    });
                    if let Some(chosen_b) = derived_b.or(base_b) {
                        let fid = if chosen_b.derived_policy_key.is_some() {
                            Some(chosen_b.form_id)
                        } else {
                            None
                        };
                        let mb_inst = make_inst(
                            &mut seq_id,
                            &probe_squad[m_idx],
                            InstructionActionKind::Battle,
                            fid,
                            CueConditionKind::OnReady,
                            0,
                            SectionKind::BurstPayoff,
                            0,
                        );
                        let mb_idx = prog.len();
                        if stepper.step_instruction(
                            mb_idx,
                            &mb_inst,
                            false,
                            &mut dummy_records,
                            &mut move_scratch,
                        ) {
                            prog.push(mb_inst);
                            matrix_battle_woven = true;
                            fs_at_last_matrix_push = stepper.final_strikes_completed();
                            stepper.advance_by_combat_ms(360);
                            let mut no_fs = 0u8;
                            let prev_len = prog.len();
                            drain_ready_zero_sp_moves(
                                &mut stepper,
                                probe_squad,
                                profiles,
                                synergy,
                                style,
                                false,
                                false,
                                &mut no_fs,
                                policies,
                                SectionKind::BurstPayoff,
                                0,
                                &mut seq_id,
                                &mut prog,
                                &mut dummy_records,
                                &mut move_scratch,
                            );
                            if prog.len() > prev_len {
                                fs_at_last_matrix_push = stepper.final_strikes_completed();
                            }
                        }
                    }
                }
            }

            stepper.describe_slot_moves(m_idx, false, &mut move_scratch);
            let p2_mv = move_scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::UltimateP2)
                .copied();
            match p2_mv.and_then(|m| m.block) {
                None if p2_mv.is_some() => {
                    for du_idx in std::mem::take(&mut deferred_short_ults) {
                        stepper.flush_now();
                        if stepper.world.slots[du_idx].energy_milli
                            >= stepper.world.slots[du_idx].ult_cost_milli
                            && stepper.world.clock.combat_ms
                                >= stepper.world.slots[du_idx].ult_cd_until_ms
                        {
                            let mut du_inst = make_inst(
                                &mut seq_id,
                                &probe_squad[du_idx],
                                InstructionActionKind::Ultimate,
                                None,
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::BurstPayoff,
                                0,
                            );
                            let dp_idx = prog.len();
                            if stepper.step_instruction(
                                dp_idx,
                                &du_inst,
                                false,
                                &mut dummy_records,
                                &mut move_scratch,
                            ) {
                                let fs_gap = stepper
                                    .final_strikes_completed()
                                    .saturating_sub(fs_at_last_matrix_push);
                                if fs_gap > 0 {
                                    du_inst.cue = CueConditionKind::AfterFinalStrike;
                                    du_inst.cue_value = 1;
                                }
                                prog.push(du_inst);
                                fs_at_last_matrix_push = stepper.final_strikes_completed();
                                stepper.advance_by_combat_ms(260);
                            }
                        }
                    }
                    let p2_inst = make_inst(
                        &mut seq_id,
                        &probe_squad[m_idx],
                        InstructionActionKind::UltimateP2,
                        Some("ult_p2"),
                        CueConditionKind::AfterP2Open,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    );
                    let p_idx = prog.len();
                    if stepper.step_instruction(
                        p_idx,
                        &p2_inst,
                        false,
                        &mut dummy_records,
                        &mut move_scratch,
                    ) {
                        prog.push(p2_inst);
                        stepper.advance_by_combat_ms(320);
                    }
                    break;
                }
                Some(MoveBlock::NeedsFinalStrikes { .. }) => {
                    stepper.advance_by_combat_ms(250);
                    let mut no_fs = 0u8;
                    let prev_len = prog.len();
                    drain_ready_zero_sp_moves(
                        &mut stepper,
                        probe_squad,
                        profiles,
                        synergy,
                        style,
                        false,
                        false,
                        &mut no_fs,
                        policies,
                        SectionKind::BurstPayoff,
                        0,
                        &mut seq_id,
                        &mut prog,
                        &mut dummy_records,
                        &mut move_scratch,
                    );
                    if prog.len() > prev_len {
                        fs_at_last_matrix_push = stepper.final_strikes_completed();
                    }
                }
                _ => break,
            }
        }
    }
    for du_idx in std::mem::take(&mut deferred_short_ults) {
        stepper.flush_now();
        if stepper.world.slots[du_idx].energy_milli >= stepper.world.slots[du_idx].ult_cost_milli
            && stepper.world.clock.combat_ms >= stepper.world.slots[du_idx].ult_cd_until_ms
        {
            let du_inst = make_inst(
                &mut seq_id,
                &probe_squad[du_idx],
                InstructionActionKind::Ultimate,
                None,
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            );
            let dp_idx = prog.len();
            if stepper.step_instruction(
                dp_idx,
                &du_inst,
                false,
                &mut dummy_records,
                &mut move_scratch,
            ) {
                prog.push(du_inst);
                stepper.advance_by_combat_ms(260);
            }
        }
    }

    // Drain any final post-Ult Combos or enhanced Battles (e.g. 明河 奔霆 after Ult!)
    if style != ChargeRoundStyle::SimpleLowPress {
        for (idx, s) in probe_squad.iter().enumerate() {
            stepper.describe_slot_moves(idx, false, &mut move_scratch);
            if let Some(enh_b) = move_scratch.items.iter().copied().find(|m| {
                m.action == InstructionActionKind::Battle
                    && m.form_id != "battle"
                    && m.derived_policy_key.is_none()
                    && m.block.is_none()
            }) {
                let eb_inst = make_inst(
                    &mut seq_id,
                    s,
                    InstructionActionKind::Battle,
                    Some(enh_b.form_id),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                );
                let p_idx = prog.len();
                if stepper.step_instruction(
                    p_idx,
                    &eb_inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(eb_inst);
                    stepper.advance_by_combat_ms(360);
                }
            }
        }
    }

    let mut no_fs = 0u8;
    drain_ready_zero_sp_moves(
        &mut stepper,
        probe_squad,
        profiles,
        synergy,
        style,
        false,
        false,
        &mut no_fs,
        policies,
        SectionKind::BurstPayoff,
        0,
        &mut seq_id,
        &mut prog,
        &mut dummy_records,
        &mut move_scratch,
    );

    // 2.4 Settle armed DamageRecordingPool (`祀` 收笔, `waits_for_inflight_damage = true`) after all burst payoffs!
    if let Some((pool_idx, close_fid)) = armed_pool_closer {
        let now = stepper.world.clock.combat_ms;
        let pool_still_open = stepper
            .world
            .target
            .damage_pools
            .iter()
            .any(|p| p.owner_slot == pool_idx as u8 && p.expires_combat_ms > now);
        if pool_still_open {
            let close_inst = make_inst(
                &mut seq_id,
                &probe_squad[pool_idx],
                InstructionActionKind::Battle,
                Some(close_fid),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            );
            let p_idx = prog.len();
            if stepper.step_instruction(
                p_idx,
                &close_inst,
                false,
                &mut dummy_records,
                &mut move_scratch,
            ) {
                prog.push(close_inst);
            }
        }
    }

    // In Timed mode, if significant combat window remains, fill remaining seconds with clean skill/combo weaves
    if let Some(h) = horizon_ms {
        let mut guard = 0u8;
        while stepper.world.clock.combat_ms + 1_800 < h && guard < 8 {
            guard += 1;
            let mut no_fs = 0u8;
            drain_ready_zero_sp_moves(
                &mut stepper,
                probe_squad,
                profiles,
                synergy,
                style,
                false,
                false,
                &mut no_fs,
                policies,
                SectionKind::ChargeTail,
                k_rounds.saturating_add(1),
                &mut seq_id,
                &mut prog,
                &mut dummy_records,
                &mut move_scratch,
            );
            let picked = (0..probe_squad.len()).find(|&idx| {
                probe_squad[idx].role != ResolvedRole::PureSupport
                    && stepper.world.sp_milli >= profiles[idx].battle.sp_cost_milli.max(100_000)
            });
            if let Some(b_idx) = picked {
                let inst = make_inst(
                    &mut seq_id,
                    &probe_squad[b_idx],
                    InstructionActionKind::Battle,
                    None,
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::ChargeTail,
                    k_rounds.saturating_add(1),
                );
                let p_idx = prog.len();
                if stepper.step_instruction(
                    p_idx,
                    &inst,
                    false,
                    &mut dummy_records,
                    &mut move_scratch,
                ) {
                    prog.push(inst);
                    stepper.advance_by_combat_ms(400);
                    continue;
                }
            }
            stepper.advance_by_combat_ms(1_200);
        }
    }

    if prog.is_empty() {
        return None;
    }

    // In Sustained mode, reject 0-Ultimate stubs where PrimaryCore never charged its Ultimate!
    if scenario == ScenarioMode::Sustained
        && probe_squad.iter().enumerate().any(|(idx, s)| {
            s.role == ResolvedRole::PrimaryCore && stepper.world.slots[idx].stats.ult_casts == 0
        })
    {
        return None;
    }

    // Compute round uniformity metadata
    let mut rounds: Vec<Vec<(u8, InstructionActionKind, Option<String>)>> = Vec::new();
    for inst in &prog {
        if matches!(inst.section, SectionKind::ChargeLoop | SectionKind::ChargeTail) {
            let r_idx = inst.loop_round.saturating_sub(1) as usize;
            if rounds.len() <= r_idx {
                rounds.resize_with(r_idx + 1, Vec::new);
            }
            rounds[r_idx].push((inst.slot, inst.action, inst.form_id.clone()));
        }
    }
    let non_empty_rounds: Vec<_> = rounds.into_iter().filter(|r| !r.is_empty()).collect();
    let charge_repeat_count = non_empty_rounds.len() as u8;
    let has_tail_variation =
        charge_repeat_count > 1 && !non_empty_rounds.windows(2).all(|w| w[0] == w[1]);

    Some(SynthesizedProgram {
        program: prog,
        charge_repeat_count,
        has_tail_variation,
    })
}

fn build_uniform_loop_variant(
    cand: &SynthesizedProgram,
    probe_squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
) -> Option<SynthesizedProgram> {
    if scenario != ScenarioMode::Sustained
        || cand.charge_repeat_count < 2
        || !cand.has_tail_variation
    {
        return None;
    }

    // Group charging instructions by round
    let mut by_round: Vec<Vec<&ProgramInstruction>> = Vec::new();
    let mut burst_steps: Vec<&ProgramInstruction> = Vec::new();
    for inst in &cand.program {
        if matches!(inst.section, SectionKind::ChargeLoop | SectionKind::ChargeTail) {
            let r_idx = inst.loop_round.saturating_sub(1) as usize;
            if by_round.len() <= r_idx {
                by_round.resize_with(r_idx + 1, Vec::new);
            }
            by_round[r_idx].push(inst);
        } else {
            burst_steps.push(inst);
        }
    }
    let non_empty: Vec<Vec<&ProgramInstruction>> =
        by_round.into_iter().filter(|r| !r.is_empty()).collect();
    if non_empty.len() < 2 {
        return None;
    }

    // Keep the common subsequence of Round 0 steps that occur in every charging round!
    let mut template: Vec<&ProgramInstruction> = Vec::new();
    let mut used_in_other: Vec<Vec<bool>> = non_empty
        .iter()
        .skip(1)
        .map(|r| vec![false; r.len()])
        .collect();
    for &step0 in &non_empty[0] {
        let mut match_positions = Vec::with_capacity(used_in_other.len());
        for (o_idx, other_r) in non_empty.iter().skip(1).enumerate() {
            if let Some(pos) = other_r.iter().enumerate().position(|(p, x)| {
                !used_in_other[o_idx][p]
                    && x.slot == step0.slot
                    && x.action == step0.action
                    && x.form_id == step0.form_id
            }) {
                match_positions.push((o_idx, pos));
            }
        }
        if match_positions.len() == used_in_other.len() {
            for (o_idx, pos) in match_positions {
                used_in_other[o_idx][pos] = true;
            }
            template.push(step0);
        }
    }
    if template.is_empty() {
        return None;
    }

    let k = non_empty.len() as u8;
    let mut uniform_prog = Vec::with_capacity(template.len() * (k as usize) + burst_steps.len());
    let mut seq = 0u32;
    for r in 1..=k {
        for &t in &template {
            seq += 1;
            let mut cl = t.clone();
            cl.id = format!("step_{seq}");
            cl.section = SectionKind::ChargeLoop;
            cl.loop_round = r;
            uniform_prog.push(cl);
        }
    }
    for &b in &burst_steps {
        seq += 1;
        let mut cl = b.clone();
        cl.id = format!("step_{seq}");
        uniform_prog.push(cl);
    }

    let (clean_prog, sim) = sanitize_candidate_via_dry_run(
        probe_squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        uniform_prog,
    );
    if sim.any_blocked
        || probe_squad.iter().enumerate().any(|(idx, s)| {
            s.role == ResolvedRole::PrimaryCore && sim.world.slots[idx].stats.ult_casts == 0
        })
    {
        return None;
    }

    // Re-check whether sanitized rounds remained strictly identical!
    let mut rounds: Vec<Vec<(u8, InstructionActionKind, Option<String>)>> = Vec::new();
    for inst in &clean_prog {
        if matches!(inst.section, SectionKind::ChargeLoop | SectionKind::ChargeTail) {
            let r_idx = inst.loop_round.saturating_sub(1) as usize;
            if rounds.len() <= r_idx {
                rounds.resize_with(r_idx + 1, Vec::new);
            }
            rounds[r_idx].push((inst.slot, inst.action, inst.form_id.clone()));
        }
    }
    let non_empty_clean: Vec<_> = rounds.into_iter().filter(|r| !r.is_empty()).collect();
    let charge_repeat_count = non_empty_clean.len() as u8;
    let has_tail_variation =
        charge_repeat_count > 1 && !non_empty_clean.windows(2).all(|w| w[0] == w[1]);
    if has_tail_variation {
        return None;
    }

    Some(SynthesizedProgram {
        program: clean_prog,
        charge_repeat_count,
        has_tail_variation: false,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn generate_candidate_programs(
    squad: &[SquadSlotStatic],
    max_domain_eff: &[f64],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    tier: TierKey,
    derived_policies: &[DerivedPolicyEntry],
) -> Vec<SynthesizedProgram> {
    if squad.is_empty() {
        return Vec::new();
    }

    let (synergy, profiles) = analyze_squad_capabilities(squad);

    // Construct a probe squad with each slot's max reachable domain charge efficiency
    // so live `SimStepper` synthesis discovers all Ultimates reachable after gear optimization!
    let mut max_probe_squad = squad.to_vec();
    for (idx, s) in max_probe_squad.iter_mut().enumerate() {
        if let Some(&max_eff) = max_domain_eff.get(idx) {
            s.panel.report.ult_charge_eff = s.panel.report.ult_charge_eff.max(max_eff);
        }
    }

    let mut full_mask = 0u8;
    let mut core_and_aura_mask = 0u8;
    let mut has_primary = false;
    for (idx, s) in squad.iter().enumerate() {
        if slot_wants_ult_in_burst(idx, s, &profiles[idx], derived_policies, true) {
            full_mask |= 1u8 << idx;
        }
        if slot_wants_ult_in_burst(idx, s, &profiles[idx], derived_policies, false) {
            core_and_aura_mask |= 1u8 << idx;
        }
        if s.role == ResolvedRole::PrimaryCore {
            has_primary = true;
        }
    }
    if !has_primary {
        full_mask |= 1;
        core_and_aura_mask |= 1;
    }

    let mut ult_masks = if tier == TierKey::Easy && core_and_aura_mask != full_mask {
        vec![core_and_aura_mask]
    } else {
        vec![full_mask]
    };
    // Also test dropping the single highest-ult-cost SubCore (>=160 cost in Standard/Limit, or any non-PrimaryCore in Easy)
    if let Some((drop_idx, _)) = squad
        .iter()
        .enumerate()
        .filter(|&(i, s)| {
            s.role != ResolvedRole::PrimaryCore
                && ((tier == TierKey::Easy
                    && (s.role == ResolvedRole::PureSupport
                        || s.panel.ult_cost_milli >= 130_000))
                    || (s.role == ResolvedRole::SubCore && s.panel.ult_cost_milli >= 160_000))
                && (full_mask & (1u8 << i)) != 0
                && !matches!(
                    policy_mode_for(derived_policies, profiles[i].post_ult_policy),
                    DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                )
        })
        .max_by_key(|(_, s)| s.panel.ult_cost_milli)
    {
        let trimmed = full_mask & !(1u8 << drop_idx);
        if trimmed != 0 && !ult_masks.contains(&trimmed) {
            ult_masks.push(trimmed);
        }
    }

    let max_primary_ult_cost = squad
        .iter()
        .filter(|s| s.role == ResolvedRole::PrimaryCore)
        .map(|s| s.panel.ult_cost_milli)
        .max()
        .unwrap_or(100_000);

    let round_counts: &[u8] = match scenario {
        ScenarioMode::HotBurst => &[0],
        ScenarioMode::Timed => &[1, 2],
        ScenarioMode::Sustained => match squad.len() {
            1 => &[2, 3, 4, 6, 8, 10],
            2 => &[1, 2, 3, 4, 6],
            _ => {
                if max_primary_ult_cost >= 180_000 {
                    &[2, 3, 4]
                } else {
                    &[1, 2, 3, 4]
                }
            }
        },
    };

    let mut seen_sigs: FxHashSet<Vec<(u8, InstructionActionKind, Option<String>)>> =
        FxHashSet::default();
    let mut out = Vec::with_capacity(16);

    let mut push_styles =
        |styles: &[ChargeRoundStyle], masks: &[u8], out_buf: &mut Vec<SynthesizedProgram>| {
            for &k in round_counts {
                for &style in styles {
                    for &umask in masks {
                        if let Some(cand) = synthesize_single_trajectory(
                            &max_probe_squad,
                            &profiles,
                            synergy,
                            target,
                            scenario,
                            horizon_ms,
                            ctrl_slot,
                            tier,
                            derived_policies,
                            k,
                            style,
                            umask,
                        ) {
                            if style == ChargeRoundStyle::SimpleLowPress
                                && let Some(uni) = build_uniform_loop_variant(
                                    &cand,
                                    &max_probe_squad,
                                    target,
                                    scenario,
                                    horizon_ms,
                                    ctrl_slot,
                                )
                            {
                                let usig: Vec<_> = uni
                                    .program
                                    .iter()
                                    .map(|p| (p.slot, p.action, p.form_id.clone()))
                                    .collect();
                                if seen_sigs.insert(usig) {
                                    out_buf.push(uni);
                                }
                            }
                            let sig: Vec<_> = cand
                                .program
                                .iter()
                                .map(|p| (p.slot, p.action, p.form_id.clone()))
                                .collect();
                            if seen_sigs.insert(sig) {
                                out_buf.push(cand);
                            }
                        }
                    }
                }
            }
        };

    match tier {
        TierKey::Easy => {
            push_styles(&[ChargeRoundStyle::SimpleLowPress], &ult_masks, &mut out);
            if out.is_empty() && core_and_aura_mask != full_mask {
                push_styles(&[ChargeRoundStyle::SimpleLowPress], &[full_mask], &mut out);
            }
            if out.is_empty() {
                push_styles(&[ChargeRoundStyle::SynergyBalanced], &[full_mask], &mut out);
            }
        }
        TierKey::Standard | TierKey::Limit => {
            let adv_styles = [
                ChargeRoundStyle::SynergyBalanced,
                ChargeRoundStyle::CompactPreBurstTail,
                ChargeRoundStyle::Round1ChainLean,
                ChargeRoundStyle::BatteryFast,
            ];
            push_styles(&adv_styles, &ult_masks, &mut out);
            if out.is_empty() && core_and_aura_mask != full_mask {
                push_styles(&adv_styles, &[core_and_aura_mask], &mut out);
            }
        }
    }

    // Fallback safety: guarantee at least 1 candidate even on 1-operator or 3s timed edge cases
    if out.is_empty() {
        let mut seq_id = 0u32;
        let s0 = &squad[0];
        let fallback_inst = ProgramInstruction {
            id: {
                seq_id += 1;
                format!("step_{seq_id}")
            },
            slot: s0.slot,
            operator_id: s0.operator_id.clone(),
            operator_name: s0.operator_name.clone(),
            action: if scenario == ScenarioMode::HotBurst {
                InstructionActionKind::Ultimate
            } else {
                InstructionActionKind::Hold
            },
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: if scenario == ScenarioMode::HotBurst {
                None
            } else {
                Some(HoldKind::CustomDuration)
            },
            hold_ms: if scenario == ScenarioMode::HotBurst {
                None
            } else {
                Some(2000)
            },
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        };
        out.push(SynthesizedProgram {
            program: vec![fallback_inst],
            charge_repeat_count: 0,
            has_tail_variation: false,
        });
    }

    out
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
