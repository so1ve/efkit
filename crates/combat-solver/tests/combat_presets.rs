use std::collections::{BTreeMap, BTreeSet};

use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;
use endfield_combat_solver::operators::OperatorId;
use serde::Serialize;

#[path = "common/presets.rs"]
mod presets;
use presets::{build_preset_req, cat, default_target, mk_slot, preset_by_id, presets};

fn empty_slot() -> SlotLoadoutInput {
    SlotLoadoutInput {
        operator_id: String::new(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12, 12, 12, 12],
        weapon_id: String::new(),
        weapon_level: 90,
        weapon_ranks: [9, 9, 4],
        weapon_pool: None,
        equip_ids: [String::new(), String::new(), String::new(), String::new()],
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

fn op_slug_from_id(char_id: &str) -> &str {
    OperatorId::from_id_or_alias(char_id)
        .map(|op| op.as_slug())
        .unwrap_or(char_id)
}

fn format_skill_slot(slot: SkillSlotKey) -> &'static str {
    match slot {
        SkillSlotKey::Attack => "attack",
        SkillSlotKey::Battle => "battle",
        SkillSlotKey::Combo => "combo",
        SkillSlotKey::Ultimate => "ultimate",
    }
}

fn format_role_badge(badge: RoleBadgeKey) -> &'static str {
    match badge {
        RoleBadgeKey::JetSubCore => "jet_sub_core",
        RoleBadgeKey::ArcaneWisd => "arcane_wisd",
        RoleBadgeKey::ArcaneWill => "arcane_will",
    }
}

fn format_mastery_groups(groups: &[Vec<SkillSlotKey>]) -> String {
    if groups.is_empty() {
        return "none".to_string();
    }
    groups
        .iter()
        .map(|g| {
            g.iter()
                .map(|&sk| format_skill_slot(sk))
                .collect::<Vec<_>>()
                .join(" = ")
        })
        .collect::<Vec<_>>()
        .join(" > ")
}

fn apply_gear_choices(
    base: &[SlotLoadoutInput],
    choices: &[SlotGearChoice],
) -> Vec<SlotLoadoutInput> {
    let mut out = base.to_vec();
    for ch in choices {
        let idx = ch.slot as usize;
        if idx < out.len() {
            out[idx].weapon_id = ch.weapon_id.clone();
            out[idx].equip_ids = ch.equip_ids.clone();
        }
    }
    out
}

fn assert_preset_solve_clean<'a>(
    base_squad: &[SlotLoadoutInput],
    resp: &'a CombatSolveResponse,
    label: &str,
) -> (
    &'a TierSolutionReport,
    &'a TierSolutionReport,
    &'a TierSolutionReport,
) {
    assert!(resp.ok, "{label} solve failed: {:?}", resp.error);
    let easy = resp.tiers.iter().find(|t| t.tier == TierKey::Easy).unwrap();
    let std = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    let lim = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Limit)
        .unwrap();
    assert!(
        easy.feasible && std.feasible && lim.feasible,
        "{label} infeasible tier"
    );
    assert!(
        lim.elapsed_dps >= std.elapsed_dps && std.elapsed_dps >= easy.elapsed_dps,
        "{label} non-monotonic DPS: easy={}, std={}, lim={}",
        easy.elapsed_dps,
        std.elapsed_dps,
        lim.elapsed_dps
    );
    let easy_is_periodic = easy.charge_repeat_count >= 2 && !easy.has_tail_variation;
    let easy_floor = if easy_is_periodic { 0.72 } else { 0.85 };
    assert!(
        easy.elapsed_dps + 1.0 >= std.elapsed_dps * easy_floor,
        "{label} Easy tier (periodic={easy_is_periodic}) lost >{:.0}% DPS vs Standard: easy={}, std={}",
        (1.0 - easy_floor) * 100.0,
        easy.elapsed_dps,
        std.elapsed_dps
    );
    for tier_rep in [easy, std, lim] {
        if let Some(slot) = base_squad
            .iter()
            .position(|s| op_slug_from_id(&s.operator_id) == "arcane")
            && let Some(last_ult) = tier_rep.cues.iter().rfind(|cue| {
                cue.slot as usize == slot && cue.action == InstructionActionKind::Ultimate
            })
        {
            assert_eq!(
                last_ult.form_id.as_str(),
                "ult_p2",
                "{label} {:?} must complete Arcane's Ultimate",
                tier_rep.tier,
            );
        }
        let hits = &tier_rep.multi_lane.hits;
        let traced: f64 = hits.iter().map(|h| h.damage).sum();
        assert!(
            (traced - tier_rep.total_damage).abs() < 1e-5,
            "{label} {:?} hit damage differs from total",
            tier_rep.tier
        );
        let active_warns: Vec<&AuditIssueReport> = tier_rep
            .issues
            .iter()
            .filter(|iss| matches!(iss.severity, AuditSeverity::Warn | AuditSeverity::Error))
            .collect();
        assert!(
            active_warns.is_empty(),
            "{label} [{:?}] emitted audit warn/error: {active_warns:?}",
            tier_rep.tier
        );
        let mut sorted_combo_slots = tier_rep.combo_priority_slots.clone();
        sorted_combo_slots.sort_unstable();
        let expected_slots: Vec<u8> = (0..base_squad.len() as u8).collect();
        assert_eq!(
            sorted_combo_slots, expected_slots,
            "{label} [{:?}] invalid combo_priority_slots: {:?}",
            tier_rep.tier, tier_rep.combo_priority_slots
        );
        for cue in &tier_rep.cues {
            assert!(
                cue.blocked_reason.is_none(),
                "{label} [{:?}] blocked cue: {}",
                tier_rep.tier,
                cue.action_key
            );
            assert!(
                cue.coverage_warning.is_none(),
                "{label} [{:?}] coverageWarning: {} ({:?})",
                tier_rep.tier,
                cue.action_key,
                cue.coverage_warning
            );
            assert!(
                cue.cue_hint_key.is_ascii(),
                "{label} [{:?}] cue_hint_key must be ASCII for {}: {:?}",
                tier_rep.tier,
                cue.action_key,
                cue.cue_hint_key
            );
        }
        let pans = combat::compute_panels(&ComputePanelsRequest {
            squad: apply_gear_choices(base_squad, &tier_rep.squad_loadout),
        });
        assert_eq!(tier_rep.squad_loadout.len(), base_squad.len(), "{label}");
        assert_eq!(tier_rep.mastery_by_slot.len(), base_squad.len(), "{label}");
        for (idx, input) in base_squad.iter().enumerate() {
            let gear = &tier_rep.squad_loadout[idx];
            assert_eq!(gear.slot as usize, idx, "{label}");
            assert_eq!(gear.operator_id, input.operator_id, "{label}");
            assert_eq!(
                cat().raw.weapons[&gear.weapon_id].weapon_type,
                cat().raw.operators[&input.operator_id].weapon_type,
                "{label}"
            );
            for (pos, id) in gear.equip_ids.iter().enumerate() {
                assert!(
                    cat().equips_by_part[pos.min(2)].contains(&cat().equip_idx_by_id[id]),
                    "{label} invalid equip {id}"
                );
            }
            let mastery = &tier_rep.mastery_by_slot[idx];
            assert_eq!(mastery.slot as usize, idx, "{label}");
            assert_eq!(mastery.operator_id, input.operator_id, "{label}");
            assert!(
                mastery.full_m3_team_gain_pct.is_finite() && mastery.full_m3_team_gain_pct >= 0.0,
                "{label}"
            );
            for skill in &mastery.skills {
                let group = mastery
                    .tier_groups
                    .iter()
                    .position(|g| g.contains(&skill.skill_slot));
                assert_eq!(
                    skill.rank as usize,
                    group.map_or(0, |g| (g + 1).min(3)),
                    "{label}"
                );
                assert_eq!(skill.tier == MasteryTier::Defer, group.is_none(), "{label}");
            }
            let p = pans.panels[idx].as_ref().expect("valid preset panel");
            assert_ne!(
                p.active_suit_id.as_deref(),
                Some("suit_generaltype"),
                "{label} [{:?}] operator {} fell back to beginner suit",
                tier_rep.tier,
                p.operator_id
            );
        }
    }
    (easy, std, lim)
}

