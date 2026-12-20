use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, HoldKind,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind,
    TargetInput, TierKey,
};
use crate::combat::engine::scheduler::{SimulationResult, execute_program};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{ComboTriggerRule, MoveDescriptor, MoveList, TacticalContract};
use crate::combat::plan::contract::SquadContractGraph;

#[derive(Clone, Debug)]
pub struct CandidateProgram {
    pub program: Vec<ProgramInstruction>,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
}

fn policy_mode_for(
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    key: Option<&str>,
) -> DerivedMovePolicyMode {
    let Some(k) = key else {
        return DerivedMovePolicyMode::Auto;
    };
    policies
        .get(k)
        .copied()
        .unwrap_or(DerivedMovePolicyMode::Auto)
}

fn allow_derived_move(
    tier: TierKey,
    mode: DerivedMovePolicyMode,
    ergonomics_cost: u16,
    used_in_round: u8,
) -> bool {
    match mode {
        DerivedMovePolicyMode::Forbid => false,
        DerivedMovePolicyMode::Prefer => true,
        DerivedMovePolicyMode::OncePerRound => used_in_round == 0,
        DerivedMovePolicyMode::Auto => {
            used_in_round == 0
                && match tier {
                    TierKey::Easy => ergonomics_cost <= 8,
                    TierKey::Standard => ergonomics_cost <= 20,
                    TierKey::Limit => true,
                }
        }
    }
}

