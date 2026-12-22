use crate::combat::api::Elem;
use crate::combat::engine::damage::upsert_buff;
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::{
    SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG, SUIT_BUFF_FRONTIERS_TEAM_DMG, SUIT_BUFF_LYNX_DMG_RED,
    SuitProcKind,
};
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    BuffConsumeOn, BuffRequest, BuffStackMode, BuffStat, BuffTarget, ElemFilter, HitSkillKind,
    SkillMask, StatusEffectKind,
};

pub fn on_skill_cast_start(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    cast_kind: HitSkillKind,
) {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let panel = &squad[slot_idx].panel;

    {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        wrt.active_cast_kind = Some(cast_kind);
        wrt.active_cast_combo_bonus = 0.0;
        wrt.active_cast_grand_vision_bonus = 0.0;
        wrt.cast_triggered_junction_point = false;
        wrt.cast_triggered_spell_vuln_wpn = false;
        wrt.cast_triggered_phys_vuln_wpn = false;
        if cast_kind == HitSkillKind::Combo
            && wrt.jade_vessel_next_combo > 0.0
            && wrt.jade_vessel_until_ms > now
        {
            wrt.active_cast_combo_bonus = wrt.jade_vessel_next_combo;
            wrt.jade_vessel_next_combo = 0.0;
            wrt.jade_vessel_until_ms = 0;
        }
        if matches!(cast_kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
            && wrt.grand_vision_bonus > 0.0
            && wrt.grand_vision_until_ms > now
            && now > wrt.grand_vision_armed_at_ms
        {
            wrt.active_cast_grand_vision_bonus = wrt.grand_vision_bonus;
            wrt.grand_vision_bonus = 0.0;
            wrt.grand_vision_until_ms = 0;
            wrt.grand_vision_armed_at_ms = 0;
        }
        world.slots[slot_idx]
            .suit_rt
            .cast_triggered_eternal_xiranite = false;
    }

    // Team-wide suit on-cast trigger: 50式应龙 ("当小队内任意干员施放战技时，装备者的下一次连携技伤害+20%，最多叠加3层")
    if cast_kind == HitSkillKind::Battle {
        for (idx, member) in squad.iter().enumerate() {
            if member.panel.suit_passive.kind == SuitProcKind::Type50Yinglung {
                upsert_buff(
                    world,
                    idx as u8,
                    &BuffRequest::new(
                        "suit_type50_yinglung_next_combo",
                        "应龙连携增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::COMBO),
                        ElemFilter::All,
                        member.panel.suit_passive.val1,
                        20_000,
                    )
                    .with_stack_mode(BuffStackMode::OwnerStack { max_stacks: 3 })
                    .with_consume_on(BuffConsumeOn::NextComboHit),
                );
            }
        }
    }

    // Suit on-cast triggers
    match panel.suit_passive.kind {
        SuitProcKind::Bonekrusha
            if matches!(cast_kind, HitSkillKind::Battle | HitSkillKind::Combo) =>
        {
            let (stat, consume_on) = if cast_kind == HitSkillKind::Battle {
                (
                    BuffStat::DmgBonus(SkillMask::COMBO),
                    BuffConsumeOn::NextComboHit,
                )
            } else {
                (BuffStat::DmgBonus(SkillMask::BATTLE), BuffConsumeOn::Never)
            };
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "suit_bonekrusha_cross_skill",
                    "碾骨技能增伤",
                    BuffTarget::SelfOnly,
                    stat,
                    ElemFilter::All,
                    panel.suit_passive.val1,
                    15_000,
                )
                .with_consume_on(consume_on),
            );
        }
        SuitProcKind::Qingbo if cast_kind == HitSkillKind::Combo => {
            world.slots[slot_idx]
                .suit_rt
                .stacks
                .add_stack(2, now, now + 15_000);
        }
        _ => {}
    }

    // Weapon on-cast triggers
    let wp = &panel.weapon_passive;
    match wp.kind {
        WeaponProcKind::Jet if matches!(cast_kind, HitSkillKind::Battle | HitSkillKind::Combo) => {
            let val = if cast_kind == HitSkillKind::Battle {
                wp.vals[0]
            } else {
                wp.vals[1]
            };
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        if cast_kind == HitSkillKind::Battle {
                            "wpn_jet_b"
                        } else {
                            "wpn_jet_c"
                        },
                        "J.E.T.法术增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        val,
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::GoldenAge if cast_kind == HitSkillKind::Ultimate => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_golden_age_team",
                        "黄金时代法伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        wp.vals[0],
                        dur,
                    ),
                );
            }
        }
        WeaponProcKind::Type42SolemnPhalanx if cast_kind == HitSkillKind::Ultimate => {
            let (wisd, will) = world.runtime_wisd_will(slot_idx, squad);
            if wisd >= will {
                if wp.vals[0] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_type42_solemn_phalanx_self_spell",
                            "肃阵自身法伤",
                            BuffTarget::SelfOnly,
                            BuffStat::DmgBonus(SkillMask::ALL),
                            ElemFilter::AllSpell,
                            wp.vals[0],
                            20_000,
                        ),
                    );
                }
                if wp.vals[2] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_vuln_wisd",
                            "肃阵法术脆弱",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[2],
                            20_000,
                        ),
                    );
                }
            } else {
                if wp.vals[1] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_others_atk",
                            "肃阵队友攻刃",
                            BuffTarget::OtherAllies,
                            BuffStat::AtkPct,
                            ElemFilter::All,
                            wp.vals[1],
                            20_000,
                        ),
                    );
                }
                if wp.vals[3] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::shared_gear(
                            "wpn_type42_solemn_phalanx_vuln_will",
                            "肃阵法术脆弱",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[3],
                            20_000,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::Oblivion
            if matches!(cast_kind, HitSkillKind::Combo | HitSkillKind::Ultimate) =>
        {
            let val = if cast_kind == HitSkillKind::Ultimate {
                wp.vals[0]
            } else {
                wp.vals[1]
            };
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        if cast_kind == HitSkillKind::Ultimate {
                            "wpn_oblivion_u"
                        } else {
                            "wpn_oblivion_c"
                        },
                        "遗忘法术增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        val,
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::Khravengger if cast_kind == HitSkillKind::Ultimate => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_khravengger_cryst",
                        "赫拉芬格寒冷增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Cryst),
                        val,
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::ForgebornScathe
            if cast_kind == HitSkillKind::Ultimate && wp.vals[0] > 0.0 =>
        {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_forgeborn_scathe_norm",
                    "熔铸火焰普攻增伤",
                    BuffTarget::SelfOnly,
                    BuffStat::DmgBonus(SkillMask::ATTACK),
                    ElemFilter::All,
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        WeaponProcKind::BlessingOfLustrousCarmine if cast_kind == HitSkillKind::Ultimate => {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_blessing_of_lustrous_carmine_atk",
                        "渡虹攻刃",
                        BuffTarget::SelfOnly,
                        BuffStat::AtkPct,
                        ElemFilter::All,
                        wp.vals[0],
                        20_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_blessing_of_lustrous_carmine_fire",
                        "渡虹全队火伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Fire),
                        wp.vals[1],
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::ObjArtsIdentifier
            if cast_kind == HitSkillKind::Combo && wp.vals[0] > 0.0 =>
        {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_obj_arts_identifier_team",
                    "OBJ术识全队增伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

fn try_trigger_eternal_xiranite(world: &mut WorldState, owner_slot: u8, squad: &[SquadSlotStatic]) {
    let idx = owner_slot as usize;
    let Some(s) = squad.get(idx) else {
        return;
    };
    if s.panel.suit_passive.kind != SuitProcKind::EternalXiranite {
        return;
    }
    if world.slots[idx].suit_rt.cast_triggered_eternal_xiranite {
        return;
    }
    world.slots[idx].suit_rt.cast_triggered_eternal_xiranite = true;
    upsert_buff(
        world,
        owner_slot,
        &BuffRequest::shared_gear(
            SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG,
            "长息队友增伤",
            BuffTarget::OtherAllies,
            BuffStat::DmgBonus(SkillMask::ALL),
            ElemFilter::All,
            s.panel.suit_passive.val1,
            s.panel.suit_passive.dur_ms,
        ),
    );
}

pub fn on_status_effect_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    kind: StatusEffectKind,
) {
    match kind {
        StatusEffectKind::Shelter | StatusEffectKind::Weaken => {
            try_trigger_eternal_xiranite(world, owner_slot, squad);
        }
    }
}

pub fn on_buff_applied_gear_hooks(
    world: &mut WorldState,
    owner_slot: u8,
    squad: &[SquadSlotStatic],
    req: &BuffRequest,
) {
    let idx = owner_slot as usize;
    let Some(s) = squad.get(idx) else {
        return;
    };
    let now = world.clock.combat_ms;

    // 长息 (suit_usp02): deduced semantically from applying TeamAmp or EnemyVuln!
    if matches!(
        (req.target, req.stat),
        (
            BuffTarget::AllAllies | BuffTarget::OtherAllies,
            BuffStat::Amp
        ) | (BuffTarget::Enemy, BuffStat::Vuln)
    ) {
        try_trigger_eternal_xiranite(world, owner_slot, squad);
    }

    let wp = &s.panel.weapon_passive;
    let active_cast = world.slots[idx].weapon_rt.active_cast_kind;

    let is_enemy_vuln = req.target == BuffTarget::Enemy && req.stat == BuffStat::Vuln;
    let is_spell_vuln = is_enemy_vuln && req.elem_filter.matches_any_spell();
    let is_phys_vuln = is_enemy_vuln && req.elem_filter.matches(Elem::Physical);

    // 联结点 (sk_wpn_funnel_0018): combo skill applies spell infliction OR spell vulnerability (deduped once per cast!)
    if is_spell_vuln
        && wp.kind == WeaponProcKind::JunctionPoint
        && active_cast == Some(HitSkillKind::Combo)
        && !world.slots[idx].weapon_rt.cast_triggered_junction_point
    {
        world.slots[idx].weapon_rt.cast_triggered_junction_point = true;
        world.slots[idx]
            .weapon_rt
            .stacks
            .add_stack(2, now, now + 20_000);
    }

    // 苍溟 / 爆破: spell vulnerability applied
    if is_spell_vuln
        && matches!(
            wp.kind,
            WeaponProcKind::DreamsOfTheStarryBeach | WeaponProcKind::DetonationUnit
        )
        && wp.vals[0] > 0.0
        && !world.slots[idx].weapon_rt.cast_triggered_spell_vuln_wpn
    {
        world.slots[idx].weapon_rt.cast_triggered_spell_vuln_wpn = true;
        upsert_buff(
            world,
            owner_slot,
            &BuffRequest::shared_gear(
                "wpn_spell_taken_vuln",
                "武器法术易伤",
                BuffTarget::Enemy,
                BuffStat::Vuln,
                ElemFilter::AllSpell,
                wp.vals[0],
                15_000,
            ),
        );
    }

    // 余众 / 扶山: physical vulnerability applied
    if is_phys_vuln && !world.slots[idx].weapon_rt.cast_triggered_phys_vuln_wpn {
        world.slots[idx].weapon_rt.cast_triggered_phys_vuln_wpn = true;
        if wp.kind == WeaponProcKind::JadeVessel {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    owner_slot,
                    &BuffRequest::shared_gear(
                        "wpn_jade_vessel_vuln",
                        "余众易伤",
                        BuffTarget::Enemy,
                        BuffStat::Vuln,
                        ElemFilter::All,
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                world.slots[idx].weapon_rt.jade_vessel_next_combo = wp.vals[1];
                world.slots[idx].weapon_rt.jade_vessel_until_ms = now + 20_000;
            }
        }
        if active_cast == Some(HitSkillKind::Battle)
            && wp.kind == WeaponProcKind::MountainBearer
            && wp.vals[2] > 0.0
        {
            let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                owner_slot,
                &BuffRequest::new(
                    "wpn_mountain_bearer_vuln_attr",
                    "扶山全属性",
                    BuffTarget::SelfOnly,
                    BuffStat::AllAttrPct,
                    ElemFilter::All,
                    wp.vals[2],
                    dur,
                ),
            );
        }
    }
}

pub fn on_skill_sp_recovered_gear_hooks(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
) {
    let Some(s) = squad.get(slot_idx) else {
        return;
    };
    let slot_u8 = slot_idx as u8;
    // 拓荒 (suit_atb01): ONLY triggers on skill SP recovery (NEVER on natural regen or Final Strike SP)!
    if s.panel.suit_passive.kind == SuitProcKind::Frontiers {
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::shared_gear(
                SUIT_BUFF_FRONTIERS_TEAM_DMG,
                "拓荒全队增伤",
                BuffTarget::AllAllies,
                BuffStat::DmgBonus(SkillMask::ALL),
                ElemFilter::All,
                s.panel.suit_passive.val1,
                s.panel.suit_passive.dur_ms,
            ),
        );
    }
    let wp = &s.panel.weapon_passive;
    if wp.kind == WeaponProcKind::NeverRest {
        if wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_never_rest_self",
                    "不知归自身物伤",
                    BuffTarget::SelfOnly,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::Exact(Elem::Physical),
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        if wp.vals[1] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_never_rest_others",
                    "不知归队友物伤",
                    BuffTarget::OtherAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::Exact(Elem::Physical),
                    wp.vals[1],
                    20_000,
                ),
            );
        }
    }
    if wp.kind == WeaponProcKind::ThermiteCutter && wp.vals[0] > 0.0 {
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::shared_gear(
                "wpn_thermite_cutter_team_atk",
                "热熔切割器全队攻刃",
                BuffTarget::AllAllies,
                BuffStat::AtkPct,
                ElemFilter::All,
                wp.vals[0],
                15_000,
            ),
        );
    }
    // 甜心契约 (sk_wpn_lance_0017) Clause 1: Wearer recovers SP via skill -> stackable team ATK%
    if wp.kind == WeaponProcKind::SweetDeal && wp.vals[0] > 0.0 {
        let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
        let max_st = (wp.vals[3].round() as u8).clamp(1, 5);
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "wpn_sweet_deal_atk",
                "甜心契约全队攻刃",
                BuffTarget::AllAllies,
                BuffStat::AtkPct,
                ElemFilter::All,
                wp.vals[0],
                dur,
            )
            .with_stack_mode(BuffStackMode::SharedStack { max_stacks: max_st }),
        );
    }
}