fn assert_si_opens_every_round(tiers: &[TierSolutionReport], label: &str) {
    let si_id = OperatorId::Si.as_char_id();
    for tier in tiers {
        let c0 = &tier.cues[0];
        assert_eq!(
            c0.operator_id, si_id,
            "{label} [{:?}] #1 must be Si",
            tier.tier
        );
        assert_eq!(c0.action, InstructionActionKind::Battle);
        assert!(c0.form_id.is_empty() || c0.form_id == "battle");

        let charge_sec = tier
            .sections
            .iter()
            .find(|s| s.kind == SectionKind::ChargeLoop)
            .unwrap();
        for (r_idx, indices) in charge_sec.round_program_indices.iter().enumerate() {
            let round_cues: Vec<&CueInstructionReport> = indices
                .iter()
                .filter_map(|&p_idx| tier.cues.iter().find(|c| c.program_index == p_idx))
                .collect();
            let pos = round_cues.iter().position(|c| {
                c.operator_id == si_id
                    && c.action == InstructionActionKind::Battle
                    && (c.form_id.is_empty() || c.form_id == "battle")
            });
            if r_idx == 0 {
                assert_eq!(
                    pos,
                    Some(0),
                    "{label} [{:?}] round 0 must open Si pool",
                    tier.tier
                );
            } else if let Some(p) = pos {
                assert_eq!(
                    p, 0,
                    "{label} [{:?}] round {r_idx} Si pool must be at index 0",
                    tier.tier
                );
            }
        }
    }
}

fn solve_offmeta(
    label: &str,
    squad: Vec<SlotLoadoutInput>,
) -> (CombatSolveRequest, CombatSolveResponse) {
    let req = CombatSolveRequest {
        squad,
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    };
    let resp = combat::solve(&req);
    assert!(resp.ok, "{label} failed: {:?}", resp.error);
    for tr in &resp.tiers {
        assert!(
            tr.feasible,
            "{label} [{:?}] infeasible: {:?}",
            tr.tier, tr.infeasible_reason
        );
        let warns: Vec<&AuditIssueReport> = tr
            .issues
            .iter()
            .filter(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error))
            .collect();
        assert!(
            warns.is_empty(),
            "{label} [{:?}] audit warns: {warns:?}",
            tr.tier
        );
        for cue in &tr.cues {
            assert!(cue.blocked_reason.is_none());
            assert!(cue.coverage_warning.is_none());
            assert!(cue.cue_hint_key.is_ascii());
        }
    }
    (req, resp)
}

#[derive(Serialize)]
struct PresetTierBrief {
    main_control: String,
    cycle_kind: CycleSummaryKind,
    charge_repeats: u8,
    elapsed_sec: f64,
    elapsed_dps_k: f64,
    button_presses: u32,
}

#[derive(Serialize)]
struct PresetSnapshot {
    easy: PresetTierBrief,
    standard: PresetTierBrief,
    limit: PresetTierBrief,
    std_loadout: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    std_mastery: Vec<String>,
    std_steps: Vec<String>,
}

fn tier_brief(t: &TierSolutionReport) -> PresetTierBrief {
    PresetTierBrief {
        main_control: op_slug_from_id(&t.main_control_operator_id).to_string(),
        cycle_kind: t.cycle_kind,
        charge_repeats: t.charge_repeat_count,
        elapsed_sec: (t.elapsed_ms as f64 / 100.0).round() / 10.0,
        elapsed_dps_k: (t.elapsed_dps / 100.0).round() / 10.0,
        button_presses: t.button_press_count,
    }
}

fn build_preset_snapshot(
    base_squad: &[SlotLoadoutInput],
    resp: &CombatSolveResponse,
) -> PresetSnapshot {
    let easy = resp.tiers.iter().find(|t| t.tier == TierKey::Easy).unwrap();
    let std = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    let lim = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Limit)
        .unwrap();
    let pans = combat::compute_panels(&ComputePanelsRequest {
        squad: apply_gear_choices(base_squad, &std.squad_loadout),
    });
    let std_loadout: Vec<String> = std
        .squad_loadout
        .iter()
        .enumerate()
        .map(|(idx, g)| {
            let pan = pans.panels.get(idx).and_then(|p| p.as_ref());
            let suit = pan
                .and_then(|p| p.active_suit_id.as_deref())
                .unwrap_or("scatter");
            let stance = pan
                .and_then(|p| p.stance_badge)
                .map(|b| format!(" ({})", format_role_badge(b)))
                .unwrap_or_default();
            format!(
                "{}: {} / {suit}{stance}",
                op_slug_from_id(&g.operator_id),
                g.weapon_id
            )
        })
        .collect();
    let std_mastery: Vec<String> = std
        .mastery_by_slot
        .iter()
        .map(|m| {
            format!(
                "{}: {}",
                op_slug_from_id(&m.operator_id),
                format_mastery_groups(&m.tier_groups)
            )
        })
        .collect();
    let std_steps: Vec<String> = std
        .cues
        .iter()
        .map(|c| match c.press_number {
            Some(n) => format!("#{n} {} {}", op_slug_from_id(&c.operator_id), c.action_key),
            None => format!("[hold] {}", c.action_key),
        })
        .collect();
    PresetSnapshot {
        easy: tier_brief(easy),
        standard: tier_brief(std),
        limit: tier_brief(lim),
        std_loadout,
        std_mastery,
        std_steps,
    }
}

