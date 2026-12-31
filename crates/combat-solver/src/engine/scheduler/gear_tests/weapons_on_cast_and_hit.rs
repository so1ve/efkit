use super::*;

#[test]
fn khravengger_checks_cold_at_combo_impact_and_battle_infliction() {
    let t = team("wpn_claym_0013");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    emit(&mut s, 0, Combo, Fx::DealHit(hit(Cryst, Combo)));
    emit(&mut s, 0, Ultimate, inflict(Cryst));
    near(bonus(&s, 0, Attack, Cryst), 0.0);
    emit(&mut s, 0, Battle, inflict(Cryst));
    near(bonus(&s, 0, Attack, Cryst), 0.10);
    at(&mut s, 100);
    emit(&mut s, 0, Combo, Fx::DealHit(hit(Cryst, Combo)));
    near(bonus(&s, 0, Attack, Cryst), 0.30);
    at(&mut s, 15000);
    near(bonus(&s, 0, Attack, Cryst), 0.20);
}

#[test]
fn jade_vessel_immobilization_and_ultimate_arm_only_the_next_whole_combo() {
    let t = team("wpn_claym_0018");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, vuln(Exact(Physical)));
    emit(
        &mut s,
        0,
        Battle,
        Fx::SetTargetControl {
            immobilize_ms: 0,
            slow_ms: 5000,
        },
    );
    let c = begin(&mut s, 0, Combo);
    near(cast_bonus(&mut s, c, Fire), 0.0);
    near(taken(&s, Cryst), 0.0);
    emit(
        &mut s,
        0,
        Battle,
        Fx::SetTargetControl {
            immobilize_ms: 1500,
            slow_ms: 0,
        },
    );
    let c = begin(&mut s, 0, Combo);
    for e in [Cryst, Physical] {
        near(cast_bonus(&mut s, c, e), 0.25);
    }
    let c = begin(&mut s, 0, Combo);
    near(cast_bonus(&mut s, c, Cryst), 0.0);
    begin(&mut s, 0, Ultimate);
    at(&mut s, 19999);
    let u = begin(&mut s, 0, Combo);
    near(cast_bonus(&mut s, u, Cryst), 0.25);
    at(&mut s, 29999);
    near(taken(&s, Cryst), 0.075);
    at(&mut s, 30000);
    near(taken(&s, Cryst), 0.0);
    begin(&mut s, 0, Ultimate);
    at(&mut s, 50000);
    let expired = begin(&mut s, 0, Combo);
    near(cast_bonus(&mut s, expired, Cryst), 0.0);
}

#[test]
fn oblivion_casts_expire_independently_at_fifteen_seconds() {
    let t = team("wpn_funnel_0009");
    let mut s = sim(&t);
    begin(&mut s, 0, Battle);
    near(bonus(&s, 0, Battle, Fire), 0.0);
    begin(&mut s, 0, Ultimate);
    at(&mut s, 1000);
    begin(&mut s, 0, Combo);
    near(bonus(&s, 0, Attack, Pulse), 0.36);
    near(bonus(&s, 0, Attack, Physical), 0.0);
    at(&mut s, 15000);
    near(bonus(&s, 0, Attack, Pulse), 0.12);
    at(&mut s, 16000);
    near(bonus(&s, 0, Attack, Pulse), 0.0);
}

#[test]
fn delivery_guaranteed_counts_only_successful_combo_launches_up_to_three_targets() {
    let t = team("wpn_funnel_0011");
    for count in [1, 2, 4] {
        let mut s = SimStepper::new(
            &t,
            &TargetInput {
                target_count: count,
                ..target()
            },
            HotBurst,
            None,
            0,
        );
        emit(&mut s, 0, Combo, control(PhysicalControl::Launch));
        emit(&mut s, 0, Combo, control(PhysicalControl::Knockdown));
        emit(&mut s, 0, Battle, control(PhysicalControl::Launch));
        near(bonus(&s, 1, Attack, Fire), 0.0);
        emit(&mut s, 0, Combo, control(PhysicalControl::Launch));
        near(
            bonus(&s, 1, Attack, Fire),
            0.12 + 0.035 * f64::from(count.min(3)),
        );
    }
}

