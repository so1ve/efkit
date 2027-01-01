mod panel_and_suits;
mod weapons_on_cast_and_hit;
mod weapons_on_status;
mod weapons_on_support;

use super::SimStepper;
use super::healing::Heal;
use crate::api::{
    BuffTarget, DamageBreakdownReport, Elem, ElemFilter, ScenarioMode::HotBurst, TargetInput,
};
use crate::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use crate::catalog::CATALOG;
use crate::compile::CompiledSlotProgram;
use crate::engine::damage::{BuffOrigin, DamageKind, deal_hit_damage, upsert_buff};
use crate::engine::observers::{EventLogSink, NoopSink, SimSink, Source};
use crate::engine::reactions::{
    ApplyInflictionArgs, ArtsAnomalyArgs, ConsumeAnomaliesArgs, ConsumeInflictionArgs, EventList,
    NoopDispatcher, PhysAnomalyArgs, SyncEventDispatcher, apply_arts_infliction,
    apply_break_stacks, apply_phys_anomaly, consume_arts_anomalies, consume_arts_infliction,
    dispatch_buff_applied, make_header, trigger_forced_arts_anomaly,
};
use crate::engine::tests::{input, near, target};
use crate::engine::types::{BuffRequest, HitOrder, MoveList, TargetAttachment};
use crate::engine::world::{CastContext, SquadSlotStatic, compile_squad_static};
use crate::kits::operators::helpers::DEFAULT_LINK_DURATION_MS;
use crate::kits::{build_operator_ir, compile_suit_ir, compile_weapon_ir};
use crate::report::projection::{ProjectedTrace, project_events};
use crate::rules::{
    ArtsAnomalyKind, AttachmentConsumeOn, AttachmentKind, BattleEvent, BuffStat, DefinitionContext,
    EventKind, EventPhase, HealTarget, HitSkillKind, PhysAnomalyKind, PhysicalControl, TargetScope,
};
use ArtsAnomalyKind::{Burning, Conduct, Corrupt, Frozen, NaturalBurst};
use Elem::{Cryst, Fire, Natural, Physical, Pulse};
use ElemFilter::{All, AllSpell, Exact};
use HitSkillKind::{Attack, Battle, Combo, Other, Ultimate};
use TestFx as Fx;
use TestHpConsumeAmount as HpConsumeAmount;
use TestHpConsumeTarget as HpConsumeTarget;

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum TestHpConsumeTarget {
    SelfOnly,
    Slot(u8),
    AllAllies,
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum TestHpConsumeAmount {
    Flat(f64),
    FractionOfCurrent(f64),
    FractionOfMax(f64),
}

#[allow(dead_code)]
enum TestFx {
    DealHit(HitOrder),
    ApplyArtsInfliction {
        reaction_override: Option<(u64, f64)>,
        elem: Elem,
        from_battle: bool,
        scope: TargetScope,
    },
    TriggerForcedArtsAnomaly {
        kind: ArtsAnomalyKind,
        duration: Option<u64>,
        enh_rate: f64,
        level: u8,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsAnomalies {
        scope: TargetScope,
        burning: bool,
        conduct: bool,
        frozen: bool,
        corrupt: bool,
    },
    ConsumeArtsInfliction {
        max_stacks: u8,
        filter: Option<Elem>,
        emit_consume_fact: bool,
        scope: TargetScope,
    },
    ApplyBuff(BuffRequest),
    RecoverSkillSp {
        sp_milli: i64,
    },
    RefundCastSp {
        sp_milli: i64,
    },
    Heal {
        target: HealTarget,
        amount: f64,
        extra_ratio: f64,
        source: HitSkillKind,
    },
    ConsumeHp {
        target: HpConsumeTarget,
        amount: HpConsumeAmount,
        floor_ratio: f64,
        bypass_shield: bool,
    },
    ApplyPhysAnomaly {
        kind: PhysAnomalyKind,
        applied_cc: bool,
        from_battle: bool,
        crush_mult_scale: f64,
    },
    AddBreakStacksDirectly {
        count: u8,
    },
    PhysicalControl {
        kind: PhysicalControl,
        duration_ms: u64,
        forced: bool,
        from_battle: bool,
    },
    SetTargetControl {
        immobilize_ms: u64,
        slow_ms: u64,
    },
    Weaken {
        rate: f64,
        duration_ms: u64,
    },
    GainLink {
        duration_ms: u64,
    },
    AttachToTarget {
        key: &'static str,
        kind: AttachmentKind,
        consume_on: AttachmentConsumeOn,
        dur_combat_ms: u64,
        status_taken: Option<(ElemFilter, f64)>,
        immobilizes: bool,
    },
    TriggerControllerFinalStrike {
        mult_override: Option<f64>,
        poise_override: Option<f64>,
        sp_gain_override_milli: Option<i64>,
        preserve_chain_progress: bool,
    },
}

fn attach_suit(slot: &mut SquadSlotStatic, inp: &crate::api::SlotLoadoutInput, suit_id: &str) {
    let cat_op = CATALOG.resolve_operator(slot.operator_id).unwrap();
    let op_ir = build_operator_ir(
        slot.panel.op_idx,
        &DefinitionContext {
            op: cat_op,
            elite: inp.elite,
            potential: inp.potential.min(5),
            skill_levels: inp.skill_levels,
            wisd: slot.panel.stance_attrs.0,
            will: slot.panel.stance_attrs.1,
        },
    );
    let wpn_ir = CATALOG
        .raw
        .weapons
        .get(&inp.weapon_id)
        .map(|w| compile_weapon_ir(w, &inp.weapon_ranks));
    let suit_ir = compile_suit_ir(suit_id, &CATALOG.raw.suits[suit_id].bb);
    let mut kits = vec![&op_ir];
    if let Some(ref w) = wpn_ir {
        kits.push(w);
    }
    kits.push(&suit_ir);
    slot.program =
        CompiledSlotProgram::compile(&kits, None, cat_op.main_attr, cat_op.sub_attr).unwrap();
}

fn team_with(entries: &[(&str, &str)]) -> Vec<SquadSlotStatic> {
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(operator, weapon)| {
            let mut slot = input(operator);
            slot.weapon_id = weapon.to_owned();
            slot
        })
        .collect();
    compile_squad_static(&inputs, &compute_squad_panels(&inputs))
}

fn team_with_ranks(entries: &[(&str, &str, [u8; 3])]) -> Vec<SquadSlotStatic> {
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(operator, weapon, ranks)| {
            let mut slot = input(operator);
            slot.weapon_id = weapon.to_owned();
            slot.weapon_ranks = ranks;
            slot
        })
        .collect();
    compile_squad_static(&inputs, &compute_squad_panels(&inputs))
}