fn solve_non_featured_group(prefixes: &[&str]) -> BTreeMap<String, PresetSnapshot> {
    let mut snaps = BTreeMap::new();
    for preset in presets()
        .iter()
        .filter(|p| !p.featured && prefixes.iter().any(|pre| p.id.starts_with(pre)))
    {
        let req = build_preset_req(preset, GearScope::KeepWeapons);
        let resp = combat::solve(&req);
        let (_easy, std, _lim) = assert_preset_solve_clean(&req.squad, &resp, &preset.id);

        if preset.id == "pulse_zhuang_fangyi_arclight" {
            let charge = std
                .sections
                .iter()
                .find(|s| s.kind == SectionKind::ChargeLoop)
                .unwrap();
            assert!(
                charge
                    .round_program_indices
                    .iter()
                    .all(|round| round.len() >= 2)
            );
            let r1_cues: Vec<&CueInstructionReport> = charge.round_program_indices[0]
                .iter()
                .map(|&p_idx| std.cues.iter().find(|c| c.program_index == p_idx).unwrap())
                .collect();
            let zhuang_idx = r1_cues.iter().position(|c| {
                c.operator_id == OperatorId::ZhuangFangyi.as_char_id()
                    && c.action == InstructionActionKind::Battle
            });
            let arc_idx = r1_cues.iter().position(|c| {
                c.operator_id == OperatorId::Arclight.as_char_id()
                    && c.action == InstructionActionKind::Battle
            });
            assert!(zhuang_idx.is_some());
            assert!(arc_idx.is_none() || zhuang_idx.unwrap() < arc_idx.unwrap());
        }

        snaps.insert(preset.id.clone(), build_preset_snapshot(&req.squad, &resp));
    }
    snaps
}