#[test]
fn phantom_pain_triggers_on_cast_not_anomaly_and_caps_at_three() {
    let t = team("wpn_claym_0016");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    emit(&mut s, 0, Ultimate, phys(PhysAnomalyKind::Break));
    near(bonus(&s, 0, Attack, Physical), 0.0);
    for (ms, k, n) in [
        (0, Battle, 1),
        (99, Combo, 1),
        (100, Combo, 2),
        (200, Battle, 3),
        (300, Battle, 3),
    ] {
        at(&mut s, ms);
        begin(&mut s, 0, k);
        near(bonus(&s, 0, Attack, Physical), 0.055 * f64::from(n));
    }
    at(&mut s, 20100);
    near(bonus(&s, 0, Attack, Physical), 0.11);
}

#[test]
fn elemental_attachment_can_leave_target_mobile_and_grand_vision_unarmed() {
    let t = team("wpn_sword_0021");
    let mut s = sim(&t);
    emit(
        &mut s,
        0,
        Combo,
        Fx::AttachToTarget {
            key: "mark",
            kind: crate::operators::AttachmentKind::Generic,
            consume_on: AttachmentConsumeOn::PhysAnomaly,
            dur_combat_ms: 10000,
            status_taken: Some((Exact(Fire), 0.1)),
            immobilizes: false,
        },
    );
    assert!(s.world.target.can_attack(s.world.clock.combat_ms));
    near(probe(&s, 0, Attack, Fire).vuln_mult, 1.1);
    near(probe(&s, 0, Attack, Physical).vuln_mult, 1.0);
    let cast = begin(&mut s, 0, Battle);
    near(cast_bonus(&mut s, cast, Physical), 0.0);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
    near(probe(&s, 0, Attack, Fire).vuln_mult, 1.0);
}

#[test]
fn grand_vision_crystal_or_freeze_arms_one_physical_cast() {
    for fx in [
        anomaly(Frozen),
        Fx::AttachToTarget {
            key: "originium_crystal",
            kind: crate::operators::AttachmentKind::OriginiumCrystal,
            consume_on: AttachmentConsumeOn::PhysAnomaly,
            dur_combat_ms: 10000,
            status_taken: Some((Exact(Physical), 0.1)),
            immobilizes: true,
        },
    ] {
        let t = team("wpn_sword_0021");
        let mut s = sim(&t);
        emit(&mut s, 0, Combo, anomaly(Conduct));
        let wrong = begin(&mut s, 0, Battle);
        near(cast_bonus(&mut s, wrong, Physical), 0.0);
        emit(&mut s, 0, Combo, fx);
        begin(&mut s, 0, Combo);
        let first = begin(&mut s, 0, Ultimate);
        let next = begin(&mut s, 0, Battle);
        near(cast_bonus(&mut s, first, Physical), 0.36);
        near(cast_bonus(&mut s, first, Fire), 0.0);
        near(cast_bonus(&mut s, next, Physical), 0.0);
    }
}

#[test]
fn lupine_scarlet_wolf_blood_and_fury_cover_physical_and_fire_only() {
    let mut t = team("wpn_sword_0022");
    t[0].panel.report.crit_rate = 1.0;
    let mut s = sim(&t);
    for n in 0..=16 {
        let v = 0.01 * f64::from(n) + if n == 16 { 0.24 } else { 0.0 };
        for e in [Physical, Fire] {
            near(bonus(&s, 0, Attack, e), v);
        }
        near(bonus(&s, 0, Attack, Cryst), 0.0);
        emit(&mut s, 0, Attack, Fx::DealHit(hit(Physical, Attack)));
    }
    at(&mut s, 20000);
    near(bonus(&s, 0, Attack, Fire), 0.0);
}

#[test]
fn exemplar_requires_skill_impact_with_independent_thirty_second_stacks() {
    let t = team("wpn_claym_0004");
    let mut s = sim(&t);
    begin(&mut s, 0, Battle);
    emit(&mut s, 0, Combo, Fx::DealHit(hit(Physical, Combo)));
    near(bonus(&s, 0, Battle, Physical), 0.0);
    for (ms, k, n) in [
        (0, Battle, 1),
        (99, Ultimate, 1),
        (100, Ultimate, 2),
        (200, Battle, 3),
        (300, Ultimate, 3),
    ] {
        at(&mut s, ms);
        emit(&mut s, 0, k, Fx::DealHit(hit(Fire, k)));
        near(bonus(&s, 0, Attack, Physical), 0.1 * f64::from(n));
        near(bonus(&s, 0, Attack, Fire), 0.0);
    }
    at(&mut s, 30100);
    near(bonus(&s, 0, Attack, Physical), 0.2);
}

