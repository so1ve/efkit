use super::*;

#[test]
fn catalog_passives_cover_all_high_rarity_weapons_and_t4_suits() {
    let mut count = 0;
    for w in CATALOG.raw.weapons.values().filter(|w| w.rarity >= 5) {
        count += 1;
        let skill = &w.skills[2];
        for rank in &skill.ranks {
            let passive = CompiledWeaponPassive::compile(&skill.id, rank);
            assert_eq!(
                matches!(passive, CompiledWeaponPassive::None),
                matches!(w.id.as_str(), "wpn_funnel_0007" | "wpn_sword_0007"),
                "{}",
                w.id
            );
        }
    }
    assert!(count > 0);
    assert!(!CATALOG.active_suit_ids.is_empty());
    for id in &CATALOG.active_suit_ids {
        assert!(
            CompiledSuitPassive::compile(id, &CATALOG.raw.suits[id].bb).is_active(),
            "{id}"
        );
    }
}

#[test]
fn hp_percent_uses_the_second_rank_for_panel_and_contributions() {
    for (id, op, low, high) in [
        ("wpn_claym_0006", "ember", 0.10, 0.78),
        ("wpn_claym_0007", "ember", 0.10, 0.78),
        ("wpn_claym_0009", "ember", 0.06, 0.468),
        ("wpn_claym_0012", "ember", 0.08, 0.624),
        ("wpn_claym_0015", "ember", 0.08, 0.624),
        ("wpn_funnel_0010", "xaihi", 0.10, 0.78),
    ] {
        let mut slot = input(op);
        slot.weapon_id = id.to_owned();
        let mut hp = vec![];
        for (rank, expected) in [(1, low), (9, high)] {
            slot.weapon_ranks[1] = rank;
            let mut p = compute_squad_panels(std::slice::from_ref(&slot))
                .remove(0)
                .unwrap();
            populate_panel_gear_contributions(&slot, p.op_idx, &mut p.report);
            let row = p
                .report
                .gear_stat_contributions
                .iter()
                .find(|x| x.key == "hp_pct")
                .unwrap();
            near(row.weapon_val, expected);
            assert!(row.is_percent);
            hp.push((p.report.hp, p.report.base_hp));
        }
        assert!(
            (f64::from(hp[1].0 - hp[0].0) - f64::from(hp[0].1) * (high - low)).abs() <= 1.0,
            "{id}"
        );
    }
}

#[test]
fn proselytize_main_attribute_only_and_finishing_call_combo_heal_only() {
    let mut slot = input("xaihi");
    slot.weapon_id = "wpn_funnel_0012".into();
    let mut panel = compute_squad_panels(std::slice::from_ref(&slot))
        .remove(0)
        .unwrap();
    populate_panel_gear_contributions(&slot, panel.op_idx, &mut panel.report);
    let rows: Vec<_> = panel
        .report
        .gear_stat_contributions
        .iter()
        .filter(|r| r.key.starts_with("pct_"))
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].key,
        format!("pct_{:?}", panel.report.main_attr).to_lowercase()
    );
    near(rows[0].weapon_val, 0.05);
    let t = team("wpn_claym_0012");
    near(t[0].panel.report.heal_output_bonus, 0.0);
    let mut s = sim(&t);
    for (kind, mult) in [(Battle, 1.0), (Combo, 1.2)] {
        s.world.health_mut(1).missing_hp = 1000.0;
        emit(&mut s, 0, kind, heal(kind, HealTarget::Slot(1)));
        near(
            1000.0 - s.world.health(1).missing_hp,
            100.0 * mult * (1.0 + t[1].panel.report.heal_taken_bonus),
        );
    }
}