// The five-Combo rotation is sensitive to the cooldown at skill level 9.
// Keep that matchup fixed when testing mastery independently of rotation search.
#[test]
fn last_rite_combo_mastery_on_a_tight_cooldown() {
    use InstructionActionKind::{Battle, Combo, Plunge, Ultimate};
    let mut req = build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    let equipment = [
        [
            "item_equip_t4_parts_wuling01_body_02",
            "item_equip_t4_suit_atk02_hand_03",
            "item_equip_t4_suit_atk02_edc_06",
            "item_equip_t4_suit_atk02_edc_06",
        ],
        [
            "item_equip_t4_suit_burst01_body_03",
            "item_equip_t4_suit_burst01_hand_01",
            "item_equip_t4_suit_burst01_edc_01",
            "item_equip_t4_suit_heal01_edc_03",
        ],
        [
            "item_equip_t4_suit_attri01_body_05",
            "item_equip_t4_suit_criti01_hand_01",
            "item_equip_t4_suit_attri01_edc_07",
            "item_equip_t4_suit_attri01_edc_07",
        ],
        [
            "item_equip_t4_suit_usp02_body_01",
            "item_equip_t4_suit_crush_fracture_hand_01",
            "item_equip_t4_suit_usp02_edc_04",
            "item_equip_t4_suit_usp02_edc_04",
        ],
    ];
    for (slot, items) in req.squad.iter_mut().zip(equipment) {
        slot.equip_ids = items.map(str::to_owned);
    }
    let charge = [
        (0, Battle),
        (3, Combo),
        (2, Combo),
        (2, Battle),
        (1, Combo),
        (0, Combo),
        (1, Battle),
        (2, Battle),
        (2, Combo),
        (1, Battle),
        (1, Combo),
    ];
    let payoff = [
        (3, Ultimate),
        (1, Combo),
        (2, Ultimate),
        (0, Ultimate),
        (2, Combo),
        (1, Plunge),
        (2, Battle),
        (3, Combo),
        (2, Battle),
        (1, Ultimate),
        (1, Combo),
        (0, Combo),
        (3, Ultimate),
    ];
    let mut program = Vec::new();
    for (round, steps) in [(1, &charge[..]), (2, &charge[..10]), (0, &payoff[..])] {
        for (i, &(slot, action)) in steps.iter().enumerate() {
            let after_strike = round == 0 && i == 4;
            program.push(ProgramInstruction {
                slot,
                operator_id: req.squad[slot as usize].operator_id.clone(),
                action,
                form_id: match action {
                    Plunge => Some("plunge".into()),
                    Ultimate if i == payoff.len() - 1 => Some("ult_p2".into()),
                    _ => None,
                },
                cue: if after_strike {
                    CueConditionKind::AfterFinalStrike
                } else {
                    CueConditionKind::OnReady
                },
                cue_value: u8::from(after_strike),
                hold_kind: None,
                hold_ms: None,
                section: if round == 0 {
                    SectionKind::BurstPayoff
                } else {
                    SectionKind::ChargeLoop
                },
                loop_round: round,
            });
        }
    }
    let report = combat::replay(&CombatReplayRequest {
        tier: Some(TierKey::Standard),
        resolved_roles: None,
        squad: req.squad,
        target: req.target,
        scenario: req.scenario,
        timed_seconds: req.timed_seconds,
        main_control_operator_id: OperatorId::LastRite.as_char_id().into(),
        pinned_combo_priority: None,
        program,
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(report.feasible);
    let [attack, _, combo, _] = &report.mastery_by_slot[1].skills;
    assert_eq!(combo.casts, 5);
    assert!(combo.team_dps_gain_pct > attack.team_dps_gain_pct);
    assert!(attack.team_dps_gain_pct > 0.0);
    assert_eq!(combo.tier, MasteryTier::Primary);
    assert_eq!(attack.tier, MasteryTier::Secondary);
}

#[test]
fn test_presets_featured_keep_weapons() {
    let mut saw_equal_priority_tie = false;
    let mut snaps: BTreeMap<String, PresetSnapshot> = BTreeMap::new();

    for preset in presets().iter().filter(|p| p.featured) {
        let req = build_preset_req(preset, GearScope::KeepWeapons);
        let resp = combat::solve(&req);
        let (easy, std, _lim) = assert_preset_solve_clean(&req.squad, &resp, &preset.id);
        snaps.insert(preset.id.clone(), build_preset_snapshot(&req.squad, &resp));

        for m in &std.mastery_by_slot {
            for group in m.tier_groups.iter().filter(|g| g.len() > 1) {
                saw_equal_priority_tie = true;
                let priority = |slot| {
                    let skill = m.skills.iter().find(|s| s.skill_slot == slot).unwrap();
                    (skill.rank, skill.tier)
                };
                for &slot in &group[1..] {
                    assert_eq!(priority(slot), priority(group[0]));
                }
            }
            if m.skills[0].casts == 0 {
                assert_eq!(m.skills[0].rank, 0);
                assert_eq!(m.skills[0].tier, MasteryTier::Defer);
            }
        }

        match preset.id.as_str() {
            "cryst_si_last_rite" => {
                assert_si_opens_every_round(&resp.tiers, &preset.id);
                let ice_charge = std
                    .sections
                    .iter()
                    .find(|s| s.kind == SectionKind::ChargeLoop)
                    .unwrap();
                assert!(ice_charge.repeat_count >= 2);
                let round_sigs: BTreeSet<Vec<(u8, u8, &str)>> = ice_charge
                    .round_program_indices
                    .iter()
                    .map(|r| {
                        r.iter()
                            .filter_map(|&p_idx| std.cues.iter().find(|c| c.program_index == p_idx))
                            .map(|c| (c.slot, c.action as u8, c.form_id.as_str()))
                            .collect()
                    })
                    .collect();
                assert_eq!(ice_charge.has_tail_variation, round_sigs.len() > 1);

                let lr_m = std
                    .mastery_by_slot
                    .iter()
                    .find(|m| m.operator_id == OperatorId::LastRite.as_char_id())
                    .unwrap();
                if std.main_control_operator_id == OperatorId::LastRite.as_char_id() {
                    // The optimized program can trade a Combo for additional attack chains.
                    // Check both mastery gains against the same equipment and presses.
                    for i in [0, 2] {
                        let mut squad = apply_gear_choices(&req.squad, &std.squad_loadout);
                        squad[lr_m.slot as usize].skill_levels[i] = 9;
                        let drop = combat::replay(&CombatReplayRequest {
                            tier: Some(std.tier),
                            resolved_roles: Some(
                                std.resolved_roles.iter().map(|r| r.resolved).collect(),
                            ),
                            squad,
                            target: req.target.clone(),
                            scenario: req.scenario,
                            timed_seconds: req.timed_seconds,
                            main_control_operator_id: std.main_control_operator_id.clone(),
                            pinned_combo_priority: None,
                            program: std.program.clone(),
                            benchmark_program: None,
                        })
                        .report
                        .unwrap();
                        assert!(drop.feasible);
                        let gain = (std.elapsed_dps / drop.elapsed_dps - 1.0) * 100.0;
                        assert!(
                            gain > 0.0 && (gain - lr_m.skills[i].team_dps_gain_pct).abs() < 1e-6
                        );
                    }
                    assert_eq!(lr_m.skills[2].tier, MasteryTier::Primary);
                } else {
                    assert!(
                        lr_m.tier_groups[0].contains(&SkillSlotKey::Combo)
                            && lr_m.tier_groups[0].contains(&SkillSlotKey::Ultimate),
                        "expected Combo and Ultimate in top mastery tier when Last Rite is off-field, got {:?}",
                        lr_m.tier_groups[0]
                    );
                }

                let mut ink_req = req.clone();
                ink_req.derived_policies.push(DerivedPolicyEntry {
                    key: "si_ink_soul".to_string(),
                    mode: DerivedMovePolicyMode::Prefer,
                });
                let ink_resp = combat::solve(&ink_req);
                assert!(ink_resp.ok, "{:?}", ink_resp.error);
                let ink_std = ink_resp
                    .tiers
                    .iter()
                    .find(|t| t.tier == TierKey::Standard)
                    .unwrap();
                assert!(ink_std.feasible);
                assert!(ink_std.cues.iter().any(|c| c.form_id == "si_ink_open"));
                assert!(ink_std.cues.iter().any(|c| c.form_id == "si_ink_close"));
            }
            "fire_laevatain_si" => {
                assert_si_opens_every_round(&resp.tiers, &preset.id);
            }
            "pulse_zhuang_fangyi_conduct" => {
                for tier in &resp.tiers {
                    let c0 = &tier.cues[0];
                    assert_eq!(c0.operator_id, OperatorId::Liino.as_char_id());
                    assert_eq!(c0.action, InstructionActionKind::Battle);
                    assert!(c0.press_combat_ms <= 100);
                    assert_eq!(c0.sp_before, 200.0);
                    assert_eq!(c0.sp_cost, 25.0);
                    assert_eq!(c0.sp_after, 175.0);
                }
                let zfy_chg = std
                    .charge_by_slot
                    .iter()
                    .find(|c| c.operator_id == OperatorId::ZhuangFangyi.as_char_id())
                    .unwrap();
                assert!(zfy_chg.actual_eff - zfy_chg.required_eff <= 0.16);
            }
            "cryst_si_yvonne_tangtang" => {
                assert_eq!(
                    std.resolved_roles
                        .iter()
                        .filter(|r| r.resolved == ResolvedRole::PrimaryCore)
                        .count(),
                    1
                );
            }
            "phys_endministrator_mimino_pogranichnik" => {
                let phys_easy_charge = easy
                    .sections
                    .iter()
                    .find(|s| s.kind == SectionKind::ChargeLoop)
                    .unwrap();
                assert_eq!(phys_easy_charge.kind, SectionKind::ChargeLoop);
                assert!(easy.button_press_count <= std.button_press_count + 2);
            }
            _ => {}
        }
    }
    assert!(
        saw_equal_priority_tie,
        "expected at least one equal-priority mastery tie"
    );
    insta::assert_yaml_snapshot!(snaps);
}

#[test]
fn expanded_loadouts_keep_the_incumbent_rotation() {
    let mut req = build_preset_req(preset_by_id("natural_arcane_main"), GearScope::KeepWeapons);
    let fixed = combat::solve(&req);
    req.gear_scope = GearScope::WeaponsAndEquips;
    let open = combat::solve(&req);
    assert!(fixed.ok && open.ok);
    for (a, b) in fixed.tiers.iter().zip(&open.tiers) {
        assert!(a.feasible && b.feasible && b.elapsed_dps >= a.elapsed_dps);
    }
}

#[test]
fn test_presets_featured_weapons_and_equips() {
    let mut snaps: BTreeMap<String, PresetSnapshot> = BTreeMap::new();
    for preset in presets().iter().filter(|p| p.featured) {
        let req = build_preset_req(preset, GearScope::WeaponsAndEquips);
        let resp = combat::solve(&req);
        assert_preset_solve_clean(
            &req.squad,
            &resp,
            &format!("{} [weapons_and_equips]", preset.id),
        );
        snaps.insert(preset.id.clone(), build_preset_snapshot(&req.squad, &resp));
    }
    insta::assert_yaml_snapshot!(snaps);
}

#[test]
fn test_presets_non_featured_cryo_and_heat() {
    let snaps = solve_non_featured_group(&["cryst_", "fire_"]);
    assert!(!snaps.is_empty());
    insta::assert_yaml_snapshot!(snaps);
}

#[test]
fn test_presets_non_featured_electric_and_nature() {
    let snaps = solve_non_featured_group(&["pulse_", "natural_"]);
    assert!(!snaps.is_empty());
    insta::assert_yaml_snapshot!(snaps);
}

#[test]
fn test_presets_non_featured_physical_and_hybrid() {
    let snaps = solve_non_featured_group(&["phys_", "hybrid_"]);
    assert!(!snaps.is_empty());

    // Confirm all presets belong to featured or one of the 3 non-featured domain groups.
    let covered = presets()
        .iter()
        .filter(|p| {
            p.featured
                || p.id.starts_with("cryst_")
                || p.id.starts_with("fire_")
                || p.id.starts_with("pulse_")
                || p.id.starts_with("natural_")
                || p.id.starts_with("phys_")
                || p.id.starts_with("hybrid_")
        })
        .count();
    assert_eq!(covered, presets().len());

    insta::assert_yaml_snapshot!(snaps);
}

#[test]
fn yinlei_scales_the_next_crush() {
    // The searched squad can spend the buff on a different Crush first.
    // Isolate the two stacks from launch and the enhanced Battle.
    use InstructionActionKind::{Battle, Combo, Ultimate};
    let operator = OperatorId::ArgentFlow;
    let program = [
        (Battle, None),
        (Combo, None),
        (Battle, Some("argent_flow_benting")),
        (Ultimate, None),
    ]
    .map(|(action, form)| ProgramInstruction {
        slot: 0,
        operator_id: operator.as_char_id().into(),
        action,
        form_id: form.map(str::to_owned),
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::BurstPayoff,
        loop_round: 0,
    });
    let report = replay_for_target(
        &[mk_slot(operator, RoleIntent::PrimaryCore, None)],
        operator,
        ScenarioMode::HotBurst,
        1,
        &program,
    );
    assert!(report.feasible, "{:?}", report.issues);
    let crush = report.cues[3].reaction_breakdown.as_ref().unwrap();
    assert_eq!(crush.hit_key, "reaction_crush");
    assert!(
        (crush.skill_multiplier - 4.5 * 1.2).abs() < 1e-4,
        "{crush:?}"
    );
}

#[test]
fn test_offmeta_phys_and_rossi() {
    let (_req, resp) = solve_offmeta(
        "argent_flow+chen_qianyu+mifu+pogranichnik",
        vec![
            mk_slot(OperatorId::ArgentFlow, RoleIntent::Auto, None),
            mk_slot(OperatorId::ChenQianyu, RoleIntent::Auto, None),
            mk_slot(OperatorId::Mifu, RoleIntent::Auto, None),
            mk_slot(OperatorId::Pogranichnik, RoleIntent::Auto, None),
        ],
    );
    let std = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    let lim = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Limit)
        .unwrap();
    for tr in [std, lim] {
        assert!(
            tr.by_operator
                .iter()
                .find(|o| o.operator_id == OperatorId::ArgentFlow.as_char_id())
                .unwrap()
                .ult_casts
                >= 1
        );
        assert!(tr.cues.iter().any(|c| {
            c.operator_id == OperatorId::ArgentFlow.as_char_id()
                && c.variant_key.as_deref() == Some("argent_flow_benting")
        }));
        let mifu = tr
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Mifu.as_char_id())
            .unwrap();
        assert!(mifu.ult_casts >= 1);
        assert!(mifu.battle_casts >= 2);
        for form in ["mifu_s2", "mifu_s3"] {
            assert!(
                tr.cues.iter().any(|c| {
                    c.operator_id == OperatorId::Mifu.as_char_id() && c.form_id == form
                }),
                "expected Mifu enhanced stage {form:?} in {:?}",
                tr.tier
            );
        }
    }
    assert!(
        std.multi_lane
            .hits
            .iter()
            .any(|hit| { hit.hit_key == "argent_flow_yinlei_crush" && hit.damage > 0.0 })
    );

    let (_r2, rossi_resp) = solve_offmeta(
        "rossi+perlica+camille+antal",
        vec![
            mk_slot(OperatorId::Rossi, RoleIntent::Auto, None),
            mk_slot(OperatorId::Perlica, RoleIntent::Auto, None),
            mk_slot(OperatorId::Camille, RoleIntent::Auto, None),
            mk_slot(OperatorId::Antal, RoleIntent::Auto, None),
        ],
    );
    for tk in [TierKey::Standard, TierKey::Limit] {
        let tr = rossi_resp.tiers.iter().find(|t| t.tier == tk).unwrap();
        let rossi = tr
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Rossi.as_char_id())
            .unwrap();
        assert!(rossi.ult_casts >= 1);
        assert!(rossi.combo_casts >= 2);
        assert!(tr.cues.iter().any(|c| {
            c.operator_id == OperatorId::Rossi.as_char_id()
                && c.action == InstructionActionKind::Ultimate
        }));
        assert!(tr.cues.iter().any(|c| {
            c.operator_id == OperatorId::Rossi.as_char_id() && c.form_id == "rossi_combo_p2"
        }));
    }

    let (_r3, dapan_resp) = solve_offmeta(
        "da_pan+chen_qianyu+mimino+pogranichnik",
        vec![
            mk_slot(OperatorId::DaPan, RoleIntent::PrimaryCore, None),
            mk_slot(OperatorId::ChenQianyu, RoleIntent::Auto, None),
            mk_slot(OperatorId::Mimino, RoleIntent::Auto, None),
            mk_slot(OperatorId::Pogranichnik, RoleIntent::Auto, None),
        ],
    );
    let std3 = dapan_resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    assert!(
        std3.by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::DaPan.as_char_id())
            .unwrap()
            .ult_casts
            >= 1
    );
    assert!(
        std3.by_operator
            .iter()
            .any(|o| o.operator_id == OperatorId::Mimino.as_char_id() && o.ult_casts >= 1)
    );
}

