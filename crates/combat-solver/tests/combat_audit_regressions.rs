use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::CATALOG;

fn default_equips() -> [String; 4] {
    let cat = &*CATALOG;
    [
        cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
    ]
}

fn zero_charge_equips() -> [String; 4] {
    let cat = &*CATALOG;
    let pick = |part: usize, skip: Option<&str>| {
        cat.equips_by_part[part]
            .iter()
            .map(|&idx| &cat.raw.t4_equips[idx])
            .find(|eq| {
                eq.suit_id != "suit_generaltype"
                    && eq.mods.iter().all(|m| m.attr != "UltimateSpGainScalar")
                    && skip.is_none_or(|s| eq.id != s)
            })
            .unwrap()
            .id
            .clone()
    };
    let a1 = pick(2, None);
    let a2 = pick(2, Some(&a1));
    [pick(0, None), pick(1, None), a1, a2]
}

fn suit_equips(suit_id: &str) -> [String; 4] {
    let cat = &*CATALOG;
    let pick = |part: usize, skip: Option<&str>| {
        cat.equips_by_part[part]
            .iter()
            .map(|&idx| &cat.raw.t4_equips[idx])
            .find(|eq| eq.suit_id == suit_id && skip.is_none_or(|s| eq.id != s))
            .unwrap()
            .id
            .clone()
    };
    let a1 = pick(2, None);
    let a2 = pick(2, Some(&a1));
    [pick(0, None), pick(1, None), a1, a2]
}

fn default_target() -> TargetInput {
    let enemy = &CATALOG.raw.enemies[0];
    TargetInput {
        enemy_id: enemy.id.clone(),
        level: 90,
        def: enemy.def,
        poise: enemy.poise,
        res: enemy.res.clone(),
        target_count: 1,
        conditions: Default::default(),
    }
}

fn mk_op(key: &str) -> SlotLoadoutInput {
    let op = CATALOG
        .resolve_operator(key)
        .unwrap_or_else(|| panic!("unknown operator {key}"));
    SlotLoadoutInput {
        operator_id: op.id.clone(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12, 12, 12, 12],
        weapon_id: op
            .recommended_weapons
            .first()
            .cloned()
            .unwrap_or_else(|| op.default_weapon_id.clone()),
        weapon_level: 90,
        weapon_ranks: [9, 9, 4],
        weapon_pool: None,
        equip_ids: default_equips(),
        equip_forge: 3,
        role_intent: RoleIntent::Auto,
        weapon_locked: false,
        equip_locked: [false; 4],
        locked_suit_id: None,
        tactical_item_id: None,
        tactical_item_locked: false,
        prebattle_potion_id: None,
        prebattle_potion_locked: false,
        extra_atk_pct: 0.0,
        extra_elem_dmg: 0.0,
        extra_crit_rate: 0.0,
        extra_crit_dmg: 0.0,
        extra_ult_charge: 0.0,
        extra_arts_intensity: 0.0,
    }
}

fn step(slot: u8, op: &str, action: InstructionActionKind) -> ProgramInstruction {
    let op_id = CATALOG.resolve_operator(op).unwrap().id.clone();
    ProgramInstruction {
        slot,
        operator_id: op_id,
        action,
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::BurstPayoff,
        loop_round: 0,
    }
}

fn hold_ms(slot: u8, op: &str, ms: u32) -> ProgramInstruction {
    let mut inst = step(slot, op, InstructionActionKind::Hold);
    inst.hold_kind = Some(HoldKind::CustomDuration);
    inst.hold_ms = Some(ms);
    inst
}

fn replay(
    squad: Vec<SlotLoadoutInput>,
    target: TargetInput,
    scenario: ScenarioMode,
    timed_seconds: f64,
    ctrl_op: &str,
    program: Vec<ProgramInstruction>,
) -> TierSolutionReport {
    let ctrl = CATALOG.resolve_operator(ctrl_op).unwrap().id.clone();
    let resp = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad,
        target,
        scenario,
        timed_seconds,
        main_control_operator_id: ctrl,
        pinned_combo_priority: None,
        program,
        benchmark_program: None,
    });
    assert!(resp.ok, "replay failed: {:?}", resp.error);
    resp.report.expect("missing replay report")
}

// =========================================================================
// C-P0-1: TalentScaled energy scales with ult_charge_eff AND spend-interval
// accounting uses the same formula (Avywenna 190% eff, U -> 7x B -> U).
// =========================================================================
#[test]
fn c_p0_1_avywenna_talent_scaled_energy_matches_charge_report() {
    let mut avy = mk_op("avywenna");
    avy.equip_ids = zero_charge_equips();
    let base_panel = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![avy.clone()],
    });
    let cur_eff = base_panel.panels[0].as_ref().unwrap().ult_charge_eff;
    avy.extra_ult_charge = (1.90 - cur_eff) * 100.0;

    let mut prog = vec![step(0, "avywenna", InstructionActionKind::Ultimate)];
    for _ in 0..7 {
        prog.push(step(0, "avywenna", InstructionActionKind::Battle));
    }
    prog.push(step(0, "avywenna", InstructionActionKind::Ultimate));

    let rep = replay(
        vec![avy],
        default_target(),
        ScenarioMode::HotBurst,
        60.0,
        "avywenna",
        prog,
    );
    assert!(rep.feasible, "expected feasible, issues: {:?}", rep.issues);
    let cr = &rep.charge_by_slot[0];
    assert_eq!(cr.ult_casts, 2);
    assert!(
        matches!(
            cr.status,
            ChargeStatusCode::Surplus | ChargeStatusCode::Tight
        ),
        "expected non-shortfall status, got {:?}",
        cr.status
    );
    assert!(cr.margin_pct_points > 2.5);
    assert!(
        (cr.required_eff - 100.0 / 53.5).abs() < 0.02,
        "expected ~186.92% required_eff, got {:.4}",
        cr.required_eff
    );
}

// =========================================================================
// C-P0-2: has_pending_tactical_energy recognizes cooldown/recovery future
// triggers within the wait budget (Perlica + 3 team-item allies -> U @ 12s).
// =========================================================================
#[test]
fn c_p0_2_tactical_item_cooldown_wait_unlocks_ultimate() {
    let mut perlica = mk_op("perlica");
    perlica.equip_ids = zero_charge_equips();
    perlica.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    let mut allies = [mk_op("arclight"), mk_op("gilberta"), mk_op("akekuri")];
    for ally in &mut allies {
        ally.equip_ids = zero_charge_equips();
        ally.tactical_item_id = Some("item_slimeml_1_agrange_1_moss_2_1".into());
    }
    let squad = vec![
        perlica,
        allies[0].clone(),
        allies[1].clone(),
        allies[2].clone(),
    ];
    let rep = replay(
        squad,
        default_target(),
        ScenarioMode::Timed,
        20.0,
        "perlica",
        vec![step(0, "perlica", InstructionActionKind::Ultimate)],
    );
    assert!(rep.feasible, "expected feasible, issues: {:?}", rep.issues);
    assert_eq!(rep.charge_by_slot[0].ult_casts, 1);
    assert!(
        rep.cues[0].blocked_reason.is_none(),
        "Ult should not be blocked during tactical cooldown"
    );
}