#[test]
fn rapid_ascent_filters_each_rossi_segment_and_stagger_is_independent() {
    let t = team_with(&[("rossi", "wpn_sword_0011")]);
    let mut s = sim(&t);
    near(t[0].panel.report.battle_skill_dmg_bonus, 0.0);
    for kind in [Battle, Ultimate] {
        near(bonus(&s, 0, kind, Physical), 0.15);
        near(bonus(&s, 0, kind, Fire), 0.0);
    }
    near(bonus(&s, 0, Combo, Physical), 0.0);
    s.world.target.stagger_until_ms = 1000;
    near(bonus(&s, 0, Battle, Fire), 0.35);
}

#[test]
fn swordmancer_cooldown_is_exactly_fifteen_seconds() {
    let t = suit("suit_phy01");
    let mut s = sim(&t);
    for (ms, count) in [(0, 1), (14999, 0), (15000, 1)] {
        at(&mut s, ms);
        let tr = emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
        assert_eq!(
            tr.hits
                .iter()
                .filter(|h| h.hit_key == "suit_heavy_shockwave")
                .count(),
            count
        );
    }
}

#[test]
fn aethertech_four_break_is_independent_of_stagger_and_expires_after_ten_seconds() {
    let t = suit("suit_poise01");
    let mut s = sim(&t);
    let mut attack = hit(Physical, Battle);
    attack.poise = 10000.0;
    emit(&mut s, 0, Battle, Fx::DealHit(attack));
    near(bonus(&s, 0, Battle, Physical), 0.0);
    s.world.target.stagger_until_ms = 0;
    for i in 1..=4 {
        emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
        near(
            bonus(&s, 0, Battle, Physical),
            0.08 * f64::from(i) + if i == 4 { 0.16 } else { 0.0 },
        );
    }
    at(&mut s, 9999);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
    near(bonus(&s, 0, Battle, Physical), 0.48);
    at(&mut s, 10000);
    near(bonus(&s, 0, Battle, Physical), 0.32);
    at(&mut s, 15000);
    near(bonus(&s, 0, Battle, Physical), 0.0);
}

#[test]
fn mi_security_keeps_fractional_layers_and_uses_full_stack_probability() {
    let mut t = suit("suit_criti01");
    t[0].panel.report.crit_rate = 0.0;
    let mut s = sim(&t);
    for p in [0.2, 0.3, 1.0] {
        let mut h = hit(Physical, Battle);
        h.extra_crit_rate = p;
        emit(&mut s, 0, Battle, Fx::DealHit(h));
    }
    near(atk(&s, 0), 0.05 * 1.5);
    near(s.world.make_world_view(0, &t).runtime_crit_rate, 0.0);
    for _ in 0..2 {
        let mut h = hit(Physical, Battle);
        h.extra_crit_rate = 1.0;
        emit(&mut s, 0, Battle, Fx::DealHit(h));
    }
    near(
        s.world.make_world_view(0, &t).runtime_crit_rate,
        0.05 * 0.2 * 0.3,
    );
    at(&mut s, 5000);
    near(atk(&s, 0), 0.0);
    near(s.world.make_world_view(0, &t).runtime_crit_rate, 0.0);
}

#[test]
fn next_cast_suits_cap_and_keep_delayed_hits_after_a_different_cast() {
    for (id, trigger, consume, expected) in [
        ("suit_attri01", Combo, Battle, 0.6),
        ("suit_atk02", Battle, Combo, 0.6),
    ] {
        let t = suit(id);
        let mut s = sim(&t);
        let wrong = begin(&mut s, 0, Ultimate);
        near(cast_bonus(&mut s, wrong, Physical), 0.0);
        for _ in 0..4 {
            begin(&mut s, usize::from(trigger == Battle), trigger);
        }
        at(&mut s, 31_000);
        let active = begin(&mut s, 0, consume);
        near(cast_bonus(&mut s, active, Physical), expected);
        let next = begin(&mut s, 0, consume);
        near(cast_bonus(&mut s, next, Physical), 0.0);
        at(&mut s, 32_500);
        near(cast_bonus(&mut s, active, Fire), expected);
    }
}