#[test]
fn mimino_deploy_launch_combo_detonates_the_unit() {
    use InstructionActionKind::{Battle, Combo, Ultimate};
    let squad = [mk_slot(OperatorId::Mimino, RoleIntent::PrimaryCore, None)];
    let program = [Battle, Ultimate, Combo].map(|action| ProgramInstruction {
        slot: 0,
        action,
        operator_id: String::new(),
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::BurstPayoff,
        loop_round: 0,
    });
    let replay = replay_for_target(
        &squad,
        OperatorId::Mimino,
        ScenarioMode::HotBurst,
        1,
        &program,
    );
    assert_eq!(replay.by_operator[0].combo_casts, 1);
    assert!(
        replay
            .multi_lane
            .hits
            .iter()
            .any(|h| h.hit_key == "mimino_armed")
    );
}

#[test]
fn test_offmeta_subcore_and_sparse() {
    let (_r1, freeze_resp) = solve_offmeta(
        "yvonne+estella+alesh+arcane",
        vec![
            mk_slot(OperatorId::Yvonne, RoleIntent::Auto, None),
            mk_slot(OperatorId::Estella, RoleIntent::SubCore, None),
            mk_slot(OperatorId::Alesh, RoleIntent::Auto, None),
            mk_slot(OperatorId::Arcane, RoleIntent::Auto, None),
        ],
    );
    let fz_std = freeze_resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    assert!(
        fz_std
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Estella.as_char_id())
            .unwrap()
            .ult_casts
            >= 1
    );
    assert!(
        fz_std
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Alesh.as_char_id())
            .unwrap()
            .ult_casts
            >= 1
    );

    let (_r2, wolf_resp) = solve_offmeta(
        "laevatain+wulfgard+camille+arcane",
        vec![
            mk_slot(OperatorId::Laevatain, RoleIntent::Auto, None),
            mk_slot(OperatorId::Wulfgard, RoleIntent::SubCore, None),
            mk_slot(OperatorId::Camille, RoleIntent::Auto, None),
            mk_slot(OperatorId::Arcane, RoleIntent::Auto, None),
        ],
    );
    assert!(
        wolf_resp
            .tiers
            .iter()
            .find(|t| t.tier == TierKey::Standard)
            .unwrap()
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Wulfgard.as_char_id())
            .unwrap()
            .ult_casts
            >= 1
    );

    solve_offmeta(
        "wulfgard+perlica+camille+antal",
        vec![
            mk_slot(OperatorId::Wulfgard, RoleIntent::Auto, None),
            mk_slot(OperatorId::Perlica, RoleIntent::Auto, None),
            mk_slot(OperatorId::Camille, RoleIntent::Auto, None),
            mk_slot(OperatorId::Antal, RoleIntent::Auto, None),
        ],
    );
    solve_offmeta(
        "zhuang_fangyi+perlica+arclight+antal",
        vec![
            mk_slot(OperatorId::ZhuangFangyi, RoleIntent::Auto, None),
            mk_slot(OperatorId::Perlica, RoleIntent::Auto, None),
            mk_slot(OperatorId::Arclight, RoleIntent::Auto, None),
            mk_slot(OperatorId::Antal, RoleIntent::Auto, None),
        ],
    );
    solve_offmeta(
        "mifu+perlica_2op",
        vec![
            mk_slot(OperatorId::Mifu, RoleIntent::Auto, None),
            mk_slot(OperatorId::Perlica, RoleIntent::Auto, None),
            empty_slot(),
            empty_slot(),
        ],
    );
    solve_offmeta(
        "mifu_1op",
        vec![
            mk_slot(OperatorId::Mifu, RoleIntent::Auto, None),
            empty_slot(),
            empty_slot(),
            empty_slot(),
        ],
    );
    solve_offmeta(
        "mimino_1op",
        vec![
            mk_slot(OperatorId::Mimino, RoleIntent::Auto, None),
            empty_slot(),
            empty_slot(),
            empty_slot(),
        ],
    );
}