fn team(weapon: &str) -> Vec<SquadSlotStatic> {
    let operator = match CATALOG.raw.weapons[weapon].weapon_type {
        1 => "endministrator",
        2 => "perlica",
        3 => "snowshine",
        5 => "avywenna",
        6 => "fluorite",
        _ => unreachable!(),
    };
    team_with(&[(operator, weapon), ("akekuri", ""), ("chen_qianyu", "")])
}

fn sim(team: &[SquadSlotStatic]) -> SimStepper<'_> {
    SimStepper::new(team, &target(), HotBurst, None, 0)
}

fn suit(id: &str) -> Vec<SquadSlotStatic> {
    let entries = [("da_pan", ""), ("akekuri", ""), ("endministrator", "")];
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(operator, weapon)| {
            let mut slot = input(operator);
            slot.weapon_id = weapon.to_owned();
            slot
        })
        .collect();
    let mut slots = compile_squad_static(&inputs, &compute_squad_panels(&inputs));
    attach_suit(&mut slots[0], &inputs[0], id);
    slots
}

fn suit_on_slots(id: &str, which: &[usize]) -> Vec<SquadSlotStatic> {
    let entries = [("da_pan", ""), ("akekuri", ""), ("endministrator", "")];
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(operator, weapon)| {
            let mut slot = input(operator);
            slot.weapon_id = weapon.to_owned();
            slot
        })
        .collect();
    let mut slots = compile_squad_static(&inputs, &compute_squad_panels(&inputs));
    for &i in which {
        attach_suit(&mut slots[i], &inputs[i], id);
    }
    slots
}