#[test]
fn lynx_protects_only_healed_slots_and_honors_overheal() {
    let t = suit("suit_heal01");
    for (overheal, reduction) in [(false, 0.15), (true, 0.30)] {
        let mut s = sim(&t);
        s.world.target.conditions.assume_overheal = overheal;
        emit(&mut s, 0, Battle, heal(Battle, HealTarget::Slot(2)));
        for i in 0..3 {
            near(
                s.world.stat_bonus(i, BuffStat::DmgReduction),
                if i == 2 { reduction } else { 0.0 },
            );
        }
        at(&mut s, 10000);
        near(s.world.stat_bonus(2, BuffStat::DmgReduction), 0.0);
    }
}

#[test]
fn eternal_xiranite_excludes_owner_and_refreshes_on_delayed_status() {
    let t = suit("suit_usp02");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 1, Attack, Fire), 0.0);
    emit(&mut s, 0, Battle, vuln(AllSpell));
    near(bonus(&s, 1, Attack, Fire), 0.16);
    at(&mut s, 5000);
    emit(
        &mut s,
        0,
        Battle,
        Fx::Weaken {
            rate: 0.1,
            duration_ms: 1000,
        },
    );
    at(&mut s, 15000);
    near(bonus(&s, 1, Attack, Fire), 0.16);
    near(bonus(&s, 0, Attack, Fire), 0.0);
    at(&mut s, 20000);
    near(bonus(&s, 1, Attack, Fire), 0.0);
}

#[test]
fn frontiers_does_not_trigger_on_refunds_or_stack_with_another_owner() {
    let mut t = suit("suit_atb01");
    t[1].panel.suit_passive = t[0].panel.suit_passive;
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, Fx::RefundCastSp { sp_milli: 50000 });
    near(bonus(&s, 2, Attack, Fire), 0.0);
    emit(&mut s, 0, Battle, recover());
    at(&mut s, 5000);
    emit(&mut s, 1, Combo, recover());
    near(bonus(&s, 2, Attack, Fire), 0.16);
    at(&mut s, 15000);
    near(bonus(&s, 2, Attack, Fire), 0.16);
    at(&mut s, 20000);
    near(bonus(&s, 2, Attack, Fire), 0.0);
}

#[test]
fn qingbo_counts_only_combo_casts_and_keeps_independent_skill_layers() {
    let t = suit("suit_combo_cd01");
    let mut s = sim(&t);
    begin(&mut s, 0, Battle);
    near(bonus(&s, 0, Battle, Fire), 0.0);
    for ms in [0, 1000, 2000] {
        at(&mut s, ms);
        begin(&mut s, 0, Combo);
    }
    near(bonus(&s, 0, Attack, Physical), 0.0);
    near(bonus(&s, 0, Battle, Fire), 0.4);
    at(&mut s, 16000);
    near(bonus(&s, 0, Ultimate, Physical), 0.2);
}

#[test]
fn tide_surge_needs_two_inflictions_and_only_increases_spell_damage() {
    let t = suit("suit_burst01");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 0, Attack, Fire), 0.0);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 0, Attack, Fire), 0.35);
    near(bonus(&s, 0, Attack, Physical), 0.0);
    at(&mut s, 15000);
    near(bonus(&s, 0, Attack, Fire), 0.0);
}

#[test]
fn deep_rampart_needs_cold_or_nature_bursts_with_a_hundred_ms_cooldown() {
    let t = suit("suit_spellburst");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    emit(&mut s, 0, Battle, inflict(Fire));
    near(arts(&s, 0), 0.0);
    for (ms, n) in [(0, 1), (99, 1), (100, 2), (200, 3), (300, 3)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, anomaly(NaturalBurst));
        near(arts(&s, 0), 16.0 * f64::from(n));
    }
    at(&mut s, 20100);
    near(arts(&s, 0), 32.0);
}