#[test]
fn test_scenarios_locks_and_derived_forbid() {
    let mut lock_req = build_preset_req(
        preset_by_id("fire_laevatain_si"),
        GearScope::WeaponsAndEquips,
    );
    lock_req.squad[2].weapon_id = "wpn_sword_0006".to_string();
    lock_req.squad[2].weapon_locked = true;
    lock_req.squad[1].equip_locked = [true, false, false, false];
    let orig_body1 = lock_req.squad[1].equip_ids[0].clone();
    let lock_res = combat::solve(&lock_req);
    assert!(lock_res.ok, "{:?}", lock_res.error);
    assert_eq!(
        lock_res.tiers[1].squad_loadout[2].weapon_id,
        "wpn_sword_0006"
    );
    assert_eq!(lock_res.tiers[1].squad_loadout[1].equip_ids[0], orig_body1);

    let mut hot_req = build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    hot_req.scenario = ScenarioMode::HotBurst;
    hot_req.timed_seconds = 20.0;
    let hot_res = combat::solve(&hot_req);
    assert!(hot_res.ok, "{:?}", hot_res.error);
    assert!(hot_res.tiers[1].combat_ms <= 20_050 && hot_res.tiers[1].elapsed_ms < 30_000);

    let mut timed_req = build_preset_req(
        preset_by_id("pulse_zhuang_fangyi_conduct"),
        GearScope::KeepWeapons,
    );
    timed_req.scenario = ScenarioMode::Timed;
    timed_req.timed_seconds = 30.0;
    let timed_res = combat::solve(&timed_req);
    assert!(timed_res.ok, "{:?}", timed_res.error);
    assert!(timed_res.tiers[1].total_damage > 100_000.0);
    for tier in &timed_res.tiers {
        assert_eq!(tier.cycle_kind, CycleSummaryKind::Timed);
        assert!(tier.charge_repeat_count <= 1);
        assert!(!tier.has_tail_variation);
        assert!(
            tier.program
                .iter()
                .filter(|inst| inst.section == SectionKind::ChargeLoop)
                .all(|inst| inst.loop_round == 1)
        );
    }

    let mut no_plunge_req =
        build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    no_plunge_req.derived_policies.push(DerivedPolicyEntry {
        key: "tangtang_plunge".to_string(),
        mode: DerivedMovePolicyMode::Forbid,
    });
    let no_plunge_res = combat::solve(&no_plunge_req);
    assert!(no_plunge_res.ok, "{:?}", no_plunge_res.error);
    assert!(
        !no_plunge_res.tiers[1]
            .program
            .iter()
            .any(|inst| inst.action == InstructionActionKind::Plunge)
    );

    let mut short_timed_req =
        build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    short_timed_req.scenario = ScenarioMode::Timed;
    short_timed_req.timed_seconds = 6.0;
    let short_timed_res = combat::solve(&short_timed_req);
    assert!(short_timed_res.ok, "{:?}", short_timed_res.error);
    assert!(short_timed_res.tiers[1].combat_ms <= 6050);

    let dual_req = CombatSolveRequest {
        squad: vec![
            mk_slot(OperatorId::Laevatain, RoleIntent::PrimaryCore, None),
            mk_slot(OperatorId::ZhuangFangyi, RoleIntent::PrimaryCore, None),
            mk_slot(OperatorId::Si, RoleIntent::PureSupport, None),
            mk_slot(OperatorId::Perlica, RoleIntent::SubCore, None),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    };
    let dual_res = combat::solve(&dual_req);
    assert!(dual_res.ok && dual_res.tiers[1].total_damage > 1_000_000.0);
}

#[test]
fn test_openers_mastery_and_architectural_invariants() {
    // 1. A sustained opener can use either setup first. Check the actual resource cost.
    let si_liino_req = CombatSolveRequest {
        squad: vec![
            mk_slot(OperatorId::Si, RoleIntent::Auto, None),
            mk_slot(OperatorId::Tangtang, RoleIntent::Auto, None),
            mk_slot(OperatorId::Arcane, RoleIntent::PrimaryCore, None),
            mk_slot(OperatorId::Liino, RoleIntent::Auto, None),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 30.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    };
    let si_liino_res = combat::solve(&si_liino_req);
    assert!(si_liino_res.ok, "{:?}", si_liino_res.error);
    for tier in &si_liino_res.tiers {
        let first = &tier.cues[0];
        assert!(tier.feasible && first.press_combat_ms <= 100);
        assert_eq!(first.action, InstructionActionKind::Battle);
        assert_eq!(first.sp_before, 200.0);
        assert!(
            first.operator_id == OperatorId::Liino.as_char_id()
                || first.operator_id == OperatorId::Si.as_char_id()
        );
        assert_eq!(first.sp_after, first.sp_before - first.sp_cost);
        assert!(
            tier.cues
                .iter()
                .any(|c| c.operator_id == OperatorId::Si.as_char_id()
                    && c.action == InstructionActionKind::Battle)
        );
    }

    // 2. Lv.9 mastery gain on ice team
    let mut ice_lv9 = build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    for s in &mut ice_lv9.squad {
        s.skill_levels = [9, 9, 9, 9];
    }
    let lv9_res = combat::solve(&ice_lv9);
    let lr_lv9 = lv9_res
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap()
        .mastery_by_slot
        .iter()
        .find(|m| m.operator_id == OperatorId::LastRite.as_char_id())
        .unwrap();
    assert!(lr_lv9.skills[2].rank <= 2);
    assert!(lr_lv9.skills[3].rank <= 2);
    assert!(lr_lv9.full_m3_team_gain_pct > 5.0 && lr_lv9.full_m3_team_gain_pct < 30.0);

    // 3. Wulfgard U->B replay
    let fire_squad = build_preset_req(
        preset_by_id("fire_laevatain_wulfgard_si_arcane"),
        GearScope::KeepWeapons,
    )
    .squad;
    let wolf_replay = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: fire_squad,
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::Laevatain.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: vec![
            ProgramInstruction {
                slot: 1,
                operator_id: OperatorId::Wulfgard.as_char_id().to_string(),
                action: InstructionActionKind::Ultimate,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                slot: 1,
                operator_id: OperatorId::Wulfgard.as_char_id().to_string(),
                action: InstructionActionKind::Battle,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ],
        benchmark_program: None,
    });
    assert!(wolf_replay.ok && wolf_replay.report.is_some());
    let wr = wolf_replay.report.unwrap();
    assert!(wr.cues[0].blocked_reason.is_none());
    assert!(wr.cues[1].blocked_reason.is_none());

    // 4. Seed-gear invariance
    let base_tang = build_preset_req(
        preset_by_id("natural_typhoeus_super"),
        GearScope::KeepWeapons,
    );
    let mut pert_tang = base_tang.clone();
    for s in &mut pert_tang.squad {
        s.equip_ids = [
            "item_equip_t4_suit_generaltype_body_01".to_string(),
            "item_equip_t4_suit_generaltype_hand_01".to_string(),
            "item_equip_t4_suit_generaltype_edc_01".to_string(),
            "item_equip_t4_suit_generaltype_edc_01".to_string(),
        ];
        s.equip_locked = [false; 4];
        s.locked_suit_id = None;
    }
    let base_std = combat::solve(&base_tang)
        .tiers
        .into_iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    let pert_std = combat::solve(&pert_tang)
        .tiers
        .into_iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    assert!((base_std.elapsed_dps - pert_std.elapsed_dps).abs() < 1e-3);
    let base_roles: Vec<_> = base_std.resolved_roles.iter().map(|r| r.resolved).collect();
    let pert_roles: Vec<_> = pert_std.resolved_roles.iter().map(|r| r.resolved).collect();
    assert_eq!(base_roles, pert_roles);
    let base_eq: Vec<_> = base_std
        .squad_loadout
        .iter()
        .map(|g| &g.equip_ids)
        .collect();
    let pert_eq: Vec<_> = pert_std
        .squad_loadout
        .iter()
        .map(|g| &g.equip_ids)
        .collect();
    assert_eq!(base_eq, pert_eq);
    assert!(
        base_std
            .by_operator
            .iter()
            .find(|o| o.operator_id == OperatorId::Liino.as_char_id())
            .unwrap()
            .ult_casts
            >= 1
    );

    // 5. suit_heal01 lock
    let mut heal_req = base_tang.clone();
    heal_req.squad[3].locked_suit_id = Some("suit_heal01".to_string());
    heal_req.squad[3].equip_locked = [false; 4];
    let heal_std = combat::solve(&heal_req)
        .tiers
        .into_iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    assert!(
        heal_std.squad_loadout[3]
            .equip_ids
            .iter()
            .filter(|id| id.contains("suit_heal01"))
            .count()
            >= 3
    );
    assert_eq!(
        heal_std.panels[3].active_suit_id.as_deref(),
        Some("suit_heal01")
    );
    assert!(
        cat()
            .raw
            .t4_equips
            .iter()
            .any(|e| e.id == "item_equip_t4_suit_heal01_edc_01")
    );

    // 6. Unclosed pool tail drain
    let ice_squad =
        build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons).squad;
    let unclosed = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: ice_squad.clone(),
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::Si.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: vec![
            ProgramInstruction {
                slot: 0,
                operator_id: OperatorId::Si.as_char_id().to_string(),
                action: InstructionActionKind::Battle,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                slot: 1,
                operator_id: OperatorId::LastRite.as_char_id().to_string(),
                action: InstructionActionKind::Ultimate,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ],
        benchmark_program: None,
    });
    if let Some(hit) = unclosed
        .report
        .unwrap()
        .multi_lane
        .hits
        .iter()
        .find(|h| h.hit_key == "pool_natural_settle")
    {
        assert!(hit.combat_ms >= 19_900);
    }

    // 7. Yvonne takeover drain
    let yvonne_squad = build_preset_req(
        preset_by_id("cryst_si_yvonne_tangtang"),
        GearScope::KeepWeapons,
    )
    .squad;
    let yvonne_replay = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: yvonne_squad,
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::Yvonne.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: vec![ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::Yvonne.as_char_id().to_string(),
            action: InstructionActionKind::Ultimate,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        }],
        benchmark_program: None,
    });
    assert!(yvonne_replay.report.unwrap().combat_ms >= 6_500);

    // 8. Illegal cue guards & pinned blocked step preservation
    let illegal_prog = vec![
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::Si.as_char_id().to_string(),
            action: InstructionActionKind::Plunge,
            form_id: None,
            cue: CueConditionKind::InsideField,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 3,
            operator_id: OperatorId::Arcane.as_char_id().to_string(),
            action: InstructionActionKind::Ultimate,
            form_id: Some("ult_p2".into()),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: OperatorId::Si.as_char_id().to_string(),
            action: InstructionActionKind::Hold,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: Some(HoldKind::PoolSettle),
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        },
    ];
    let illegal_replay = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: ice_squad.clone(),
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::Si.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: illegal_prog.clone(),
        benchmark_program: None,
    });
    let ir = illegal_replay.report.unwrap();
    assert!(ir.cues[0].blocked_reason.is_some());
    assert!(ir.cues[1].blocked_reason.is_some());
    assert!(ir.cues[2].blocked_reason.is_some());

    let mut pinned_req =
        build_preset_req(preset_by_id("cryst_si_last_rite"), GearScope::KeepWeapons);
    pinned_req.pinned_program = Some(illegal_prog.clone());
    let pinned_res = combat::solve(&pinned_req);
    assert_eq!(
        pinned_res.pinned_solution.unwrap().program.len(),
        illegal_prog.len()
    );

    // 9. Double-ult HotBurst deficit
    let double_ult = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: ice_squad,
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 30.0,
        main_control_operator_id: OperatorId::Si.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: vec![
            ProgramInstruction {
                slot: 1,
                operator_id: OperatorId::LastRite.as_char_id().to_string(),
                action: InstructionActionKind::Ultimate,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                slot: 1,
                operator_id: OperatorId::LastRite.as_char_id().to_string(),
                action: InstructionActionKind::Ultimate,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ],
        benchmark_program: None,
    });
    let dr = double_ult.report.unwrap();
    assert!(!dr.feasible);
    assert_eq!(
        dr.charge_by_slot
            .iter()
            .find(|c| c.operator_id == OperatorId::LastRite.as_char_id())
            .unwrap()
            .status,
        ChargeStatusCode::Unreachable
    );
}