pub fn on_heal_proc_gear_hooks(
    world: &mut WorldState,
    healer_slot: usize,
    squad: &[SquadSlotStatic],
    is_combo: bool,
    target_controller_only: bool,
) {
    let Some(s) = squad.get(healer_slot) else {
        return;
    };
    let now = world.clock.combat_ms;

    if s.panel.suit_passive.kind == SuitProcKind::Lynx && s.panel.suit_passive.val1 > 0.0 {
        let cr = world.runtime_crit_rate(healer_slot, squad);
        let red = (1.0 - cr) * s.panel.suit_passive.val1 + cr * s.panel.suit_passive.val2;
        upsert_buff(
            world,
            healer_slot as u8,
            &BuffRequest::shared_gear(
                SUIT_BUFF_LYNX_DMG_RED,
                "生物辅助全队减伤",
                BuffTarget::AllAllies,
                BuffStat::DmgReduction,
                ElemFilter::All,
                red,
                s.panel.suit_passive.dur_ms,
            ),
        );
    }

    let wp = &s.panel.weapon_passive;
    match wp.kind {
        WeaponProcKind::BedazzlingNightDebut if wp.vals[0] > 0.0 => {
            // 曜夜 (sk_wpn_lance_0014): ONLY triggers when an actual heal proc occurs!
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[2].round() as usize).clamp(1, 8);
            let ctrl = world.current_controller_slot() as usize;
            for (tidx, slot_state) in world.slots.iter_mut().enumerate().take(squad.len()) {
                if target_controller_only && tidx != ctrl {
                    continue;
                }
                let wrt = &mut slot_state.weapon_rt;
                wrt.bedazzling_night_debut_step_val =
                    wrt.bedazzling_night_debut_step_val.max(wp.vals[0]);
                wrt.bedazzling_night_debut_stacks
                    .add_stack(max_st, now, now + dur);
            }
        }
        WeaponProcKind::ChivalricVirtues if is_combo && wp.vals[0] > 0.0 => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                healer_slot as u8,
                &BuffRequest::shared_gear(
                    "wpn_chivalric_virtues_team_atk",
                    "骑士精神全队攻刃",
                    BuffTarget::AllAllies,
                    BuffStat::AtkPct,
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

pub(super) fn trigger_arts_burst_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
) {
    let now = world.clock.combat_ms;
    let s = &squad[slot_idx];
    let slot_u8 = slot_idx as u8;

    if s.panel.suit_passive.kind == SuitProcKind::DeepRampart
        && matches!(elem, Elem::Natural | Elem::Cryst)
    {
        let srt = &mut world.slots[slot_idx].suit_rt;
        if now >= srt.stacks.icd_until_ms {
            srt.stacks.icd_until_ms = now + 100;
            srt.stacks.add_stack(3, now, now + 20_000);
        }
    }

    let wp = &s.panel.weapon_passive;
    match wp.kind {
        WeaponProcKind::UmbraOfFrigidEventide => {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_umbra_of_frigid_eventide_arts",
                        "寒夜源石技艺",
                        BuffTarget::SelfOnly,
                        BuffStat::ArtsIntensity,
                        ElemFilter::All,
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_umbra_of_frigid_eventide_spell",
                        "寒夜法术增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::RaidComet if elem == Elem::Natural => {
            if wp.vals[1] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_raid_comet_spell",
                        "流星法伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
            if wp.vals[2] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_raid_comet_nat",
                        "流星自然增伤",
                        BuffTarget::AllAllies,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Natural),
                        wp.vals[2],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::SufferingsEnd if elem == Elem::Natural => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_sufferings_end_nat",
                        "苦难自然增伤",
                        BuffTarget::SelfOnly,
                        BuffStat::DmgBonus(SkillMask::ALL),
                        ElemFilter::Exact(Elem::Natural),
                        val,
                        15_000,
                    ),
                );
            }
        }
        // 甜心契约 (sk_wpn_lance_0017) Clause 2: Wearer triggers Arts Burst -> team Spell DMG%
        WeaponProcKind::SweetDeal if wp.vals[1] > 0.0 => {
            let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_sweet_deal_spell",
                    "甜心契约全队法伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    wp.vals[1],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

pub(super) fn trigger_weapon_on_arts_inflict_consumed(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
) {
    let now = world.clock.combat_ms;
    let s = &squad[slot_idx];
    let slot_u8 = slot_idx as u8;

    let wp = &s.panel.weapon_passive;
    let active_cast = world.slots[slot_idx].weapon_rt.active_cast_kind;
    match wp.kind {
        WeaponProcKind::BrigandsCalling => {
            // 落草 (sk_wpn_pistol_0011): strictly checks wearer's active cast kind!
            if matches!(
                active_cast,
                Some(HitSkillKind::Battle | HitSkillKind::Ultimate)
            ) {
                if wp.vals[0] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_brigands_calling_cryst",
                            "落草寒冷增伤",
                            BuffTarget::SelfOnly,
                            BuffStat::DmgBonus(SkillMask::ALL),
                            ElemFilter::Exact(Elem::Cryst),
                            wp.vals[0],
                            15_000,
                        ),
                    );
                }
                if wp.vals[1] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::shared_gear(
                            "wpn_brigands_calling_vuln",
                            "落草法术易伤",
                            BuffTarget::Enemy,
                            BuffStat::Vuln,
                            ElemFilter::AllSpell,
                            wp.vals[1],
                            15_000,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::LoneBarge => {
            let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            world.slots[slot_idx]
                .weapon_rt
                .stacks
                .add_stack(3, now, now + dur);
        }
        WeaponProcKind::DeliveryGuaranteed if wp.vals[0] + wp.vals[1] > 0.0 => {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_delivery_guaranteed_team",
                    "使命必达全队法伤",
                    BuffTarget::AllAllies,
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    wp.vals[0] + wp.vals[1],
                    15_000,
                ),
            );
        }
        WeaponProcKind::Clannibal
            if now >= world.slots[slot_idx].weapon_rt.clannibal_cd_until_ms =>
        {
            let cd = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            world.slots[slot_idx].weapon_rt.clannibal_cd_until_ms = now + cd;
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_clannibal_vuln",
                        "同类相食易伤",
                        BuffTarget::Enemy,
                        BuffStat::Vuln,
                        ElemFilter::AllSpell,
                        wp.vals[0],
                        dur,
                    ),
                );
            }
        }
        _ => {}
    }
}