#[test]
fn sundered_prince_only_doubles_attack_and_boosts_poise_for_the_controller_final_strike() {
    let t = team("wpn_claym_0008");
    for controller in [0, 1] {
        let mut s = SimStepper::new(&t, &target(), HotBurst, None, controller);
        let mut h = hit(Physical, Attack);
        h.poise = 10.0;
        emit(&mut s, 0, Attack, Fx::DealHit(h.clone()));
        near(atk(&s, 0), 0.0);
        h.is_final_strike = true;
        emit(&mut s, 0, Attack, Fx::DealHit(h));
        near(atk(&s, 0), if controller == 0 { 0.20 } else { 0.1 });
        near(
            s.world.target.poise_current,
            if controller == 0 { 21.2 } else { 20.0 },
        );
        at(&mut s, 8000);
        near(atk(&s, 0), 0.0);
    }
}

#[test]
fn home_longing_combo_layers_only_affect_cold_and_nature_battle_hits() {
    let t = team("wpn_pistol_0007");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    near(bonus(&s, 0, Battle, Cryst), 0.0);
    begin(&mut s, 0, Combo);
    at(&mut s, 500);
    begin(&mut s, 0, Combo);
    for e in [Natural, Cryst] {
        near(bonus(&s, 0, Battle, e), 0.16);
        near(bonus(&s, 0, Combo, e), 0.0);
    }
    near(bonus(&s, 0, Battle, Fire), 0.0);
    at(&mut s, 20000);
    near(bonus(&s, 0, Battle, Natural), 0.08);
}

#[test]
fn wedge_battle_cast_and_anomaly_are_separate() {
    let t = team("wpn_pistol_0008");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, anomaly(Frozen));
    near(bonus(&s, 0, Battle, Cryst), 0.0);
    begin(&mut s, 0, Battle);
    near(bonus(&s, 0, Combo, Fire), 0.08);
    at(&mut s, 200);
    emit(&mut s, 0, Battle, anomaly(Burning));
    near(bonus(&s, 0, Combo, Fire), 0.24);
    at(&mut s, 15000);
    near(bonus(&s, 0, Combo, Fire), 0.16);
}

#[test]
fn glorious_memory_and_aspirant_have_distinct_break_and_launch_conditions_and_half_second_icds() {
    for (id, launch) in [("wpn_sword_0017", false), ("wpn_sword_0015", true)] {
        let t = team(id);
        let mut s = sim(&t);
        emit(&mut s, 0, Attack, phys(PhysAnomalyKind::Break));
        let c = begin(&mut s, 0, Ultimate);
        near(cast_bonus(&mut s, c, Physical), 0.0);
        for ms in [0, 499, 500, 1000, 1500] {
            at(&mut s, ms);
            s.world.target.break_stacks = 1;
            emit(
                &mut s,
                0,
                Battle,
                if launch {
                    control(PhysicalControl::Launch)
                } else {
                    phys(PhysAnomalyKind::Break)
                },
            );
        }
        let b = begin(&mut s, 0, Battle);
        near(cast_bonus(&mut s, b, Physical), 0.0);
        let u = begin(&mut s, 0, Ultimate);
        near(cast_bonus(&mut s, u, Physical), 0.36);
        near(cast_bonus(&mut s, u, Fire), if launch { 0.0 } else { 0.36 });
        let u = begin(&mut s, 0, Ultimate);
        near(cast_bonus(&mut s, u, Physical), 0.0);
        for ms in [2000, 2499, 2500] {
            at(&mut s, ms);
            s.world.target.break_stacks = 1;
            emit(&mut s, 0, Combo, control(PhysicalControl::Launch));
        }
        let u = begin(&mut s, 0, Ultimate);
        near(cast_bonus(&mut s, u, Physical), 0.24);
    }
}

#[test]
fn ancient_canal_requires_consumed_break_and_scales_by_actual_layers() {
    let t = team("wpn_claym_0014");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Crush));
    near(bonus(&s, 0, Battle, Physical), 0.0);
    s.world.target.break_stacks = 4;
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Fracture));
    near(bonus(&s, 0, Battle, Physical), 0.2);
    near(bonus(&s, 0, Battle, Fire), 0.0);
}