#[test]
fn hot_work_and_pulser_labs_match_only_the_two_named_anomalies() {
    for (id, kind, e, wrong) in [
        ("suit_fire_natr01", Burning, Fire, Conduct),
        ("suit_fire_natr01", Corrupt, Natural, Frozen),
        ("suit_pulse_cryst01", Conduct, Pulse, Burning),
        ("suit_pulse_cryst01", Frozen, Cryst, Corrupt),
    ] {
        let t = suit(id);
        let mut s = sim(&t);
        emit(&mut s, 0, Battle, anomaly(wrong));
        near(bonus(&s, 0, Attack, e), 0.0);
        emit(&mut s, 0, Battle, anomaly(kind));
        near(bonus(&s, 0, Attack, e), 0.5);
        at(&mut s, 10000);
        near(bonus(&s, 0, Attack, e), 0.0);
    }
}

#[test]
fn grizzled_edge_uses_preconsumption_vulnerability_and_break_count() {
    let mut t = team("wpn_claym_0006");
    t[0].panel.suit_passive = CompiledSuitPassive::compile(
        "suit_crush_fracture",
        &CATALOG.raw.suits["suit_crush_fracture"].bb,
    );
    for enhanced in [false, true] {
        let mut s = sim(&t);
        emit(&mut s, 0, Battle, Fx::AddBreakStacksDirectly { count: 2 });
        near(bonus(&s, 0, Attack, Physical), 0.0);
        if enhanced {
            emit(&mut s, 0, Battle, vuln(Exact(Physical)));
        }
        emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Fracture));
        near(
            bonus(&s, 0, Attack, Physical),
            if enhanced { 0.18 } else { 0.12 },
        );
        at(&mut s, 20000);
        near(bonus(&s, 0, Attack, Physical), 0.0);
    }
}

#[test]
fn all_t4_static_contributions_start_at_exactly_three_pieces() {
    let cases: &[(&str, &[(&str, f64)])] = &[
        ("suit_atb01", &[("combo_cd", 0.15)]),
        ("suit_atk02", &[("atk_pct", 0.15)]),
        ("suit_attri01", &[("atk_pct", 0.15)]),
        ("suit_burst01", &[("all_skill_dmg", 0.2)]),
        ("suit_combo_cd01", &[("combo_cd", 0.15)]),
        ("suit_criti01", &[("crit_rate", 0.05)]),
        ("suit_crush_fracture", &[("atk_pct", 0.08)]),
        ("suit_expend_spell01", &[("atk_pct", 0.10)]),
        ("suit_fire_natr01", &[("arts_intensity", 30.0)]),
        (
            "suit_generaltype",
            &[("all_dmg", 0.2), ("dmg_red", 0.1), ("ult_charge", 0.1)],
        ),
        ("suit_heal01", &[("heal_out", 0.2)]),
        ("suit_phy01", &[("poise_up", 0.2)]),
        ("suit_poise01", &[("atk_pct", 0.08)]),
        ("suit_pulse_cryst01", &[("arts_intensity", 30.0)]),
        ("suit_spellburst", &[("spell_dmg", 0.16)]),
        ("suit_usp02", &[("hp_flat", 1000.0)]),
    ];
    assert_eq!(cases.len(), CATALOG.active_suit_ids.len());
    for &(id, expected) in cases {
        let mut slot = input("chen_qianyu");
        for (part, equip_id) in slot.equip_ids.iter_mut().take(3).enumerate() {
            *equip_id = CATALOG
                .raw
                .t4_equips
                .iter()
                .find(|eq| eq.suit_id == id && eq.part == part as u8)
                .unwrap()
                .id
                .clone();
        }
        for count in [3, 2] {
            slot.equip_ids[count].clear();
            let mut p = compute_squad_panels(std::slice::from_ref(&slot))
                .remove(0)
                .unwrap();
            populate_panel_gear_contributions(&slot, p.op_idx, &mut p.report);
            assert_eq!(
                p.report.active_suit_id.as_deref(),
                (count == 3).then_some(id)
            );
            let rows: Vec<_> = p
                .report
                .gear_stat_contributions
                .iter()
                .filter(|r| r.suit_val != 0.0)
                .collect();
            if count == 2 {
                assert!(rows.is_empty());
                continue;
            }
            assert_eq!(rows.len(), expected.len(), "{id}");
            for &(key, value) in expected {
                near(rows.iter().find(|r| r.key == key).unwrap().suit_val, value);
            }
        }
    }
}