fn mk_inst(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    dense_slot: u8,
    action: InstructionActionKind,
    form_id: Option<&str>,
    cue: CueConditionKind,
    cue_value: u8,
    section: SectionKind,
    loop_round: u8,
) -> ProgramInstruction {
    *seq_id += 1;
    let (fslot, op_id, op_name) = squad
        .get(dense_slot as usize)
        .map(|s| (s.slot, s.operator_id.clone(), s.operator_name.clone()))
        .unwrap_or((dense_slot, String::new(), String::new()));
    ProgramInstruction {
        id: format!("p{}", *seq_id),
        slot: fslot,
        operator_id: op_id,
        operator_name: op_name,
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

fn mk_hold_inst(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    dense_slot: u8,
    hold_ms: u32,
    section: SectionKind,
) -> ProgramInstruction {
    let mut inst = mk_inst(
        seq_id,
        squad,
        dense_slot,
        InstructionActionKind::Hold,
        Some("hold"),
        CueConditionKind::Immediate,
        0,
        section,
        0,
    );
    inst.hold_kind = Some(HoldKind::CustomDuration);
    inst.hold_ms = Some(hold_ms);
    inst
}

#[allow(clippy::too_many_arguments)]
fn weave_derived_followups(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
    tier: TierKey,
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    used_in_round: &mut FxHashMap<&'static str, u8>,
    trigger_slot: u8,
    trigger_action: InstructionActionKind,
    section: SectionKind,
    round_idx: u8,
    out: &mut Vec<ProgramInstruction>,
) {
    let has_ally_cc_trigger = (0..squad.len() as u8).any(|sl| {
        sl != trigger_slot
            && (graph.slot_produces_phys_break_on_battle(sl)
                || graph
                    .slot_consumes_infliction_for_anomaly(sl)
                    .is_some_and(|(_, _, anom)| {
                        matches!(anom, crate::combat::operators::ArtsAnomalyKind::Frozen)
                    }))
    });
    let snapshot_used = used_in_round.clone();
    for ac in &graph.items {
        if ac.slot != trigger_slot {
            continue;
        }
        if let TacticalContract::DerivedFollowUp {
            trigger_action: ta,
            follow_action,
            follow_form_id,
            policy_key,
            ergonomics_cost,
        } = ac.contract
            && ta == trigger_action
        {
            let cnt = snapshot_used.get(policy_key).copied().unwrap_or(0);
            let mode = policy_mode_for(policies, Some(policy_key));
            if policy_key == "mimino_unit_detonate"
                && mode == DerivedMovePolicyMode::Auto
                && has_ally_cc_trigger
            {
                continue;
            }
            let eff_cost = if policy_key == "mimino_unit_detonate"
                && mode == DerivedMovePolicyMode::Auto
                && !has_ally_cc_trigger
            {
                6
            } else {
                ergonomics_cost
            };
            if allow_derived_move(tier, mode, eff_cost, cnt) {
                *used_in_round.entry(policy_key).or_insert(0) += 1;
                out.push(mk_inst(
                    seq_id,
                    squad,
                    trigger_slot,
                    follow_action,
                    Some(follow_form_id),
                    CueConditionKind::OnReady,
                    0,
                    section,
                    round_idx,
                ));
                // If this derived follow-up consumes Physical Break (e.g. `弭弗 追形`), weave `OnPhysBreakConsumed`
                // responders (`骏卫 盈月邀击`, +35 SP) immediately so recovered SP funds subsequent stages (`开天`)!
                let follow_consumes_break = graph.items.iter().any(|bc| {
                    bc.slot == trigger_slot
                        && matches!(
                            bc.contract,
                            TacticalContract::ConsumesPhysBreak {
                                action,
                                form_id,
                                ..
                            } if action == follow_action && form_id == follow_form_id
                        )
                });
                if follow_consumes_break {
                    for rslot in 0..(squad.len() as u8) {
                        if rslot != trigger_slot
                            && matches!(
                                graph.combo_trigger_for_slot(rslot),
                                Some(ComboTriggerRule::OnPhysBreakConsumed)
                            )
                        {
                            let rfslot = squad[rslot as usize].slot;
                            if !out.iter().any(|x| {
                                x.slot == rfslot && x.action == InstructionActionKind::Combo
                            }) {
                                out.push(mk_inst(
                                    seq_id,
                                    squad,
                                    rslot,
                                    InstructionActionKind::Combo,
                                    Some("combo"),
                                    CueConditionKind::OnReady,
                                    0,
                                    section,
                                    round_idx,
                                ));
                                for aslot in 0..(squad.len() as u8) {
                                    if aslot != rslot
                                        && matches!(
                                            graph.combo_trigger_for_slot(aslot),
                                            Some(ComboTriggerRule::OnAllyCombo)
                                        )
                                    {
                                        let afslot = squad[aslot as usize].slot;
                                        if !out.iter().any(|x| {
                                            x.slot == afslot
                                                && x.action == InstructionActionKind::Combo
                                        }) {
                                            out.push(mk_inst(
                                                seq_id,
                                                squad,
                                                aslot,
                                                InstructionActionKind::Combo,
                                                Some("combo"),
                                                CueConditionKind::OnReady,
                                                0,
                                                section,
                                                round_idx,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn build_stance_opener_prefix(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
) -> Vec<ProgramInstruction> {
    let mut prefix = Vec::new();
    for ac in &graph.items {
        if let TacticalContract::StanceOpenerAndToggle { enter_form_id, .. } = ac.contract {
            let fslot = squad[ac.slot as usize].slot;
            if !prefix.iter().any(|x: &ProgramInstruction| {
                x.slot == fslot && x.action == InstructionActionKind::Battle
            }) {
                prefix.push(mk_inst(
                    seq_id,
                    squad,
                    ac.slot,
                    InstructionActionKind::Battle,
                    Some(enter_form_id),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::Opener,
                    0,
                ));
            }
        }
    }
    prefix
}

/// Inspects live operator moves at the current world snapshot.
fn query_slot_moves(
    world: &WorldState,
    squad: &[SquadSlotStatic],
    slot_idx: usize,
) -> Vec<MoveDescriptor> {
    let mut list = MoveList::default();
    let has_fn = |k: &str| world.has_buff_key(k);
    let view = world.make_world_view(slot_idx, squad, &has_fn);
    squad[slot_idx]
        .kit
        .describe_moves(&world.slots[slot_idx].local_state, view, &mut list);
    list.items
}

/// Orders battle-skill producers for a charging round solely from TacticalContracts & Role.
fn rank_charge_battle_slots(
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    variant: u8,
) -> Vec<u8> {
    let dom = graph.dominant_elem;
    let wants_pure_dom_stacks = dom.is_spell()
        && (0..squad.len() as u8).any(|sl| {
            graph
                .slot_consumes_infliction_on_combo(sl)
                .is_some_and(|(e, _, _)| e == dom)
        });
    let wants_cross_corrupt = graph.wants_cross_corrupt();
    let has_hybrid_break_combo = graph.has_hybrid_break_combo();
    let wants_any_spell_hybrid = graph.wants_any_spell_for_hybrid_combo();
    let any_battle_inflict_consumer =
        (0..squad.len() as u8).any(|sl| graph.slot_consumes_infliction_for_anomaly(sl).is_some());

    let mut scored: Vec<(u8, i32)> = Vec::with_capacity(squad.len());

    for (i, s) in squad.iter().enumerate() {
        let slot = i as u8;
        if graph.slot_is_unproductive_pure_support_battle(squad, slot) {
            continue;
        }
        let has_stance_toggle = graph.items.iter().any(|ac| {
            ac.slot == slot && matches!(ac.contract, TacticalContract::StanceOpenerAndToggle { .. })
        });
        if has_stance_toggle {
            continue;
        }
        let mut score = 0i32;
        let consumes_inflict_for_anom = graph.slot_consumes_infliction_for_anomaly(slot).is_some();
        let consumes_phys_break = graph.slot_consumes_phys_break(slot).is_some();

        // Check contracts on Battle skill
        for ac in &graph.items {
            if ac.slot != slot {
                continue;
            }
            match ac.contract {
                TacticalContract::SpBattery {
                    action: InstructionActionKind::Battle,
                    net_sp_gain_milli,
                } => {
                    // Refunding / SP-positive battle skills are high priority, EXCEPT Physical Break consumers
                    // (`骏卫 粉碎阵线`) which must run AFTER Break producers (`黎风`, `陈千语`) build stacks!
                    if consumes_phys_break {
                        score += 45;
                    } else {
                        score += 205 + (net_sp_gain_milli / 1000) as i32;
                    }
                }
                TacticalContract::ProducesInfliction {
                    action: InstructionActionKind::Battle,
                    elem,
                    needs_final_strike_followup,
                    ..
                } => {
                    if elem == dom {
                        score += 250;
                    } else if elem.is_spell() && dom.is_spell() {
                        if wants_pure_dom_stacks {
                            score -= 340;
                        } else if wants_cross_corrupt {
                            // Cross-element primer MUST apply BEFORE Natural applicator so incoming Natural triggers Corrupt!
                            score += 390;
                        } else if wants_any_spell_hybrid {
                            score += 185;
                        } else {
                            score -= 180;
                        }
                    } else if elem.is_spell() && wants_any_spell_hybrid {
                        score += 185;
                    }
                    if needs_final_strike_followup {
                        score += 65; // Arm early so Final Strike lands while ally casts!
                    }
                }
                TacticalContract::ConsumesInflictionForAnomaly {
                    action: InstructionActionKind::Battle,
                    ..
                } => {
                    // Run AFTER pure infliction producers in the same round so 2-3 stacks are consumed!
                    score += 115;
                }
                TacticalContract::ProducesPhysBreak {
                    action: InstructionActionKind::Battle,
                    stacks_added,
                } => {
                    if matches!(
                        graph.combo_trigger_for_slot(slot),
                        Some(ComboTriggerRule::OnTargetControlledAfterBattleArm)
                    ) {
                        // Deployable unit (`米米诺 区域标记`) arms BEFORE ally CC/Break producers so incoming CC triggers 0-SP Combo!
                        score += 320;
                    } else if dom == Elem::Physical {
                        // Break producers MUST precede Break consumers (Crush / Fracture)!
                        score += 250 + (stacks_added as i32) * 35;
                    } else if has_hybrid_break_combo {
                        score += 175 + (stacks_added as i32) * 25;
                    } else {
                        score += 40;
                    }
                }
                TacticalContract::ConsumesPhysBreak {
                    action: InstructionActionKind::Battle,
                    kind,
                    ..
                } => {
                    if dom == Elem::Physical {
                        score += match kind {
                            crate::combat::operators::PhysAnomalyKind::Fracture => 165,
                            _ => 125,
                        };
                    }
                }
                TacticalContract::PayoffAnchor {
                    action: InstructionActionKind::Battle,
                    priority,
                    ..
                } => {
                    // Finisher battle skills (e.g. 4-Molten 焚灭) run AFTER stack builders in each round!
                    score += (priority as i32) / 7;
                }
                TacticalContract::ProvidesTimedBuff {
                    action: InstructionActionKind::Battle,
                    is_damage_pool,
                    ..
                } => {
                    let arms_combo = matches!(
                        graph.combo_trigger_for_slot(slot),
                        Some(ComboTriggerRule::OnFinalStrike {
                            requires_battle_arm: true,
                            ..
                        })
                    );
                    if arms_combo {
                        // e.g. 赛希 分布式拒绝服务 arms 2 orbs -> triggers 压力测试 (+1 Cryst + team spell amp)!
                        score += if any_battle_inflict_consumer || variant >= 1 {
                            220
                        } else {
                            160
                        };
                    } else if is_damage_pool {
                        // Damage-recording pool openers (`祀 河山共影`) settle any prior pool without loss,
                        // open a fresh 20s 13% true-damage pool for every subsequent hit in the round, and
                        // immediately apply Slot-01 infliction without waiting for a Final Strike — MUST open first!
                        score += 600;
                    } else if dom == Elem::Physical {
                        score += 85;
                    } else {
                        score -= 35;
                    }
                }
                TacticalContract::DerivedFollowUp {
                    trigger_action: InstructionActionKind::Battle,
                    policy_key,
                    ..
                } => {
                    if matches!(
                        policy_mode_for(policies, Some(policy_key)),
                        DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                    ) {
                        score += 180;
                    }
                }
                _ => {}
            }
        }

        if s.role == ResolvedRole::PrimaryCore && !consumes_inflict_for_anom {
            let needs_conduct_anomaly = graph.items.iter().any(|ac| {
                ac.slot == slot
                    && matches!(
                        ac.contract,
                        TacticalContract::PayoffAnchor {
                            requires_anomaly_on_target: Some(
                                crate::combat::operators::ArtsAnomalyKind::Conduct
                            ),
                            ..
                        }
                    )
            });
            score += if needs_conduct_anomaly {
                245
            } else if consumes_phys_break {
                55
            } else {
                75
            };
        } else if s.role == ResolvedRole::SubCore {
            score += 25;
        }

        // Variant 1/2 explores alternate producer ordering
        if variant == 1 && i % 2 == 1 {
            score += 55;
        } else if variant == 2 && i >= 2 {
            score += 70;
        }
        scored.push((slot, score));
    }

    scored.sort_by(|a, b| b.1.cmp(&a.1));
    scored.into_iter().map(|(s, _)| s).collect()
}

fn push_combo_plus_ally_chains(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
    dummy_world: &WorldState,
    tier: TierKey,
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    used_in_round: &mut FxHashMap<&'static str, u8>,
    cslot: u8,
    cue: CueConditionKind,
    cue_val: u8,
    section: SectionKind,
    round_idx: u8,
    allow_followups: bool,
    out: &mut Vec<ProgramInstruction>,
) -> bool {
    let cs = &squad[cslot as usize];
    if out
        .iter()
        .any(|x| x.slot == cs.slot && x.action == InstructionActionKind::Combo)
    {
        return false;
    }
    let cmoves = query_slot_moves(dummy_world, squad, cslot as usize);
    let Some(cmv) = cmoves
        .iter()
        .find(|m| m.action == InstructionActionKind::Combo)
    else {
        return false;
    };
    if cs.role == ResolvedRole::PureSupport && cmv.consumes_team_reaction_for_self {
        return false;
    }

    // If this Combo triggers `arcane_prison_detonate` (100 SP inside 4s prison), wait `AfterFinalStrike(1)`
    // inside the 4s combo prompt first so SP refills before the 4s prison timer starts!
    let wants_fs_sp_bridge = allow_followups
        && graph.items.iter().any(|ac| {
            ac.slot == cslot
                && matches!(
                    ac.contract,
                    TacticalContract::DerivedFollowUp {
                        trigger_action: InstructionActionKind::Combo,
                        policy_key: "arcane_prison_detonate",
                        ergonomics_cost,
                        ..
                    } if allow_derived_move(
                        tier,
                        policy_mode_for(policies, Some("arcane_prison_detonate")),
                        ergonomics_cost,
                        used_in_round.get("arcane_prison_detonate").copied().unwrap_or(0),
                    )
                )
        });
    let (final_cue, final_val) = if wants_fs_sp_bridge {
        (CueConditionKind::AfterFinalStrike, 1)
    } else {
        (cue, cue_val)
    };

    out.push(mk_inst(
        seq_id,
        squad,
        cslot,
        InstructionActionKind::Combo,
        Some(cmv.form_id),
        final_cue,
        final_val,
        section,
        round_idx,
    ));

    if allow_followups {
        weave_derived_followups(
            seq_id,
            squad,
            graph,
            tier,
            policies,
            used_in_round,
            cslot,
            InstructionActionKind::Combo,
            section,
            round_idx,
            out,
        );
    }

    // Chain `OnAllyCombo` responders (e.g. 管理员 锁闭序列)!
    for aslot in 0..(squad.len() as u8) {
        if aslot != cslot
            && matches!(
                graph.combo_trigger_for_slot(aslot),
                Some(ComboTriggerRule::OnAllyCombo)
            )
        {
            let afslot = squad[aslot as usize].slot;
            if !out
                .iter()
                .any(|x| x.slot == afslot && x.action == InstructionActionKind::Combo)
            {
                out.push(mk_inst(
                    seq_id,
                    squad,
                    aslot,
                    InstructionActionKind::Combo,
                    Some("combo"),
                    CueConditionKind::OnReady,
                    0,
                    section,
                    round_idx,
                ));
            }
        }
    }
    true
}

/// Builds a single charging round (`battles_per_round` Battle skills + optional extra core Battle + triggered Combos).
#[allow(clippy::too_many_arguments)]
fn build_single_charge_round(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
    tier: TierKey,
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    battle_order: &[u8],
    battles_per_round: usize,
    round_idx: u8,
    total_rounds: u8,
    is_tail_before_burst: bool,
    extra_core_battle: bool,
) -> Vec<ProgramInstruction> {
    let mut round = Vec::new();
    let section = if is_tail_before_burst {
        SectionKind::ChargeTail
    } else {
        SectionKind::ChargeLoop
    };

    let dummy_target = TargetInput {
        enemy_id: String::new(),
        level: 90,
        def: 100.0,
        poise: 100.0,
        res: Default::default(),
    };
    let dummy_world = WorldState::new(squad, &dummy_target, ScenarioMode::Sustained, 0, false, 0);

    let dom = graph.dominant_elem;
    let wants_pure_dom_stacks = dom.is_spell()
        && (0..squad.len() as u8).any(|sl| {
            graph
                .slot_consumes_infliction_on_combo(sl)
                .is_some_and(|(e, _, _)| e == dom)
        });
    let has_fire_fs_absorber = dom == Elem::Fire
        && (0..squad.len() as u8).any(|sl| {
            matches!(
                graph.combo_trigger_for_slot(sl),
                Some(ComboTriggerRule::OnArtsAnomaly)
            ) && graph.items.iter().any(|ac| {
                ac.slot == sl
                    && matches!(
                        ac.contract,
                        TacticalContract::PayoffAnchor {
                            action: InstructionActionKind::Battle,
                            elem: Elem::Fire,
                            ..
                        }
                    )
            })
        });

    // Select which `battles_per_round` operators participate BEFORE sorting into causal execution order!
    // Otherwise a PrimaryCore reaction consumer (`伊冯 冰冰弹`, `莱万汀 焚灭`, `骏卫 粉碎阵线`) whose causal execution
    // position is at the END of the round would be dropped ahead of a PureSupport (`赛希`, `祀`) when `battles_per_round == 2`!
    let mut eligible_battles: Vec<(u8, &'static str, usize, i32)> = Vec::new();
    for (exec_rank, &slot) in battle_order.iter().enumerate() {
        if graph.slot_is_unproductive_pure_support_battle(squad, slot) {
            continue;
        }
        let has_stance_toggle = graph.items.iter().any(|ac| {
            ac.slot == slot && matches!(ac.contract, TacticalContract::StanceOpenerAndToggle { .. })
        });
        if has_stance_toggle {
            continue;
        }
        if wants_pure_dom_stacks {
            let applies_off_elem = graph.items.iter().any(|ac| {
                ac.slot == slot
                    && matches!(
                        ac.contract,
                        TacticalContract::ProducesInfliction {
                            action: InstructionActionKind::Battle,
                            elem,
                            ..
                        } if elem.is_spell() && elem != dom
                    )
            });
            if applies_off_elem {
                continue;
            }
        }
        let s = &squad[slot as usize];
        let moves = query_slot_moves(&dummy_world, squad, slot as usize);
        let Some(bmv) = moves
            .iter()
            .find(|m| m.action == InstructionActionKind::Battle && m.form_id == "battle")
            .or_else(|| {
                moves
                    .iter()
                    .find(|m| m.action == InstructionActionKind::Battle)
            })
        else {
            continue;
        };

        if s.role == ResolvedRole::PureSupport && bmv.consumes_team_reaction_for_self {
            continue;
        }
        if is_tail_before_burst && bmv.consumes_team_reaction_for_self {
            continue;
        }
        let pmode = policy_mode_for(policies, bmv.derived_policy_key);
        if bmv.derived_policy_key.is_some()
            && !allow_derived_move(tier, pmode, bmv.ergonomics_cost, 0)
        {
            continue;
        }

        // Participation priority when `battles_per_round < eligible_battles.len()`:
        // Keep PrimaryCore / SubCore / cross-element Corrupt primers & SP batteries first; trim PureSupport pool/orb setup first!
        let mut keep_prio = match s.role {
            ResolvedRole::PrimaryCore => 300,
            ResolvedRole::SubCore => 220,
            ResolvedRole::PureSupport => 100,
        };
        if graph.wants_cross_corrupt()
            && graph
                .slot_produces_infliction_on_battle(slot)
                .is_some_and(|(e, _)| e.is_spell() && e != dom)
        {
            keep_prio += 260;
        }
        let has_sp_battery = graph.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::SpBattery {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                )
        });
        if has_sp_battery {
            keep_prio += 50;
        }
        if matches!(
            graph.combo_trigger_for_slot(slot),
            Some(ComboTriggerRule::OnTargetControlledAfterBattleArm)
        ) {
            keep_prio += 130;
        }
        let has_battle_followup_chain = graph.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::DerivedFollowUp {
                        trigger_action: InstructionActionKind::Battle,
                        ..
                    }
                )
        });
        if s.role == ResolvedRole::PrimaryCore && has_battle_followup_chain {
            keep_prio += 120;
        }
        if graph.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::DerivedFollowUp {
                        trigger_action: InstructionActionKind::Battle,
                        policy_key,
                        ..
                    } if matches!(
                        policy_mode_for(policies, Some(policy_key)),
                        DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                    )
                )
        }) {
            keep_prio += 350;
        }
        if dom == Elem::Physical {
            let primary_has_multistage_break_consumer = squad.iter().enumerate().any(|(pi, ps)| {
                ps.role == ResolvedRole::PrimaryCore
                    && graph.slot_consumes_phys_break(pi as u8).is_some()
                    && graph.items.iter().any(|ac| {
                        ac.slot == pi as u8
                            && matches!(
                                ac.contract,
                                TacticalContract::DerivedFollowUp {
                                    trigger_action: InstructionActionKind::Battle,
                                    ..
                                }
                            )
                    })
            });
            let produces_break = graph.slot_produces_phys_break_on_battle(slot);
            let consumes_kind = graph.slot_consumes_phys_break(slot).map(|x| x.3);
            if produces_break {
                keep_prio += 160;
            }
            match consumes_kind {
                Some(crate::combat::operators::PhysAnomalyKind::Fracture)
                    if !primary_has_multistage_break_consumer =>
                {
                    keep_prio += 140;
                }
                Some(crate::combat::operators::PhysAnomalyKind::Crush)
                    if s.role != ResolvedRole::PrimaryCore
                        && !produces_break
                        && !has_sp_battery =>
                {
                    keep_prio -= 75;
                }
                _ => {}
            }
        }
        if graph.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::ProvidesTimedBuff {
                        action: InstructionActionKind::Battle,
                        is_damage_pool: true,
                        ..
                    }
                )
        }) {
            if round_idx == 0 {
                keep_prio += 135;
            } else {
                keep_prio -= 60;
            }
        }
        keep_prio -= (exec_rank as i32) * 5;
        eligible_battles.push((slot, bmv.form_id, exec_rank, keep_prio));
    }

    if eligible_battles.len() > battles_per_round {
        eligible_battles.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.2.cmp(&b.2)));
        eligible_battles.truncate(battles_per_round);
        eligible_battles.sort_by_key(|x| x.2);
    }
    let best_core_topup: Option<(u8, &'static str)> = eligible_battles
        .iter()
        .filter(|&&(sl, _, _, _)| squad[sl as usize].role == ResolvedRole::PrimaryCore)
        .max_by_key(|x| x.3)
        .or_else(|| {
            eligible_battles
                .iter()
                .filter(|&&(sl, _, _, _)| squad[sl as usize].role != ResolvedRole::PureSupport)
                .max_by_key(|x| x.3)
        })
        .map(|&(sl, fid, _, _)| (sl, fid));

    let mut chosen_battles: Vec<(u8, &'static str)> = eligible_battles
        .into_iter()
        .map(|(sl, fid, _, _)| (sl, fid))
        .collect();

    if !is_tail_before_burst
        && chosen_battles.len() < 2
        && chosen_battles.len() < battles_per_round
        && let Some(&first) = chosen_battles.first()
    {
        chosen_battles.push(first);
    }
    if extra_core_battle && let Some(core_pair) = best_core_topup {
        if let Some(pos) = chosen_battles.iter().rposition(|&p| p.0 == core_pair.0) {
            chosen_battles.insert(pos + 1, core_pair);
        } else {
            chosen_battles.push(core_pair);
        }
    }

    let mut prev_needed_final_strike = false;
    let mut active_spell_elem_in_round: Option<Elem> = None;
    let mut round_break_stacks: u8 = 0;
    let mut armed_orb_slots: Vec<u8> = Vec::new();
    let mut armed_cc_unit_slots: Vec<u8> = Vec::new();
    let mut used_in_round: FxHashMap<&'static str, u8> = FxHashMap::default();

    // Cross-element Corrupt + Prison Detonation backward-aligned parity (`智诀主C`):
    // - `hold_tail == true`: non-tail rounds detonate `囹圄` once per round (`dist % 2 == 0` runs `[佩丽卡, 诀 -> 应龙四式 -> 引爆囹圄]`;
    //   `dist % 2 == 1` runs `[诀 -> 应龙四式 -> 引爆囹圄, 佩丽卡]` clearing stacks to 0 via Conduct), and the final `is_tail_before_burst`
    //   round (`dist == 0`) runs `[佩丽卡, 诀]` to trigger fresh 22s Corrupt + 10s `动火用` (+50% Natural Dmg) right before BurstPayoff!
    if graph.wants_cross_corrupt() {
        let detonate_mode = policy_mode_for(policies, Some("arcane_prison_detonate"));
        let detonate_this_round =
            !is_tail_before_burst && allow_derived_move(tier, detonate_mode, 12, 0);
        let dist_from_burst = total_rounds.saturating_sub(1).saturating_sub(round_idx);
        if detonate_this_round {
            if dist_from_burst % 2 == 1 {
                chosen_battles.sort_by_key(|&(sl, _)| {
                    if squad[sl as usize].panel.report.element == Elem::Natural {
                        0u8
                    } else {
                        1u8
                    }
                });
            }
        } else {
            used_in_round.insert("arcane_prison_detonate", 1);
        }
    }

    for (b_idx, &(bslot, bform)) in chosen_battles.iter().enumerate() {
        let is_fire_battle_anchor = graph.items.iter().any(|ac| {
            ac.slot == bslot
                && matches!(
                    ac.contract,
                    TacticalContract::PayoffAnchor {
                        action: InstructionActionKind::Battle,
                        elem: Elem::Fire,
                        ..
                    }
                )
        });
        let cue = if prev_needed_final_strike || (has_fire_fs_absorber && is_fire_battle_anchor) {
            CueConditionKind::AfterFinalStrike
        } else {
            CueConditionKind::OnReady
        };
        let bfslot = squad[bslot as usize].slot;
        let combo_followup_form = graph.items.iter().find_map(|ac| {
            if ac.slot == bslot
                && let TacticalContract::DerivedFollowUp {
                    trigger_action: InstructionActionKind::Combo,
                    follow_action: InstructionActionKind::Battle,
                    follow_form_id,
                    ..
                } = ac.contract
            {
                Some(follow_form_id)
            } else {
                None
            }
        });
        let combo_already_opened_battle_stage =
            combo_followup_form.is_some_and(|fform| {
                round.iter().any(|x: &ProgramInstruction| {
                    x.slot == bfslot && x.action == InstructionActionKind::Combo
                }) && !round.iter().any(|x: &ProgramInstruction| {
                    x.slot == bfslot
                        && x.action == InstructionActionKind::Battle
                        && x.form_id.as_deref() == Some(fform)
                })
            });

        if combo_already_opened_battle_stage {
            // An earlier Combo in this round (e.g. `弭弗 拳出无悔`) already advanced `bslot` into stage-2 `追形`,
            // so consume that stage-2 -> stage-3 chain directly without emitting a redundant stage-1 `Battle("battle")`!
            weave_derived_followups(
                seq_id,
                squad,
                graph,
                tier,
                policies,
                &mut used_in_round,
                bslot,
                InstructionActionKind::Combo,
                section,
                round_idx,
                &mut round,
            );
            prev_needed_final_strike = false;
        } else {
            round.push(mk_inst(
                seq_id,
                squad,
                bslot,
                InstructionActionKind::Battle,
                Some(bform),
                cue,
                if cue == CueConditionKind::AfterFinalStrike {
                    1
                } else {
                    0
                },
                section,
                round_idx,
            ));
            prev_needed_final_strike = graph.slot_needs_final_strike_after_battle(bslot);

            if matches!(
                graph.combo_trigger_for_slot(bslot),
                Some(ComboTriggerRule::OnFinalStrike {
                    requires_battle_arm: true,
                    ..
                })
            ) && !armed_orb_slots.contains(&bslot)
            {
                armed_orb_slots.push(bslot);
            }
            if matches!(
                graph.combo_trigger_for_slot(bslot),
                Some(ComboTriggerRule::OnTargetControlledAfterBattleArm)
            ) && !armed_cc_unit_slots.contains(&bslot)
            {
                armed_cc_unit_slots.push(bslot);
            }

            if chosen_battles[..b_idx]
                .iter()
                .any(|&(prev_sl, _)| prev_sl == bslot)
            {
                for ac in &graph.items {
                    if ac.slot == bslot
                        && let TacticalContract::DerivedFollowUp {
                            trigger_action: InstructionActionKind::Battle,
                            policy_key,
                            ..
                        } = ac.contract
                    {
                        used_in_round.remove(policy_key);
                    }
                }
            }

            weave_derived_followups(
                seq_id,
                squad,
                graph,
                tier,
                policies,
                &mut used_in_round,
                bslot,
                InstructionActionKind::Battle,
                section,
                round_idx,
                &mut round,
            );
        }

        let produced_inflict = graph
            .slot_produces_infliction_on_battle(bslot)
            .map(|(e, _)| e);
        let consumed_for_anom = graph.slot_consumes_infliction_for_anomaly(bslot);
        let produced_break_stacks: u8 = graph
            .items
            .iter()
            .filter_map(|ac| {
                if ac.slot == bslot
                    && let TacticalContract::ProducesPhysBreak {
                        action: InstructionActionKind::Battle,
                        stacks_added,
                    } = ac.contract
                {
                    Some(stacks_added)
                } else {
                    None
                }
            })
            .sum();
        let produced_break = produced_break_stacks > 0;
        let consumed_break = graph.slot_consumes_phys_break(bslot).is_some();
        let has_jet = squad[bslot as usize].panel.weapon_passive.kind == WeaponProcKind::Jet;

        if produced_break {
            round_break_stacks = (round_break_stacks + produced_break_stacks).min(4);
        }
        if consumed_break {
            round_break_stacks = 0;
        }

        let mut triggered_anomaly = consumed_for_anom.is_some() || has_jet || is_fire_battle_anchor;
        let mut triggered_inflict_consume = consumed_for_anom.is_some();
        let mut consumed_spell_elem: Option<Elem> = consumed_for_anom.map(|(_, e, _)| e);
        let mut triggered_freeze_cc = consumed_for_anom.is_some_and(|(_, _, anom)| {
            matches!(anom, crate::combat::operators::ArtsAnomalyKind::Frozen)
        });

        if let Some(pe) = produced_inflict {
            if let Some(prev_e) = active_spell_elem_in_round
                && prev_e != pe
            {
                triggered_anomaly = true;
                triggered_inflict_consume = true;
                consumed_spell_elem = Some(prev_e);
                if pe == Elem::Cryst {
                    triggered_freeze_cc = true;
                }
                active_spell_elem_in_round = None;
            } else {
                active_spell_elem_in_round = Some(pe);
            }
        }
        if consumed_for_anom.is_some() {
            active_spell_elem_in_round = None;
        }

        // 1. Direct event-driven Combos (sorted so 1-Break responders like `陈千语 见天河` add +1 Break
        //    before 3/4-Break threshold responders like `弭弗 拳出无悔` / `大潘 加料！` check `round_break_stacks`!):
        let mut combo_slot_order: Vec<(u8, u8)> = (0..(squad.len() as u8))
            .map(|cs| {
                let min_b = match graph.combo_trigger_for_slot(cs) {
                    Some(ComboTriggerRule::OnPhysBreakApplied { min_stacks }) => min_stacks,
                    Some(ComboTriggerRule::OnTargetControlledAfterBattleArm) => 1,
                    _ => 2,
                };
                (cs, min_b)
            })
            .collect();
        combo_slot_order.sort_by_key(|&(_, mb)| mb);

        for (cslot, _) in combo_slot_order {
            if graph.slot_consumes_infliction_on_combo(cslot).is_some() {
                continue;
            }
            let should_weave = match graph.combo_trigger_for_slot(cslot) {
                Some(ComboTriggerRule::OnArtsInflictionApplied { elem_filter, .. }) => {
                    produced_inflict.is_some_and(|e| elem_filter.matches(e))
                }
                Some(ComboTriggerRule::OnPhysBreakApplied { min_stacks }) => {
                    let odd_round_long_cd = min_stacks >= 3
                        && round_idx % 2 == 1
                        && chosen_battles[b_idx + 1..]
                            .iter()
                            .any(|&(upcoming_sl, _)| upcoming_sl == cslot);
                    produced_break && !odd_round_long_cd && round_break_stacks >= min_stacks.min(3)
                }
                Some(ComboTriggerRule::OnPhysBreakConsumed) => consumed_break,
                Some(ComboTriggerRule::OnTargetControlledAfterBattleArm) => {
                    cslot != bslot
                        && armed_cc_unit_slots.contains(&cslot)
                        && (produced_break || triggered_freeze_cc)
                }
                Some(ComboTriggerRule::OnPhysBreakAndInfliction) => {
                    round_break_stacks > 0 && active_spell_elem_in_round.is_some()
                }
                _ => false,
            };
            if should_weave {
                let c_cue = if prev_needed_final_strike {
                    CueConditionKind::AfterFinalStrike
                } else {
                    CueConditionKind::OnReady
                };
                // If `cslot` (e.g. `弭弗`) has an upcoming Battle turn later in this same round,
                // let that Battle turn consume the stage-2 continuation instead of double-weaving Battle followups!
                let slot_has_upcoming_battle_in_round = chosen_battles[b_idx + 1..]
                    .iter()
                    .any(|&(upcoming_sl, _)| upcoming_sl == cslot)
                    && graph.items.iter().any(|ac| {
                        ac.slot == cslot
                            && matches!(
                                ac.contract,
                                TacticalContract::DerivedFollowUp {
                                    trigger_action: InstructionActionKind::Combo,
                                    follow_action: InstructionActionKind::Battle,
                                    ..
                                }
                            )
                    });
                let len_before = round.len();
                push_combo_plus_ally_chains(
                    seq_id,
                    squad,
                    graph,
                    &dummy_world,
                    tier,
                    policies,
                    &mut used_in_round,
                    cslot,
                    c_cue,
                    1,
                    section,
                    round_idx,
                    !is_tail_before_burst && !slot_has_upcoming_battle_in_round,
                    &mut round,
                );
                if round.len() > len_before {
                    let combo_added_break: u8 = graph
                        .items
                        .iter()
                        .filter_map(|ac| {
                            if ac.slot == cslot
                                && let TacticalContract::ProducesPhysBreak {
                                    action: InstructionActionKind::Combo,
                                    stacks_added,
                                } = ac.contract
                            {
                                Some(stacks_added)
                            } else {
                                None
                            }
                        })
                        .sum();
                    if combo_added_break > 0
                        || matches!(
                            graph.combo_trigger_for_slot(cslot),
                            Some(ComboTriggerRule::OnTargetControlledAfterBattleArm)
                        )
                    {
                        round_break_stacks = (round_break_stacks + combo_added_break.max(1)).min(4);
                    }
                    // `洛茜 燎影时刻 二段` ("rossi_combo_p2") consumes existing Arts Infliction and adds +2 Physical Break!
                    if round[len_before..]
                        .iter()
                        .any(|inst| inst.form_id.as_deref() == Some("rossi_combo_p2"))
                    {
                        if let Some(ce) = active_spell_elem_in_round.take() {
                            triggered_inflict_consume = true;
                            consumed_spell_elem = Some(ce);
                        }
                        round_break_stacks = (round_break_stacks + 2).min(4);
                    }
                    // If `cslot` wove a derived follow-up that consumed Break (e.g. `弭弗 追形`), reset `round_break_stacks`
                    if round[len_before..]
                        .iter()
                        .any(|inst| inst.form_id.as_deref() == Some("mifu_s2"))
                    {
                        round_break_stacks = 0;
                    }
                }
            }
        }

        // 2. Final-Strike Combos (`佩丽卡 闪链`, `庄方宜 一息万变`, `黎风 忿怒相`, `艾维文娜`, `伊冯 速冻仔` after Frozen)
        // When `extra_core_battle` scheduled a repeated core Battle later in this same round, stagger multiple
        // `OnFinalStrike` Combos (1 per step) so two anomaly/Conduct triggers don't overwrite each other on the same Final Strike!
        let has_repeated_core_later = chosen_battles[b_idx + 1..]
            .iter()
            .any(|&(later_sl, _)| chosen_battles[..=b_idx].iter().any(|&(earlier_sl, _)| earlier_sl == later_sl));
        let mut fs_combos_emitted_this_step = 0u8;
        for cslot in 0..(squad.len() as u8) {
            if has_repeated_core_later && fs_combos_emitted_this_step >= 1 {
                break;
            }
            match graph.combo_trigger_for_slot(cslot) {
                Some(ComboTriggerRule::OnFinalStrike {
                    requires_battle_arm: false,
                    ..
                }) => {
                    // Weave if target condition is ready (e.g. Frozen for 伊冯, Break/Vuln for 黎风, or universal 佩丽卡)
                    let ok = if graph.slot_consumes_infliction_for_anomaly(cslot).is_some() {
                        triggered_anomaly
                    } else if squad[cslot as usize].panel.report.element == Elem::Physical {
                        produced_break || consumed_break
                    } else {
                        true
                    };
                    if ok
                        && push_combo_plus_ally_chains(
                            seq_id,
                            squad,
                            graph,
                            &dummy_world,
                            tier,
                            policies,
                            &mut used_in_round,
                            cslot,
                            CueConditionKind::AfterFinalStrike,
                            1,
                            section,
                            round_idx,
                            !is_tail_before_burst,
                            &mut round,
                        )
                    {
                        fs_combos_emitted_this_step += 1;
                        // e.g. 佩丽卡 闪链 applies Conduct anomaly!
                        if graph.items.iter().any(|ac| {
                            ac.slot == cslot
                                && matches!(
                                    ac.contract,
                                    TacticalContract::ProvidesTimedBuff {
                                        action: InstructionActionKind::Combo,
                                        ..
                                    }
                                )
                        }) {
                            triggered_anomaly = true;
                        }
                    }
                }
                _ => {}
            }
        }

        // 3. `OnArtsAnomaly` Combos (`洁尔佩塔`, `梨诺`, `弧光`, `莱万汀 沸腾`, `伊冯 速冻仔`)
        if triggered_anomaly {
            for cslot in 0..(squad.len() as u8) {
                if matches!(
                    graph.combo_trigger_for_slot(cslot),
                    Some(ComboTriggerRule::OnArtsAnomaly)
                ) {
                    let is_yvonne_frozen =
                        graph.slot_consumes_infliction_for_anomaly(cslot).is_some();
                    let c_cue = if is_yvonne_frozen {
                        CueConditionKind::AfterFinalStrike
                    } else {
                        CueConditionKind::OnReady
                    };
                    push_combo_plus_ally_chains(
                        seq_id,
                        squad,
                        graph,
                        &dummy_world,
                        tier,
                        policies,
                        &mut used_in_round,
                        cslot,
                        c_cue,
                        1,
                        section,
                        round_idx,
                        !is_tail_before_burst,
                        &mut round,
                    );
                }
            }
        }

        // 4. `OnArtsInflictionConsumed` Combos triggered during the round (e.g. 莱万汀 Final Strike absorbing Fire -> 卡缪 锥心之棘 & 祀 成竹在胸)
        if !is_tail_before_burst
            && (triggered_inflict_consume
                || (has_fire_fs_absorber && produced_inflict == Some(Elem::Fire)))
        {
            if has_fire_fs_absorber && !triggered_inflict_consume {
                active_spell_elem_in_round = None;
            }
            let consume_cue = if has_fire_fs_absorber && !triggered_inflict_consume {
                CueConditionKind::AfterFinalStrike
            } else {
                CueConditionKind::OnReady
            };
            let consume_val = if consume_cue == CueConditionKind::AfterFinalStrike {
                1
            } else {
                0
            };
            for cslot in 0..(squad.len() as u8) {
                if let Some(ComboTriggerRule::OnArtsInflictionConsumed { elem_filter }) =
                    graph.combo_trigger_for_slot(cslot)
                    && elem_filter.matches(consumed_spell_elem.unwrap_or(dom))
                {
                    push_combo_plus_ally_chains(
                        seq_id,
                        squad,
                        graph,
                        &dummy_world,
                        tier,
                        policies,
                        &mut used_in_round,
                        cslot,
                        consume_cue,
                        consume_val,
                        section,
                        round_idx,
                        !is_tail_before_burst,
                        &mut round,
                    );
                }
            }
        }
    }

    // 5. Armed 2-Final-Strike Orb Combos (`赛希 压力测试`) at end of round once 2 Final Strikes complete!
    for cslot in armed_orb_slots {
        push_combo_plus_ally_chains(
            seq_id,
            squad,
            graph,
            &dummy_world,
            tier,
            policies,
            &mut used_in_round,
            cslot,
            CueConditionKind::OnReady,
            0,
            section,
            round_idx,
            !is_tail_before_burst,
            &mut round,
        );
    }

    // 6. Optional Stance Toggle Battery (`梨诺 姿态中止 -> 闪耀焦点` in Limit)
    if !is_tail_before_burst {
        for ac in &graph.items {
            if let TacticalContract::StanceOpenerAndToggle {
                enter_form_id,
                cancel_form_id,
                policy_key,
                ergonomics_cost,
            } = ac.contract
            {
                let cnt = used_in_round.get(policy_key).copied().unwrap_or(0);
                let mode = policy_mode_for(policies, Some(policy_key));
                if allow_derived_move(tier, mode, ergonomics_cost, cnt) {
                    *used_in_round.entry(policy_key).or_insert(0) += 1;
                    round.push(mk_inst(
                        seq_id,
                        squad,
                        ac.slot,
                        InstructionActionKind::Battle,
                        Some(cancel_form_id),
                        CueConditionKind::OnReady,
                        0,
                        section,
                        round_idx,
                    ));
                    round.push(mk_inst(
                        seq_id,
                        squad,
                        ac.slot,
                        InstructionActionKind::Battle,
                        Some(enter_form_id),
                        CueConditionKind::OnReady,
                        0,
                        section,
                        round_idx,
                    ));
                }
            }
        }
    }

    // 7. Stack-consuming Vulnerability Detonator Combo (`别礼 噬冬` -> `祀 成竹在胸` / `阿列什`):
    if !is_tail_before_burst {
        for cslot in 0..(squad.len() as u8) {
            if let Some((elem, min_st, _ideal_st)) = graph.slot_consumes_infliction_on_combo(cslot)
            {
                let cue = if prev_needed_final_strike {
                    CueConditionKind::AfterFinalStrike
                } else {
                    CueConditionKind::AtInflictStacks
                };
                round.push(mk_inst(
                    seq_id,
                    squad,
                    cslot,
                    InstructionActionKind::Combo,
                    Some("combo"),
                    cue,
                    if cue == CueConditionKind::AfterFinalStrike {
                        1
                    } else {
                        min_st.max(3)
                    },
                    section,
                    round_idx,
                ));
                for fslot in 0..(squad.len() as u8) {
                    if fslot == cslot {
                        continue;
                    }
                    let matches_consume = matches!(
                        graph.combo_trigger_for_slot(fslot),
                        Some(ComboTriggerRule::OnArtsInflictionConsumed { elem_filter })
                            if elem_filter.matches(elem)
                    ) || matches!(
                        graph.combo_trigger_for_slot(fslot),
                        Some(ComboTriggerRule::OnAllyCombo)
                    );
                    if matches_consume {
                        push_combo_plus_ally_chains(
                            seq_id,
                            squad,
                            graph,
                            &dummy_world,
                            tier,
                            policies,
                            &mut used_in_round,
                            fslot,
                            CueConditionKind::OnReady,
                            0,
                            section,
                            round_idx,
                            true,
                            &mut round,
                        );
                    }
                }
            }
        }
    }

    round
}

/// Synthesizes the backward-aligned `BurstPayoff` sequence from `SquadContractGraph`.
fn build_burst_payoff_template(
    seq_id: &mut u32,
    squad: &[SquadSlotStatic],
    graph: &SquadContractGraph,
    controller_slot: u8,
    tier: TierKey,
    policies: &FxHashMap<String, DerivedMovePolicyMode>,
    include_ult_for_slot: &[bool],
) -> Vec<ProgramInstruction> {
    let mut burst: Vec<ProgramInstruction> = Vec::new();
    let dom = graph.dominant_elem;
    let mut ult_scheduled = [false; 4];
    let mut burst_used_policies: FxHashMap<&'static str, u8> = FxHashMap::default();

    let schedule_ult_with_hooks =
        |seq_id: &mut u32,
         uslot: u8,
         form_id: &str,
         ult_scheduled: &mut [bool; 4],
         used_map: &mut FxHashMap<&'static str, u8>,
         burst_out: &mut Vec<ProgramInstruction>| {
            for ac in &graph.items {
                if ac.slot == uslot
                    && let TacticalContract::PreUltSetup {
                        setup_action,
                        setup_form_id,
                        policy_key,
                        ergonomics_cost,
                    } = ac.contract
                {
                    let cnt = used_map.get(policy_key).copied().unwrap_or(0);
                    let mode = policy_mode_for(policies, Some(policy_key));
                    if allow_derived_move(tier, mode, ergonomics_cost, cnt) {
                        *used_map.entry(policy_key).or_insert(0) += 1;
                        let ufslot = squad[uslot as usize].slot;
                        if !burst_out.iter().any(|x| {
                            x.slot == ufslot
                                && x.action == setup_action
                                && x.form_id.as_deref() == Some(setup_form_id)
                        }) {
                            burst_out.push(mk_inst(
                                seq_id,
                                squad,
                                uslot,
                                setup_action,
                                Some(setup_form_id),
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::BurstPayoff,
                                0,
                            ));
                        }
                    }
                }
            }
            ult_scheduled[uslot as usize] = true;
            burst_out.push(mk_inst(
                seq_id,
                squad,
                uslot,
                InstructionActionKind::Ultimate,
                Some(form_id),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
            weave_derived_followups(
                seq_id,
                squad,
                graph,
                tier,
                policies,
                used_map,
                uslot,
                InstructionActionKind::Ultimate,
                SectionKind::BurstPayoff,
                0,
                burst_out,
            );
        };

    // 1. SP-spending Spell-team Battle setup buffs (`艾尔黛拉`, `赛希 分布式拒绝服务`)
    let mut opened_manual_pools: Vec<(u8, &'static str)> = Vec::new();
    let mut burst_armed_orbs: Vec<u8> = Vec::new();

    let mut early_battle_buffs = graph.buffs_matching_elem(dom);
    early_battle_buffs.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.5.cmp(&a.5)));
    for (bslot, action, form_id, dur, is_pool, _weight) in &early_battle_buffs {
        let is_stance_opener = graph.items.iter().any(|ac| {
            ac.slot == *bslot
                && matches!(ac.contract, TacticalContract::StanceOpenerAndToggle { .. })
        });
        let has_plunge_ult = include_ult_for_slot
            .get(*bslot as usize)
            .copied()
            .unwrap_or(false)
            && graph.items.iter().any(|ac| {
                ac.slot == *bslot
                    && matches!(ac.contract, TacticalContract::PlungeInteractiveField { .. })
            });
        let is_phys_battle = dom == Elem::Physical;
        let arms_orbs = matches!(
            graph.combo_trigger_for_slot(*bslot),
            Some(ComboTriggerRule::OnFinalStrike {
                requires_battle_arm: true,
                ..
            })
        );
        if !*is_pool
            && !is_stance_opener
            && !has_plunge_ult
            && !is_phys_battle
            && *action == InstructionActionKind::Battle
            && (*dur >= 15_000 || arms_orbs)
        {
            let bfslot = squad[*bslot as usize].slot;
            if !burst.iter().any(|x| {
                x.slot == bfslot && x.action == *action && x.form_id.as_deref() == Some(*form_id)
            }) {
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    *bslot,
                    *action,
                    Some(form_id),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                ));
                if arms_orbs {
                    burst_armed_orbs.push(*bslot);
                }
            }
        }
    }

    // 2. Utility / SPBattery / Infliction / Non-Anchor PhysBreak Ultimates BEFORE opening 20s Damage Pool (`笔意`) & short 10s-15s Timed Buffs!
    // (e.g. 卡缪 猩红坠雨 -> 追猎 -> 锥心之棘 builds 4 Molten BEFORE 祀 opens 20s 笔意 + 12s 流华; 骏卫 盾卫旗队，上前 arms 5 铁誓 BEFORE 黎风/粉碎阵线!)
    for uslot in 0..(squad.len() as u8) {
        if !include_ult_for_slot
            .get(uslot as usize)
            .copied()
            .unwrap_or(false)
            || ult_scheduled[uslot as usize]
        {
            continue;
        }
        let is_anchor_ult = graph.items.iter().any(|ac| {
            ac.slot == uslot
                && matches!(
                    ac.contract,
                    TacticalContract::PayoffAnchor {
                        action: InstructionActionKind::Ultimate,
                        ..
                    }
                )
        });
        let has_sp_battery_ult = graph.items.iter().any(|ac| {
            ac.slot == uslot
                && matches!(
                    ac.contract,
                    TacticalContract::SpBattery {
                        action: InstructionActionKind::Ultimate,
                        ..
                    }
                )
        });
        let is_timed_or_field_ult = !has_sp_battery_ult
            && graph.items.iter().any(|ac| {
                ac.slot == uslot
                    && matches!(
                        ac.contract,
                        TacticalContract::ProvidesTimedBuff {
                            action: InstructionActionKind::Ultimate,
                            ..
                        } | TacticalContract::PlungeInteractiveField { .. }
                            | TacticalContract::TwoStageUltimate { .. }
                            | TacticalContract::ReducesSlot0ComboCd {
                                action: InstructionActionKind::Ultimate,
                                ..
                            }
                    )
            });
        if is_anchor_ult || is_timed_or_field_ult {
            continue;
        }
        let has_utility_ult = graph.items.iter().any(|ac| {
            ac.slot == uslot
                && match ac.contract {
                    TacticalContract::SpBattery {
                        action: InstructionActionKind::Ultimate,
                        ..
                    }
                    | TacticalContract::ProducesPhysBreak {
                        action: InstructionActionKind::Ultimate,
                        ..
                    }
                    | TacticalContract::PreUltSetup { .. } => true,
                    TacticalContract::ProducesInfliction {
                        action: InstructionActionKind::Ultimate,
                        elem,
                        ..
                    } => elem == dom || !dom.is_spell(),
                    _ => false,
                }
        });
        if has_utility_ult {
            schedule_ult_with_hooks(
                seq_id,
                uslot,
                "ult",
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
            // If this utility ult produced dominant Fire infliction on a Fire FS-absorber team (`卡缪` -> `莱万汀` absorbs 4 Molten),
            // weave `卡缪 锥心之棘` right here before 20s `笔意` & 12s `流华` open!
            if dom == Elem::Fire
                && matches!(
                    graph.combo_trigger_for_slot(uslot),
                    Some(ComboTriggerRule::OnArtsInflictionConsumed { .. })
                )
            {
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    uslot,
                    InstructionActionKind::Combo,
                    Some("combo"),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                ));
            }
        }
    }

    // 2b. Damage Recording Pool (`祀 河山共影 -> 起墨`) right before timed team-buff & carry Ultimates!
    for (bslot, action, form_id, _dur, is_pool, _weight) in graph.buffs_matching_elem(dom) {
        if is_pool && action == InstructionActionKind::Battle {
            burst.push(mk_inst(
                seq_id,
                squad,
                bslot,
                InstructionActionKind::Battle,
                Some(form_id),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
            for ac in &graph.items {
                if ac.slot == bslot
                    && let TacticalContract::DamagePoolManualClose {
                        open_form_id,
                        close_form_id,
                        policy_key,
                        ergonomics_cost,
                    } = ac.contract
                {
                    let mode = policy_mode_for(policies, Some(policy_key));
                    if allow_derived_move(tier, mode, ergonomics_cost, 0) {
                        opened_manual_pools.push((bslot, close_form_id));
                        burst.push(mk_inst(
                            seq_id,
                            squad,
                            bslot,
                            InstructionActionKind::Battle,
                            Some(open_form_id),
                            CueConditionKind::OnReady,
                            0,
                            SectionKind::BurstPayoff,
                            0,
                        ));
                    }
                }
            }
        }
    }

    // 2b. Physical Causal Pre-Ult Chain (`黎风 荡浊身` -> `陈千语 见天河` -> `骏卫 粉碎阵线` -> `骏卫 盈月邀击` -> `管理员 锁闭序列`)!
    // Unlocked in Standard/Limit (`Easy` fires Ultimates directly off the final uniform round's Fracture/Crystal for lower press count & zero mid-burst SP wait).
    if dom == Elem::Physical && tier != TierKey::Easy {
        let mut burst_produced_phys_break = false;
        for (bslot, action, form_id, _dur, is_pool, _weight) in &early_battle_buffs {
            if !*is_pool
                && *action == InstructionActionKind::Battle
                && graph.slot_produces_phys_break_on_battle(*bslot)
            {
                burst_produced_phys_break = true;
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    *bslot,
                    *action,
                    Some(form_id),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                ));
                for cslot in 0..(squad.len() as u8) {
                    if matches!(
                        graph.combo_trigger_for_slot(cslot),
                        Some(ComboTriggerRule::OnPhysBreakApplied { .. })
                    ) {
                        burst.push(mk_inst(
                            seq_id,
                            squad,
                            cslot,
                            InstructionActionKind::Combo,
                            Some("combo"),
                            CueConditionKind::OnReady,
                            0,
                            SectionKind::BurstPayoff,
                            0,
                        ));
                    }
                }
            }
        }
        if burst_produced_phys_break {
            for (bslot, action, form_id, _dur, is_pool, _weight) in &early_battle_buffs {
                if !*is_pool
                    && *action == InstructionActionKind::Battle
                    && graph.slot_consumes_phys_break(*bslot).is_some()
                {
                    burst.push(mk_inst(
                        seq_id,
                        squad,
                        *bslot,
                        *action,
                        Some(form_id),
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    ));
                    for cslot in 0..(squad.len() as u8) {
                        if matches!(
                            graph.combo_trigger_for_slot(cslot),
                            Some(ComboTriggerRule::OnPhysBreakConsumed)
                        ) {
                            burst.push(mk_inst(
                                seq_id,
                                squad,
                                cslot,
                                InstructionActionKind::Combo,
                                Some("combo"),
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::BurstPayoff,
                                0,
                            ));
                            for aslot in 0..(squad.len() as u8) {
                                if aslot != cslot
                                    && matches!(
                                        graph.combo_trigger_for_slot(aslot),
                                        Some(ComboTriggerRule::OnAllyCombo)
                                    )
                                {
                                    burst.push(mk_inst(
                                        seq_id,
                                        squad,
                                        aslot,
                                        InstructionActionKind::Combo,
                                        Some("combo"),
                                        CueConditionKind::OnReady,
                                        0,
                                        SectionKind::BurstPayoff,
                                        0,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Two-Stage Ultimate P1 (`破晦` 20s field) — 0 SP cost, opens right after SP battle setup!
    let mut two_stage_slots: Vec<(u8, u8, bool)> = Vec::new();
    for ac in &graph.items {
        if let TacticalContract::TwoStageUltimate {
            final_strikes_needed,
            is_primary_nuke,
            ..
        } = ac.contract
            && include_ult_for_slot
                .get(ac.slot as usize)
                .copied()
                .unwrap_or(false)
        {
            two_stage_slots.push((ac.slot, final_strikes_needed, is_primary_nuke));
            schedule_ult_with_hooks(
                seq_id,
                ac.slot,
                "ult",
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
        }
    }

    // 4. Long (> 10_000ms) Timed Buffs & Slot-0 Combo CD Reducer Ultimates (`谁都不许扫兴` 20s, `赛希 栈溢出` 12s, `梨诺 晨星的协奏曲` 15s)
    // Placed BEFORE `PlungeInteractiveField`; `<= 10_000ms` / `OnArtsInflictionApplied` buff Ultimates (`阵诀 意 破晦` 10s) run right AFTER
    // `PlungeInteractiveField` so `诀` gains `应龙四式` combo energy first and preserves full 10s vulnerability across the main nuke!
    // Ultra-short `<= 6_000ms` buffs (`洁尔佩塔 秘杖 重力场` 5s!) are deferred to Step 6 right before the climax nuke!
    let has_active_plunge_field = graph.items.iter().any(|ac| {
        matches!(ac.contract, TacticalContract::PlungeInteractiveField { .. })
            && include_ult_for_slot
                .get(ac.slot as usize)
                .copied()
                .unwrap_or(false)
            && !ult_scheduled[ac.slot as usize]
    });
    let mut short_ult_buffs: Vec<(u8, &'static str)> = Vec::new();
    let mut mid_after_plunge_ult_buffs: Vec<(u8, &'static str)> = Vec::new();
    let mut timed_buffs = graph.buffs_matching_elem(dom);
    timed_buffs.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.5.cmp(&a.5)));

    let mut shortest_burst_team_buff_ms: u64 = u64::MAX;
    for (bslot, action, form_id, dur, is_pool, _weight) in timed_buffs {
        if is_pool {
            continue;
        }
        let is_stance_opener = graph.items.iter().any(|ac| {
            ac.slot == bslot
                && matches!(ac.contract, TacticalContract::StanceOpenerAndToggle { .. })
        });
        let has_plunge_ult = include_ult_for_slot
            .get(bslot as usize)
            .copied()
            .unwrap_or(false)
            && graph.items.iter().any(|ac| {
                ac.slot == bslot
                    && matches!(ac.contract, TacticalContract::PlungeInteractiveField { .. })
            });
        if (is_stance_opener && action == InstructionActionKind::Battle)
            || (has_plunge_ult && action == InstructionActionKind::Battle)
            || (dom == Elem::Physical && action == InstructionActionKind::Battle)
        {
            continue;
        }
        let bfslot = squad[bslot as usize].slot;
        let has_slot0_cd_reduce = graph.items.iter().any(|ac| {
            ac.slot == bslot
                && matches!(
                    ac.contract,
                    TacticalContract::ReducesSlot0ComboCd {
                        action: InstructionActionKind::Ultimate,
                        ..
                    }
                )
        });
        if action == InstructionActionKind::Ultimate {
            if has_slot0_cd_reduce {
                // Defer `ReducesSlot0ComboCd` Ultimates (`祀 谁都不许扫兴`) to Step 4c right after `PlungeInteractiveField`
                // so slot-0's earlier Combo is already on cooldown when the -20s reset fires!
                continue;
            }
            if include_ult_for_slot
                .get(bslot as usize)
                .copied()
                .unwrap_or(false)
                && !ult_scheduled[bslot as usize]
            {
                if dur <= 6_000 {
                    if !short_ult_buffs.iter().any(|(s, _)| *s == bslot) {
                        short_ult_buffs.push((bslot, form_id));
                    }
                    shortest_burst_team_buff_ms = shortest_burst_team_buff_ms.min(dur);
                } else if has_active_plunge_field
                    && (dur <= 10_000
                        || matches!(
                            graph.combo_trigger_for_slot(bslot),
                            Some(ComboTriggerRule::OnArtsInflictionApplied { elem_filter, .. })
                                if elem_filter.matches(dom)
                        ))
                {
                    if !mid_after_plunge_ult_buffs.iter().any(|(s, _)| *s == bslot) {
                        mid_after_plunge_ult_buffs.push((bslot, form_id));
                    }
                    shortest_burst_team_buff_ms = shortest_burst_team_buff_ms.min(dur);
                } else {
                    shortest_burst_team_buff_ms = shortest_burst_team_buff_ms.min(dur);
                    schedule_ult_with_hooks(
                        seq_id,
                        bslot,
                        form_id,
                        &mut ult_scheduled,
                        &mut burst_used_policies,
                        &mut burst,
                    );
                }
            }
        } else if action == InstructionActionKind::Battle
            && !burst.iter().any(|x| {
                x.slot == bfslot && x.action == action && x.form_id.as_deref() == Some(form_id)
            })
        {
            burst.push(mk_inst(
                seq_id,
                squad,
                bslot,
                action,
                Some(form_id),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
            weave_derived_followups(
                seq_id,
                squad,
                graph,
                tier,
                policies,
                &mut burst_used_policies,
                bslot,
                action,
                SectionKind::BurstPayoff,
                0,
                &mut burst,
            );
        }
    }

    // 4b. Plunge-Interactive Field (`汤汤 大当家盯着呢！` -> controller `Plunge` inside water field!)
    for ac in &graph.items {
        if let TacticalContract::PlungeInteractiveField {
            policy_key,
            ergonomics_cost,
            ..
        } = ac.contract
            && include_ult_for_slot
                .get(ac.slot as usize)
                .copied()
                .unwrap_or(false)
            && !ult_scheduled[ac.slot as usize]
        {
            burst.push(mk_inst(
                seq_id,
                squad,
                ac.slot,
                InstructionActionKind::Combo,
                Some("combo"),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
            schedule_ult_with_hooks(
                seq_id,
                ac.slot,
                "ult",
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
            let plunge_mode = policy_mode_for(policies, Some(policy_key));
            if allow_derived_move(tier, plunge_mode, ergonomics_cost, 0) {
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    controller_slot,
                    InstructionActionKind::Plunge,
                    Some("plunge"),
                    CueConditionKind::InsideField,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                ));
            }
            // Copy/extend dominant infliction right after field Ult/Plunge (`诀 应龙四式` 8s vuln starts late so all slashes stay covered!)
            for cslot in 0..(squad.len() as u8) {
                if cslot != ac.slot
                    && matches!(
                        graph.combo_trigger_for_slot(cslot),
                        Some(ComboTriggerRule::OnArtsInflictionApplied { elem_filter, .. })
                            if elem_filter.matches(dom)
                    )
                {
                    burst.push(mk_inst(
                        seq_id,
                        squad,
                        cslot,
                        InstructionActionKind::Combo,
                        Some("combo"),
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    ));
                }
            }
        }
    }

    for (uslot, uform) in mid_after_plunge_ult_buffs {
        if !ult_scheduled[uslot as usize] {
            schedule_ult_with_hooks(
                seq_id,
                uslot,
                uform,
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
        }
    }

    for ac in &graph.items {
        if let TacticalContract::ReducesSlot0ComboCd {
            action: InstructionActionKind::Ultimate,
            ..
        } = ac.contract
            && include_ult_for_slot
                .get(ac.slot as usize)
                .copied()
                .unwrap_or(false)
            && !ult_scheduled[ac.slot as usize]
        {
            schedule_ult_with_hooks(
                seq_id,
                ac.slot,
                "ult",
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
        }
    }

    // 5. Infliction-Consuming Vulnerability Detonator (`别礼 噬冬` on 3-4 stacks) -> followed by `OnArtsInflictionConsumed` Combo (`祀 成竹在胸`)!
    for cslot in 0..(squad.len() as u8) {
        if let Some((elem, min_st, _ideal_st)) = graph.slot_consumes_infliction_on_combo(cslot) {
            burst.push(mk_inst(
                seq_id,
                squad,
                cslot,
                InstructionActionKind::Combo,
                Some("combo"),
                CueConditionKind::AtInflictStacks,
                min_st.max(3),
                SectionKind::BurstPayoff,
                0,
            ));
            for fslot in 0..(squad.len() as u8) {
                if fslot != cslot
                    && matches!(
                        graph.combo_trigger_for_slot(fslot),
                        Some(ComboTriggerRule::OnArtsInflictionConsumed { elem_filter })
                            if elem_filter.matches(elem)
                    )
                {
                    burst.push(mk_inst(
                        seq_id,
                        squad,
                        fslot,
                        InstructionActionKind::Combo,
                        Some("combo"),
                        CueConditionKind::OnReady,
                        0,
                        SectionKind::BurstPayoff,
                        0,
                    ));
                }
            }
        }
    }

    // 6. Payoff Anchors:
    // Collect active anchors; if a slot has BOTH `PayoffAnchor(Battle)` AND an active `PayoffAnchor(Ultimate, takeover)`,
    // skip the pre-ult base `Battle` so SP & resources (e.g. 4 Molten on 莱万汀) are spent inside the enhanced takeover form!
    let mut anchors: Vec<(u8, InstructionActionKind, &'static str, Option<u64>, u16)> = Vec::new();
    for ac in &graph.items {
        if let TacticalContract::PayoffAnchor {
            action,
            form_id,
            is_takeover_window_ms,
            priority,
            ..
        } = ac.contract
        {
            if action == InstructionActionKind::UltimateP2 {
                continue; // Handled in step 7
            }
            if action == InstructionActionKind::Battle {
                let same_slot_has_takeover_ult = include_ult_for_slot
                    .get(ac.slot as usize)
                    .copied()
                    .unwrap_or(false)
                    && graph.items.iter().any(|other| {
                        other.slot == ac.slot
                            && matches!(
                                other.contract,
                                TacticalContract::PayoffAnchor {
                                    action: InstructionActionKind::Ultimate,
                                    is_takeover_window_ms: Some(_),
                                    ..
                                }
                            )
                    });
                if same_slot_has_takeover_ult {
                    continue;
                }
            }
            anchors.push((ac.slot, action, form_id, is_takeover_window_ms, priority));
        }
    }
    anchors.sort_by(|a, b| {
        a.3.is_some()
            .cmp(&b.3.is_some())
            .then_with(|| b.4.cmp(&a.4))
    });

    let total_active_takeovers = anchors
        .iter()
        .filter(|(aslot, action, _, takeover_opt, _)| {
            takeover_opt.is_some()
                && (*action != InstructionActionKind::Ultimate
                    || (include_ult_for_slot
                        .get(*aslot as usize)
                        .copied()
                        .unwrap_or(false)
                        && !ult_scheduled[*aslot as usize]))
        })
        .count();

    // If there are NO `TwoStageUltimate` primary nukes AND NO Takeover Ultimates (which spend several seconds inside
    // enhanced stance before their final Battle finisher), open ultra-short `<= 6s` buffs right now!
    if two_stage_slots.is_empty() && total_active_takeovers == 0 {
        for &(uslot, uform) in &short_ult_buffs {
            if !ult_scheduled[uslot as usize] {
                schedule_ult_with_hooks(
                    seq_id,
                    uslot,
                    uform,
                    &mut ult_scheduled,
                    &mut burst_used_policies,
                    &mut burst,
                );
            }
        }
    }

    let mut seen_takeovers = 0usize;
    for (aslot, action, form_id, takeover_opt, _prio) in anchors {
        if action == InstructionActionKind::Ultimate {
            if !include_ult_for_slot
                .get(aslot as usize)
                .copied()
                .unwrap_or(false)
                || ult_scheduled[aslot as usize]
            {
                continue;
            }
            if takeover_opt.is_some() && seen_takeovers > 0 {
                burst.push(mk_hold_inst(
                    seq_id,
                    squad,
                    controller_slot,
                    4_200,
                    SectionKind::BurstPayoff,
                ));
            }
            schedule_ult_with_hooks(
                seq_id,
                aslot,
                form_id,
                &mut ult_scheduled,
                &mut burst_used_policies,
                &mut burst,
            );
        } else {
            burst.push(mk_inst(
                seq_id,
                squad,
                aslot,
                action,
                Some(form_id),
                CueConditionKind::OnReady,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
            weave_derived_followups(
                seq_id,
                squad,
                graph,
                tier,
                policies,
                &mut burst_used_policies,
                aslot,
                action,
                SectionKind::BurstPayoff,
                0,
                &mut burst,
            );
        }

        if let Some(win_ms) = takeover_opt {
            seen_takeovers += 1;
            let _ = shortest_burst_team_buff_ms;
            // Long 25s takeover (`庄方宜 万钧风雷`): Easy weaves 1 free sword-cast + Combo;
            // Standard weaves 2 sword-cast + Combo pairs; Limit weaves 3 sword-cast + Combo pairs inside 25s 天理合真!
            // Shorter takeovers (`莱万汀` 15s under 12s 流华, `伊冯` 7s 冷冻射手): 1 clean Battle + Combo inside buff coverage!
            let pairs = if win_ms >= 20_000 {
                match tier {
                    TierKey::Easy => 1usize,
                    TierKey::Standard => 2usize,
                    TierKey::Limit => 3usize,
                }
            } else {
                1usize
            };
            for p_idx in 0..pairs {
                // Inside the final Takeover Ultimate, open ultra-short `<= 6s` buffs (`洁尔佩塔 秘杖 重力场` 5s)
                // right before the climax finisher Battle so the 5s window never expires during early takeover attacks!
                if two_stage_slots.is_empty()
                    && seen_takeovers == total_active_takeovers
                    && p_idx + 1 == pairs
                {
                    let wait_fs = win_ms < 20_000 && dom == Elem::Fire;
                    for &(uslot, uform) in &short_ult_buffs {
                        if !ult_scheduled[uslot as usize] {
                            if wait_fs {
                                ult_scheduled[uslot as usize] = true;
                                burst.push(mk_inst(
                                    seq_id,
                                    squad,
                                    uslot,
                                    InstructionActionKind::Ultimate,
                                    Some(uform),
                                    CueConditionKind::AfterFinalStrike,
                                    1,
                                    SectionKind::BurstPayoff,
                                    0,
                                ));
                            } else {
                                schedule_ult_with_hooks(
                                    seq_id,
                                    uslot,
                                    uform,
                                    &mut ult_scheduled,
                                    &mut burst_used_policies,
                                    &mut burst,
                                );
                            }
                        }
                    }
                }
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    aslot,
                    InstructionActionKind::Battle,
                    Some("battle"),
                    CueConditionKind::OnReady,
                    0,
                    SectionKind::BurstPayoff,
                    0,
                ));
                let combo_cue = if matches!(
                    graph.combo_trigger_for_slot(aslot),
                    Some(ComboTriggerRule::OnFinalStrike { .. })
                ) || graph.slot_consumes_infliction_for_anomaly(aslot).is_some()
                {
                    CueConditionKind::AfterFinalStrike
                } else {
                    CueConditionKind::OnReady
                };
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    aslot,
                    InstructionActionKind::Combo,
                    Some("combo"),
                    combo_cue,
                    if combo_cue == CueConditionKind::AfterFinalStrike {
                        1
                    } else {
                        0
                    },
                    SectionKind::BurstPayoff,
                    0,
                ));
                if p_idx + 1 == pairs {
                    // Weave any armed 2-Final-Strike orb Combo (`赛希 压力测试`) only on >=12s takeovers (which naturally land >=2 Final Strikes),
                    // avoiding +8s post-burst normal-attack grinding on short 7s bursts (`伊冯 冷冻射手`).
                    if win_ms >= 12_000 {
                        for &oslot in &burst_armed_orbs {
                            burst.push(mk_inst(
                                seq_id,
                                squad,
                                oslot,
                                InstructionActionKind::Combo,
                                Some("combo"),
                                CueConditionKind::OnReady,
                                0,
                                SectionKind::BurstPayoff,
                                0,
                            ));
                        }
                    }
                    if dom == Elem::Fire {
                        for fslot in 0..(squad.len() as u8) {
                            if fslot != aslot
                                && matches!(
                                    graph.combo_trigger_for_slot(fslot),
                                    Some(ComboTriggerRule::OnArtsInflictionConsumed { elem_filter })
                                        if elem_filter.matches(Elem::Fire)
                                )
                            {
                                burst.push(mk_inst(
                                    seq_id,
                                    squad,
                                    fslot,
                                    InstructionActionKind::Combo,
                                    Some("combo"),
                                    CueConditionKind::OnReady,
                                    0,
                                    SectionKind::BurstPayoff,
                                    0,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // 7. Two-Stage Ultimate P2 (`破晦诀明` after 2 controller Final Strikes inside 破晦阵)
    // Open ultra-short `<= 6s` buffs (`洁尔佩塔 秘杖 重力场` 5s) AFTER the 1st Final Strike lands so `破晦诀明` hits well inside the 5s window!
    if !two_stage_slots.is_empty() {
        for &(uslot, _uform) in &short_ult_buffs {
            if !ult_scheduled[uslot as usize] {
                ult_scheduled[uslot as usize] = true;
                burst.push(mk_inst(
                    seq_id,
                    squad,
                    uslot,
                    InstructionActionKind::Ultimate,
                    Some("ult"),
                    CueConditionKind::AfterFinalStrike,
                    1,
                    SectionKind::BurstPayoff,
                    0,
                ));
            }
        }
        for (tslot, _fs_needed, _is_nuke) in two_stage_slots {
            burst.push(mk_inst(
                seq_id,
                squad,
                tslot,
                InstructionActionKind::UltimateP2,
                Some("ult_p2"),
                CueConditionKind::AfterP2Open,
                0,
                SectionKind::BurstPayoff,
                0,
            ));
        }
    }

    // 8. Manual Damage Recording Pool Close (`收笔` if `起墨` was woven)
    for (islot, close_form) in opened_manual_pools {
        burst.push(mk_inst(
            seq_id,
            squad,
            islot,
            InstructionActionKind::Battle,
            Some(close_form),
            CueConditionKind::OnReady,
            0,
            SectionKind::BurstPayoff,
            0,
        ));
    }

    burst
}

/// Prunes any speculative instruction that was blocked during dry-run simulation,
/// returning a 100% legal, zero-block executable `ProgramInstruction` sequence!
pub fn sanitize_candidate_via_dry_run(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    controller_slot: u8,
    raw_program: Vec<ProgramInstruction>,
) -> (Vec<ProgramInstruction>, SimulationResult) {
    let first_sim = execute_program(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        &raw_program,
        false,
    );
    if !first_sim.any_blocked {
        return (raw_program, first_sim);
    }

    let mut clean: Vec<ProgramInstruction> = raw_program
        .into_iter()
        .enumerate()
        .filter(|(idx, _)| first_sim.executed_mask.get(*idx).copied().unwrap_or(false))
        .map(|(_, inst)| inst)
        .collect();

    // Up to 2 fixed-point passes in case removing a blocked step shifts timing
    for _ in 0..2 {
        let sim = execute_program(
            squad,
            target,
            scenario,
            horizon_combat_ms,
            controller_slot,
            &clean,
            false,
        );
        if !sim.any_blocked {
            return (clean, sim);
        }
        clean = clean
            .into_iter()
            .enumerate()
            .filter(|(idx, _)| sim.executed_mask.get(*idx).copied().unwrap_or(false))
            .map(|(_, inst)| inst)
            .collect();
    }

    let final_sim = execute_program(
        squad,
        target,
        scenario,
        horizon_combat_ms,
        controller_slot,
        &clean,
        false,
    );
    (clean, final_sim)
}

/// Generates structured, human-playable candidate programs for `(tier, scenario)`.
pub fn generate_candidate_programs(
    squad: &[SquadSlotStatic],
    inputs: &[crate::combat::api::SlotLoadoutInput],
    scenario: ScenarioMode,
    timed_horizon_ms: Option<u64>,
    controller_slot: u8,
    tier: TierKey,
    policy_entries: &[DerivedPolicyEntry],
) -> Vec<CandidateProgram> {
    if squad.is_empty() {
        return Vec::new();
    }
    let graph = SquadContractGraph::build(squad, inputs);
    let mut policies = FxHashMap::default();
    for p in policy_entries {
        policies.insert(p.key.clone(), p.mode);
    }

    let all_ults: Vec<bool> = (0..squad.len())
        .map(|i| graph.has_ult_role(i as u8))
        .collect();

    // Also test a subset where high-cost PureSupport ult is every-2-cycles (optional fallback if 0+1 charge is tight)
    let core_ults_only: Vec<bool> = (0..squad.len())
        .map(|i| {
            squad[i].role != ResolvedRole::PureSupport
                || graph.items.iter().any(|ac| {
                    ac.slot == i as u8
                        && matches!(
                            ac.contract,
                            TacticalContract::ReducesSlot0ComboCd { .. }
                                | TacticalContract::PlungeInteractiveField { .. }
                                | TacticalContract::TwoStageUltimate { .. }
                        )
                })
        })
        .collect();

    let mut out = Vec::new();

    match scenario {
        ScenarioMode::HotBurst => {
            // HotBurst: 0 or 1 quick stack-priming opener round -> full BurstPayoff!
            let order0 = rank_charge_battle_slots(squad, &graph, &policies, 0);
            for opener_battles in [0usize, 1, 2] {
                let mut seq_id = 0u32;
                let mut prog = build_stance_opener_prefix(&mut seq_id, squad, &graph);
                if opener_battles > 0 {
                    let mut op_round = build_single_charge_round(
                        &mut seq_id,
                        squad,
                        &graph,
                        tier,
                        &policies,
                        &order0,
                        opener_battles,
                        0,
                        1,
                        true,
                        false,
                    );
                    for inst in &mut op_round {
                        inst.section = SectionKind::Opener;
                    }
                    prog.append(&mut op_round);
                }
                let mut burst = build_burst_payoff_template(
                    &mut seq_id,
                    squad,
                    &graph,
                    controller_slot,
                    tier,
                    &policies,
                    &all_ults,
                );
                prog.append(&mut burst);
                out.push(CandidateProgram {
                    program: prog,
                    charge_repeat_count: 0,
                    has_tail_variation: false,
                });
            }
        }
        ScenarioMode::Sustained => {
            let variants: &[u8] = match tier {
                TierKey::Easy => &[0],
                TierKey::Standard => &[0, 1],
                TierKey::Limit => &[0, 1, 2],
            };
            let battles_choices: &[usize] = match tier {
                TierKey::Easy => &[2, 3],
                TierKey::Standard | TierKey::Limit => &[2, 3],
            };

            let round_choices: &[u8] = match squad.len() {
                1 => &[2, 3, 4, 6, 8],
                2 => &[1, 2, 3, 4, 5],
                _ => &[1, 2, 3, 4],
            };

            for &v in variants {
                let order = rank_charge_battle_slots(squad, &graph, &policies, v);
                let order_alt = rank_charge_battle_slots(squad, &graph, &policies, (v + 1) % 2);

                for &b_cnt in battles_choices {
                    for &k_rounds in round_choices {
                        // 1-round rapid charge needs >=3 Battles (or extra core top-up) on 3-4 op teams
                        if k_rounds == 1 && squad.len() >= 3 && b_cnt < 3 {
                            continue;
                        }
                        for (mask_idx, ults_mask) in
                            [&all_ults, &core_ults_only].into_iter().enumerate()
                        {
                            if mask_idx == 1 && all_ults == core_ults_only {
                                continue;
                            }
                            let has_stack_consumer = (0..squad.len() as u8)
                                .any(|s| graph.slot_consumes_infliction_on_combo(s).is_some())
                                || (tier != TierKey::Easy && graph.wants_cross_corrupt());
                            let tail_modes: &[bool] = if has_stack_consumer {
                                &[false, true]
                            } else {
                                &[false]
                            };

                            for &hold_tail in tail_modes {
                                let mut seq_id = 0u32;
                                let mut prog =
                                    build_stance_opener_prefix(&mut seq_id, squad, &graph);

                                for r in 0..k_rounds {
                                    let is_tail = hold_tail && (r + 1 == k_rounds);
                                    let mut round_insts = build_single_charge_round(
                                        &mut seq_id,
                                        squad,
                                        &graph,
                                        tier,
                                        &policies,
                                        &order,
                                        b_cnt,
                                        r,
                                        k_rounds,
                                        is_tail,
                                        false,
                                    );
                                    prog.append(&mut round_insts);
                                }

                                let mut burst = build_burst_payoff_template(
                                    &mut seq_id,
                                    squad,
                                    &graph,
                                    controller_slot,
                                    tier,
                                    &policies,
                                    ults_mask,
                                );
                                prog.append(&mut burst);

                                out.push(CandidateProgram {
                                    program: prog,
                                    charge_repeat_count: k_rounds,
                                    has_tail_variation: hold_tail && k_rounds > 1,
                                });
                            }

                            // Quasi-periodic / per-round micro-adjusted schedules (`进阶标准` & `极限上限`):
                            // Allow reducing total charging rounds (`k_rounds <= 3`, e.g. 3 -> 2 or 2.5 compact rounds)
                            // via slight, purposeful per-round tweaks instead of forcing 100% identical loops!
                            if tier != TierKey::Easy && mask_idx == 0 && k_rounds <= 3 {
                                // 1a. Cold-Start Frontloaded Opener (`3` Battles in Round 0 burning initial 200 SP bank,
                                //     followed by compact `2`-Battle subsequent rounds omitting still-active 20s pool filler!)
                                if b_cnt == 2 && k_rounds >= 2 {
                                    for &fl_tail in tail_modes {
                                        let mut seq_fl = 0u32;
                                        let mut prog_fl =
                                            build_stance_opener_prefix(&mut seq_fl, squad, &graph);
                                        for r in 0..k_rounds {
                                            let r_battles = if r == 0 { 3 } else { 2 };
                                            let is_fl_tail = fl_tail && (r + 1 == k_rounds);
                                            let mut round_insts = build_single_charge_round(
                                                &mut seq_fl,
                                                squad,
                                                &graph,
                                                tier,
                                                &policies,
                                                &order,
                                                r_battles,
                                                r,
                                                k_rounds,
                                                is_fl_tail,
                                                false,
                                            );
                                            prog_fl.append(&mut round_insts);
                                        }
                                        let mut burst_fl = build_burst_payoff_template(
                                            &mut seq_fl,
                                            squad,
                                            &graph,
                                            controller_slot,
                                            tier,
                                            &policies,
                                            ults_mask,
                                        );
                                        prog_fl.append(&mut burst_fl);
                                        out.push(CandidateProgram {
                                            program: prog_fl,
                                            charge_repeat_count: k_rounds,
                                            has_tail_variation: true,
                                        });
                                    }
                                }

                                // 1b. Compact SP-Banked Pre-Burst Tail (`b_cnt` Battles in early rounds, `b_cnt - 1` Battles in final round
                                //     banking 100+ SP into BurstPayoff so takeover skills & pre-Ult chains fire immediately without SP stalls!)
                                if b_cnt >= 2 && k_rounds >= 2 {
                                    let last_b = b_cnt - 1;
                                    for &tail_hold in tail_modes {
                                        let mut seq_ct = 0u32;
                                        let mut prog_ct =
                                            build_stance_opener_prefix(&mut seq_ct, squad, &graph);
                                        for r in 0..k_rounds {
                                            let is_last = r + 1 == k_rounds;
                                            let r_battles = if is_last { last_b } else { b_cnt };
                                            let mut round_insts = build_single_charge_round(
                                                &mut seq_ct,
                                                squad,
                                                &graph,
                                                tier,
                                                &policies,
                                                &order,
                                                r_battles,
                                                r,
                                                k_rounds,
                                                tail_hold && is_last,
                                                false,
                                            );
                                            prog_ct.append(&mut round_insts);
                                        }
                                        let mut burst_ct = build_burst_payoff_template(
                                            &mut seq_ct,
                                            squad,
                                            &graph,
                                            controller_slot,
                                            tier,
                                            &policies,
                                            ults_mask,
                                        );
                                        prog_ct.append(&mut burst_ct);
                                        out.push(CandidateProgram {
                                            program: prog_ct,
                                            charge_repeat_count: k_rounds,
                                            has_tail_variation: true,
                                        });
                                    }
                                }

                                // 1c. Focused Core Top-Up Round (`extra_core_battle` in Round 0 burning initial 200 SP bank):
                                //     Weaves 1 extra PrimaryCore/SubCore Battle (+ triggered Combos) in Round 0 so stack/energy
                                //     builders (`庄方宜` 9 swords, `莱万汀` 4 Molten, `别礼` 240 USP, etc.) finish in `k_rounds <= 2`
                                //     instead of repeating an entire extra full round!
                                if k_rounds <= 2 {
                                    for &tu_tail in tail_modes {
                                        let mut seq_tu = 0u32;
                                        let mut prog_tu = build_stance_opener_prefix(
                                            &mut seq_tu,
                                            squad,
                                            &graph,
                                        );
                                        for r in 0..k_rounds {
                                            let is_tu_tail = tu_tail && (r + 1 == k_rounds);
                                            let mut round_insts = build_single_charge_round(
                                                &mut seq_tu,
                                                squad,
                                                &graph,
                                                tier,
                                                &policies,
                                                &order,
                                                b_cnt,
                                                r,
                                                k_rounds,
                                                is_tu_tail,
                                                r == 0,
                                            );
                                            prog_tu.append(&mut round_insts);
                                        }
                                        let mut burst_tu = build_burst_payoff_template(
                                            &mut seq_tu,
                                            squad,
                                            &graph,
                                            controller_slot,
                                            tier,
                                            &policies,
                                            ults_mask,
                                        );
                                        prog_tu.append(&mut burst_tu);
                                        out.push(CandidateProgram {
                                            program: prog_tu,
                                            charge_repeat_count: k_rounds,
                                            has_tail_variation: k_rounds > 1,
                                        });
                                    }
                                }

                                // 2. Alternating round producer order
                                if k_rounds >= 2 && order_alt != order {
                                    let mut seq_alt = 0u32;
                                    let mut prog_alt =
                                        build_stance_opener_prefix(&mut seq_alt, squad, &graph);
                                    for r in 0..k_rounds {
                                        let is_tail = has_stack_consumer && (r + 1 == k_rounds);
                                        let use_ord = if r % 2 == 1 { &order_alt } else { &order };
                                        let mut round_insts = build_single_charge_round(
                                            &mut seq_alt,
                                            squad,
                                            &graph,
                                            tier,
                                            &policies,
                                            use_ord,
                                            b_cnt,
                                            r,
                                            k_rounds,
                                            is_tail,
                                            false,
                                        );
                                        prog_alt.append(&mut round_insts);
                                    }
                                    let mut burst_alt = build_burst_payoff_template(
                                        &mut seq_alt,
                                        squad,
                                        &graph,
                                        controller_slot,
                                        tier,
                                        &policies,
                                        ults_mask,
                                    );
                                    prog_alt.append(&mut burst_alt);
                                    out.push(CandidateProgram {
                                        program: prog_alt,
                                        charge_repeat_count: k_rounds,
                                        has_tail_variation: true,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        ScenarioMode::Timed => {
            let horizon_ms = timed_horizon_ms.unwrap_or(45_000).max(3_000);
            let approx_cycles = ((horizon_ms / 24_000) as usize + 1).clamp(1, 5);
            let order = rank_charge_battle_slots(squad, &graph, &policies, 0);
            let k_choices: &[u8] = if horizon_ms < 14_000 {
                &[0, 1, 2]
            } else if horizon_ms < 28_000 {
                &[1, 2, 3]
            } else {
                &[2, 3]
            };

            let has_stack_consumer = (0..squad.len() as u8)
                .any(|s| graph.slot_consumes_infliction_on_combo(s).is_some());

            for &k_rounds in k_choices {
                if k_rounds == 0 {
                    let mut seq_z = 0u32;
                    let mut prog_z = build_stance_opener_prefix(&mut seq_z, squad, &graph);
                    let mut op_round = build_single_charge_round(
                        &mut seq_z,
                        squad,
                        &graph,
                        tier,
                        &policies,
                        &order,
                        2,
                        0,
                        1,
                        false,
                        false,
                    );
                    for inst in &mut op_round {
                        inst.section = SectionKind::Opener;
                    }
                    let mut burst_z = build_burst_payoff_template(
                        &mut seq_z,
                        squad,
                        &graph,
                        controller_slot,
                        tier,
                        &policies,
                        &all_ults,
                    );
                    prog_z.append(&mut op_round);
                    prog_z.append(&mut burst_z);
                    out.push(CandidateProgram {
                        program: prog_z,
                        charge_repeat_count: 0,
                        has_tail_variation: false,
                    });
                } else {
                    let frontload_modes: &[bool] = if tier == TierKey::Easy || k_rounds < 2 {
                        &[false]
                    } else {
                        &[false, true]
                    };
                    for &frontload_r0 in frontload_modes {
                        let mut seq_t = 0u32;
                        let mut prog_t = build_stance_opener_prefix(&mut seq_t, squad, &graph);
                        for cyc in 0..approx_cycles {
                            for r in 0..k_rounds {
                                let is_tail = has_stack_consumer && (r + 1 == k_rounds);
                                let r_battles = if frontload_r0 && cyc == 0 && r == 0 {
                                    3
                                } else {
                                    2
                                };
                                let mut round_insts = build_single_charge_round(
                                    &mut seq_t,
                                    squad,
                                    &graph,
                                    tier,
                                    &policies,
                                    &order,
                                    r_battles,
                                    r,
                                    k_rounds,
                                    is_tail,
                                    false,
                                );
                                prog_t.append(&mut round_insts);
                            }
                            let mut burst = build_burst_payoff_template(
                                &mut seq_t,
                                squad,
                                &graph,
                                controller_slot,
                                tier,
                                &policies,
                                &all_ults,
                            );
                            prog_t.append(&mut burst);
                        }
                        out.push(CandidateProgram {
                            program: prog_t,
                            charge_repeat_count: k_rounds,
                            has_tail_variation: (has_stack_consumer || frontload_r0)
                                && k_rounds > 1,
                        });
                    }
                }
            }
        }
    }

    let mut deduped: Vec<CandidateProgram> = Vec::with_capacity(out.len());
    for cand in out {
        let is_dup = deduped.iter().any(|existing| {
            existing.program.len() == cand.program.len()
                && existing
                    .program
                    .iter()
                    .zip(cand.program.iter())
                    .all(|(a, b)| {
                        a.slot == b.slot
                            && a.action == b.action
                            && a.form_id == b.form_id
                            && a.cue == b.cue
                            && a.cue_value == b.cue_value
                    })
        });
        if !is_dup {
            deduped.push(cand);
        }
    }
    deduped
}