fn team_with_suit(weapon: &str, suit_id: &str) -> Vec<SquadSlotStatic> {
    let operator = match CATALOG.raw.weapons[weapon].weapon_type {
        1 => "endministrator",
        2 => "perlica",
        3 => "snowshine",
        5 => "avywenna",
        6 => "fluorite",
        _ => unreachable!(),
    };
    let entries = [(operator, weapon), ("akekuri", ""), ("chen_qianyu", "")];
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(op, wpn)| {
            let mut slot = input(op);
            slot.weapon_id = wpn.to_owned();
            slot
        })
        .collect();
    let mut slots = compile_squad_static(&inputs, &compute_squad_panels(&inputs));
    attach_suit(&mut slots[0], &inputs[0], suit_id);
    slots
}

fn begin(s: &mut SimStepper<'_>, slot: usize, kind: HitSkillKind) -> CastContext {
    let team = s.ctx.squad;
    let cast = CastContext::begin(&mut s.world, team, slot as u8, kind);
    let mut ev = BattleEvent::simple(
        make_header(&s.world, Some(slot as u8), EventPhase::BeforeCast, None),
        EventKind::CastStarted,
    );
    ev.skill_kind = Some(kind);
    let mut deferred = EventList::new();
    s.ctx.dispatch_sync(
        &mut s.world,
        EventPhase::BeforeCast,
        ev,
        &mut deferred,
        &mut NoopSink,
    );
    cast
}