#[test]
fn permanent_only_weapons_grant_arts_without_combat_events() {
    for (op, id, key) in [
        ("perlica", "wpn_funnel_0007", "pct_wisd"),
        ("endministrator", "wpn_sword_0007", "atk_pct"),
    ] {
        let mut slot = input(op);
        slot.weapon_id = id.to_owned();
        let mut p = compute_squad_panels(std::slice::from_ref(&slot))
            .remove(0)
            .unwrap();
        populate_panel_gear_contributions(&slot, p.op_idx, &mut p.report);
        for (stat, value) in [("arts_intensity", 25.0), (key, 0.05)] {
            near(
                p.report
                    .gear_stat_contributions
                    .iter()
                    .find(|r| r.key == stat)
                    .unwrap()
                    .weapon_val,
                value,
            );
        }
        let t = team(id);
        let mut s = sim(&t);
        begin(&mut s, 0, Ultimate);
        emit(&mut s, 0, Combo, anomaly(Conduct));
        near(arts(&s, 0), 0.0);
        near(atk(&s, 0), 0.0);
    }
}

#[test]
fn consume_hp_and_real_overheal_drive_hp_ratios_and_lynx_without_assume_overheal() {
    let t = suit("suit_heal01");
    let mut s = sim(&t);
    let max_hp = f64::from(t[2].panel.report.hp);
    assert!(max_hp > 0.0);
    assert!(!s.world.target.conditions.assume_overheal);

    emit(
        &mut s,
        0,
        Battle,
        Fx::ConsumeHp {
            target: crate::operators::HpConsumeTarget::Slot(2),
            amount: crate::operators::HpConsumeAmount::FractionOfMax(0.40),
            floor_ratio: 0.10,
            bypass_shield: true,
        },
    );
    near(s.world.hp_ratio(2, &t), 0.60);
    near(s.world.make_move_world_view(0, &t).hp_ratios[2], 0.60);

    // Partial heal: no overflow -> base Lynx DR (15%).
    emit(
        &mut s,
        0,
        Battle,
        Fx::Heal {
            target: HealTarget::Slot(2),
            amount: max_hp * 0.10,
            extra_ratio: 0.0,
            source: Battle,
        },
    );
    let heal_mult =
        (1.0 + t[0].panel.report.heal_output_bonus) * (1.0 + t[2].panel.report.heal_taken_bonus);
    near(s.world.hp_ratio(2, &t), 0.60 + 0.10 * heal_mult);
    near(s.world.stat_bonus(2, BuffStat::DmgReduction), 0.15);

    // Real overflow heal past 100% HP upgrades Lynx DR to 30% without `assume_overheal`.
    emit(
        &mut s,
        0,
        Battle,
        Fx::Heal {
            target: HealTarget::Slot(2),
            amount: max_hp * 0.50,
            extra_ratio: 0.0,
            source: Battle,
        },
    );
    near(s.world.hp_ratio(2, &t), 1.0);
    near(s.world.stat_bonus(2, BuffStat::DmgReduction), 0.30);
}

#[test]
fn triggered_controller_final_strike_preserves_chain_and_applies_sp_and_poise() {
    let t = suit("suit_heal01");
    let mut s = sim(&t);
    s.world.sp_milli = 100_000;
    let stage_before = s.controller_chain_progress();
    let poise_before = s.world.target.poise_current;

    emit(
        &mut s,
        1,
        Combo,
        Fx::TriggerControllerFinalStrike {
            mult_override: Some(2.0),
            poise_override: Some(15.0),
            sp_gain_override_milli: Some(12_000),
            preserve_chain_progress: true,
        },
    );
    assert_eq!(s.controller_chain_progress(), stage_before);
    assert_eq!(s.world.sp_milli, 112_000);
    near(s.world.target.poise_current - poise_before, 15.0);
}