// =========================================================================
// C-P0-3: Pre-battle potions do not alter Arcane's stance (WisdDominant).
// =========================================================================
#[test]
fn c_p0_3_prebattle_potion_preserves_arcane_stance() {
    let mut base = mk_op("arcane");
    base.weapon_id = "wpn_funnel_0013".into();
    base.weapon_ranks = [1, 1, 1];
    base.equip_forge = 0;
    base.equip_ids = [
        "item_equip_t4_parts_wuling01_body_01".into(),
        "item_equip_t4_parts_wuling02_hand_02".into(),
        "item_equip_t4_parts_wuling01_edc_04".into(),
        "item_equip_t4_suit_burst01_edc_03".into(),
    ];
    let mut with_tea = base.clone();
    with_tea.prebattle_potion_id = Some("item_inn_drink_5".into());

    let p_base = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![base.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();
    let p_tea = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![with_tea.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();

    assert_eq!(p_base.stance_id, StanceId::WisdDominant);
    assert_eq!(
        p_tea.stance_id,
        StanceId::WisdDominant,
        "Pear Tea (+27 all attrs) must not flip Arcane's stance (wisd={}, will={})",
        p_tea.wisd_val,
        p_tea.will_val
    );
    assert!(p_tea.will_val > p_tea.wisd_val);

    // Battle skill damage with Pear Tea must exceed base (still using 5.0x Wisd scale, not 3.0x Will).
    let r_base = replay(
        vec![base],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "arcane",
        vec![step(0, "arcane", InstructionActionKind::Battle)],
    );
    let r_tea = replay(
        vec![with_tea],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "arcane",
        vec![step(0, "arcane", InstructionActionKind::Battle)],
    );
    assert!(
        r_tea.total_damage > r_base.total_damage,
        "Pear Tea should increase damage in Wisd stance ({} vs {})",
        r_tea.total_damage,
        r_base.total_damage
    );
}

// =========================================================================
// C-P0-4: All 4 categories of 4-star weapon conditional ATK% passives.
// =========================================================================
#[test]
fn c_p0_4_four_star_weapon_conditional_atk_passives() {
    // 1. BattleHit: Perlica + wpn_funnel_0003 (ranks [1,1,1] => +12% ATK for 20s)
    let mut perlica = mk_op("perlica");
    perlica.weapon_id = "wpn_funnel_0003".into();
    perlica.weapon_ranks = [1, 1, 1];
    perlica.equip_ids = zero_charge_equips();
    let rep = replay(
        vec![perlica],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "perlica",
        vec![
            step(0, "perlica", InstructionActionKind::Battle),
            step(0, "perlica", InstructionActionKind::Battle),
            step(0, "perlica", InstructionActionKind::Ultimate),
        ],
    );
    let atk0 = rep.cues[0]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    let atk1 = rep.cues[1]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    let atk2 = rep.cues[2]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    assert!(
        (atk1 - atk0 - 0.12).abs() < 1e-4,
        "BattleHit passive should add +0.12 runtime_atk_pct on 2nd B ({atk0} -> {atk1})"
    );
    assert!(
        (atk2 - atk0 - 0.12).abs() < 1e-4,
        "BattleHit passive should still be active on U ({atk0} -> {atk2})"
    );

    // 2. HighHpAtk (>80% HP): Perlica + wpn_funnel_0001 (ranks [1,1,1] => +15% ATK at full HP)
    let mut high_hp = mk_op("perlica");
    high_hp.weapon_id = "wpn_funnel_0001".into();
    high_hp.weapon_ranks = [1, 1, 1];
    high_hp.equip_ids = zero_charge_equips();
    let panel_hp = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![high_hp.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();
    let rep_hp = replay(
        vec![high_hp],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "perlica",
        vec![step(0, "perlica", InstructionActionKind::Battle)],
    );
    let hit_atk = rep_hp.cues[0]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    assert!(
        (hit_atk - panel_hp.permanent_atk_pct - 0.15).abs() < 1e-4,
        "HighHpAtk passive should add +0.15 ATK% at full HP (panel={}, runtime={hit_atk})",
        panel_hp.permanent_atk_pct
    );

    // 3. FinalStrike: Ember + wpn_claym_0009 (ranks [1,1,1] => +12% ATK)
    let mut claym = mk_op("ember");
    claym.weapon_id = "wpn_claym_0009".into();
    claym.weapon_ranks = [1, 1, 1];
    claym.equip_ids = zero_charge_equips();
    let panel_cl = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![claym.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();
    let mut after_fs = step(0, "ember", InstructionActionKind::Battle);
    after_fs.cue = CueConditionKind::AfterFinalStrike;
    after_fs.cue_value = 1;
    let rep_cl = replay(
        vec![claym],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "ember",
        vec![after_fs],
    );
    let cl_atk = rep_cl.cues[0]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    assert!(
        (cl_atk - panel_cl.permanent_atk_pct - 0.12).abs() < 1e-4,
        "FinalStrike passive should add +0.12 ATK% (panel={}, runtime={cl_atk})",
        panel_cl.permanent_atk_pct
    );
}

// =========================================================================
// C-P0-5: Delayed follow-ups preserve generic CastContext (Last Rite mirage
// Link 1.3x + Khravengger Cryo buff; Arcane cluster hits Link 1.2x).
// =========================================================================
#[test]
fn c_p0_5_delayed_followups_preserve_cast_context() {
    // Last Rite + Akekuri
    let lr = mk_op("last_rite");
    let ake = mk_op("akekuri");
    let no_link = replay(
        vec![lr.clone(), ake.clone()],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "last_rite",
        vec![
            step(0, "last_rite", InstructionActionKind::Battle),
            hold_ms(0, "last_rite", 3500),
        ],
    );
    let with_link = replay(
        vec![lr, ake],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "last_rite",
        vec![
            step(1, "akekuri", InstructionActionKind::Ultimate),
            hold_ms(0, "last_rite", 180),
            step(0, "last_rite", InstructionActionKind::Battle),
            hold_ms(0, "last_rite", 3500),
        ],
    );
    let lr_dmg_no = no_link
        .by_operator
        .iter()
        .find(|d| d.slot == 0)
        .unwrap()
        .total_damage;
    let lr_dmg_yes = with_link
        .by_operator
        .iter()
        .find(|d| d.slot == 0)
        .unwrap()
        .total_damage;
    assert!(
        lr_dmg_yes > lr_dmg_no * 1.14,
        "Last Rite mirage must inherit Akekuri Link 1.3x ({lr_dmg_no:.1} vs {lr_dmg_yes:.1})"
    );
    assert!(
        no_link
            .multi_lane
            .buff_spans
            .iter()
            .any(|b| b.buff_key.contains("khravengger") || b.buff_key.contains("cryst")),
        "Last Rite mirage Cryo infliction must carry from_battle=true to proc Khravengger: {:?}",
        no_link
            .multi_lane
            .buff_spans
            .iter()
            .map(|b| &b.buff_key)
            .collect::<Vec<_>>()
    );

    // Arcane + Akekuri: cluster hits inherit 1.2x Link multiplier
    let arc = mk_op("arcane");
    let ake = mk_op("akekuri");
    let arc_no = replay(
        vec![arc.clone(), ake.clone()],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "arcane",
        vec![
            step(0, "arcane", InstructionActionKind::Ultimate),
            hold_ms(0, "arcane", 7000),
        ],
    );
    let arc_yes = replay(
        vec![arc, ake],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "arcane",
        vec![
            step(1, "akekuri", InstructionActionKind::Ultimate),
            step(0, "arcane", InstructionActionKind::Ultimate),
            hold_ms(0, "arcane", 7000),
        ],
    );
    let a_no = arc_no
        .by_operator
        .iter()
        .find(|d| d.slot == 0)
        .unwrap()
        .total_damage;
    let a_yes = arc_yes
        .by_operator
        .iter()
        .find(|d| d.slot == 0)
        .unwrap()
        .total_damage;
    assert!(
        a_yes > a_no * 1.10,
        "Arcane cluster follow-ups must inherit Ult Link 1.2x ({a_no:.1} vs {a_yes:.1})"
    );
}

// =========================================================================
// C-P0-6: Typhoeus multi-target Nature burst dedup & max-2 aerial consumption.
// =========================================================================
#[test]
fn c_p0_6_typhoeus_multitarget_burst_dedup_and_bounded_consumption() {
    // Part A: Same-ms Nature burst across 2 targets only grants 1 Revelation (Combo stays blocked)
    for target_count in [1u8, 2u8] {
        let mut t = default_target();
        t.target_count = target_count;
        let rep = replay(
            vec![mk_op("typhoeus"), mk_op("gilberta"), mk_op("fluorite")],
            t,
            ScenarioMode::Timed,
            25.0,
            "typhoeus",
            vec![
                hold_ms(0, "typhoeus", 10_500),
                step(1, "gilberta", InstructionActionKind::Battle),
                step(1, "gilberta", InstructionActionKind::Battle),
                step(2, "fluorite", InstructionActionKind::Combo),
                step(1, "gilberta", InstructionActionKind::Battle),
                step(0, "typhoeus", InstructionActionKind::Combo),
            ],
        );
        assert!(
            rep.cues[5].blocked_reason.is_some(),
            "Typhoeus Combo should stay blocked on target_count={target_count} (only 7 Revelation)"
        );
    }

    // Part B: 4 targets, Typhoeus aerial consumes at most 2 targets, leaving 2 with Nature
    // so Alesh Ult triggers Freeze and unlocks Gilberta Combo!
    let mut t4 = default_target();
    t4.target_count = 4;
    let rep4 = replay(
        vec![mk_op("typhoeus"), mk_op("gilberta"), mk_op("alesh")],
        t4,
        ScenarioMode::HotBurst,
        0.0,
        "typhoeus",
        vec![
            step(1, "gilberta", InstructionActionKind::Battle),
            step(0, "typhoeus", InstructionActionKind::Battle),
            hold_ms(0, "typhoeus", 900),
            step(2, "alesh", InstructionActionKind::Ultimate),
            step(1, "gilberta", InstructionActionKind::Combo),
        ],
    );
    assert!(
        rep4.cues[4].blocked_reason.is_none(),
        "Gilberta Combo must execute on 4 targets because Typhoeus only consumes <=2 Nature targets: {:?}",
        rep4.cues[4].blocked_reason
    );
}

// =========================================================================
// C-P0-7: M.I. Police 3pc preserves all 20 Liino Ult crit hits (no 10-hit cap).
// =========================================================================
#[test]
fn c_p0_7_mi_police_keeps_all_twenty_liino_ult_hits() {
    let mut liino = mk_op("liino");
    liino.equip_ids = suit_equips("suit_criti01");
    let panel = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![liino.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();
    let mut liino_0 = liino.clone();
    liino_0.extra_crit_rate = -100.0;
    // Adjust crit_rate to exactly 10%
    liino.extra_crit_rate = (0.10 - panel.crit_rate) * 100.0;
    let prog = vec![
        step(0, "liino", InstructionActionKind::Ultimate),
        step(0, "liino", InstructionActionKind::Combo),
    ];
    let rep_0 = replay(
        vec![liino_0],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "liino",
        prog.clone(),
    );
    let rep_10 = replay(
        vec![liino],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "liino",
        prog,
    );
    let atk_0 = rep_0.cues[1]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    let atk_10 = rep_10.cues[1]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .runtime_atk_pct;
    // 20+1 Ult hits @ 10% crit => E[min(S,5)] ~2.08 => ~10.4% ATK% (not truncated 5.0%!)
    let mi_atk_gain = atk_10 - atk_0;
    assert!(
        mi_atk_gain > 0.095,
        "Expected ~10.4% M.I. Police ATK% from 20+1 Liino Ult hits (not truncated 5%), got {mi_atk_gain:.4}"
    );
}

// =========================================================================
// C-P0-8: Arcane Wisd ult amp stays active through extended p2_expires_ms.
// =========================================================================
#[test]
fn c_p0_8_arcane_wisd_ult_amp_covers_extended_p2_window() {
    let rep = replay(
        vec![mk_op("arcane")],
        default_target(),
        ScenarioMode::HotBurst,
        30.0,
        "arcane",
        vec![
            step(0, "arcane", InstructionActionKind::Ultimate),
            hold_ms(0, "arcane", 20_100),
            ProgramInstruction {
                form_id: Some("ult_p2".into()),
                ..step(0, "arcane", InstructionActionKind::Ultimate)
            },
        ],
    );
    assert!(
        rep.cues[2].blocked_reason.is_none(),
        "Arcane P2 at ~20.1s should be legal"
    );
    let amp = rep.cues[2].primary_breakdown.as_ref().unwrap().amp_mult;
    assert!(
        (amp - 1.24).abs() < 1e-4,
        "Arcane Wisd P2 must keep 1.24 amp_mult past 20s, got {amp:.4}"
    );
}

// =========================================================================
// C-P0-9: Laevatain secondary-only combo emits AllyComboExecuted without
// inflating primary-target damage.
// =========================================================================
#[test]
fn c_p0_9_laevatain_secondary_only_combo_unlocks_endministrator() {
    let mut t2 = default_target();
    t2.target_count = 2;
    let rep = replay(
        vec![
            mk_op("wulfgard"),
            mk_op("laevatain"),
            mk_op("endministrator"),
        ],
        t2,
        ScenarioMode::HotBurst,
        0.0,
        "laevatain",
        vec![
            step(0, "wulfgard", InstructionActionKind::Ultimate),
            step(0, "wulfgard", InstructionActionKind::Battle),
            hold_ms(1, "laevatain", 900),
            step(1, "laevatain", InstructionActionKind::Combo),
            step(2, "endministrator", InstructionActionKind::Combo),
        ],
    );
    assert!(rep.cues[3].blocked_reason.is_none());
    assert!(
        rep.cues[3].total_damage.abs() < 1e-6,
        "Secondary-only Laevatain Combo must not inflate primary damage (got {})",
        rep.cues[3].total_damage
    );
    assert!(
        rep.cues[4].blocked_reason.is_none(),
        "Endministrator Combo must unlock after secondary-only Laevatain Combo: {:?}",
        rep.cues[4].blocked_reason
    );
}

// =========================================================================
// C-P0-10: Negative extra* derived multipliers clamped >= 0.0 (no negative DPS).
// =========================================================================
#[test]
fn c_p0_10_negative_extra_stats_clamped_non_negative() {
    let mut op = mk_op("perlica");
    op.extra_atk_pct = -500.0;
    op.extra_elem_dmg = -500.0;
    op.extra_crit_rate = -500.0;
    op.extra_crit_dmg = -500.0;
    op.extra_ult_charge = -500.0;
    op.extra_arts_intensity = -500.0;

    let panel = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![op.clone()],
    })
    .panels[0]
        .clone()
        .unwrap();
    assert!(panel.panel_atk >= 0.0 && panel.panel_atk.is_finite());
    assert!((0.0..=1.0).contains(&panel.crit_rate));
    assert!(panel.crit_dmg >= 0.0);
    assert!(panel.ult_charge_eff >= 0.0);
    assert!(panel.arts_intensity >= 0);

    let rep = replay(
        vec![op],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "perlica",
        vec![step(0, "perlica", InstructionActionKind::Battle)],
    );
    assert!(rep.total_damage >= 0.0 && rep.total_damage.is_finite());
    assert!(rep.elapsed_dps >= 0.0 && rep.elapsed_dps.is_finite());
}

// =========================================================================
// C-P1-2: Mifu chain source policies & Tangtang plunge policy key.
// =========================================================================
#[test]
fn c_p1_2_mifu_chain_and_tangtang_plunge_policies() {
    // Mifu: solve with mifu_combo_chain forbidden vs preferred doesn't leak forbidden chains
    let mut req = CombatSolveRequest {
        squad: vec![mk_op("mifu"), mk_op("perlica")],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 15.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("mifu".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: vec![
            DerivedPolicyEntry {
                key: "mifu_combo_chain".into(),
                mode: DerivedMovePolicyMode::Forbid,
            },
            DerivedPolicyEntry {
                key: "mifu_ult_chain".into(),
                mode: DerivedMovePolicyMode::Forbid,
            },
        ],
    };
    let resp = combat::solve(&req);
    assert!(resp.ok, "mifu solve failed: {:?}", resp.error);

    // Tangtang: forbidding tangtang_plunge excludes Plunge steps
    req.squad = vec![mk_op("tangtang"), mk_op("perlica")];
    req.pinned_main_control = Some("tangtang".into());
    req.derived_policies = vec![DerivedPolicyEntry {
        key: "tangtang_plunge".into(),
        mode: DerivedMovePolicyMode::Forbid,
    }];
    let tt_resp = combat::solve(&req);
    assert!(tt_resp.ok, "tangtang solve failed: {:?}", tt_resp.error);
    for tier in &tt_resp.tiers {
        assert!(
            !tier
                .program
                .iter()
                .any(|p| p.action == InstructionActionKind::Plunge),
            "tangtang_plunge Forbid must exclude Plunge moves in tier {:?}",
            tier.tier
        );
    }
}

// =========================================================================
// C-P1-4: Non-monotonic <50% tactical item threshold (Perlica solo, all
// lock combos feasible & auto_consumables never lowers pre-selected DPS).
// =========================================================================
fn perlica_threshold_repro() -> (SlotLoadoutInput, TargetInput, Vec<ProgramInstruction>) {
    let mut perlica = mk_op("perlica");
    perlica.role_intent = RoleIntent::PrimaryCore;
    perlica.equip_ids = zero_charge_equips();
    let mut target = default_target();
    target.target_count = 2;
    target.poise = 10_000.0;
    let prog = vec![
        hold_ms(0, "perlica", 2_000),
        step(0, "perlica", InstructionActionKind::Battle),
        hold_ms(0, "perlica", 5_000),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Ultimate),
    ];
    (perlica, target, prog)
}

#[test]
fn c_p1_4_non_monotonic_tactical_threshold_and_auto_consumables_monotonicity() {
    let (perlica, target, prog) = perlica_threshold_repro();

    // Test representative equip_locked masks (including only-hand unlocked & all unlocked)
    for mask in [
        [true, false, true, true],
        [false, false, true, true],
        [false, false, false, false],
    ] {
        let mut p = perlica.clone();
        p.equip_locked = mask;
        let resp = combat::solve(&CombatSolveRequest {
            squad: vec![p],
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: Some("perlica".into()),
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: true,
            pinned_program: Some(prog.clone()),
            derived_policies: Vec::new(),
        });
        let pinned = resp.pinned_solution.expect("missing pinned solution");
        assert!(
            pinned.feasible,
            "equip_locked={mask:?} must find feasible low-charge + tactical item solution (issues={:?})",
            pinned.issues
        );
    }

    // Pre-selected unlocked consumables: turning auto_consumables ON must never drop DPS
    for scope in [GearScope::KeepWeapons, GearScope::WeaponsAndEquips] {
        let mut p = perlica.clone();
        p.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
        p.prebattle_potion_id = Some("item_inn_drink_10".into());
        let off = combat::solve(&CombatSolveRequest {
            squad: vec![p.clone()],
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: scope,
            pinned_main_control: Some("perlica".into()),
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: Some(prog.clone()),
            derived_policies: Vec::new(),
        })
        .pinned_solution
        .unwrap();
        let on = combat::solve(&CombatSolveRequest {
            squad: vec![p],
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: scope,
            pinned_main_control: Some("perlica".into()),
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: true,
            pinned_program: Some(prog.clone()),
            derived_policies: Vec::new(),
        })
        .pinned_solution
        .unwrap();
        assert!(off.feasible && on.feasible);
        assert!(
            on.elapsed_dps + 1e-3 >= off.elapsed_dps,
            "scope={scope:?}: auto_consumables ON ({:.2}) dropped below OFF ({:.2})",
            on.elapsed_dps,
            off.elapsed_dps
        );
    }
}

// =========================================================================
// C-P1-5: locked_only starter suit allows consumable trials without equipLocked.
// =========================================================================
#[test]
fn c_p1_5_locked_only_starter_suit_allows_auto_consumables() {
    let mut perlica = mk_op("perlica");
    perlica.role_intent = RoleIntent::PrimaryCore;
    perlica.equip_ids = suit_equips("suit_generaltype");
    perlica.equip_locked = [false; 4];

    let mut target = default_target();
    target.poise = 10_000.0;
    let prog = vec![
        hold_ms(0, "perlica", 7_000),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Ultimate),
    ];

    let unlocked = combat::solve(&CombatSolveRequest {
        squad: vec![perlica.clone()],
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("perlica".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: Some(prog.clone()),
        derived_policies: Vec::new(),
    })
    .pinned_solution
    .unwrap();

    perlica.equip_locked = [true; 4];
    let locked = combat::solve(&CombatSolveRequest {
        squad: vec![perlica],
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("perlica".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: Some(prog),
        derived_policies: Vec::new(),
    })
    .pinned_solution
    .unwrap();

    assert!(unlocked.feasible && locked.feasible);
    assert!(
        (unlocked.elapsed_dps - locked.elapsed_dps).abs() < 1e-2,
        "locked_only starter suit must not depend on equip_locked ({:.2} vs {:.2})",
        unlocked.elapsed_dps,
        locked.elapsed_dps
    );
}

// =========================================================================
// C-P1-6: Pinned manual program without Ultimate optimizes DPS instead of
// fabricating a PrimaryCore Ultimate charge requirement.
// =========================================================================
#[test]
fn c_p1_6_no_ult_pinned_program_does_not_optimize_for_missing_ult() {
    let mut perlica = mk_op("perlica");
    perlica.role_intent = RoleIntent::PrimaryCore;
    perlica.equip_ids = zero_charge_equips();
    perlica.tactical_item_id = None;
    perlica.tactical_item_locked = true;

    let mut target = default_target();
    target.poise = 10_000.0;
    let prog = vec![
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
    ];

    let auto_sol = combat::solve(&CombatSolveRequest {
        squad: vec![perlica.clone()],
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("perlica".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: Some(prog.clone()),
        derived_policies: Vec::new(),
    })
    .pinned_solution
    .unwrap();

    let mut with_atk = perlica.clone();
    with_atk.prebattle_potion_id = Some("item_inn_drink_10".into());
    with_atk.prebattle_potion_locked = true;
    let manual_atk = replay(
        vec![with_atk],
        target.clone(),
        ScenarioMode::Sustained,
        0.0,
        "perlica",
        prog.clone(),
    );

    assert!(auto_sol.feasible);
    assert!(
        auto_sol.elapsed_dps + 1.0 >= manual_atk.elapsed_dps,
        "No-ult pinned program should pick DPS potion (auto={:.2} vs atk={:.2})",
        auto_sol.elapsed_dps,
        manual_atk.elapsed_dps
    );

    let tables = combat::compute_tables(&CombatTablesRequest {
        squad: vec![perlica],
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: CATALOG.resolve_operator("perlica").unwrap().id.clone(),
        program: prog,
        focus_slot: 0,
    });
    assert!(tables.ok);
    assert!(
        tables.required_charge_eff <= 1.01,
        "No-ult program must not report phantom charge requirement (got {:.4})",
        tables.required_charge_eff
    );
}

// =========================================================================
// C-P1-7 & C-P1-8: Theorycraft tables per-variant meetsRequirement/meetsCharge
// AND potential ladder unified r0/r1/ess3 decomposition & exact isCurrent.
// =========================================================================
#[test]
fn c_p1_7_and_8_tables_per_variant_charge_and_potential_ladder_is_current() {
    // Part A (C-P1-7): Unreachable single-U program without consumables marks 0 variants feasible
    let mut perlica = mk_op("perlica");
    perlica.equip_ids = zero_charge_equips();
    let unreachable_tables = combat::compute_tables(&CombatTablesRequest {
        squad: vec![perlica.clone()],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: perlica.operator_id.clone(),
        program: vec![step(0, "perlica", InstructionActionKind::Ultimate)],
        focus_slot: 0,
    });
    assert!(unreachable_tables.ok);
    assert!(
        unreachable_tables
            .charge_rows
            .iter()
            .all(|r| !r.meets_requirement),
        "Unreachable U-only program must not mark charge rows as meeting requirement"
    );
    assert!(
        unreachable_tables
            .weapon_rows
            .iter()
            .flat_map(|w| &w.tiers)
            .all(|t| !t.meets_charge),
        "Unreachable U-only program must not mark weapon rows as meeting charge"
    );
    assert!(
        unreachable_tables.suit_rows.iter().all(|s| !s.meets_charge),
        "Unreachable U-only program must not mark suit rows as meeting charge"
    );

    // Part B (C-P1-7): Non-monotonic Perlica tactical program — every row's meets flag matches replay
    let (mut p_tac, target2, prog2) = perlica_threshold_repro();
    p_tac.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    p_tac.prebattle_potion_id = Some("item_inn_drink_10".into());
    let tac_tables = combat::compute_tables(&CombatTablesRequest {
        squad: vec![p_tac.clone()],
        target: target2.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: p_tac.operator_id.clone(),
        program: prog2.clone(),
        focus_slot: 0,
    });
    assert!(tac_tables.ok);
    for row in &tac_tables.charge_rows {
        let mut s = p_tac.clone();
        s.equip_ids = row.equip_ids.clone();
        let rep = replay(
            vec![s],
            target2.clone(),
            ScenarioMode::Sustained,
            0.0,
            "perlica",
            prog2.clone(),
        );
        let actual_ok = !matches!(
            rep.charge_by_slot[0].status,
            ChargeStatusCode::Deficit | ChargeStatusCode::Unreachable
        );
        assert_eq!(
            row.meets_requirement, actual_ok,
            "charge_row cp={} (eff={:.4}) meets_requirement mismatch vs replay",
            row.charge_pieces, row.ult_charge_eff
        );
    }

    // Part C (C-P1-8): Potential ladder with [4,4,4] P0 (ess3=0, cur_pot=3) must NOT mark P0R1 current
    let mut arc = mk_op("arcane");
    arc.potential = 0;
    arc.weapon_ranks = [4, 4, 4];
    let t_444 = combat::compute_tables(&CombatTablesRequest {
        squad: vec![arc.clone()],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        main_control_operator_id: arc.operator_id.clone(),
        program: vec![step(0, "arcane", InstructionActionKind::Battle)],
        focus_slot: 0,
    });
    assert!(t_444.ok);
    assert!(
        t_444.potential_rows.iter().all(|r| !r.is_current),
        "[4,4,4] P0 must not match P0R1 ([4,4,1]) in potential ladder"
    );

    arc.weapon_ranks = [4, 4, 1];
    let t_441 = combat::compute_tables(&CombatTablesRequest {
        squad: vec![arc],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        main_control_operator_id: CATALOG.resolve_operator("arcane").unwrap().id.clone(),
        program: vec![step(0, "arcane", InstructionActionKind::Battle)],
        focus_slot: 0,
    });
    assert!(t_441.ok);
    let current_rows: Vec<_> = t_441
        .potential_rows
        .iter()
        .filter(|r| r.is_current)
        .map(|r| (r.potential, r.refine))
        .collect();
    assert_eq!(current_rows, vec![(0, 1)]);
}

// =========================================================================
// C-P1-9: Duplicate-operator squad slot matching prefers (slot, operator_id).
// =========================================================================
#[test]
fn c_p1_9_duplicate_operator_slot_routing() {
    let p0 = mk_op("perlica");
    let p1 = mk_op("perlica");
    let rep = replay(
        vec![p0, p1],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "perlica",
        vec![
            step(1, "perlica", InstructionActionKind::Battle),
            step(1, "perlica", InstructionActionKind::Ultimate),
        ],
    );
    assert!(rep.feasible);
    assert_eq!(rep.charge_by_slot[0].ult_casts, 0);
    assert_eq!(rep.charge_by_slot[1].ult_casts, 1);
    assert!(rep.by_operator[1].total_damage > 0.0);
}

// =========================================================================
// C-P1-10: Sustained tactical-item dependency audit checks ALL cast intervals.
// =========================================================================
#[test]
fn c_p1_10_sustained_tactical_dependency_catches_earlier_cast() {
    let mut perlica = mk_op("perlica");
    perlica.equip_ids = zero_charge_equips();
    perlica.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    let base_eff = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![perlica.clone()],
    })
    .panels[0]
        .as_ref()
        .unwrap()
        .ult_charge_eff;
    perlica.extra_ult_charge = (1.3739 - base_eff) * 100.0;

    let mut prog = vec![
        hold_ms(0, "perlica", 7_000),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Battle),
        step(0, "perlica", InstructionActionKind::Ultimate),
    ];
    for _ in 0..9 {
        prog.push(step(0, "perlica", InstructionActionKind::Battle));
    }
    prog.push(step(0, "perlica", InstructionActionKind::Ultimate));

    let rep = replay(
        vec![
            perlica,
            mk_op("zhuang_fangyi"),
            mk_op("arclight"),
            mk_op("gilberta"),
        ],
        default_target(),
        ScenarioMode::Sustained,
        0.0,
        "perlica",
        prog,
    );
    assert!(rep.feasible);
    assert_eq!(rep.charge_by_slot[0].ult_casts, 2);
    let dep = rep
        .issues
        .iter()
        .find(|i| i.code == AuditIssueCode::TacticalItemFiniteCharges)
        .expect("Expected TacticalItemFiniteCharges audit issue for cast #1");
    assert_eq!(
        dep.limiting_cast,
        Some(LimitingCastKind::NthCast { cast_number: 1 })
    );
}

// =========================================================================
// P2 #1: PhysicalControl::Launch uses .max(...) & valid airborne durations.
// =========================================================================
#[test]
fn p2_1_launch_airborne_duration_enables_gilberta_extend_airborne() {
    let rep = replay(
        vec![mk_op("da_pan"), mk_op("gilberta"), mk_op("chen_qianyu")],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "da_pan",
        vec![
            step(2, "chen_qianyu", InstructionActionKind::Battle),
            step(0, "da_pan", InstructionActionKind::Ultimate),
            step(1, "gilberta", InstructionActionKind::Ultimate),
        ],
    );
    assert!(rep.feasible);
    assert!(rep.cues.iter().all(|c| c.blocked_reason.is_none()));
}

// =========================================================================
// P2 #3: Solo Si sustained charge loop recognizes in-flight AlreadyInStance
// expiration and reaches a real Ultimate cycle instead of 1-step fallback.
// =========================================================================
#[test]
fn p2_3_solo_si_sustained_charge_loop_closes_ultimate() {
    let mut si = mk_op("si");
    si.role_intent = RoleIntent::PrimaryCore;
    let resp = combat::solve(&CombatSolveRequest {
        squad: vec![si],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("si".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(resp.ok, "solo si solve failed: {:?}", resp.error);
    let std_tier = &resp.tiers[1];
    assert!(
        std_tier.feasible,
        "solo si must find a feasible sustained loop (issues={:?})",
        std_tier.issues
    );
    assert!(
        std_tier.charge_by_slot[0].ult_casts >= 1,
        "solo si must close at least 1 Ultimate, got program len {}",
        std_tier.program.len()
    );
}

// =========================================================================
// P2 #4: Bounded final polish inserts ready ultimate follow-up in Sustained and
// prunes newly redundant steps on the winning loadout.
// =========================================================================
#[test]
fn p2_4_final_polish_inserts_sustained_p2_and_prunes_redundant_step() {
    // 1. cryst_si_last_rite (locked_only, sustained, auto_consumables=true):
    // Limit tier should include Arcane's ultimate follow-up if Arcane casts Ultimate.
    let si_lr = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("last_rite"),
            mk_op("si"),
            mk_op("liino"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("last_rite".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(si_lr.ok);
    let limit = &si_lr.tiers[2];
    assert!(limit.feasible);
    let arcane_cast_p1 = limit.program.iter().any(|p| p.slot == 3 && p.is_base_ult());
    let arcane_cast_p2 = limit
        .program
        .iter()
        .any(|p| p.slot == 3 && p.is_derived_ult());
    if arcane_cast_p1 {
        assert!(
            arcane_cast_p2,
            "Final polish should insert ready Arcane ultimate follow-up in Sustained Limit"
        );
    }

    // 2. fire_laevatain_si (weapons_and_equips, sustained, auto_consumables=true):
    // Verify no single non-Ultimate step deletion improves DPS while preserving casts & cleanliness.
    let fire_req = CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("si"),
            mk_op("liino"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: Some("laevatain".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let fire = combat::solve(&fire_req);
    assert!(fire.ok);
    let fire_limit = &fire.tiers[2];
    assert!(fire_limit.feasible);
    let mut solved_sq = fire_req.squad.clone();
    for choice in &fire_limit.squad_loadout {
        let s = &mut solved_sq[choice.slot as usize];
        s.weapon_id.clone_from(&choice.weapon_id);
        s.equip_ids.clone_from(&choice.equip_ids);
        s.tactical_item_id.clone_from(&choice.tactical_item_id);
        s.prebattle_potion_id
            .clone_from(&choice.prebattle_potion_id);
    }
    let base_clean = !fire_limit
        .issues
        .iter()
        .any(|i| matches!(i.severity, AuditSeverity::Error | AuditSeverity::Warn));
    for i in 0..fire_limit.program.len() {
        if matches!(
            fire_limit.program[i].action,
            InstructionActionKind::Ultimate
        ) {
            continue;
        }
        let mut trial = fire_limit.program.clone();
        trial.remove(i);
        let cand = combat::replay(&CombatReplayRequest {
            tier: Some(TierKey::Limit),
            resolved_roles: Some(
                fire_limit
                    .resolved_roles
                    .iter()
                    .map(|r| r.resolved)
                    .collect(),
            ),
            squad: solved_sq.clone(),
            target: fire_req.target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            main_control_operator_id: fire_limit.main_control_operator_id.clone(),
            pinned_combo_priority: None,
            program: trial,
            benchmark_program: None,
        })
        .report
        .unwrap();
        let cand_clean = !cand
            .issues
            .iter()
            .any(|x| matches!(x.severity, AuditSeverity::Error | AuditSeverity::Warn));
        let keeps_casts = fire_limit
            .charge_by_slot
            .iter()
            .zip(&cand.charge_by_slot)
            .all(|(a, b)| b.ult_casts >= a.ult_casts);
        if cand.feasible && (!base_clean || cand_clean) && keeps_casts {
            assert!(
                cand.elapsed_dps <= fire_limit.elapsed_dps * 1.005,
                "Deleting step {i} ({:?}) jumped Limit DPS {:.2} -> {:.2}",
                fire_limit.program[i].action,
                fire_limit.elapsed_dps,
                cand.elapsed_dps
            );
        }
    }
}

// =========================================================================
// Linkage, Player Operations & Charge-Accelerating Ultimates Regressions
// =========================================================================

#[test]
fn indirect_final_strike_combos_and_link_ordering_fire_laevatain() {
    let squad = vec![
        mk_op("laevatain"),
        mk_op("si"),
        mk_op("camille"),
        mk_op("antal"),
    ];
    let resp = combat::solve(&CombatSolveRequest {
        squad,
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("chr_0016_laevat".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(resp.ok, "solve failed: {:?}", resp.error);
    let std_tier = &resp.tiers[1];
    assert!(std_tier.feasible, "issues: {:?}", std_tier.issues);

    // Both Si (slot 1) and Camille (slot 2) must fire an early Combo (< 8.5s) via
    // Laevatain's Final Strike Fire absorption rather than timing out at 250ms.
    let early_si_combo = std_tier
        .cues
        .iter()
        .find(|c| c.slot == 1 && c.action == InstructionActionKind::Combo);
    let early_camille_combo = std_tier
        .cues
        .iter()
        .find(|c| c.slot == 2 && c.action == InstructionActionKind::Combo);
    assert!(
        early_si_combo.is_some_and(|c| c.press_combat_ms < 8_500),
        "expected early Si Combo via Laevatain Final Strike Fire consume, cues: {:?}",
        std_tier
            .cues
            .iter()
            .map(|c| (c.slot, c.action, c.press_combat_ms))
            .collect::<Vec<_>>()
    );
    assert!(
        early_camille_combo.is_some_and(|c| c.press_combat_ms < 8_500),
        "expected early Camille Combo via Laevatain Final Strike Fire consume, cues: {:?}",
        std_tier
            .cues
            .iter()
            .map(|c| (c.slot, c.action, c.press_combat_ms))
            .collect::<Vec<_>>()
    );
    assert!(
        std_tier.cues.iter().any(|c| {
            matches!(
                c.linkage,
                Some(CueLinkageKind::ComboFromTrigger {
                    trigger: ComboTriggerKind::FireInflictConsumed
                        | ComboTriggerKind::CrystOrFireInflictConsumed,
                    ..
                })
            )
        }),
        "expected ComboFromTrigger linkage on Fire-consumed combos"
    );
    assert!(
        std_tier.cues.iter().any(|c| c.wait_before.is_some()),
        "expected causal wait_before reports on cues"
    );

    // PureSupport Ultimates (Si slot 1, Camille slot 2, Antal slot 3) must not steal
    // active Link in BurstPayoff across any tier, and FFI grants_link / consumed_link_stacks
    // accounting must remain consistent.
    for tier_rep in &resp.tiers {
        assert!(tier_rep.feasible, "tier {:?} infeasible", tier_rep.tier);
        assert!(
            tier_rep.cues.iter().any(|c| c.grants_link),
            "tier {:?}: expected Camille Combo/Hunt to report grants_link == true",
            tier_rep.tier
        );
        for (idx, cue) in tier_rep.cues.iter().enumerate() {
            if cue.grants_link
                && let Some(consumer) = tier_rep.cues[idx + 1..]
                    .iter()
                    .find(|c| c.consumed_link_stacks > 0)
            {
                assert!(
                    matches!(
                        consumer.action,
                        InstructionActionKind::Battle | InstructionActionKind::Ultimate
                    ),
                    "tier {:?}: only Battle or Ultimate may consume Link, got {:?}",
                    tier_rep.tier,
                    consumer.action
                );
                let consumer_is_pure_support = tier_rep
                    .resolved_roles
                    .iter()
                    .any(|r| r.slot == consumer.slot && r.resolved == ResolvedRole::PureSupport);
                assert!(
                    !((cue.section == SectionKind::BurstPayoff
                        || consumer.section == SectionKind::BurstPayoff)
                        && consumer_is_pure_support
                        && consumer.is_base_ult()),
                    "tier {:?}: PureSupport Ultimate (slot {}) stole BurstPayoff Link at step #{idx}: {:?}",
                    tier_rep.tier,
                    consumer.slot,
                    consumer
                );
            }
        }
    }
}

#[test]
fn off_controller_zhuang_fangyi_switches_controller_and_forced_takeover_persists() {
    // 1. Palette exposes SwitchController for every occupied squad slot.
    let panels_resp = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![mk_op("perlica"), mk_op("zhuang_fangyi")],
    });
    assert!(panels_resp.ok);
    for pal in &panels_resp.palette_by_slot {
        assert!(
            pal.moves.iter().any(|m| {
                m.action == InstructionActionKind::SwitchController
                    && m.cue_hint_key == "switch_controller"
                    && !m.needs_main_control
            }),
            "palette for slot {} missing SwitchController",
            pal.slot
        );
    }

    // 2. Off-controller Zhuang Fangyi in HotBurst: solver emits SwitchController so she
    //    actually performs her 3-stage enhanced basic attacks during her 25s Ultimate.
    let mut perlica = mk_op("perlica");
    perlica.role_intent = RoleIntent::PureSupport;
    let mut zhuang = mk_op("zhuang_fangyi");
    zhuang.role_intent = RoleIntent::PrimaryCore;
    let solve_resp = combat::solve(&CombatSolveRequest {
        squad: vec![perlica, zhuang, mk_op("arcane"), mk_op("liino")],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 22.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("perlica".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(solve_resp.ok, "solve failed: {:?}", solve_resp.error);
    let std_tier = &solve_resp.tiers[1];
    assert!(std_tier.feasible);
    assert!(
        std_tier.cues.iter().any(|c| {
            c.slot == 1
                && c.action == InstructionActionKind::SwitchController
                && c.blocked_reason.is_none()
        }),
        "expected solver to emit SwitchController to off-controller Zhuang Fangyi: {:?}",
        std_tier
            .cues
            .iter()
            .map(|c| (c.slot, c.action, &c.action_key))
            .collect::<Vec<_>>()
    );
    assert!(
        std_tier
            .multi_lane
            .controller_chains
            .iter()
            .any(|ch| ch.slot == 1 && ch.is_enhanced_form),
        "expected Zhuang Fangyi (slot 1) to execute enhanced basic chain stages after SwitchController"
    );

    // 3. Yvonne 7s forced takeover persists active controller after expiry (no 0ms magic teleport)
    //    and populates tail_span when finishing in stance, plus explicit SwitchController back.
    let tail_rep = replay(
        vec![mk_op("perlica"), mk_op("yvonne")],
        default_target(),
        ScenarioMode::HotBurst,
        0.0,
        "perlica",
        vec![step(1, "yvonne", InstructionActionKind::Ultimate)],
    );
    assert!(tail_rep.feasible);
    let tail = tail_rep
        .tail_span
        .as_ref()
        .expect("expected tail_span for trailing Yvonne shooter stance");
    assert!(
        tail.duration_combat_ms >= 6_000 && tail.enhanced_attacks > 0 && tail.tail_damage > 0.0
    );
    assert!(tail.has_auto_finisher);

    let persist_rep = replay(
        vec![mk_op("perlica"), mk_op("yvonne")],
        default_target(),
        ScenarioMode::HotBurst,
        14.0,
        "perlica",
        vec![
            step(1, "yvonne", InstructionActionKind::Ultimate),
            hold_ms(1, "yvonne", 9_500),
            step(0, "perlica", InstructionActionKind::SwitchController),
            hold_ms(0, "perlica", 2_000),
        ],
    );
    assert!(persist_rep.feasible, "issues: {:?}", persist_rep.issues);
    // Between 7.3s (after Yvonne's 7s forced lock expires) and 9.5s (before explicit SwitchController),
    // controller must remain on Yvonne (slot 1), NOT teleport back to Perlica (slot 0).
    let post_lock_chains: Vec<_> = persist_rep
        .multi_lane
        .controller_chains
        .iter()
        .filter(|c| c.hit_combat_ms > 7_400 && c.hit_combat_ms < 9_400)
        .collect();
    assert!(
        !post_lock_chains.is_empty() && post_lock_chains.iter().all(|c| c.slot == 1),
        "controller should persist on Yvonne after forced takeover expiry until explicit switch: {post_lock_chains:?}"
    );
    let sw_cue = &persist_rep.cues[2];
    assert!(sw_cue.blocked_reason.is_none());
    assert_eq!(sw_cue.controller_slot_at_press, 1);
    assert_eq!(sw_cue.controller_slot_after, 0);
    assert_eq!(
        sw_cue.player_ops.first(),
        Some(&PlayerOperationKind::ManualControllerSwitch {
            from_slot: 1,
            to_slot: 0,
        })
    );
    assert!(
        persist_rep
            .multi_lane
            .controller_spans
            .iter()
            .any(|s| s.slot == 0 && s.kind == ControllerSpanKind::ManualSwitch),
        "expected ManualSwitch controller span in multi_lane.controller_spans"
    );
}

#[test]
fn active_controller_footwork_pickup_kay_and_ardelia_respects_custom_duration() {
    // 1. Kay pickup defaults to 1100ms on active controller (is_off_field == false) and honors custom pickup_footwork_ms.
    for (custom_ms, expected_ms) in [(None, 1_100u32), (Some(600), 600), (Some(1_800), 1_800)] {
        let mut target = default_target();
        target.conditions.pickup_footwork_ms = custom_ms;
        let rep = replay(
            vec![mk_op("laevatain"), mk_op("kay")],
            target,
            ScenarioMode::HotBurst,
            15.0,
            "laevatain",
            vec![
                step(1, "kay", InstructionActionKind::Ultimate),
                step(1, "kay", InstructionActionKind::Pickup),
            ],
        );
        let pickup = &rep.cues[1];
        assert!(
            pickup.blocked_reason.is_none(),
            "{:?}",
            pickup.blocked_reason
        );
        assert!(
            !pickup.is_off_field,
            "Pickup must run on active controller (not off-field)"
        );
        assert_eq!(
            pickup.release_combat_ms - pickup.press_combat_ms,
            u64::from(expected_ms)
        );
        assert_eq!(
            pickup.player_ops.first(),
            Some(&PlayerOperationKind::ControllerGroundPickup {
                controller_slot: 0,
                footwork_ms: expected_ms,
            })
        );
    }

    // 2. Ardelia exposes ardelia_pickup in derived_policies & palette, and runs via active controller footwork.
    let panels = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![mk_op("laevatain"), mk_op("ardelia")],
    });
    assert!(panels.ok);
    assert!(
        panels
            .derived_policies
            .iter()
            .any(|p| p.key == "ardelia_pickup"),
        "expected ardelia_pickup in derived_policies: {:?}",
        panels.derived_policies
    );
    assert!(
        panels.palette_by_slot[1]
            .moves
            .iter()
            .any(|m| m.action == InstructionActionKind::Pickup),
        "expected Pickup in Ardelia palette moves"
    );
    let ard_rep = replay(
        vec![mk_op("laevatain"), mk_op("ardelia")],
        default_target(),
        ScenarioMode::HotBurst,
        15.0,
        "laevatain",
        vec![
            step(1, "ardelia", InstructionActionKind::Ultimate),
            hold_ms(0, "laevatain", 3_200),
            step(1, "ardelia", InstructionActionKind::Pickup),
        ],
    );
    let ard_pickup = &ard_rep.cues[2];
    assert!(
        ard_pickup.blocked_reason.is_none(),
        "Ardelia pickup blocked: {:?}",
        ard_pickup.blocked_reason
    );
    assert!(!ard_pickup.is_off_field);
    assert_eq!(
        ard_pickup.player_ops.first(),
        Some(&PlayerOperationKind::ControllerGroundPickup {
            controller_slot: 0,
            footwork_ms: 1_100,
        })
    );
}

#[test]
fn charge_accelerating_ultimates_vs_pure_burst_ultimates_and_ffi_badges() {
    // 1. Mimino (Physical 12s Vuln) must NEVER leak into ChargeLoop, while Pogranichnik is eligible.
    let phys_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("endministrator"),
            mk_op("mimino"),
            mk_op("pogranichnik"),
            mk_op("chen_qianyu"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(phys_resp.ok, "{:?}", phys_resp.error);
    for tier in &phys_resp.tiers {
        assert!(tier.feasible);
        assert!(
            !tier.cues.iter().any(|c| {
                c.slot == 1 && c.is_base_ult() && c.section == SectionKind::ChargeLoop
            }),
            "Mimino 12s Physical Vuln Ultimate leaked into ChargeLoop in {:?}: {:?}",
            tier.tier,
            tier.cues
                .iter()
                .map(|c| (c.slot, c.action, c.section, c.press_combat_ms))
                .collect::<Vec<_>>()
        );
        for cue in tier
            .cues
            .iter()
            .filter(|c| c.slot == 2 && c.is_base_ult() && c.section == SectionKind::ChargeLoop)
        {
            assert!(
                cue.charge_ult.is_some(),
                "Pogranichnik ChargeLoop Ultimate must populate charge_ult badge"
            );
        }
    }

    // 2. Camille (+80 SP via Ult + 0-SP Hunt) & Akekuri (+80 SP) populate ChargeUltReport in ChargeLoop,
    //    while Arcane / Liino / Xaihi stay strictly out of ChargeLoop.
    let mut camille_chg = mk_op("camille");
    camille_chg.extra_ult_charge = 650.0;
    let mut ake_chg = mk_op("akekuri");
    ake_chg.extra_ult_charge = 650.0;
    let mut chg_ult_cam = step(1, "camille", InstructionActionKind::Ultimate);
    chg_ult_cam.section = SectionKind::ChargeLoop;
    let mut chg_hunt = step(1, "camille", InstructionActionKind::Battle);
    chg_hunt.form_id = Some("camille_hunt".into());
    chg_hunt.section = SectionKind::ChargeLoop;
    let mut chg_ult_ake = step(2, "akekuri", InstructionActionKind::Ultimate);
    chg_ult_ake.section = SectionKind::ChargeLoop;
    let mut chg_laev_b = step(0, "laevatain", InstructionActionKind::Battle);
    chg_laev_b.section = SectionKind::ChargeLoop;

    let battery_rep = replay(
        vec![mk_op("laevatain"), camille_chg, ake_chg],
        default_target(),
        ScenarioMode::Sustained,
        0.0,
        "laevatain",
        vec![
            chg_laev_b.clone(),
            chg_laev_b.clone(),
            chg_laev_b.clone(),
            chg_ult_cam,
            chg_hunt,
            chg_ult_ake,
            chg_laev_b,
        ],
    );
    let cam_cu = battery_rep.cues[3]
        .charge_ult
        .as_ref()
        .expect("Camille ChargeLoop Ult should report charge_ult");
    assert_eq!(cam_cu.role, ChargeUltRole::SpBattery);
    assert!(
        cam_cu.sp_recovered >= 79.0,
        "Camille charge_ult should aggregate Ult + 0-SP Hunt SP recovery, got {}",
        cam_cu.sp_recovered
    );
    let ake_cu = battery_rep.cues[5]
        .charge_ult
        .as_ref()
        .expect("Akekuri ChargeLoop Ult should report charge_ult");
    assert_eq!(ake_cu.role, ChargeUltRole::SpBattery);
    assert!(ake_cu.sp_recovered >= 79.0);

    // 3. fire_laevatain_si with auto_consumables: Arcane stays out of ChargeLoop while Camille can accelerate ChargeLoop.
    let fire_si_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("si"),
            mk_op("camille"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("laevatain".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(fire_si_resp.ok, "{:?}", fire_si_resp.error);
    for tier in &fire_si_resp.tiers {
        assert!(tier.feasible);
        assert!(
            !tier.cues.iter().any(|c| {
                c.slot == 3
                    && matches!(c.action, InstructionActionKind::Ultimate)
                    && c.section == SectionKind::ChargeLoop
            }),
            "Arcane Ultimate must stay out of ChargeLoop in {:?}",
            tier.tier
        );
    }
}

#[test]
fn dynamic_inflight_probes_enemy_reaction_defaults_and_multilane_spans() {
    // 1. Fluorite 3260ms sticky bomb unlocks Kay Combo via dynamic in-flight probing (< 7.5s).
    let fk_resp = combat::solve(&CombatSolveRequest {
        squad: vec![mk_op("fluorite"), mk_op("kay")],
        target: default_target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 12.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("fluorite".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(fk_resp.ok, "{:?}", fk_resp.error);
    let fk_std = &fk_resp.tiers[1];
    assert!(
        fk_std.cues.iter().any(|c| {
            c.slot == 1 && c.action == InstructionActionKind::Combo && c.press_combat_ms < 7_500
        }),
        "expected Kay Combo after Fluorite 3260ms sticky bomb explosion, cues: {:?}",
        fk_std
            .cues
            .iter()
            .map(|c| (c.slot, c.action, c.press_combat_ms))
            .collect::<Vec<_>>()
    );

    // 2. enemy_attacks == true without explicit enemy_charge_ms / enemy_hit_damage uses defaults
    //    so Catcher & Snowshine reactive combos trigger cleanly.
    let mut enemy_target = default_target();
    enemy_target.conditions.enemy_attacks = true;
    enemy_target.conditions.enemy_charge_ms = None;
    enemy_target.conditions.enemy_hit_damage = None;
    let react_rep = replay(
        vec![mk_op("catcher"), mk_op("snowshine")],
        enemy_target,
        ScenarioMode::Timed,
        20.0,
        "catcher",
        vec![
            step(0, "catcher", InstructionActionKind::Combo),
            hold_ms(0, "catcher", 9_500),
            step(1, "snowshine", InstructionActionKind::Combo),
        ],
    );
    assert!(
        react_rep.cues[0].blocked_reason.is_none(),
        "Catcher reactive Combo should unlock with default enemy_charge_ms: {:?}",
        react_rep.cues[0].blocked_reason
    );
    assert!(
        react_rep.cues[2].blocked_reason.is_none(),
        "Snowshine reactive Combo should unlock with default enemy_hit_damage: {:?}",
        react_rep.cues[2].blocked_reason
    );

    // 3. Typhoeus aerial volley records is_aerial ChainStageSpans + stance_spans, and stagger Finisher
    //    records is_finisher (~950ms) without swallowing Final Strikes.
    let mut stag_target = default_target();
    stag_target.poise = 15.0;
    stag_target.conditions.enable_finisher = true;
    let typh_rep = replay(
        vec![mk_op("typhoeus")],
        stag_target,
        ScenarioMode::Timed,
        10.0,
        "typhoeus",
        vec![
            step(0, "typhoeus", InstructionActionKind::Battle),
            hold_ms(0, "typhoeus", 6_500),
        ],
    );
    assert!(
        typh_rep
            .multi_lane
            .controller_chains
            .iter()
            .any(|c| c.is_aerial),
        "expected is_aerial ChainStageSpan for Typhoeus airborne shots"
    );
    assert!(
        typh_rep
            .multi_lane
            .stance_spans
            .iter()
            .any(|s| s.kind == StanceWindowKind::AerialVolley),
        "expected AerialVolley StanceWindowSpan in multi_lane.stance_spans"
    );
    assert!(
        typh_rep
            .multi_lane
            .controller_chains
            .iter()
            .any(|c| c.is_finisher && (c.end_elapsed_ms - c.start_elapsed_ms) >= 900),
        "expected 950ms is_finisher ChainStageSpan during stagger: {:?}",
        typh_rep.multi_lane.controller_chains
    );
    assert!(
        typh_rep
            .multi_lane
            .controller_chains
            .iter()
            .any(|c| c.is_final_strike),
        "stagger Finisher must not swallow controller Final Strike"
    );
}

#[test]
fn wait_cause_distinguishes_tactical_energy_inflight_energy_and_binding_animation_lock() {
    // 1. Perlica Combo -> Perlica Ult without tactical items:
    //    Combo hit lands at +240ms and tops off Perlica's Ultimate energy, while Perlica's own
    //    Combo cast animation continues until +680ms (+440ms > 150ms). Must report ActorAnimationLock
    //    and NEVER TacticalEnergy.
    let mut perlica = mk_op("perlica");
    perlica.equip_ids = zero_charge_equips();
    perlica.extra_ult_charge = 600.0;
    let perlica_rep = replay(
        vec![perlica],
        default_target(),
        ScenarioMode::Sustained,
        0.0,
        "perlica",
        vec![
            step(0, "perlica", InstructionActionKind::Battle),
            step(0, "perlica", InstructionActionKind::Combo),
            step(0, "perlica", InstructionActionKind::Ultimate),
        ],
    );
    assert!(
        perlica_rep.feasible,
        "expected feasible Perlica B -> C -> U, issues: {:?}",
        perlica_rep.issues
    );
    let ult_wait = perlica_rep.cues[2]
        .wait_before
        .as_ref()
        .expect("expected wait_before on Perlica Ult after Combo");
    assert_eq!(ult_wait.wait_combat_ms, 680);
    assert_eq!(
        ult_wait.reason,
        CueWaitKind::ActorAnimationLock,
        "440ms trailing animation recovery past +240ms Combo hit must report ActorAnimationLock, got {:?}",
        ult_wait.reason
    );

    // 2. Idle operator waiting on an ally's in-flight hit to finish Ultimate energy (0ms trailing
    //    actor lock) reports InflightEnergy — even if a tactical item is in flight (2000ms cast)
    //    when an in-flight Freeze hit at +580ms fills energy first without any item landing.
    let tangtang = mk_op("tangtang");
    let yvonne = mk_op("yvonne");
    let mut alesh = mk_op("alesh");
    alesh.equip_ids = zero_charge_equips();
    let cur_eff = combat::compute_panels(&ComputePanelsRequest {
        squad: vec![alesh.clone()],
    })
    .panels[0]
        .as_ref()
        .unwrap()
        .ult_charge_eff;
    alesh.extra_ult_charge = (7.4 - cur_eff) * 100.0;
    let freeze_prog = vec![
        step(0, "tangtang", InstructionActionKind::Battle),
        hold_ms(0, "tangtang", 300),
        step(1, "yvonne", InstructionActionKind::Battle),
        step(2, "alesh", InstructionActionKind::Ultimate),
    ];
    let inflight_rep = replay(
        vec![tangtang.clone(), yvonne.clone(), alesh.clone()],
        default_target(),
        ScenarioMode::Sustained,
        0.0,
        "tangtang",
        freeze_prog.clone(),
    );
    assert!(
        inflight_rep.cues[3].blocked_reason.is_none(),
        "Alesh Ult should unlock from Yvonne in-flight Freeze hit: {:?}",
        inflight_rep.cues[3].blocked_reason
    );
    let alesh_wait = inflight_rep.cues[3]
        .wait_before
        .as_ref()
        .expect("expected wait_before on Alesh Ult");
    assert_eq!(
        alesh_wait.reason,
        CueWaitKind::InflightEnergy,
        "expected InflightEnergy when ally in-flight hit fills energy without tactical item, got {:?}",
        alesh_wait.reason
    );

    let mut alesh_with_item = alesh;
    alesh_with_item.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    let preempted_item_rep = replay(
        vec![tangtang, yvonne, alesh_with_item],
        default_target(),
        ScenarioMode::Sustained,
        0.0,
        "tangtang",
        freeze_prog,
    );
    assert!(preempted_item_rep.cues[3].blocked_reason.is_none());
    let preempted_wait = preempted_item_rep.cues[3]
        .wait_before
        .as_ref()
        .expect("expected wait_before on Alesh Ult with unlanded tactical item");
    assert_eq!(
        preempted_wait.reason,
        CueWaitKind::InflightEnergy,
        "must downgrade to InflightEnergy when no tactical item landed in (wait_started_combat_ms, press_combat_ms]"
    );

    // 3. Genuine tactical item landing during Ultimate wait still reports TacticalEnergy.
    let mut tac_perlica = mk_op("perlica");
    tac_perlica.equip_ids = zero_charge_equips();
    tac_perlica.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    let mut tac_allies = [mk_op("arclight"), mk_op("gilberta"), mk_op("akekuri")];
    for ally in &mut tac_allies {
        ally.equip_ids = zero_charge_equips();
        ally.tactical_item_id = Some("item_slimeml_1_agrange_1_moss_2_1".into());
    }
    let tac_rep = replay(
        vec![
            tac_perlica,
            tac_allies[0].clone(),
            tac_allies[1].clone(),
            tac_allies[2].clone(),
        ],
        default_target(),
        ScenarioMode::Timed,
        20.0,
        "perlica",
        vec![step(0, "perlica", InstructionActionKind::Ultimate)],
    );
    assert!(matches!(
        tac_rep.cues[0].wait_before.as_ref().map(|w| &w.reason),
        Some(CueWaitKind::TacticalEnergy { .. })
    ));

    // 4. Full solve of pulse_zhuang_fangyi_conduct without consumables never emits TacticalEnergy.
    let zfy_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("zhuang_fangyi"),
            mk_op("perlica"),
            mk_op("arcane"),
            mk_op("liino"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("zhuang_fangyi".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(zfy_resp.ok, "{:?}", zfy_resp.error);
    for tier in &zfy_resp.tiers {
        assert!(
            tier.tactical_item_events.is_empty(),
            "expected zero tactical item events when auto_consumables is false"
        );
        for cue in &tier.cues {
            assert!(
                !matches!(
                    cue.wait_before.as_ref().map(|w| &w.reason),
                    Some(CueWaitKind::TacticalEnergy { .. })
                ),
                "tier {:?} cue #{} ({} {:?}) emitted bogus TacticalEnergy without tactical items: {:?}",
                tier.tier,
                cue.program_index,
                cue.operator_id,
                cue.action,
                cue.wait_before
            );
        }
    }
}

#[test]
fn natural_typhoeus_super_four_target_orders_liino_ult_before_typhoeus_and_closes_arcane_p2() {
    let mut target = default_target();
    target.target_count = 4;
    let resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("typhoeus"),
            mk_op("kay"),
            mk_op("arcane"),
            mk_op("liino"),
        ],
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(
        resp.ok,
        "4-target natural_typhoeus_super failed: {:?}",
        resp.error
    );
    assert_eq!(resp.tiers.len(), 3);

    for tier in &resp.tiers {
        assert!(
            tier.feasible,
            "tier {:?} infeasible: {:?}",
            tier.tier, tier.issues
        );
        assert!(
            !tier
                .issues
                .iter()
                .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error)),
            "tier {:?} emitted audit warnings/errors: {:?}",
            tier.tier,
            tier.issues
        );
        assert!(
            tier.charge_by_slot
                .iter()
                .any(|c| c.slot == 1 && c.ult_casts >= 1),
            "tier {:?} left Kay without an Ultimate cast in 4-target Sustained: {:?}",
            tier.tier,
            tier.charge_by_slot
        );

        let typhoeus_ult = tier
            .cues
            .iter()
            .find(|c| c.slot == 0 && c.section == SectionKind::BurstPayoff && c.is_base_ult());
        let liino_ult = tier
            .cues
            .iter()
            .find(|c| c.slot == 3 && c.section == SectionKind::BurstPayoff && c.is_base_ult());
        if let (Some(liino_u), Some(typh_u)) = (liino_ult, typhoeus_ult) {
            assert!(
                liino_u.program_index < typh_u.program_index
                    && liino_u.press_combat_ms <= typh_u.press_combat_ms,
                "tier {:?} must cast Liino Ultimate before Typhoeus Ultimate in BurstPayoff, cues: {:?}",
                tier.tier,
                tier.cues
                    .iter()
                    .map(|c| (c.program_index, c.slot, c.action, c.press_combat_ms))
                    .collect::<Vec<_>>()
            );
        }

        let arcane_is_will = tier
            .resolved_roles
            .iter()
            .any(|r| r.slot == 2 && r.badge == Some(RoleBadgeKey::ArcaneWill));
        if arcane_is_will
            && let Some(arc_ult) = tier.cues.iter().find(|c| c.slot == 2 && c.is_base_ult())
        {
            // Array opens at Ultimate cue (+240ms) for 20s.
            let array_open_ms = arc_ult.press_combat_ms + 240;
            let array_close_ms = array_open_ms + 20_000;
            let fs_in_array = tier
                .multi_lane
                .controller_chains
                .iter()
                .filter(|ch| {
                    ch.is_final_strike
                        && ch.hit_combat_ms > array_open_ms
                        && ch.hit_combat_ms <= array_close_ms
                })
                .count();
            if fs_in_array >= 2 {
                let arc_p2 = tier.cues.iter().find(|c| {
                    c.slot == 2
                        && c.is_derived_ult()
                        && c.program_index > arc_ult.program_index
                        && c.blocked_reason.is_none()
                });
                assert!(
                    arc_p2.is_some(),
                    "tier {:?} cast Arcane Ultimate (arcane_will) with {fs_in_array} Final Strikes in array but never closed ultimate follow-up, cues: {:?}",
                    tier.tier,
                    tier.cues
                        .iter()
                        .map(|c| (
                            c.program_index,
                            c.slot,
                            c.action,
                            &c.action_key,
                            c.press_combat_ms
                        ))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}

fn apply_solved_loadout(
    base_squad: &[SlotLoadoutInput],
    tier: &TierSolutionReport,
) -> Vec<SlotLoadoutInput> {
    let mut out = base_squad.to_vec();
    for g in &tier.squad_loadout {
        let idx = g.slot as usize;
        if idx < out.len() {
            out[idx].weapon_id.clone_from(&g.weapon_id);
            out[idx].equip_ids.clone_from(&g.equip_ids);
            out[idx].tactical_item_id.clone_from(&g.tactical_item_id);
            out[idx]
                .prebattle_potion_id
                .clone_from(&g.prebattle_potion_id);
        }
    }
    out
}

fn mk_preset_op(key: &str) -> SlotLoadoutInput {
    let mut slot = mk_op(key);
    let op = CATALOG.resolve_operator(key).unwrap();
    if op.recommended_weapons.is_empty()
        && let Some(w) = CATALOG
            .raw
            .weapons
            .values()
            .filter(|w| w.weapon_type == op.weapon_type)
            .max_by_key(|w| w.rarity)
    {
        slot.weapon_id.clone_from(&w.id);
    }
    slot
}

#[test]
fn p0_1_non_primary_squads_never_promote_pure_support_or_will_locked_arcane() {
    let mut will_wpn_arcane = mk_op("arcane");
    will_wpn_arcane.weapon_id = "wpn_funnel_0010".to_string();
    will_wpn_arcane.weapon_locked = true;

    let pick_will_equip = |part: usize, skip: Option<&str>| {
        CATALOG.equips_by_part[part]
            .iter()
            .map(|&idx| &CATALOG.raw.t4_equips[idx])
            .find(|eq| {
                skip.is_none_or(|s| eq.id != s)
                    && eq.mods.iter().any(|m| m.attr == "Will")
                    && !eq.mods.iter().any(|m| m.attr == "Wisd")
            })
            .unwrap()
            .id
            .clone()
    };
    let mut will_forced_arcane = will_wpn_arcane.clone();
    let acc1 = pick_will_equip(2, None);
    let acc2 = pick_will_equip(2, Some(&acc1));
    will_forced_arcane.equip_ids = [
        pick_will_equip(0, None),
        pick_will_equip(1, None),
        acc1,
        acc2,
    ];
    will_forced_arcane.equip_locked = [true; 4];

    let cases: Vec<(&str, Vec<SlotLoadoutInput>, &[u8])> = vec![
        (
            "cryst_si_tangtang_carry_will_wpn_locked",
            vec![
                mk_op("si"),
                mk_op("tangtang"),
                will_wpn_arcane,
                mk_op("liino"),
            ],
            &[0, 3],
        ),
        (
            "cryst_si_tangtang_carry_will_fully_locked",
            vec![
                mk_op("si"),
                mk_op("tangtang"),
                will_forced_arcane,
                mk_op("liino"),
            ],
            &[0, 2, 3],
        ),
        (
            "pulse_argent_flow_hyper_thunder",
            vec![
                mk_op("argent_flow"),
                mk_op("perlica"),
                mk_op("arcane"),
                mk_op("liino"),
            ],
            &[3],
        ),
        (
            "pulse_avywenna_spear",
            vec![
                mk_op("avywenna"),
                mk_op("arclight"),
                mk_op("perlica"),
                mk_op("antal"),
            ],
            &[3],
        ),
        (
            "phys_da_pan_mimino_slam",
            vec![
                mk_op("da_pan"),
                mk_op("chen_qianyu"),
                mk_op("mimino"),
                mk_op("pogranichnik"),
            ],
            &[2],
        ),
        (
            "cryst_budget_estella_snowshine",
            vec![
                mk_op("estella"),
                mk_op("alesh"),
                mk_op("snowshine"),
                mk_op("xaihi"),
            ],
            &[2, 3],
        ),
    ];

    for (label, squad, pure_support_slots) in cases {
        let resp = combat::solve(&CombatSolveRequest {
            squad,
            target: default_target(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(resp.ok, "{label} failed: {:?}", resp.error);
        for tier in &resp.tiers {
            assert!(tier.feasible, "{label} {:?} infeasible", tier.tier);
            for r in &tier.resolved_roles {
                if pure_support_slots.contains(&r.slot) || r.badge == Some(RoleBadgeKey::ArcaneWill)
                {
                    assert_ne!(
                        r.resolved,
                        ResolvedRole::PrimaryCore,
                        "{label} {:?} promoted PureSupport slot {} ({}, badge={:?}) to PrimaryCore: {:?}",
                        tier.tier,
                        r.slot,
                        r.operator_id,
                        r.badge,
                        tier.resolved_roles
                    );
                }
            }
        }
    }
}

#[test]
fn p0_2_endgame_ultimate_recovery_includes_primary_core_yvonne_and_burst_lead_in_pogranichnik() {
    let mut target2 = default_target();
    target2.target_count = 2;
    let yvonne_squad = vec![
        mk_op("yvonne"),
        mk_op("tangtang"),
        mk_op("xaihi"),
        mk_op("arcane"),
    ];
    let ac0 = combat::solve(&CombatSolveRequest {
        squad: yvonne_squad.clone(),
        target: target2.clone(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    let ac1 = combat::solve(&CombatSolveRequest {
        squad: yvonne_squad,
        target: target2,
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(ac0.ok && ac1.ok, "{:?} {:?}", ac0.error, ac1.error);
    for (t0, t1) in ac0.tiers.iter().zip(&ac1.tiers) {
        assert!(t1.feasible && t1.total_damage + 1e-4 >= t0.total_damage);
        let yv_casts = t1
            .charge_by_slot
            .iter()
            .find(|c| c.slot == 0)
            .map_or(0, |c| c.ult_casts);
        assert!(
            yv_casts >= 1,
            "cryst_yvonne_freeze tc2 Timed ac1 {:?} left PrimaryCore Yvonne with ult_casts == 0",
            t1.tier
        );
    }

    let rossi_wheelchair = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_preset_op("rossi"),
            mk_preset_op("ember"),
            mk_preset_op("wulfgard"),
            mk_preset_op("pogranichnik"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(rossi_wheelchair.ok, "{:?}", rossi_wheelchair.error);
    for tier in &rossi_wheelchair.tiers {
        assert!(tier.feasible);
        let pog_casts = tier
            .charge_by_slot
            .iter()
            .find(|c| c.slot == 3)
            .map_or(0, |c| c.ult_casts);
        assert!(
            pog_casts >= 1,
            "hybrid_rossi_ember_wheelchair {:?} missed Pogranichnik Ultimate in lead-in window (all_dps={:?}, len={}, dps={:.1}, tail_var={}, slack={:?}, charges={:?}, steps={:?})",
            tier.tier,
            rossi_wheelchair
                .tiers
                .iter()
                .map(|t| (
                    t.tier,
                    t.elapsed_dps,
                    t.program.len(),
                    t.charge_by_slot
                        .iter()
                        .find(|c| c.slot == 3)
                        .map_or(0, |c| c.ult_casts)
                ))
                .collect::<Vec<_>>(),
            tier.program.len(),
            tier.elapsed_dps,
            tier.has_tail_variation,
            tier.tightest_slack_ms,
            tier.charge_by_slot
                .iter()
                .map(|c| (c.slot, c.status, c.actual_eff, c.required_eff, c.ult_casts))
                .collect::<Vec<_>>(),
            tier.cues
                .iter()
                .map(|c| (
                    c.program_index,
                    c.section,
                    c.loop_round,
                    &c.operator_id,
                    &c.action_key
                ))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn p0_3_sustained_controller_closure_and_two_round_repeatability() {
    let cases: Vec<(&str, [&str; 4], Option<&str>, bool)> = vec![
        (
            "pulse_zhuang_fangyi_arclight_ac0",
            ["zhuang_fangyi", "perlica", "arclight", "arcane"],
            None,
            false,
        ),
        (
            "pulse_zhuang_fangyi_arclight_ac1",
            ["zhuang_fangyi", "perlica", "arclight", "arcane"],
            None,
            true,
        ),
        (
            "zhuang_fangyi_pinned_perlica",
            ["zhuang_fangyi", "perlica", "arclight", "arcane"],
            Some("perlica"),
            false,
        ),
        (
            "zhuang_fangyi_pinned_arclight",
            ["zhuang_fangyi", "perlica", "arclight", "arcane"],
            Some("arclight"),
            false,
        ),
        (
            "fire_laevatain_antal_akekuri",
            ["laevatain", "wulfgard", "antal", "akekuri"],
            None,
            false,
        ),
        (
            "laevatain_pinned_wulfgard",
            ["laevatain", "wulfgard", "gilberta", "akekuri"],
            Some("wulfgard"),
            false,
        ),
    ];

    let mut checked_transition_tiers = 0usize;
    for (label, ops, pin, auto_consumables) in cases {
        let base_squad: Vec<_> = ops.into_iter().map(mk_preset_op).collect();
        let resp = combat::solve(&CombatSolveRequest {
            squad: base_squad.clone(),
            target: default_target(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: pin.map(str::to_string),
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(resp.ok, "{label} solve failed: {:?}", resp.error);

        for tier in &resp.tiers {
            assert!(tier.feasible, "{label} {:?} infeasible", tier.tier);
            let last_ctrl = tier
                .cues
                .iter()
                .rev()
                .find(|c| c.blocked_reason.is_none())
                .map_or(tier.main_control_slot, |c| c.controller_slot_after);
            assert_eq!(
                last_ctrl, tier.main_control_slot,
                "{label} {:?} controller drifted: start={} end={}",
                tier.tier, tier.main_control_slot, last_ctrl
            );
            if let Some(ref ts) = tier.tail_span {
                assert_eq!(
                    ts.controller_slot, tier.main_control_slot,
                    "{label} {:?} tail_span controller {} != main_control_slot {}",
                    tier.tier, ts.controller_slot, tier.main_control_slot
                );
            }

            let has_ctrl_transition = tier
                .program
                .iter()
                .any(|p| p.action == InstructionActionKind::SwitchController)
                || tier.cues.iter().any(|c| {
                    c.blocked_reason.is_none() && c.controller_slot_after != tier.main_control_slot
                })
                || tier
                    .multi_lane
                    .controller_spans
                    .iter()
                    .any(|s| s.slot != tier.main_control_slot);
            if !has_ctrl_transition {
                continue;
            }
            checked_transition_tiers += 1;

            // Build 2-cycle program `[round1 (+ tail drain if present), round2]` and verify 0 stalls!
            // Note: finite-charge tactical items under `auto_consumables` spend their single charge
            // in Round 1, so full energy repeatability across infinite cycles applies to `ac0`,
            // while `ac1` must still never block on controller-drift prompt/cooldown errors.
            let mut two_rounds = tier.program.clone();
            if tier.tail_span.is_some() {
                let last_press_cb = tier
                    .cues
                    .iter()
                    .rev()
                    .find(|c| c.blocked_reason.is_none())
                    .map_or(0, |c| c.press_combat_ms);
                let mut rem = tier
                    .combat_ms
                    .saturating_sub(last_press_cb.saturating_add(170));
                while rem >= 100 {
                    let chunk = rem.min(20_000) as u32;
                    two_rounds.push(ProgramInstruction {
                        slot: tier.main_control_slot,
                        operator_id: tier.main_control_operator_id.clone(),
                        action: InstructionActionKind::Hold,
                        form_id: None,
                        cue: CueConditionKind::Immediate,
                        cue_value: 0,
                        hold_kind: Some(HoldKind::CustomDuration),
                        hold_ms: Some(chunk),
                        section: SectionKind::BurstPayoff,
                        loop_round: 0,
                    });
                    rem = rem.saturating_sub(u64::from(chunk));
                }
            }
            two_rounds.extend(tier.program.iter().cloned());

            let rep2 = combat::replay(&CombatReplayRequest {
                tier: Some(tier.tier),
                resolved_roles: Some(tier.resolved_roles.iter().map(|r| r.resolved).collect()),
                squad: apply_solved_loadout(&base_squad, tier),
                target: default_target(),
                scenario: ScenarioMode::Sustained,
                timed_seconds: 0.0,
                main_control_operator_id: tier.main_control_operator_id.clone(),
                pinned_combo_priority: None,
                program: two_rounds,
                benchmark_program: None,
            })
            .report
            .expect("2-round replay report");
            let cues_to_check: &[CueInstructionReport] = if auto_consumables {
                let first_energy_stop = rep2
                    .cues
                    .iter()
                    .position(|c| {
                        matches!(
                            c.blocked_reason,
                            Some(MoveBlockReason::InsufficientEnergy { .. })
                        )
                    })
                    .unwrap_or(rep2.cues.len());
                &rep2.cues[..first_energy_stop]
            } else {
                &rep2.cues
            };
            let blocked: Vec<_> = cues_to_check
                .iter()
                .filter(|c| c.blocked_reason.is_some())
                .map(|c| {
                    (
                        c.program_index,
                        &c.operator_id,
                        &c.action_key,
                        &c.blocked_reason,
                    )
                })
                .collect();
            assert!(
                blocked.is_empty(),
                "{label} {:?} (1-round len={}) stalled in 2-round steady-state replay: {blocked:?}",
                tier.tier,
                tier.program.len(),
            );
        }
    }
    assert!(
        checked_transition_tiers >= 9,
        "expected >= 9 controller-changing Sustained tier solutions, got {checked_transition_tiers}"
    );
}

#[test]
fn p0_5_multi_stage_and_free_followups_complete_without_orphans() {
    // 1. Rossi free 0-SP `rossi_combo_p2` during takeover & `<= 250ms` precise timing
    for (scenario, timed_seconds) in [(ScenarioMode::HotBurst, 20.0), (ScenarioMode::Timed, 45.0)] {
        let resp = combat::solve(&CombatSolveRequest {
            squad: vec![
                mk_op("laevatain"),
                mk_op("rossi"),
                mk_op("wulfgard"),
                mk_op("gilberta"),
            ],
            target: default_target(),
            scenario,
            timed_seconds,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: true,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(resp.ok, "{scenario:?} failed: {:?}", resp.error);
        for tier in &resp.tiers {
            for (idx, cue) in tier.cues.iter().enumerate() {
                if cue.slot == 1
                    && cue.action == InstructionActionKind::Combo
                    && cue.form_id == "combo"
                {
                    let next_p2 = tier.cues[idx + 1..]
                        .iter()
                        .find(|c| c.slot == 1 && c.form_id == "rossi_combo_p2");
                    let Some(p2) = next_p2 else {
                        panic!(
                            "{scenario:?} {:?} orphaned rossi:combo at #{} without free rossi_combo_p2",
                            tier.tier, idx
                        );
                    };
                    assert!(
                        matches!(
                            &p2.linkage,
                            Some(CueLinkageKind::DerivedFollowUp {
                                is_precise_timing: true,
                                ..
                            })
                        ),
                        "{scenario:?} {:?} rossi_combo_p2 missed <=250ms precise linkage: {:?}",
                        tier.tier,
                        p2.linkage
                    );
                }
            }
        }
    }

    // 2. Si zero orphaned `si_ink_open`, zero 0-damage `si_ink_close` across all tiers (including Easy),
    //    and PureSupport Arcane closes `ultimate follow-up`.
    let si_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("si"),
            mk_op("last_rite"),
            mk_op("tangtang"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(si_resp.ok, "{:?}", si_resp.error);
    for tier in &si_resp.tiers {
        for (idx, cue) in tier.cues.iter().enumerate() {
            if cue.form_id == "si_ink_open" {
                let closer = tier.cues[idx + 1..].iter().find(|c| {
                    c.slot == cue.slot
                        && (c.form_id == "si_ink_open" || c.form_id == "si_ink_close")
                });
                assert!(
                    closer.is_some_and(|c| c.form_id == "si_ink_close" && c.total_damage > 1e-6),
                    "tier {:?} left orphaned si_ink_open or 0-damage si_ink_close at #{idx}",
                    tier.tier
                );
            }
            if cue.form_id == "si_ink_close" {
                assert!(
                    cue.total_damage > 1e-6,
                    "tier {:?} settled 0-damage si_ink_close at #{idx}",
                    tier.tier
                );
            }
        }
        if let Some(arc_ult) = tier.cues.iter().find(|c| c.slot == 3 && c.is_base_ult()) {
            let array_open = arc_ult.press_combat_ms + 240;
            let fs_cnt = tier
                .multi_lane
                .controller_chains
                .iter()
                .filter(|ch| {
                    ch.is_final_strike
                        && ch.hit_combat_ms > array_open
                        && ch.hit_combat_ms <= array_open + 20_000
                })
                .count();
            if fs_cnt >= 2 {
                assert!(
                    tier.cues.iter().any(|c| {
                        c.slot == 3 && c.is_derived_ult() && c.program_index > arc_ult.program_index
                    }),
                    "tier {:?} left PureSupport Arcane Ultimate unclosed despite {fs_cnt} Final Strikes",
                    tier.tier
                );
            }
        }
    }
}

#[test]
fn p1_1_timed_advances_buffer_ult_and_short_window_ult_covers_stance_battle() {
    let mut target4 = default_target();
    target4.target_count = 4;
    let lr_gilb = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("last_rite"),
            mk_op("tangtang"),
            mk_op("xaihi"),
            mk_op("gilberta"),
        ],
        target: target4,
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(lr_gilb.ok, "{:?}", lr_gilb.error);
    let std_timed = &lr_gilb.tiers[1];
    if let (Some(gilb_u), Some(lr_u)) = (
        std_timed
            .cues
            .iter()
            .rfind(|c| c.slot == 3 && c.is_base_ult()),
        std_timed
            .cues
            .iter()
            .rfind(|c| c.slot == 0 && c.is_base_ult()),
    ) {
        assert!(
            gilb_u.program_index < lr_u.program_index,
            "expected Gilberta Ult (#{}) before Last Rite Ult (#{}) in Timed",
            gilb_u.program_index,
            lr_u.program_index
        );
    }

    let laev_gilb = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("wulfgard"),
            mk_op("gilberta"),
            mk_op("akekuri"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(laev_gilb.ok, "{:?}", laev_gilb.error);
    let std_sust = &laev_gilb.tiers[1];
    if std_sust.cues.iter().any(|c| c.slot == 2 && c.is_base_ult()) {
        let covered_carry_payoff = std_sust.multi_lane.hits.iter().any(|h| {
            h.slot == 0
                && h.program_index.is_some()
                && h.active_coverages
                    .iter()
                    .any(|k| k.contains("gilberta_gravity_vuln"))
        });
        assert!(
            covered_carry_payoff,
            "Gilberta 5s Ult expired without covering any Laevatain skill hit in Twilight"
        );
    }
}

#[test]
fn p1_2_protects_burst_links_from_zero_damage_casts_and_caps_high_sp_non_sp_stalls() {
    let laev_budget = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("wulfgard"),
            mk_op("antal"),
            mk_op("akekuri"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(laev_budget.ok, "{:?}", laev_budget.error);
    for tier in &laev_budget.tiers {
        for (idx, cue) in tier.cues.iter().enumerate() {
            if !cue.grants_link {
                continue;
            }
            if let Some(consumer) = tier.cues[idx + 1..]
                .iter()
                .find(|c| c.consumed_link_stacks > 0)
            {
                let in_burst = cue.section == SectionKind::BurstPayoff
                    || consumer.section == SectionKind::BurstPayoff;
                if in_burst {
                    assert!(
                        consumer.total_damage > 1e-6,
                        "tier {:?} wasted BurstPayoff Link from #{} on 0-damage cast #{} ({}:{})",
                        tier.tier,
                        idx,
                        consumer.program_index,
                        consumer.operator_id,
                        consumer.action_key
                    );
                }
            }
        }
    }

    let mut target4 = default_target();
    target4.target_count = 4;
    let laev_si = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("si"),
            mk_op("camille"),
            mk_op("arcane"),
        ],
        target: target4,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(laev_si.ok, "{:?}", laev_si.error);
    for tier in &laev_si.tiers {
        for cue in &tier.cues {
            if let Some(ref wait) = cue.wait_before
                && matches!(
                    wait.reason,
                    CueWaitKind::StanceLockout { .. } | CueWaitKind::SkillCooldown { .. }
                )
                && cue.sp_before >= 150.0
            {
                assert!(
                    wait.wait_combat_ms <= 5_000,
                    "tier {:?} cue #{} ({}:{}) dead-stalled {}ms at {:.1} SP on {:?}",
                    tier.tier,
                    cue.program_index,
                    cue.operator_id,
                    cue.action_key,
                    wait.wait_combat_ms,
                    cue.sp_before,
                    wait.reason
                );
            }
        }
    }
}

#[test]
fn p2_1_auto_consumables_preserves_monotonicity_with_pruned_screen_budget() {
    let squad = vec![
        mk_op("argent_flow"),
        mk_op("perlica"),
        mk_op("arcane"),
        mk_op("liino"),
    ];
    let base = combat::solve(&CombatSolveRequest {
        squad: squad.clone(),
        target: default_target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    let assisted = combat::solve(&CombatSolveRequest {
        squad,
        target: default_target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(
        base.ok && assisted.ok,
        "{:?} {:?}",
        base.error,
        assisted.error
    );
    for (b, a) in base.tiers.iter().zip(&assisted.tiers) {
        assert!(a.feasible);
        assert!(
            a.total_damage + 1e-4 >= b.total_damage,
            "tier {:?} autoConsumables total_damage {} < noConsumables {}",
            a.tier,
            a.total_damage,
            b.total_damage
        );
    }
    assert!(
        assisted
            .tiers
            .windows(2)
            .all(|w| w[1].total_damage + 1e-4 >= w[0].total_damage),
        "non-monotonic assisted tiers: {:?}",
        assisted
            .tiers
            .iter()
            .map(|t| (t.tier, t.total_damage))
            .collect::<Vec<_>>()
    );
    assert!(
        assisted.sims_evaluated < 110_000 && assisted.sims_evaluated <= base.sims_evaluated * 3,
        "expected pruned autoConsumables simulation budget <= 3x base ({}) and < 110,000, got {}",
        base.sims_evaluated,
        assisted.sims_evaluated
    );
}

#[test]
fn p0_2_yvonne_xaihi_p5_timed_45s_auto_consumables_monotonic_across_tiers() {
    let mut xaihi = mk_op("xaihi");
    xaihi.potential = 5;
    let squad = vec![mk_op("yvonne"), mk_op("tangtang"), xaihi, mk_op("arcane")];
    let mut target = default_target();
    target.target_count = 2;

    let base = combat::solve(&CombatSolveRequest {
        squad: squad.clone(),
        target: target.clone(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    let base_squad_clone = squad.clone();
    let target_clone = target.clone();
    let assisted = combat::solve(&CombatSolveRequest {
        squad,
        target,
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(
        base.ok && assisted.ok,
        "{:?} {:?}",
        base.error,
        assisted.error
    );
    for (b, a) in base.tiers.iter().zip(&assisted.tiers) {
        assert!(a.feasible, "tier {:?} infeasible", a.tier);
        let primary_slots: Vec<u8> = a
            .resolved_roles
            .iter()
            .filter(|r| r.resolved == ResolvedRole::PrimaryCore)
            .map(|r| r.slot)
            .collect();
        assert!(
            !primary_slots.is_empty(),
            "tier {:?} expected at least one resolved PrimaryCore",
            a.tier
        );
        for slot in primary_slots {
            let ults = a
                .charge_by_slot
                .iter()
                .find(|c| c.slot == slot)
                .map_or(0, |c| c.ult_casts);
            assert!(
                ults >= 1,
                "tier {:?} resolved PrimaryCore slot {slot} expected ult_casts >= 1 under Timed 45s autoConsumables, got 0 (total_damage={})",
                a.tier,
                a.total_damage
            );
        }
        assert!(
            a.total_damage + 1e-4 >= b.total_damage,
            "tier {:?} autoConsumables total_damage {} < noConsumables {}",
            a.tier,
            a.total_damage,
            b.total_damage
        );
    }
    assert!(
        assisted
            .tiers
            .windows(2)
            .all(|w| w[1].total_damage + 1e-4 >= w[0].total_damage),
        "expected Easy <= Standard <= Limit total_damage on cryst_yvonne_freeze (xaihi P5, tc2, Timed 45s, ac1), got {:?}",
        assisted
            .tiers
            .iter()
            .map(|t| (t.tier, t.total_damage))
            .collect::<Vec<_>>()
    );

    // When Yvonne is explicitly PrimaryCore, she must cast >= 1 Ultimate across all tiers.
    let mut explicit_squad = base_squad_clone;
    explicit_squad[0].role_intent = RoleIntent::PrimaryCore;
    let explicit_assisted = combat::solve(&CombatSolveRequest {
        squad: explicit_squad,
        target: target_clone,
        scenario: ScenarioMode::Timed,
        timed_seconds: 45.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(explicit_assisted.ok, "{:?}", explicit_assisted.error);
    let yvonne_id = &explicit_assisted.tiers[0].squad_loadout[0].operator_id;
    for a in &explicit_assisted.tiers {
        assert!(a.feasible, "explicit Yvonne tier {:?} infeasible", a.tier);
        let yvonne_ults = a
            .by_operator
            .iter()
            .find(|o| &o.operator_id == yvonne_id)
            .map_or(0, |o| o.ult_casts);
        assert!(
            yvonne_ults >= 1,
            "explicit PrimaryCore Yvonne tier {:?} expected ult_casts >= 1, got 0",
            a.tier
        );
    }
    assert!(
        explicit_assisted
            .tiers
            .windows(2)
            .all(|w| w[1].total_damage + 1e-4 >= w[0].total_damage),
        "expected monotonic tiers for explicit PrimaryCore Yvonne, got {:?}",
        explicit_assisted
            .tiers
            .iter()
            .map(|t| (
                t.tier,
                t.total_damage,
                t.feasible,
                t.issues
                    .iter()
                    .map(|i| (i.severity, i.code))
                    .collect::<Vec<_>>(),
                t.squad_loadout
                    .iter()
                    .map(|g| (&g.weapon_id, &g.tactical_item_id, &g.prebattle_potion_id))
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn easy_tier_synthesizes_periodic_human_loop_and_retains_essential_mechanics() {
    // 1. Stateful self-stacking carry + persistent stance opener (Laevatain + Si + Liino + Arcane):
    // Easy must prime into a periodic `!has_tail_variation` loop (with Opener separated),
    // trigger full-stack molten Combustion + Combos every round, omit 25-SP ink micro-pools,
    // and stay >= 85% of Standard DPS.
    let fire_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("laevatain"),
            mk_op("si"),
            mk_op("liino"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(fire_resp.ok, "{:?}", fire_resp.error);
    let fire_easy = &fire_resp.tiers[0];
    let fire_std = &fire_resp.tiers[1];
    assert!(
        fire_easy.charge_repeat_count >= 2 && !fire_easy.has_tail_variation,
        "expected isomorphic multi-round Easy loop on fire_laevatain_liino_hyper, got repeats={} var={}",
        fire_easy.charge_repeat_count,
        fire_easy.has_tail_variation
    );
    assert!(
        fire_easy
            .sections
            .iter()
            .any(|s| s.kind == SectionKind::Opener && !s.template_program_indices.is_empty()),
        "expected non-empty one-time Opener section before isomorphic ChargeLoop"
    );
    assert!(
        fire_easy
            .cues
            .iter()
            .any(|c| c.section == SectionKind::ChargeLoop
                && c.action_key == "laevatain_battle_molten"),
        "Easy loop must retain full-stack molten Combustion trigger"
    );
    assert!(
        fire_easy
            .cues
            .iter()
            .any(|c| c.section == SectionKind::ChargeLoop
                && c.action == InstructionActionKind::Combo),
        "Easy loop must retain reactive Combo cash-ins"
    );
    assert!(
        !fire_easy
            .program
            .iter()
            .any(|p| p.form_id.as_deref() == Some("si_ink_open")),
        "Easy loop must omit optional 25-SP micro-pool weaving"
    );
    assert!(
        fire_easy.elapsed_dps >= fire_std.elapsed_dps * 0.85,
        "Easy DPS {} fell below 85% of Standard {}",
        fire_easy.elapsed_dps,
        fire_std.elapsed_dps
    );
    assert!(
        !fire_std.cues.last().is_some_and(|last| {
            last.section == SectionKind::BurstPayoff
                && last.action == InstructionActionKind::Battle
                && last.action_key == "battle"
                && last.active_stance_owner_slot.is_none()
        }),
        "Standard BurstPayoff on fire_laevatain_liino_hyper must not append post-stance un-armed base Battle filler, got last={:?}",
        fire_std.cues.last()
    );

    // 2. Plunge & freeze reaction team (Yvonne + Tangtang + Xaihi + Arcane):
    // Easy must synthesize an isomorphic repeating charge loop and retain Plunge + Combos.
    let yv_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("yvonne"),
            mk_op("tangtang"),
            mk_op("xaihi"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(yv_resp.ok, "{:?}", yv_resp.error);
    let yv_easy = &yv_resp.tiers[0];
    let yv_std = &yv_resp.tiers[1];
    assert!(
        yv_easy.charge_repeat_count >= 2 && !yv_easy.has_tail_variation,
        "expected isomorphic multi-round Easy loop on cryst_yvonne_freeze, got repeats={} var={}",
        yv_easy.charge_repeat_count,
        yv_easy.has_tail_variation
    );
    assert!(
        yv_easy
            .cues
            .iter()
            .any(|c| c.action == InstructionActionKind::Plunge),
        "Easy burst must retain field Plunge payoff"
    );
    assert!(
        yv_easy.elapsed_dps >= yv_std.elapsed_dps * 0.85,
        "Easy DPS {} fell below 85% of Standard {}",
        yv_easy.elapsed_dps,
        yv_std.elapsed_dps
    );

    // 3. 20s pool-gated Cryo plunge team (Si + Last Rite + Tangtang + Arcane):
    // Easy must retain Plunge + Combos, keep button count <= Standard, close any paired
    // si_ink_open -> si_ink_close with real damage, and satisfy Easy's >= 1000ms coverage
    // slack margin without warnings.
    let ice_resp = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("si"),
            mk_op("last_rite"),
            mk_op("tangtang"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(ice_resp.ok, "{:?}", ice_resp.error);
    let ice_easy = &ice_resp.tiers[0];
    let ice_std = &ice_resp.tiers[1];
    assert!(
        ice_easy.feasible && ice_easy.charge_repeat_count >= 2,
        "expected feasible multi-round Easy loop on cryst_si_last_rite, got repeats={} var={}",
        ice_easy.charge_repeat_count,
        ice_easy.has_tail_variation
    );
    assert!(
        ice_easy.button_press_count <= ice_std.button_press_count,
        "Easy presses ({}) must not exceed Standard ({}) on cryst_si_last_rite",
        ice_easy.button_press_count,
        ice_std.button_press_count
    );
    assert!(
        ice_easy
            .cues
            .iter()
            .any(|c| c.action == InstructionActionKind::Plunge),
        "Easy burst must retain field Plunge payoff"
    );
    for (idx, cue) in ice_easy.cues.iter().enumerate() {
        if cue.form_id == "si_ink_open" {
            let closer = ice_easy.cues[idx + 1..].iter().find(|c| {
                c.slot == cue.slot && (c.form_id == "si_ink_open" || c.form_id == "si_ink_close")
            });
            assert!(
                closer.is_some_and(|c| c.form_id == "si_ink_close" && c.total_damage > 1e-6),
                "Easy si_ink_open at #{idx} must close cleanly with positive damage"
            );
        }
    }
    assert!(
        ice_easy.cues.iter().all(|c| c.coverage_warning.is_none()),
        "Easy tier on cryst_si_last_rite must keep clean >= 1000ms slack coverage"
    );
    assert!(
        ice_easy.elapsed_dps >= ice_std.elapsed_dps * 0.85,
        "Easy DPS {} fell below 85% of Standard {}",
        ice_easy.elapsed_dps,
        ice_std.elapsed_dps
    );
}

#[test]
fn round2_burst_closure_p2_ordering_and_easy_periodicity() {
    // 1. Flagship `natural_typhoeus_super` (KeepWeapons & WeaponsAndEquips):
    //    - Easy synthesizes a strictly isomorphic periodic loop (`charge_repeat_count >= 2 && !has_tail_variation`).
    //    - PureSupport Arcane never prematurely closes `arcane_ult_p2` before `typhoeus:ultimate`.
    //    - BurstPayoff closes cleanly without trailing next-cycle charge filler.
    for scope in [GearScope::KeepWeapons, GearScope::WeaponsAndEquips] {
        let resp = combat::solve(&CombatSolveRequest {
            squad: vec![
                mk_op("typhoeus"),
                mk_op("kay"),
                mk_op("arcane"),
                mk_op("liino"),
            ],
            target: default_target(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: scope,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(resp.ok, "{scope:?}: {:?}", resp.error);
        let easy = &resp.tiers[0];
        assert!(
            easy.charge_repeat_count >= 2 && !easy.has_tail_variation,
            "natural_typhoeus_super ({scope:?}) Easy must synthesize an isomorphic periodic loop, got repeats={} var={} easy_dps={:.1} std_dps={:.1} roles={:?} cues={:?}",
            easy.charge_repeat_count,
            easy.has_tail_variation,
            easy.elapsed_dps,
            resp.tiers[1].elapsed_dps,
            easy.resolved_roles
                .iter()
                .map(|r| (r.slot, r.resolved, r.badge))
                .collect::<Vec<_>>(),
            easy.cues
                .iter()
                .map(|c| (
                    c.program_index,
                    c.slot,
                    c.action,
                    &c.form_id,
                    c.section,
                    c.loop_round
                ))
                .collect::<Vec<_>>()
        );
        for tier in &resp.tiers[..2] {
            let typh_ult = tier
                .cues
                .iter()
                .find(|c| c.slot == 0 && c.section == SectionKind::BurstPayoff && c.is_base_ult());
            let arc_p2 = tier.cues.iter().find(|c| {
                c.slot == 2 && c.section == SectionKind::BurstPayoff && c.is_derived_ult()
            });
            if let (Some(tu), Some(p2)) = (typh_ult, arc_p2) {
                assert!(
                    p2.program_index > tu.program_index,
                    "natural_typhoeus_super ({scope:?}) {:?} closed arcane_ult_p2 (#{}) before typhoeus:ultimate (#{}), roles={:?}, cues={:?}",
                    tier.tier,
                    p2.program_index,
                    tu.program_index,
                    tier.resolved_roles
                        .iter()
                        .map(|r| (r.slot, r.resolved, r.badge))
                        .collect::<Vec<_>>(),
                    tier.cues
                        .iter()
                        .map(|c| (
                            c.program_index,
                            c.slot,
                            c.action,
                            &c.form_id,
                            c.section,
                            c.press_combat_ms,
                            c.release_combat_ms
                        ))
                        .collect::<Vec<_>>()
                );
            }
            let last_non_switch = tier
                .cues
                .iter()
                .rev()
                .find(|c| c.action != InstructionActionKind::SwitchController)
                .unwrap();
            assert!(
                matches!(last_non_switch.action, InstructionActionKind::Ultimate),
                "natural_typhoeus_super ({scope:?}) {:?} left trailing next-cycle filler at end of BurstPayoff: {:?}",
                tier.tier,
                last_non_switch
            );
        }
    }

    // 2. `cryst_si_tangtang_carry`: never tack a back-to-back `[si_ink_open, si_ink_close]` pair
    //    onto the end of BurstPayoff after all Ultimates and ultimate follow-ups have finished.
    let si_tt = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("si"),
            mk_op("tangtang"),
            mk_op("arcane"),
            mk_op("liino"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(si_tt.ok, "{:?}", si_tt.error);
    for tier in &si_tt.tiers {
        let len = tier.cues.len();
        if len >= 2 {
            assert!(
                !(tier.cues[len - 2].form_id == "si_ink_open"
                    && tier.cues[len - 1].form_id == "si_ink_close"),
                "cryst_si_tangtang_carry {:?} left trailing [si_ink_open, si_ink_close] at end of BurstPayoff",
                tier.tier
            );
        }
    }

    // 3. Multi-stage `Standard` charge segmentation (`phys_mifu_argent_flow_crush` & `natural_arcane_main`)
    //    and isomorphic `Easy` synthesis (`natural_arcane_main` & `pulse_zhuang_fangyi_arclight`).
    let mifu_af = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("mifu"),
            mk_op("argent_flow"),
            mk_op("chen_qianyu"),
            mk_op("pogranichnik"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(mifu_af.ok, "{:?}", mifu_af.error);
    assert!(
        mifu_af.tiers[1].charge_repeat_count >= 2,
        "phys_mifu_argent_flow_crush Standard must segment charge rounds >= 2, got {}",
        mifu_af.tiers[1].charge_repeat_count
    );

    let arc_main = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("arcane"),
            mk_op("perlica"),
            mk_op("gilberta"),
            mk_op("liino"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(arc_main.ok, "{:?}", arc_main.error);
    assert!(
        arc_main.tiers[0].charge_repeat_count >= 2 && !arc_main.tiers[0].has_tail_variation,
        "natural_arcane_main Easy must synthesize an isomorphic periodic loop, got ctrl={} repeats={} var={} easy_dps={:.1} std_dps={:.1} cues={:?}",
        arc_main.tiers[0].main_control_operator_id,
        arc_main.tiers[0].charge_repeat_count,
        arc_main.tiers[0].has_tail_variation,
        arc_main.tiers[0].elapsed_dps,
        arc_main.tiers[1].elapsed_dps,
        arc_main.tiers[0]
            .cues
            .iter()
            .map(|c| (
                c.program_index,
                c.slot,
                c.action,
                &c.form_id,
                c.section,
                c.loop_round
            ))
            .collect::<Vec<_>>()
    );
    assert!(
        arc_main.tiers[1].charge_repeat_count >= 2,
        "natural_arcane_main Standard must segment charge rounds >= 2"
    );

    let zfy_arc = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("zhuang_fangyi"),
            mk_op("perlica"),
            mk_op("arclight"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(zfy_arc.ok, "{:?}", zfy_arc.error);
    assert!(
        zfy_arc.tiers[0].charge_repeat_count >= 2
            && !zfy_arc.tiers[0].has_tail_variation
            && zfy_arc.tiers[0].button_press_count <= zfy_arc.tiers[1].button_press_count,
        "pulse_zhuang_fangyi_arclight Easy must synthesize a compact isomorphic periodic loop: easy(rep={}, var={}, btn={}, dps={:.1}) vs std(rep={}, var={}, btn={}, dps={:.1}) cues={:?}",
        zfy_arc.tiers[0].charge_repeat_count,
        zfy_arc.tiers[0].has_tail_variation,
        zfy_arc.tiers[0].button_press_count,
        zfy_arc.tiers[0].elapsed_dps,
        zfy_arc.tiers[1].charge_repeat_count,
        zfy_arc.tiers[1].has_tail_variation,
        zfy_arc.tiers[1].button_press_count,
        zfy_arc.tiers[1].elapsed_dps,
        zfy_arc.tiers[0]
            .cues
            .iter()
            .map(|c| (
                c.program_index,
                c.slot,
                c.action,
                &c.form_id,
                c.section,
                c.loop_round
            ))
            .collect::<Vec<_>>(),
    );

    // 4. Periodic Easy loops on dual-core / long-buff electric & hybrid teams and clean Standard
    //    burst endings on freeze / honey teams.
    for (label, ops, scope) in [
        (
            "pulse_argent_flow_hyper_thunder",
            ["argent_flow", "perlica", "liino", "arcane"],
            GearScope::KeepWeapons,
        ),
        (
            "pulse_argent_flow_avywenna_dual",
            ["argent_flow", "avywenna", "arclight", "liino"],
            GearScope::KeepWeapons,
        ),
        (
            "pulse_avywenna_spear",
            ["avywenna", "arclight", "perlica", "antal"],
            GearScope::KeepWeapons,
        ),
        (
            "hybrid_rossi_dual_combo",
            ["rossi", "camille", "antal", "perlica"],
            GearScope::WeaponsAndEquips,
        ),
    ] {
        let solved = combat::solve(&CombatSolveRequest {
            squad: ops.into_iter().map(mk_op).collect(),
            target: default_target(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: scope,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(solved.ok, "{label}: {:?}", solved.error);
        let easy = &solved.tiers[0];
        let std = &solved.tiers[1];
        assert!(
            !easy.has_tail_variation
                && (easy.charge_repeat_count >= 2
                    || easy.button_press_count <= std.button_press_count),
            "{label} ({scope:?}) Easy must synthesize a clean non-varying loop, got easy=(dps={:.1} repeats={} var={} btn={} elapsed={}ms) std=(dps={:.1} repeats={} var={} btn={} elapsed={}ms)",
            easy.elapsed_dps,
            easy.charge_repeat_count,
            easy.has_tail_variation,
            easy.button_press_count,
            easy.elapsed_ms,
            std.elapsed_dps,
            std.charge_repeat_count,
            std.has_tail_variation,
            std.button_press_count,
            std.elapsed_ms,
        );
    }

    let yvonne_freeze = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("yvonne"),
            mk_op("tangtang"),
            mk_op("xaihi"),
            mk_op("arcane"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(yvonne_freeze.ok, "{:?}", yvonne_freeze.error);
    assert_eq!(
        yvonne_freeze.tiers[1]
            .cues
            .last()
            .map(|c| (c.action, c.form_id.as_str())),
        Some((InstructionActionKind::Ultimate, "ult_p2")),
        "cryst_yvonne_freeze Standard must close cleanly on arcane_ult_p2 without trailing yvonne:battle",
    );

    let kay_honey = combat::solve(&CombatSolveRequest {
        squad: vec![
            mk_op("kay"),
            mk_op("gilberta"),
            mk_op("fluorite"),
            mk_op("liino"),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    });
    assert!(kay_honey.ok, "{:?}", kay_honey.error);
    assert_ne!(
        kay_honey.tiers[1].cues.last().map(|c| c.action),
        Some(InstructionActionKind::Battle),
        "natural_kay_carry_honey Standard must not end on trailing gilberta:battle filler",
    );
}

#[test]
fn pinned_tangtang_multi_target_si_tangtang_arcane_liino_closes_arcane_ult_p2_and_links_parents() {
    let mut two_targets = default_target();
    two_targets.target_count = 2;

    for scope in [GearScope::KeepWeapons, GearScope::WeaponsAndEquips] {
        let solved = combat::solve(&CombatSolveRequest {
            squad: vec![
                mk_op("si"),
                mk_op("tangtang"),
                mk_op("arcane"),
                mk_op("liino"),
            ],
            target: two_targets.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: scope,
            pinned_main_control: Some("chr_0027_tangtang".to_string()),
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            auto_consumables: false,
            pinned_program: None,
            derived_policies: Vec::new(),
        });
        assert!(solved.ok, "{scope:?}: {:?}", solved.error);

        for tier in &solved.tiers {
            assert!(tier.feasible, "{scope:?} {:?} must be feasible", tier.tier);
            assert!(tier.program.iter().all(|inst| {
                inst.action != InstructionActionKind::Hold
                    && (inst.cue != CueConditionKind::AfterFinalStrike || inst.is_derived_ult())
            }));
            let arcane_ults: Vec<usize> = tier
                .cues
                .iter()
                .filter(|c| {
                    c.operator_id == "chr_0032_lizhiyan"
                        && c.blocked_reason.is_none()
                        && c.is_base_ult()
                })
                .map(|c| c.program_index)
                .collect();
            let arcane_p2s: Vec<&CueInstructionReport> = tier
                .cues
                .iter()
                .filter(|c| {
                    c.operator_id == "chr_0032_lizhiyan"
                        && c.blocked_reason.is_none()
                        && c.is_derived_ult()
                })
                .collect();
            assert_eq!(
                arcane_p2s.len(),
                arcane_ults.len(),
                "{scope:?} {:?} must close every Arcane Ultimate with ultimate follow-up (ults={arcane_ults:?}, cues={:?})",
                tier.tier,
                tier.cues
                    .iter()
                    .map(|c| format!(
                        "#{} s{}:{:?}({})",
                        c.program_index + 1,
                        c.slot,
                        c.action,
                        c.form_id
                    ))
                    .collect::<Vec<_>>(),
            );
            for p2 in &arcane_p2s {
                assert!(
                    p2.coverage_warning.is_none(),
                    "{scope:?} {:?} arcane_ult_p2 must have clean buff coverage, got {:?}",
                    tier.tier,
                    p2.coverage_warning,
                );
                let Some(CueLinkageKind::DerivedFollowUp {
                    parent_program_index: Some(parent_idx),
                    ..
                }) = p2.linkage.as_ref()
                else {
                    panic!(
                        "{scope:?} {:?} arcane_ult_p2 missing DerivedFollowUp parent",
                        tier.tier
                    );
                };
                assert_eq!(
                    tier.cues[*parent_idx].action,
                    InstructionActionKind::Ultimate,
                    "{scope:?} {:?} arcane_ult_p2 parent must be Arcane Ultimate, got {:?}",
                    tier.tier,
                    tier.cues[*parent_idx],
                );
            }
            for close_cue in tier.cues.iter().filter(|c| c.form_id == "si_ink_close") {
                let Some(CueLinkageKind::DerivedFollowUp {
                    parent_program_index: Some(parent_idx),
                    ..
                }) = close_cue.linkage.as_ref()
                else {
                    panic!("si_ink_close missing DerivedFollowUp parent");
                };
                assert_eq!(
                    tier.cues[*parent_idx].form_id, "si_ink_open",
                    "si_ink_close parent must be si_ink_open even when si:combo intervenes",
                );
            }
        }
        assert!(
            solved.tiers[1].elapsed_dps > 82_000.0,
            "{scope:?} Standard DPS with a playable second Ultimate, got {}",
            solved.tiers[1].elapsed_dps,
        );
        assert!(
            solved.tiers[0].elapsed_dps <= solved.tiers[1].elapsed_dps + 1e-6
                && solved.tiers[1].elapsed_dps <= solved.tiers[2].elapsed_dps + 1e-6,
            "{scope:?} tiers must be monotonically ordered: Easy={:.0} Standard={:.0} Limit={:.0}",
            solved.tiers[0].elapsed_dps,
            solved.tiers[1].elapsed_dps,
            solved.tiers[2].elapsed_dps,
        );
    }
}