#[test]
fn chimeric_justice_does_not_refresh_on_an_existing_break() {
    let t = team("wpn_lance_0004");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
    near(atk(&s, 0), 0.15);
    at(&mut s, 1000);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
    at(&mut s, 15000);
    near(atk(&s, 0), 0.0);
}

#[test]
fn cohesive_traction_consumes_unexpired_combo_layers_on_one_battle_only() {
    let t = team("wpn_lance_0006");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    let c = begin(&mut s, 0, Battle);
    near(cast_bonus(&mut s, c, Pulse), 0.0);
    for ms in [0, 100, 200] {
        at(&mut s, ms);
        begin(&mut s, 0, Combo);
    }
    at(&mut s, 30000);
    let c = begin(&mut s, 0, Battle);
    near(cast_bonus(&mut s, c, Pulse), 0.2);
    near(cast_bonus(&mut s, c, Fire), 0.0);
    let c = begin(&mut s, 0, Battle);
    near(cast_bonus(&mut s, c, Pulse), 0.0);
}

#[test]
fn valiant_follows_physical_anomalies_only() {
    let t = team("wpn_lance_0010");
    let mut s = sim(&t);
    for (fx, n) in [(anomaly(Conduct), 0), (phys(PhysAnomalyKind::Break), 1)] {
        let trace = emit(&mut s, 0, Battle, fx);
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "wpn_valiant_followup")
                .count(),
            n
        );
    }
}

#[test]
fn jet_battle_and_combo_grant_separate_spell_windows() {
    let t = team("wpn_lance_0011");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    near(bonus(&s, 0, Battle, Fire), 0.0);
    begin(&mut s, 0, Battle);
    at(&mut s, 1000);
    begin(&mut s, 0, Combo);
    near(bonus(&s, 0, Ultimate, Fire), 0.24);
    near(bonus(&s, 0, Battle, Physical), 0.0);
    at(&mut s, 15000);
    near(bonus(&s, 0, Ultimate, Fire), 0.12);
    at(&mut s, 16000);
    near(bonus(&s, 0, Ultimate, Fire), 0.0);
}

#[test]
fn artzy_tyrannical_crit_layers_have_independent_thirty_second_windows() {
    let mut t = team("wpn_pistol_0010");
    t[0].panel.report.crit_rate = 1.0;
    let mut s = sim(&t);
    for (ms, k, n) in [
        (0, Ultimate, 0),
        (0, Battle, 1),
        (99, Combo, 1),
        (100, Combo, 2),
        (200, Battle, 3),
        (300, Battle, 3),
    ] {
        at(&mut s, ms);
        emit(&mut s, 0, k, Fx::DealHit(hit(Cryst, k)));
        near(bonus(&s, 0, Attack, Cryst), 0.14 * f64::from(n));
        near(bonus(&s, 0, Attack, Natural), 0.0);
    }
    at(&mut s, 30100);
    near(bonus(&s, 0, Attack, Cryst), 0.28);
}

#[test]
fn sundering_steel_requires_physical_anomalies_and_limits_procs_to_one_per_100ms() {
    let t = team("wpn_sword_0005");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, anomaly(Conduct));
    near(atk(&s, 0), 0.0);
    for (ms, n) in [(0, 1), (99, 1), (100, 2), (200, 2)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
        near(atk(&s, 0), 0.075 * f64::from(n));
    }
    at(&mut s, 20100);
    near(atk(&s, 0), 0.075);
}

#[test]
fn forgeborn_scathe_only_empowers_normal_attacks_after_ultimate() {
    let t = team("wpn_sword_0006");
    let mut s = sim(&t);
    begin(&mut s, 0, Combo);
    near(bonus(&s, 0, Attack, Fire), 0.0);
    begin(&mut s, 0, Ultimate);
    near(bonus(&s, 0, Attack, Fire), 0.75);
    near(bonus(&s, 0, Ultimate, Fire), 0.0);
    at(&mut s, 20000);
    near(bonus(&s, 0, Attack, Fire), 0.0);
}

#[test]
fn eminent_repute_grants_half_attack_to_allies_only_after_consumption() {
    let t = team("wpn_sword_0013");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, Fx::AddBreakStacksDirectly { count: 2 });
    near(atk(&s, 0), 0.0);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Crush));
    near(atk(&s, 0), 0.10);
    near(atk(&s, 1), 0.05);
    at(&mut s, 20000);
    near(atk(&s, 1), 0.0);
}