fn batch(
    s: &mut SimStepper<'_>,
    slot: usize,
    cast: CastContext,
    effects: Vec<Fx>,
) -> ProjectedTrace {
    let mut trace = EventLogSink::new(true);
    trace.replace_source(Source {
        program_index: Some(0),
        press_slot: Some(slot as u8),
    });
    let prev_cast_kind = s.world.active_slots()[slot].active_cast_kind;
    s.world.active_slots_mut()[slot].active_cast_kind =
        (cast.kind != HitSkillKind::Other).then_some(cast.kind);

    let squad = s.ctx.squad;
    let mut events = EventList::new();
    for fx in effects {
        match fx {
            Fx::DealHit(mut h) => {
                if h.kind == cast.kind {
                    h.cast_bonus = cast.bonus;
                    h.weapon_stacks = cast.weapon_stacks;
                    if cast.link_stacks > 0 {
                        let step = if cast.kind == HitSkillKind::Battle {
                            0.15
                        } else {
                            0.10
                        };
                        h.link_mult = 1.0 + step * f64::from(1 + cast.link_stacks);
                    }
                }
                deal_hit_damage(
                    &mut s.world,
                    slot,
                    squad,
                    &h,
                    DamageKind::Direct,
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::ApplyArtsInfliction {
                reaction_override,
                elem,
                from_battle,
                scope,
            } => {
                let (duration, enh_rate) = match reaction_override {
                    Some((d, e)) => (Some(d), e),
                    None => (None, 1.0),
                };
                apply_arts_infliction(
                    &mut s.world,
                    slot,
                    squad,
                    ApplyInflictionArgs {
                        elem,
                        from_battle,
                        scope,
                        duration,
                        enh_rate,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::TriggerForcedArtsAnomaly {
                kind,
                duration,
                enh_rate,
                level,
                from_battle,
                scope,
            } => {
                trigger_forced_arts_anomaly(
                    &mut s.world,
                    slot,
                    squad,
                    ArtsAnomalyArgs {
                        kind,
                        duration,
                        enh_rate,
                        level,
                        from_battle,
                        scope,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::ConsumeArtsAnomalies {
                scope,
                burning,
                conduct,
                frozen,
                corrupt,
            } => {
                consume_arts_anomalies(
                    &mut s.world,
                    slot,
                    squad,
                    ConsumeAnomaliesArgs {
                        scope,
                        burning,
                        conduct,
                        frozen,
                        corrupt,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::ConsumeArtsInfliction {
                max_stacks,
                filter,
                emit_consume_fact,
                scope,
            } => {
                consume_arts_infliction(
                    &mut s.world,
                    slot,
                    ConsumeInflictionArgs {
                        filter,
                        max_stacks,
                        emit_consume_fact,
                        scope,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::ApplyBuff(req) => {
                upsert_buff(
                    &mut s.world,
                    slot as u8,
                    BuffOrigin::Operator,
                    &req,
                    &mut trace,
                );
                dispatch_buff_applied(
                    &mut s.world,
                    slot as u8,
                    squad,
                    &req,
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::RecoverSkillSp { sp_milli } => {
                s.world.recover_sp(sp_milli);
                let sev = BattleEvent::simple(
                    make_header(
                        &s.world,
                        Some(slot as u8),
                        EventPhase::ImmediateReaction,
                        Some(0),
                    ),
                    EventKind::SkillSpRecovered,
                );
                s.ctx.dispatch_sync(
                    &mut s.world,
                    EventPhase::ImmediateReaction,
                    sev,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::RefundCastSp { sp_milli } => {
                s.world.recover_sp(sp_milli);
            }
            Fx::Heal {
                target,
                amount,
                extra_ratio,
                source,
            } => {
                let recipients: Vec<usize> = match target {
                    HealTarget::SelfOnly => vec![slot],
                    HealTarget::Controller | HealTarget::ControllerOrLowest => {
                        vec![s.world.current_controller_slot() as usize]
                    }
                    HealTarget::Slot(i) => vec![i as usize],
                    HealTarget::Team | HealTarget::TeamWithLowHpBonus { .. } => {
                        (0..squad.len()).collect()
                    }
                };
                let src = (source != HitSkillKind::Other).then_some(source);
                for r in recipients {
                    let amt = amount + extra_ratio * f64::from(squad[r].panel.report.hp);
                    s.ctx.heal(
                        &mut s.world,
                        Heal {
                            healer: slot,
                            recipient: r,
                            amount: amt,
                            source: src,
                        },
                        &mut events,
                        &mut trace,
                    );
                }
            }
            Fx::ConsumeHp {
                target,
                amount,
                floor_ratio,
                bypass_shield,
            } => {
                let targets: Vec<usize> = match target {
                    HpConsumeTarget::SelfOnly => vec![slot],
                    HpConsumeTarget::Slot(i) => vec![i as usize],
                    HpConsumeTarget::AllAllies => (0..squad.len()).collect(),
                };
                for idx in targets {
                    let max_hp = f64::from(squad[idx].panel.report.hp);
                    let cur_hp = (max_hp - s.world.health(idx).missing_hp).max(0.0);
                    let floor_hp = max_hp * floor_ratio;
                    let raw = match amount {
                        HpConsumeAmount::Flat(v) => v,
                        HpConsumeAmount::FractionOfCurrent(r) => cur_hp * r,
                        HpConsumeAmount::FractionOfMax(r) => max_hp * r,
                    };
                    let mut rem = raw.min((cur_hp - floor_hp).max(0.0));
                    if !bypass_shield && rem > 0.0 {
                        let sh = s.world.health(idx).shield;
                        let absorbed = sh.min(rem);
                        s.world.health_mut(idx).shield -= absorbed;
                        rem -= absorbed;
                    }
                    if rem > 0.0 {
                        s.world.health_mut(idx).missing_hp =
                            (s.world.health(idx).missing_hp + rem).min(max_hp);
                        let mut ev = BattleEvent::simple(
                            make_header(
                                &s.world,
                                Some(slot as u8),
                                EventPhase::ImmediateReaction,
                                Some(0),
                            ),
                            EventKind::SlotHpLost,
                        );
                        ev.recipient_slot = Some(idx as u8);
                        ev.scalar_a = rem;
                        ev.scalar_b = s.world.hp_ratio(idx, squad);
                        s.ctx.dispatch_sync(
                            &mut s.world,
                            EventPhase::ImmediateReaction,
                            ev,
                            &mut events,
                            &mut trace,
                        );
                    }
                }
            }
            Fx::ApplyPhysAnomaly {
                kind,
                applied_cc,
                from_battle,
                crush_mult_scale,
            } => {
                apply_phys_anomaly(
                    &mut s.world,
                    slot,
                    squad,
                    PhysAnomalyArgs {
                        kind,
                        applied_cc,
                        from_battle,
                        force_control: false,
                        crush_mult_scale,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::AddBreakStacksDirectly { count } => {
                apply_break_stacks(
                    &mut s.world,
                    slot,
                    count,
                    cast.kind == HitSkillKind::Battle,
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::PhysicalControl {
                kind,
                duration_ms,
                forced,
                from_battle,
            } => {
                let now = s.world.clock.combat_ms;
                if forced || s.world.target.break_stacks > 0 {
                    let mut pev = BattleEvent::simple(
                        make_header(
                            &s.world,
                            Some(slot as u8),
                            EventPhase::ImmediateReaction,
                            Some(0),
                        ),
                        EventKind::PhysicalControlApplied,
                    );
                    pev.control_kind = Some(kind);
                    pev.count = s.world.target.target_count;
                    s.ctx.dispatch_sync(
                        &mut s.world,
                        EventPhase::ImmediateReaction,
                        pev,
                        &mut events,
                        &mut trace,
                    );
                    if kind == PhysicalControl::Launch {
                        s.world.target.airborne_until_ms =
                            s.world.target.airborne_until_ms.max(now + duration_ms);
                    } else {
                        s.world.target.airborne_until_ms = 0;
                    }
                }
                apply_phys_anomaly(
                    &mut s.world,
                    slot,
                    squad,
                    PhysAnomalyArgs {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: true,
                        from_battle,
                        force_control: forced,
                        crush_mult_scale: 1.0,
                    },
                    &mut s.ctx,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::SetTargetControl {
                immobilize_ms,
                slow_ms,
            } => {
                let now = s.world.clock.combat_ms;
                if immobilize_ms > 0 {
                    let ev = BattleEvent::simple(
                        make_header(
                            &s.world,
                            Some(slot as u8),
                            EventPhase::ImmediateReaction,
                            Some(0),
                        ),
                        EventKind::ImmobilizeApplied,
                    );
                    s.ctx.dispatch_sync(
                        &mut s.world,
                        EventPhase::ImmediateReaction,
                        ev,
                        &mut events,
                        &mut trace,
                    );
                    s.world.target.immobilized_until_ms =
                        s.world.target.immobilized_until_ms.max(now + immobilize_ms);
                }
                if slow_ms > 0 {
                    let end = &mut s.world.target.slowed_until_ms[slot];
                    *end =
                        (*end).max(u32::try_from(now.saturating_add(slow_ms)).unwrap_or(u32::MAX));
                }
            }
            Fx::Weaken { rate, duration_ms } => {
                let now = s.world.clock.combat_ms;
                s.world.target.weaken_rate = s.world.target.weaken_rate.max(rate);
                s.world.target.weaken_until_ms =
                    s.world.target.weaken_until_ms.max(now + duration_ms);
                let ev = BattleEvent::simple(
                    make_header(
                        &s.world,
                        Some(slot as u8),
                        EventPhase::ImmediateReaction,
                        Some(0),
                    ),
                    EventKind::WeakenApplied,
                );
                s.ctx.dispatch_sync(
                    &mut s.world,
                    EventPhase::ImmediateReaction,
                    ev,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::GainLink { duration_ms } => {
                let now = s.world.clock.combat_ms;
                let index = usize::from(s.world.link_stacks.min(3));
                let expiry = now.saturating_add(duration_ms).min(u64::from(u32::MAX)) as u32;
                if s.world.link_stacks < 4 || s.world.link_expiries[index] < expiry {
                    s.world.link_expiries[index] = expiry;
                }
                s.world.link_stacks = (s.world.link_stacks + 1).min(4);
                s.world.link_expiries[..usize::from(s.world.link_stacks)]
                    .sort_unstable_by(|a, b| b.cmp(a));
                let mut ev = BattleEvent::simple(
                    make_header(
                        &s.world,
                        Some(slot as u8),
                        EventPhase::ImmediateReaction,
                        Some(0),
                    ),
                    EventKind::LinkGained,
                );
                ev.count = s.world.link_stacks;
                s.ctx.dispatch_sync(
                    &mut s.world,
                    EventPhase::ImmediateReaction,
                    ev,
                    &mut events,
                    &mut trace,
                );
            }
            Fx::AttachToTarget {
                key,
                kind,
                consume_on,
                dur_combat_ms: dur_ms,
                status_taken,
                immobilizes,
            } => {
                let now = s.world.clock.combat_ms;
                let mut aev = BattleEvent::simple(
                    make_header(
                        &s.world,
                        Some(slot as u8),
                        EventPhase::ImmediateReaction,
                        Some(0),
                    ),
                    EventKind::AttachmentApplied,
                );
                aev.attachment_kind = Some(kind);
                aev.key = Some(key);
                s.ctx.dispatch_sync(
                    &mut s.world,
                    EventPhase::ImmediateReaction,
                    aev,
                    &mut events,
                    &mut trace,
                );
                s.world
                    .target
                    .attachments
                    .retain(|a| a.key != key || a.owner_slot != slot as u8);
                s.world.target.attachments.push(TargetAttachment {
                    owner_slot: slot as u8,
                    key,
                    kind,
                    consume_on,
                    expires_combat_ms: now + dur_ms,
                    status_taken,
                    immobilizes,
                });
                if immobilizes {
                    s.world.target.immobilized_until_ms =
                        s.world.target.immobilized_until_ms.max(now + dur_ms);
                    let ev = BattleEvent::simple(
                        make_header(
                            &s.world,
                            Some(slot as u8),
                            EventPhase::ImmediateReaction,
                            Some(0),
                        ),
                        EventKind::ImmobilizeApplied,
                    );
                    s.ctx.dispatch_sync(
                        &mut s.world,
                        EventPhase::ImmediateReaction,
                        ev,
                        &mut events,
                        &mut trace,
                    );
                }
            }
            Fx::TriggerControllerFinalStrike {
                mult_override,
                poise_override,
                sp_gain_override_milli,
                preserve_chain_progress,
            } => {
                s.ctx.execute_triggered_controller_final_strike(
                    &mut s.world,
                    slot as u8,
                    mult_override,
                    poise_override,
                    sp_gain_override_milli,
                    preserve_chain_progress,
                    &mut events,
                    &mut trace,
                );
            }
        }
    }
    s.world.active_slots_mut()[slot].active_cast_kind = prev_cast_kind;
    s.ctx.broadcast_events(&mut s.world, events, &mut trace);
    project_events(&trace, s.squad(), 1, s.world.clock)
}

fn emit(s: &mut SimStepper<'_>, slot: usize, kind: HitSkillKind, fx: Fx) -> ProjectedTrace {
    batch(
        s,
        slot,
        CastContext {
            kind,
            link_stacks: 0,
            weapon_stacks: 0,
            bonus: None,
        },
        vec![fx],
    )
}

fn hit(elem: Elem, kind: HitSkillKind) -> HitOrder {
    HitOrder::new(elem, 1.0, kind, "battle", 0.0)
}

// Probe a copy so checking a hit cannot itself add a layer or spend the next cast.
fn probe(s: &SimStepper<'_>, slot: usize, kind: HitSkillKind, elem: Elem) -> DamageBreakdownReport {
    let mut world = s.world.clone();
    let mut trace = EventLogSink::new(true);
    trace.replace_source(Source {
        program_index: Some(0),
        press_slot: Some(slot as u8),
    });
    deal_hit_damage(
        &mut world,
        slot,
        s.squad(),
        &hit(elem, kind),
        DamageKind::Direct,
        &mut NoopDispatcher,
        &mut EventList::new(),
        &mut trace,
    );
    trace.breakdowns.remove(0)
}

fn atk(s: &SimStepper<'_>, slot: usize) -> f64 {
    probe(s, slot, Attack, Physical).runtime_atk_pct
        - s.squad()[slot].panel.report.permanent_atk_pct
}

fn bonus(s: &SimStepper<'_>, slot: usize, kind: HitSkillKind, elem: Elem) -> f64 {
    let r = &s.squad()[slot].panel.report;
    let skill = match kind {
        Battle => r.battle_skill_dmg_bonus + r.all_skill_dmg_bonus,
        Combo => r.combo_skill_dmg_bonus + r.all_skill_dmg_bonus,
        Ultimate => r.ult_skill_dmg_bonus + r.all_skill_dmg_bonus,
        Attack => r.normal_attack_dmg_bonus,
        Other => 0.0,
    };
    probe(s, slot, kind, elem).dmg_bonus_mult
        - 1.0
        - r.all_dmg_bonus
        - r.elem_dmg_bonus.to_array()[elem.idx()]
        - skill
        - if elem.is_spell() {
            r.spell_dmg_bonus
        } else {
            0.0
        }
}

fn arts(s: &SimStepper<'_>, slot: usize) -> f64 {
    s.world.runtime_arts_intensity(slot, s.squad()) - s.squad()[slot].panel.arts_intensity_f64
}

fn cast_bonus(s: &mut SimStepper<'_>, cast: CastContext, elem: Elem) -> f64 {
    let base = probe(s, 0, cast.kind, elem).dmg_bonus_mult;
    let mut trace = batch(s, 0, cast, vec![Fx::DealHit(hit(elem, cast.kind))]);
    trace
        .step_buckets
        .remove(0)
        .primary_breakdown
        .unwrap()
        .dmg_bonus_mult
        - base
}

fn inflict(elem: Elem) -> Fx {
    Fx::ApplyArtsInfliction {
        reaction_override: None,
        elem,
        from_battle: false,
        scope: TargetScope::AllTargets,
    }
}
fn anomaly(kind: ArtsAnomalyKind) -> Fx {
    Fx::TriggerForcedArtsAnomaly {
        kind,
        duration: None,
        enh_rate: 1.0,
        level: 1,
        from_battle: false,
        scope: TargetScope::PrimaryOnly,
    }
}
fn consume(kind: ArtsAnomalyKind) -> Fx {
    Fx::ConsumeArtsAnomalies {
        scope: TargetScope::PrimaryOnly,
        burning: kind == Burning,
        conduct: kind == Conduct,
        frozen: kind == Frozen,
        corrupt: kind == Corrupt,
    }
}
fn spend() -> Fx {
    Fx::ConsumeArtsInfliction {
        max_stacks: 0,
        filter: None,
        emit_consume_fact: true,
        scope: TargetScope::PrimaryOnly,
    }
}
fn vuln(filter: ElemFilter) -> Fx {
    Fx::ApplyBuff(BuffRequest::new(
        "vuln",
        BuffTarget::Enemy,
        BuffStat::Vuln,
        filter,
        0.1,
        1000,
    ))
}
fn amp(filter: ElemFilter, target: BuffTarget) -> Fx {
    Fx::ApplyBuff(BuffRequest::new(
        "amp",
        target,
        BuffStat::Amp,
        filter,
        0.1,
        1000,
    ))
}
fn recover() -> Fx {
    Fx::RecoverSkillSp { sp_milli: 1000 }
}
fn heal(source: HitSkillKind, target: HealTarget) -> Fx {
    Fx::Heal {
        target,
        amount: 100.0,
        extra_ratio: 0.0,
        source,
    }
}
fn phys(kind: PhysAnomalyKind) -> Fx {
    Fx::ApplyPhysAnomaly {
        kind,
        applied_cc: false,
        from_battle: false,
        crush_mult_scale: 1.0,
    }
}
fn control(kind: PhysicalControl) -> Fx {
    Fx::PhysicalControl {
        kind,
        duration_ms: 1000,
        forced: false,
        from_battle: false,
    }
}
fn at(s: &mut SimStepper<'_>, ms: u64) {
    s.world.advance_combat_time(ms - s.world.clock.combat_ms);
}

fn taken(s: &SimStepper<'_>, elem: Elem) -> f64 {
    probe(s, 1, Attack, elem)
        .vuln_sources
        .iter()
        .filter(|row| row.key.starts_with("wpn_"))
        .map(|row| row.value)
        .sum()
}
