use std::time::Instant;

use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::CATALOG;
use endfield_combat_solver::operators::OperatorId;
use endfield_combat_solver::solve_combat_json;

fn default_equips() -> [String; 4] {
    let cat = &*CATALOG;
    [
        cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
    ]
}

fn default_target() -> TargetInput {
    let cat = &*CATALOG;
    TargetInput {
        enemy_id: cat.raw.enemies[0].id.clone(),
        level: 90,
        def: 100.0,
        poise: 300.0,
        res: ElemResMap::default(),
        target_count: 1,
        conditions: Default::default(),
    }
}

fn mk_op(key: &str) -> SlotLoadoutInput {
    if key.is_empty() {
        return SlotLoadoutInput {
            operator_id: String::new(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: String::new(),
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
        };
    }
    let cat = &*CATALOG;
    let op = cat
        .resolve_operator(key)
        .unwrap_or_else(|| panic!("unknown operator key: {key}"));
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

fn mk_op_with_weapon_and_role(
    key: &str,
    wpn_override: Option<&str>,
    role: RoleIntent,
) -> SlotLoadoutInput {
    let cat = &*CATALOG;
    let op = cat
        .resolve_operator(key)
        .unwrap_or_else(|| panic!("unknown operator key: {key}"));
    SlotLoadoutInput {
        operator_id: op.id.clone(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12, 12, 12, 12],
        weapon_id: wpn_override
            .map(String::from)
            .unwrap_or_else(|| op.default_weapon_id.clone()),
        weapon_level: 90,
        weapon_ranks: [9, 9, 4],
        weapon_pool: None,
        equip_ids: default_equips(),
        equip_forge: 3,
        role_intent: role,
        weapon_locked: wpn_override.is_some(),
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

#[test]
fn test_all_catalog_operators_registered_and_compile() {
    let cat = &*CATALOG;
    assert!(!cat.raw.operators.is_empty());
    assert_eq!(
        OperatorId::ALL.len(),
        cat.raw.operators.len(),
        "Every catalog operator must have a dedicated Rust module"
    );
    for (name, op) in &cat.raw.operators {
        let resolved = OperatorId::from_id_or_alias(&op.id)
            .unwrap_or_else(|| panic!("Missing Rust module for {} ({})", name, op.id));
        assert_eq!(resolved.as_char_id(), op.id);
        let slot = mk_op(&op.id);
        let resp = combat::compute_panels(&ComputePanelsRequest { squad: vec![slot] });
        assert!(resp.ok, "Panel computation failed for {name}");
        let panel = resp.panels[0].as_ref().expect("panel present");
        assert!(panel.panel_atk > 500.0, "Unexpected panel_atk for {name}");
    }
}

#[test]
fn test_ice_team_three_tiers_single_combo_and_multi_slash_coverage() {
    let squad = vec![
        mk_op("last_rite"),
        mk_op("si"),
        mk_op("tangtang"),
        mk_op("arcane"),
    ];
    let target = default_target();

    let solve_req = CombatSolveRequest {
        squad: squad.clone(),
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 45.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    };
    let raw_json = solve_combat_json(&serde_json::to_string(&solve_req).unwrap());
    let resp: CombatSolveResponse = serde_json::from_str(&raw_json).unwrap();
    assert!(resp.ok, "solve failed: {:?}", resp.error);
    assert_eq!(resp.tiers.len(), 3);

    let std_tier = &resp.tiers[1];
    assert_eq!(std_tier.tier, TierKey::Standard);
    assert!(
        std_tier.feasible,
        "Standard tier must be feasible: {:?} | charge={:?} | cues={:?}",
        std_tier.infeasible_reason,
        std_tier.charge_by_slot,
        std_tier
            .cues
            .iter()
            .map(|c| (&c.operator_id, &c.action_key, &c.blocked_reason))
            .collect::<Vec<_>>()
    );
    assert!(
        std_tier.elapsed_ms > std_tier.combat_ms + 2_000,
        "Dual clock must account for ultimate cutscene stops (elapsed={}, combat={})",
        std_tier.elapsed_ms,
        std_tier.combat_ms
    );
    assert!(
        std_tier.total_damage > 1_800_000.0,
        "Ice team 0+1 sustained cycle damage too low: {}",
        std_tier.total_damage
    );
    assert!(
        std_tier.charge_repeat_count <= 4,
        "Ice team 0+1 cycle should complete within <=4 charge rounds, got {}",
        std_tier.charge_repeat_count
    );
    assert!(
        resp.tiers[2].elapsed_dps + 1.0 >= resp.tiers[1].elapsed_dps
            && resp.tiers[1].elapsed_dps + 1.0 >= resp.tiers[0].elapsed_dps,
        "Expected Limit >= Standard >= Easy DPS, got Easy={}, Std={}, Limit={}",
        resp.tiers[0].elapsed_dps,
        resp.tiers[1].elapsed_dps,
        resp.tiers[2].elapsed_dps
    );
    assert!(
        !std_tier.multi_lane.controller_chains.is_empty(),
        "Controller bottom-lane normal attack chain must run continuously"
    );
    assert!(
        std_tier.cues.iter().all(|c| c.blocked_reason.is_none()),
        "Synthesized rotation must have 0 blocked cues"
    );

    // Verify structured protocol fields: elem_hint and BuffScope
    assert!(
        std_tier
            .cues
            .iter()
            .any(|c| c.elem_hint == Some(Elem::Cryst)),
        "Ice team cues must emit structured elem_hint=Cryst"
    );
    assert!(
        std_tier
            .multi_lane
            .buff_spans
            .iter()
            .any(|b| b.category == BuffCategory::Vuln && b.scope == BuffScope::Enemy)
            && std_tier
                .multi_lane
                .buff_spans
                .iter()
                .any(|b| b.category == BuffCategory::Amp && b.scope == BuffScope::Team),
        "BuffCoverageSpan must accurately tag Enemy vuln and Team amp scopes"
    );

    // Check all 3 distinct slashes of Last Rite Ult exist and have 0 missed coverages!
    let last_rite_slashes: Vec<&HitTickReport> = std_tier
        .multi_lane
        .hits
        .iter()
        .filter(|h| {
            h.operator_id == OperatorId::LastRite.as_char_id()
                && h.hit_key.starts_with("last_rite_ult_slash_")
        })
        .collect();
    assert_eq!(
        last_rite_slashes.len(),
        3,
        "Last Rite Ult must emit 3 distinct post-cutscene slash impacts"
    );
    assert!(
        last_rite_slashes[2].combat_ms > last_rite_slashes[0].combat_ms + 1_200,
        "Slash 3 must occur >1.2s after Slash 1"
    );
    for sl in &last_rite_slashes {
        assert!(
            sl.missed_coverages.is_empty(),
            "Slash {} dropped coverage: {:?}",
            sl.hit_key,
            sl.missed_coverages
        );
    }

    // Verify strict single-instance combo consumption:
    // Manual sequence trying to cast 祀 成竹在胸 TWICE off a SINGLE 噬冬 Cryo consume after 谁都不许扫兴 -20s CD MUST block the 2nd 成竹在胸!
    let fake_double_prog = vec![
        ProgramInstruction {
            slot: 2,
            operator_id: OperatorId::Tangtang.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("battle".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::Opener,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("battle".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::Opener,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 2,
            operator_id: OperatorId::Tangtang.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("battle".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::Opener,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::LastRite.as_char_id().into(),
            action: InstructionActionKind::Combo,
            form_id: Some("combo".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Combo,
            form_id: Some("combo".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Combo,
            form_id: Some("combo".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
    ];
    let mut fake_squad = squad.clone();
    // Put Si in slot 0 so her Ult reduces her own CD by -20s to test prompt exhaustion directly!
    fake_squad.swap(0, 1);
    let replay = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: fake_squad,
        target: target.clone(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: OperatorId::LastRite.as_char_id().into(),
        pinned_combo_priority: None,
        program: fake_double_prog,
        benchmark_program: None,
    });
    let r_rep = replay.report.unwrap();
    assert!(
        r_rep.cues[4].blocked_reason.is_none(),
        "1st 成竹在胸 after 噬冬 should succeed: {:?}",
        r_rep.cues[4].blocked_reason
    );
    assert!(
        r_rep.cues[6].blocked_reason.is_some(),
        "2nd 成竹在胸 without a new Cryo/Fire consume MUST be blocked even after CD reset!"
    );

    // Theorycraft tables check
    let tbl = combat::compute_tables(&CombatTablesRequest {
        squad,
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: std_tier.main_control_operator_id.clone(),
        focus_slot: 0,
        program: std_tier.program.clone(),
    });
    assert!(tbl.ok);
    assert!(!tbl.charge_rows.is_empty());
    assert!(!tbl.weapon_rows.is_empty());
    assert!(!tbl.suit_rows.is_empty());
    assert_eq!(tbl.potential_rows.len(), 7);
}

#[test]
fn test_multi_archetype_offmeta_and_physical_teams() {
    let cat = &*CATALOG;
    let target = default_target();

    // 1. Fire + Off-meta J.E.T. 小刻 (`wpn_lance_0011`) + PureSupport 狼卫 (must NOT steal Fire stacks!)
    let jet_wpn_id = cat
        .raw
        .weapons
        .values()
        .find(|w| w.skills.last().is_some_and(|s| s.id == "sk_wpn_lance_0011"))
        .map(|w| w.id.as_str())
        .unwrap();
    let fire_squad = vec![
        mk_op_with_weapon_and_role("laevatain", None, RoleIntent::PrimaryCore),
        mk_op_with_weapon_and_role("kay", Some(jet_wpn_id), RoleIntent::Auto),
        mk_op_with_weapon_and_role("wulfgard", None, RoleIntent::PureSupport),
        mk_op_with_weapon_and_role("ardelia", None, RoleIntent::PureSupport),
    ];
    let fire_resp = combat::solve(&CombatSolveRequest {
        squad: fire_squad,
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(fire_resp.ok);
    let fire_std = &fire_resp.tiers[1];
    assert!(
        fire_std.feasible,
        "Fire tier must be feasible: {:?} | charge={:?} | cues={:?}",
        fire_std.infeasible_reason,
        fire_std.charge_by_slot,
        fire_std
            .cues
            .iter()
            .map(|c| (&c.operator_id, &c.action_key, &c.blocked_reason))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        fire_std.resolved_roles[1].resolved,
        ResolvedRole::SubCore,
        "Locked J.E.T. on 小刻 must auto-resolve to SubCore"
    );
    for tier in &fire_resp.tiers {
        assert_eq!(tier.resolved_roles[2].resolved, ResolvedRole::PureSupport);
        assert!(
            tier.cues
                .iter()
                .all(|c| !(c.operator_id == OperatorId::Wulfgard.as_char_id()
                    && c.form_id == "battle_consume")),
            "{:?} support consumed a team reaction",
            tier.tier
        );
    }

    // 2. Physical Team (`管理员 / 黎风 / 骏卫 / 陈千语`)
    let phys_squad = vec![
        mk_op_with_weapon_and_role("endministrator", None, RoleIntent::Auto),
        mk_op_with_weapon_and_role("lifeng", None, RoleIntent::Auto),
        mk_op_with_weapon_and_role("pogranichnik", None, RoleIntent::Auto),
        mk_op_with_weapon_and_role("chen_qianyu", None, RoleIntent::Auto),
    ];
    let phys_resp = combat::solve(&CombatSolveRequest {
        squad: phys_squad,
        target,
        scenario: ScenarioMode::Timed,
        timed_seconds: 35.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(phys_resp.ok);
    assert!(phys_resp.tiers[1].combat_ms <= 35_050);
    assert!(phys_resp.tiers[1].total_damage > 500_000.0);
}

#[test]
fn test_sparse_squad_derived_policies_strict_forms_audit_and_non_stacking_gear() {
    let cat = &*CATALOG;
    let default_eqs = default_equips();
    let target = default_target();

    // 1. Sparse 3-operator squad with empty slot 02 (`[祀, "", 别礼, 汤汤]`): must not panic and must preserve slots 0, 2, 3!
    let sparse_squad = vec![
        mk_op("si"),
        mk_op(""),
        mk_op("last_rite"),
        mk_op("tangtang"),
    ];
    let sparse_res = combat::solve(&CombatSolveRequest {
        squad: sparse_squad,
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: Some(OperatorId::LastRite.as_char_id().to_string()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(sparse_res.ok, "sparse solve failed: {:?}", sparse_res.error);
    let sp_std = &sparse_res.tiers[1];
    assert_eq!(
        sp_std.main_control_slot, 2,
        "Pinned 别礼 in formation slot 03 must report main_control_slot == 2"
    );
    for span in &sp_std.multi_lane.actor_spans {
        assert_ne!(
            span.slot, 1,
            "Empty formation slot 1 must have no actor spans"
        );
    }
    for inst in &sp_std.program {
        assert_ne!(
            inst.slot, 1,
            "Empty formation slot 1 must have no program instructions"
        );
    }

    // 2. Derived action policies (`liino_toggle`, `kay_pickup`, `camille_hunt`, `mimino_unit_detonate`) genuinely toggle!
    let nat_squad = vec![
        mk_op("typhoeus"),
        mk_op("kay"),
        mk_op("arcane"),
        mk_op("liino"),
    ];
    let mut nat_req = CombatSolveRequest {
        squad: nat_squad,
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: vec![
            DerivedPolicyEntry {
                key: "liino_toggle".into(),
                mode: DerivedMovePolicyMode::Prefer,
            },
            DerivedPolicyEntry {
                key: "kay_pickup".into(),
                mode: DerivedMovePolicyMode::Prefer,
            },
        ],
        auto_consumables: false,
        pinned_program: None,
    };
    // With free controller selection, canceling the stance can cost a
    // delayed aerial hit its team ATK buff. Prefer must allow a clean route.
    let free = combat::solve(&nat_req);
    assert!(free.ok && free.tiers[1].feasible);
    assert!(
        free.tiers[1]
            .cues
            .iter()
            .any(|c| c.action == InstructionActionKind::Pickup)
    );
    assert!(
        free.tiers[1]
            .issues
            .iter()
            .all(|i| i.code != AuditIssueCode::BuffCoverageDropped)
    );

    // Keep the same controller for both policies so the two preferred
    // actions can be exercised together without sacrificing coverage.
    nat_req.pinned_main_control = Some("kay".into());
    let nat_prefer = combat::solve(&nat_req);
    assert!(nat_prefer.ok);
    let nat_std = &nat_prefer.tiers[1];
    assert!(
        nat_std.cues.iter().any(|c| c.form_id == "liino_cancel"),
        "Prefer liino_toggle must weave liino_cancel"
    );
    assert!(
        nat_std
            .cues
            .iter()
            .any(|c| c.action == InstructionActionKind::Pickup),
        "Prefer kay_pickup must weave Pickup"
    );

    for policy in &mut nat_req.derived_policies {
        policy.mode = DerivedMovePolicyMode::Forbid;
    }
    let nat_forbid = combat::solve(&nat_req);
    assert!(nat_forbid.ok);
    for t in &nat_forbid.tiers {
        assert!(
            t.cues
                .iter()
                .all(|c| c.form_id != "liino_cancel" && c.action != InstructionActionKind::Pickup),
            "Forbid must eliminate liino_cancel and Pickup across all tiers"
        );
    }

    let fire_cam_squad = vec![
        mk_op("laevatain"),
        mk_op("si"),
        mk_op("camille"),
        mk_op("arcane"),
    ];
    let fire_cam = combat::solve(&CombatSolveRequest {
        squad: fire_cam_squad,
        target: target.clone(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: vec![DerivedPolicyEntry {
            key: "camille_hunt".into(),
            mode: DerivedMovePolicyMode::Prefer,
        }],
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(
        fire_cam.tiers[1]
            .cues
            .iter()
            .any(|c| c.form_id == "camille_hunt"),
        "camille_hunt must be synthesized after 卡缪 Ultimate"
    );

    let mim_squad = vec![
        mk_op("mifu"),
        mk_op("mimino"),
        mk_op("pogranichnik"),
        mk_op("endministrator"),
    ];
    let mim_res = combat::solve(&CombatSolveRequest {
        squad: mim_squad,
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: vec![DerivedPolicyEntry {
            key: "mimino_unit_detonate".into(),
            mode: DerivedMovePolicyMode::Prefer,
        }],
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(
        mim_res.tiers[1]
            .cues
            .iter()
            .any(|c| c.form_id == "mimino_cancel"),
        "Prefer mimino_unit_detonate must weave mimino_cancel"
    );

    // 3. Explicit manual derived forms without prerequisite state MUST block (never fall back to 100-SP base battle!)
    //    AND expired-before-press buffs/pools MUST flag coverage_warning & slack_ms == 0!
    let ice_squad = vec![
        mk_op("last_rite"),
        mk_op("si"),
        mk_op("tangtang"),
        mk_op("arcane"),
    ];
    let manual_prog = vec![
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("si_ink_open".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::Opener,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("battle".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Si.as_char_id().into(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::LastRite.as_char_id().into(),
            action: InstructionActionKind::Hold,
            form_id: None,
            cue: CueConditionKind::Immediate,
            cue_value: 0,
            hold_kind: Some(HoldKind::PoolSettle),
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::LastRite.as_char_id().into(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
    ];
    let manual_rep = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: ice_squad.clone(),
        target: target.clone(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::LastRite.as_char_id().into(),
        pinned_combo_priority: None,
        program: manual_prog,
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(
        matches!(
            manual_rep.cues[0].blocked_reason,
            Some(MoveBlockReason::NeedsDamagePool)
        ),
        "ink_open without pool must block instead of falling back to base battle: {:?}",
        manual_rep.cues[0]
    );
    assert!(
        manual_rep.cues[4].coverage_warning.is_some() && manual_rep.cues[4].slack_ms == Some(0),
        "Expired pool & amp before Last Rite Ult MUST trigger coverage_warning & slack_ms == 0: {:?}",
        manual_rep.cues[4].coverage_warning
    );

    // Verify cinematic shift on active BuffCoverageSpan (`end_elapsed_ms - start_elapsed_ms > end_combat_ms - start_combat_ms`)
    let pool_span = manual_rep
        .multi_lane
        .buff_spans
        .iter()
        .find(|b| b.category == BuffCategory::Pool)
        .expect("pool span recorded");
    assert!(
        (pool_span.end_elapsed_ms - pool_span.start_elapsed_ms)
            >= (pool_span.end_combat_ms - pool_span.start_combat_ms) + 1_300,
        "Active pool span must shift end_elapsed_ms across 祀 Ultimate cutscene: {:?}",
        pool_span
    );

    // 4. Short 6.0s Timed Challenge must respect 6.0s horizon instead of clamping to 10.0s!
    let short_timed = combat::solve(&CombatSolveRequest {
        squad: ice_squad,
        target: target.clone(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 6.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    assert!(short_timed.ok);
    assert!(
        short_timed.tiers[1].combat_ms <= 6_050,
        "6.0s Timed challenge must stop at ~6000ms combat clock, got {}",
        short_timed.tiers[1].combat_ms
    );

    // 5. Same-suit team aura (`suit_atb01` 拓荒) worn by 2 supports must NOT double-stack!
    let tuohuang_eqs: Vec<String> = [0usize, 1, 2]
        .into_iter()
        .map(|part| {
            cat.equips_by_part[part]
                .iter()
                .map(|&i| &cat.raw.t4_equips[i])
                .find(|e| e.suit_id == "suit_atb01")
                .unwrap()
                .id
                .clone()
        })
        .collect();
    let th4 = [
        tuohuang_eqs[0].clone(),
        tuohuang_eqs[1].clone(),
        tuohuang_eqs[2].clone(),
        default_eqs[3].clone(),
    ];
    let mut s1 = vec![mk_op("laevatain"), mk_op("camille"), mk_op("kay")];
    s1[1].equip_ids = th4.clone();
    let mut s2 = s1.clone();
    s2[2].equip_ids = th4;
    let p_th = vec![
        ProgramInstruction {
            slot: 1,
            operator_id: OperatorId::Camille.as_char_id().into(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 2,
            operator_id: OperatorId::Kay.as_char_id().into(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::Laevatain.as_char_id().into(),
            action: InstructionActionKind::Battle,
            form_id: Some("battle".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
    ];
    let rep1 = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: s1,
        target: target.clone(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: OperatorId::Laevatain.as_char_id().into(),
        pinned_combo_priority: None,
        program: p_th.clone(),
        benchmark_program: None,
    })
    .report
    .unwrap();
    let rep2 = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: s2,
        target,
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: OperatorId::Laevatain.as_char_id().into(),
        pinned_combo_priority: None,
        program: p_th,
        benchmark_program: None,
    })
    .report
    .unwrap();
    let bd1 = rep1.cues[2].primary_breakdown.as_ref().unwrap();
    let bd2 = rep2.cues[2].primary_breakdown.as_ref().unwrap();
    assert!(
        (bd1.dmg_bonus_mult - bd2.dmg_bonus_mult).abs() < 1e-6,
        "Two wearers of 拓荒 must NOT double-stack team dmg bonus on 莱万汀 ({} vs {})",
        bd1.dmg_bonus_mult,
        bd2.dmg_bonus_mult
    );
}

#[test]
fn test_rayon_solve_deterministic_across_repeated_runs() {
    let target = default_target();

    let cases = [
        (
            "祀汤诀梨(KeepWeapons)",
            vec![
                mk_op("si"),
                mk_op("tangtang"),
                mk_op("arcane"),
                mk_op("liino"),
            ],
            GearScope::KeepWeapons,
        ),
        (
            "庄佩诀梨(WeaponsAndEquips)",
            vec![
                mk_op("zhuang_fangyi"),
                mk_op("perlica"),
                mk_op("arcane"),
                mk_op("liino"),
            ],
            GearScope::WeaponsAndEquips,
        ),
    ];

    for (label, squad, gear_scope) in cases {
        let req = CombatSolveRequest {
            squad,
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let t0 = Instant::now();
        let first = combat::solve(&req);
        let first_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(first.ok, "solve failed on {label}: {:?}", first.error);
        assert!(first.search_complete, "search_complete false on {label}");
        assert!(first.sims_evaluated > 0, "sims_evaluated == 0 on {label}");
        assert_eq!(first.tiers.len(), 3, "expected 3 tiers on {label}");
        for tier in &first.tiers {
            assert!(
                tier.elapsed_dps > 0.0 && !tier.program.is_empty(),
                "invalid tier {:?} on {label}",
                tier.tier
            );
        }
        let first_json = serde_json::to_string(&first).unwrap();

        for run_idx in 1..=2 {
            let repeat = combat::solve(&req);
            let repeat_json = serde_json::to_string(&repeat).unwrap();
            assert_eq!(
                first_json, repeat_json,
                "Rayon parallel solve differed on {label} (run #{run_idx})"
            );
        }
        println!(
            "[RAYON DETERMINISM {label}] elapsed={first_ms:.1}ms | sims={}",
            first.sims_evaluated
        );
    }
}
