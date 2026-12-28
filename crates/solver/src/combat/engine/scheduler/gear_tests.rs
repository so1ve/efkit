mod panel_and_suits;
mod weapons_on_cast_and_hit;
mod weapons_on_status;
mod weapons_on_support;

use super::SimStepper;
use super::effects::CueEffectBatch;
use crate::combat::api::{
    BuffTarget, DamageBreakdownReport, Elem, ElemFilter, ScenarioMode::HotBurst, TargetInput,
};
use crate::combat::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use crate::combat::catalog::CATALOG;
use crate::combat::engine::damage::{DamageKind, deal_hit_damage};
use crate::combat::engine::observers::{EventLogSink, NoopSink, SimSink, Source};
use crate::combat::engine::reactions::on_skill_cast_start;
use crate::combat::engine::tests::{input, near, target};
use crate::combat::engine::world::{CastContext, SquadSlotStatic, compile_squad_static};
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::*;
use crate::combat::report::projection::{ProjectedTrace, project_events};
use ArtsAnomalyKind::{Burning, Conduct, Corrupt, Frozen, NaturalBurst};
use Elem::{Cryst, Fire, Natural, Physical, Pulse};
use ElemFilter::{All, AllSpell, Exact};
use HitSkillKind::{Attack, Battle, Combo, Other, Ultimate};
use WorldEffect as Fx;

fn team_with(entries: &[(&str, &str)]) -> Vec<SquadSlotStatic> {
    let inputs: Vec<_> = entries
        .iter()
        .map(|&(operator, weapon)| {
            let mut slot = input(operator);
            slot.weapon_id = weapon.to_owned();
            slot
        })
        .collect();
    compile_squad_static(&inputs, &compute_squad_panels(&inputs), &[])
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
    let mut slots = team_with(&[("da_pan", ""), ("akekuri", ""), ("endministrator", "")]);
    slots[0].panel.suit_passive = CompiledSuitPassive::compile(id, &CATALOG.raw.suits[id].bb);
    slots
}

fn begin(s: &mut SimStepper<'_>, slot: usize, kind: HitSkillKind) -> CastContext {
    let team = s.ctx.squad;
    let cast = CastContext::begin(
        &mut s.world,
        slot as u8,
        kind,
        team[slot].panel.weapon_passive,
    );
    on_skill_cast_start(&mut s.world, slot, team, kind, &mut NoopSink);
    cast
}

fn batch(
    s: &mut SimStepper<'_>,
    slot: usize,
    cast: CastContext,
    effects: Vec<Fx>,
) -> ProjectedTrace {
    let mut trace = EventLogSink::new(true);
    s.ctx.process_effects_and_facts(
        &mut s.world,
        CueEffectBatch {
            origin_slot: slot,
            press_slot: Some(slot as u8),
            program_index: Some(0),
            cast,
            pending_sp_convert_milli: 0,
            effects: effects.into(),
        },
        &mut trace,
    );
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
        &mut crate::combat::operators::FactList::new(),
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
    Fx::ApplyBuff(BuffRequest::enemy_vuln("vuln", filter, 0.1, 1000))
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