fn replay_for_target(
    squad: &[SlotLoadoutInput],
    main_ctrl: OperatorId,
    scenario: ScenarioMode,
    target_count: u8,
    program: &[ProgramInstruction],
) -> TierSolutionReport {
    let mut target = default_target();
    target.target_count = target_count;
    let res = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: squad.to_vec(),
        target,
        scenario,
        timed_seconds: 30.0,
        main_control_operator_id: main_ctrl.as_char_id().to_string(),
        pinned_combo_priority: None,
        program: program.to_vec(),
        benchmark_program: None,
    });
    assert!(res.ok, "replay failed: {:?}", res.error);
    res.report.unwrap()
}

fn max_medallion_stacks(rep: &TierSolutionReport, badge_key: &str) -> u8 {
    rep.cues
        .iter()
        .flat_map(|c| c.hud_badges.iter())
        .filter(|m| m.badge_key == badge_key)
        .filter_map(|m| m.stacks)
        .max()
        .unwrap_or(0)
}

fn armor_break_stacks_on_last_cue(rep: &TierSolutionReport) -> u8 {
    rep.cues
        .last()
        .unwrap()
        .enemy_badges
        .iter()
        .find_map(|b| match b {
            EnemyBadgeEntry::ArmorBreak { stacks } => Some(*stacks),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn test_multi_target_mechanics_and_single_target_parity() {
    // 1. Laevatain multi-target: Akekuri AoE Fire + 灼心 4-target absorb -> instant 4-Molten 焚灭
    //    AND 沸腾 Combo hits 4 Burning enemies -> 35 energy vs 25 energy at 1 target!
    let laev_squad = vec![
        mk_slot(OperatorId::Laevatain, RoleIntent::PrimaryCore, None),
        mk_slot(OperatorId::Wulfgard, RoleIntent::SubCore, None),
        mk_slot(OperatorId::Antal, RoleIntent::PureSupport, None),
        mk_slot(OperatorId::Akekuri, RoleIntent::PureSupport, None),
    ];
    let prog = vec![
        ProgramInstruction {
            slot: 3, // Akekuri AoE Fire infliction
            operator_id: String::new(),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::Immediate,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::ChargeLoop,
            loop_round: 1,
        },
        ProgramInstruction {
            slot: 0, // Laevatain Battle
            operator_id: String::new(),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::AfterFinalStrike,
            cue_value: 1,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::ChargeLoop,
            loop_round: 1,
        },
        ProgramInstruction {
            slot: 0, // Laevatain Combo
            operator_id: String::new(),
            action: InstructionActionKind::Combo,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::ChargeLoop,
            loop_round: 1,
        },
    ];
    let rep1 = replay_for_target(
        &laev_squad,
        OperatorId::Laevatain,
        ScenarioMode::Sustained,
        1,
        &prog,
    );
    let rep4 = replay_for_target(
        &laev_squad,
        OperatorId::Laevatain,
        ScenarioMode::Sustained,
        4,
        &prog,
    );
    assert!(
        rep4.total_damage > rep1.total_damage * 1.4,
        "expected 4-target Laevatain 灼心 4-molten absorb to beat 1-target primary damage: t1={} t4={}",
        rep1.total_damage,
        rep4.total_damage
    );
    assert!(
        rep4.charge_by_slot[0].base_from_battle > rep1.charge_by_slot[0].base_from_battle,
        "expected 4-target full-molten 焚灭 +100 battle energy bonus"
    );
    assert!(
        (rep4.charge_by_slot[0].base_from_combo - 35.0).abs() < 1e-6,
        "expected 沸腾 to grant 35.0 base energy when hitting 3+ Burning enemies, got {}",
        rep4.charge_by_slot[0].base_from_combo
    );

    // Full solver comparison on Laevatain preset: target_count=4 improves primary-target DPS cleanly
    let laev_preset = preset_by_id("fire_laevatain_wulfgard_si_arcane");
    let mut req1 = build_preset_req(laev_preset, GearScope::KeepWeapons);
    req1.target.target_count = 1;
    let mut req4 = req1.clone();
    req4.target.target_count = 4;
    let resp1 = combat::solve(&req1);
    let resp4 = combat::solve(&req4);
    let (_, std1, _) = assert_preset_solve_clean(&req1.squad, &resp1, "laev_t1");
    let (_, std4, _) = assert_preset_solve_clean(&req4.squad, &resp4, "laev_t4");
    assert!(
        std4.elapsed_dps > std1.elapsed_dps,
        "expected 4-target primary DPS ({}) > 1-target primary DPS ({})",
        std4.elapsed_dps,
        std1.elapsed_dps
    );

    // 2. Da Pan: Ult grants 1 stack 备菜 at 1 target vs 2 stacks at 2 targets; P5 Battle grants +1 Break ONLY at 1 target!
    let mut dp_slot = mk_slot(OperatorId::DaPan, RoleIntent::SubCore, None);
    dp_slot.potential = 5;
    let dp_squad = vec![dp_slot];
    let dp_battle_prog = vec![
        ProgramInstruction {
            slot: 0,
            operator_id: String::new(),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::Immediate,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::ChargeLoop,
            loop_round: 1,
        },
        ProgramInstruction {
            slot: 0,
            operator_id: String::new(),
            action: InstructionActionKind::Hold,
            form_id: None,
            cue: CueConditionKind::Immediate,
            cue_value: 0,
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(1_000),
            section: SectionKind::ChargeLoop,
            loop_round: 1,
        },
    ];
    let dp_b1 = replay_for_target(
        &dp_squad,
        OperatorId::DaPan,
        ScenarioMode::Sustained,
        1,
        &dp_battle_prog,
    );
    let dp_b2 = replay_for_target(
        &dp_squad,
        OperatorId::DaPan,
        ScenarioMode::Sustained,
        2,
        &dp_battle_prog,
    );
    assert_eq!(
        armor_break_stacks_on_last_cue(&dp_b1),
        2,
        "P5 Da Pan Battle vs 1 target should apply 2 Break stacks"
    );
    assert_eq!(
        armor_break_stacks_on_last_cue(&dp_b2),
        1,
        "P5 Da Pan Battle vs 2 targets should apply only 1 Break stack"
    );
    assert!(
        (dp_b1.total_damage - dp_b2.total_damage).abs() < dp_b1.total_damage * 0.25,
        "damage must remain primary-target-only (not scaled 2x)"
    );

    let dp_ult_prog = vec![ProgramInstruction {
        slot: 0,
        operator_id: String::new(),
        action: InstructionActionKind::Ultimate,
        form_id: None,
        cue: CueConditionKind::Immediate,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::BurstPayoff,
        loop_round: 0,
    }];
    let dp_u1 = replay_for_target(
        &dp_squad,
        OperatorId::DaPan,
        ScenarioMode::HotBurst,
        1,
        &dp_ult_prog,
    );
    let dp_u2 = replay_for_target(
        &dp_squad,
        OperatorId::DaPan,
        ScenarioMode::HotBurst,
        2,
        &dp_ult_prog,
    );
    assert_eq!(
        max_medallion_stacks(&dp_u1, "da_pan_prep"),
        1,
        "Da Pan Ult vs 1 target should grant 1 备菜 stack"
    );
    assert_eq!(
        max_medallion_stacks(&dp_u2, "da_pan_prep"),
        2,
        "Da Pan Ult vs 2 targets should grant 2 备菜 stacks"
    );

    // 3. Chen Qianyu: Talent 斩锋 grants `target_count` stacks (clamped to 5) on Battle hit
    let cq_squad = vec![mk_slot(OperatorId::ChenQianyu, RoleIntent::SubCore, None)];
    let cq_b1 = replay_for_target(
        &cq_squad,
        OperatorId::ChenQianyu,
        ScenarioMode::Sustained,
        1,
        &dp_battle_prog,
    );
    let cq_b3 = replay_for_target(
        &cq_squad,
        OperatorId::ChenQianyu,
        ScenarioMode::Sustained,
        3,
        &dp_battle_prog,
    );
    assert_eq!(
        max_medallion_stacks(&cq_b1, "chen_qianyu_edge"),
        1,
        "Chen Qianyu Battle vs 1 target should grant 1 斩锋 stack"
    );
    assert_eq!(
        max_medallion_stacks(&cq_b3, "chen_qianyu_edge"),
        3,
        "Chen Qianyu Battle vs 3 targets should grant 3 斩锋 stacks"
    );
}
