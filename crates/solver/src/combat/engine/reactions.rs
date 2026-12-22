use crate::combat::api::Elem;
use crate::combat::engine::damage::{deal_hit_damage, upsert_buff};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffKind, BuffRequest, BuffStackMode, CombatFact, ElemFilter, HitOrder,
    HitSkillKind, PhysAnomalyKind, StatusEffectKind, TargetEntityKind, TargetScope,
};

#[inline]
pub fn arts_anomaly_enhance(em: f64) -> f64 {
    if em <= 0.0 {
        0.0
    } else {
        (2.0 * em) / (em + 300.0)
    }
}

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
        wrt.active_cast_hongyuan_bonus = 0.0;
        wrt.cast_triggered_lianjiedian = false;
        wrt.cast_triggered_spell_vuln_wpn = false;
        wrt.cast_triggered_phys_vuln_wpn = false;
        if cast_kind == HitSkillKind::Combo
            && wrt.yuzhong_next_combo > 0.0
            && wrt.yuzhong_until_ms > now
        {
            wrt.active_cast_combo_bonus = wrt.yuzhong_next_combo;
            wrt.yuzhong_next_combo = 0.0;
            wrt.yuzhong_until_ms = 0;
        }
        if matches!(cast_kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
            && wrt.hongyuan_bonus > 0.0
            && wrt.hongyuan_until_ms > now
            && now > wrt.hongyuan_armed_at_ms
        {
            wrt.active_cast_hongyuan_bonus = wrt.hongyuan_bonus;
            wrt.hongyuan_bonus = 0.0;
            wrt.hongyuan_until_ms = 0;
            wrt.hongyuan_armed_at_ms = 0;
        }
        world.slots[slot_idx].suit_rt.cast_triggered_changxi = false;
    }

    // Team-wide suit on-cast trigger: 50式应龙 ("当小队内任意干员施放战技时，装备者的下一次连携技伤害+20%，最多叠加3层")
    if cast_kind == HitSkillKind::Battle {
        for (idx, member) in squad.iter().enumerate() {
            if member.panel.suit_passive.kind == SuitProcKind::Yinglong {
                upsert_buff(
                    world,
                    idx as u8,
                    &BuffRequest::new(
                        "suit_yinglong_next_combo",
                        "应龙连携增伤",
                        BuffKind::NextComboBonus,
                        ElemFilter::All,
                        member.panel.suit_passive.val1,
                        20_000,
                    )
                    .with_stack_mode(BuffStackMode::OwnerStack { max_stacks: 3 }),
                );
            }
        }
    }

    // Suit on-cast triggers
    match panel.suit_passive.kind {
        SuitProcKind::Niangu if matches!(cast_kind, HitSkillKind::Battle | HitSkillKind::Combo) => {
            let target_kind = if cast_kind == HitSkillKind::Battle {
                BuffKind::NextComboBonus
            } else {
                BuffKind::SelfBattleDmg
            };
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "suit_niangu_cross_skill",
                    "碾骨技能增伤",
                    target_kind,
                    ElemFilter::All,
                    panel.suit_passive.val1,
                    15_000,
                ),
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
                        BuffKind::SelfDmg,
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
                        BuffKind::TeamDmg,
                        ElemFilter::AllSpell,
                        wp.vals[0],
                        dur,
                    ),
                );
            }
        }
        WeaponProcKind::Suzhen if cast_kind == HitSkillKind::Ultimate => {
            let (wisd, will) = world.runtime_wisd_will(slot_idx, squad);
            if wisd >= will {
                if wp.vals[0] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_suzhen_self_spell",
                            "肃阵自身法伤",
                            BuffKind::SelfDmg,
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
                            "wpn_suzhen_vuln_wisd",
                            "肃阵法术脆弱",
                            BuffKind::EnemyVuln,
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
                        &BuffRequest::new(
                            "wpn_suzhen_others_atk",
                            "肃阵队友攻刃",
                            BuffKind::TeamOthersAtk,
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
                            "wpn_suzhen_vuln_will",
                            "肃阵法术脆弱",
                            BuffKind::EnemyVuln,
                            ElemFilter::AllSpell,
                            wp.vals[3],
                            20_000,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::Yiwang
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
                            "wpn_yiwang_u"
                        } else {
                            "wpn_yiwang_c"
                        },
                        "遗忘法术增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::AllSpell,
                        val,
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::Helafenge if cast_kind == HitSkillKind::Ultimate => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_helafenge_cryst",
                        "赫拉芬格寒冷增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Cryst),
                        val,
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::Rongzhu if cast_kind == HitSkillKind::Ultimate && wp.vals[0] > 0.0 => {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_rongzhu_norm",
                    "熔铸火焰普攻增伤",
                    BuffKind::SelfNormalAtk,
                    ElemFilter::All,
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        WeaponProcKind::Duhong if cast_kind == HitSkillKind::Ultimate => {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_duhong_atk",
                        "渡虹攻刃",
                        BuffKind::SelfAtk,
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
                        "wpn_duhong_fire",
                        "渡虹全队火伤",
                        BuffKind::TeamDmg,
                        ElemFilter::Exact(Elem::Fire),
                        wp.vals[1],
                        20_000,
                    ),
                );
            }
        }
        WeaponProcKind::ObjShushi if cast_kind == HitSkillKind::Combo && wp.vals[0] > 0.0 => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_obj_shushi_team",
                    "OBJ术识全队增伤",
                    BuffKind::TeamDmg,
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

fn try_trigger_changxi(world: &mut WorldState, owner_slot: u8, squad: &[SquadSlotStatic]) {
    let idx = owner_slot as usize;
    let Some(s) = squad.get(idx) else {
        return;
    };
    if s.panel.suit_passive.kind != SuitProcKind::Changxi {
        return;
    }
    if world.slots[idx].suit_rt.cast_triggered_changxi {
        return;
    }
    world.slots[idx].suit_rt.cast_triggered_changxi = true;
    upsert_buff(
        world,
        owner_slot,
        &BuffRequest::new(
            "suit_changxi_others_dmg",
            "长息队友增伤",
            BuffKind::TeamOthersDmg,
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
            try_trigger_changxi(world, owner_slot, squad);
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
    if matches!(req.kind, BuffKind::TeamAmp | BuffKind::EnemyVuln) {
        try_trigger_changxi(world, owner_slot, squad);
    }

    let wp = &s.panel.weapon_passive;
    let active_cast = world.slots[idx].weapon_rt.active_cast_kind;

    let is_spell_vuln = req.kind == BuffKind::EnemyVuln && req.elem_filter.matches_any_spell();
    let is_phys_vuln = req.kind == BuffKind::EnemyVuln && req.elem_filter.matches(Elem::Physical);

    // 联结点 (sk_wpn_funnel_0018): combo skill applies spell infliction OR spell vulnerability (deduped once per cast!)
    if is_spell_vuln
        && wp.kind == WeaponProcKind::Lianjiedian
        && active_cast == Some(HitSkillKind::Combo)
        && !world.slots[idx].weapon_rt.cast_triggered_lianjiedian
    {
        world.slots[idx].weapon_rt.cast_triggered_lianjiedian = true;
        world.slots[idx]
            .weapon_rt
            .stacks
            .add_stack(2, now, now + 20_000);
    }

    // 苍溟 / 爆破: spell vulnerability applied
    if is_spell_vuln
        && matches!(wp.kind, WeaponProcKind::Cangming | WeaponProcKind::Baopo)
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
                BuffKind::EnemyVuln,
                ElemFilter::AllSpell,
                wp.vals[0],
                15_000,
            ),
        );
    }

    // 余众 / 扶山: physical vulnerability applied
    if is_phys_vuln && !world.slots[idx].weapon_rt.cast_triggered_phys_vuln_wpn {
        world.slots[idx].weapon_rt.cast_triggered_phys_vuln_wpn = true;
        if wp.kind == WeaponProcKind::Yuzhong {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    owner_slot,
                    &BuffRequest::shared_gear(
                        "wpn_yuzhong_vuln",
                        "余众易伤",
                        BuffKind::EnemyVuln,
                        ElemFilter::All,
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.vals[1] > 0.0 {
                world.slots[idx].weapon_rt.yuzhong_next_combo = wp.vals[1];
                world.slots[idx].weapon_rt.yuzhong_until_ms = now + 20_000;
            }
        }
        if active_cast == Some(HitSkillKind::Battle)
            && wp.kind == WeaponProcKind::Fushan
            && wp.vals[2] > 0.0
        {
            let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                owner_slot,
                &BuffRequest::new(
                    "wpn_fushan_vuln_attr",
                    "扶山全属性",
                    BuffKind::SelfAllAttrPct,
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
    if s.panel.suit_passive.kind == SuitProcKind::Tuohuang {
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::shared_gear(
                "suit_tuohuang_team_dmg",
                "拓荒全队增伤",
                BuffKind::TeamDmg,
                ElemFilter::All,
                s.panel.suit_passive.val1,
                s.panel.suit_passive.dur_ms,
            ),
        );
    }
    let wp = &s.panel.weapon_passive;
    if wp.kind == WeaponProcKind::Buzhigui {
        if wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_buzhigui_self",
                    "不知归自身物伤",
                    BuffKind::SelfDmg,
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
                    "wpn_buzhigui_others",
                    "不知归队友物伤",
                    BuffKind::TeamOthersDmgStack,
                    ElemFilter::Exact(Elem::Physical),
                    wp.vals[1],
                    20_000,
                ),
            );
        }
    }
    if wp.kind == WeaponProcKind::Rerong && wp.vals[0] > 0.0 {
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::shared_gear(
                "wpn_rerong_team_atk",
                "热熔切割器全队攻刃",
                BuffKind::TeamAtk,
                ElemFilter::All,
                wp.vals[0],
                15_000,
            ),
        );
    }
    // 甜心契约 (sk_wpn_lance_0017) Clause 1: Wearer recovers SP via skill -> stackable team ATK%
    if wp.kind == WeaponProcKind::Sweetdeal && wp.vals[0] > 0.0 {
        let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
        let max_st = (wp.vals[3].round() as u8).clamp(1, 5);
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "wpn_sweetdeal_atk",
                "甜心契约全队攻刃",
                BuffKind::TeamAtkStack,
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

    if s.panel.suit_passive.kind == SuitProcKind::Heal01 && s.panel.suit_passive.val1 > 0.0 {
        let cr = world.runtime_crit_rate(healer_slot, squad);
        let red = (1.0 - cr) * s.panel.suit_passive.val1 + cr * s.panel.suit_passive.val2;
        upsert_buff(
            world,
            healer_slot as u8,
            &BuffRequest::shared_gear(
                "suit_heal01_dmg_red",
                "生物辅助全队减伤",
                BuffKind::TeamDmgReduction,
                ElemFilter::All,
                red,
                s.panel.suit_passive.dur_ms,
            ),
        );
    }

    let wp = &s.panel.weapon_passive;
    match wp.kind {
        WeaponProcKind::Yaoye if wp.vals[0] > 0.0 => {
            // 曜夜 (sk_wpn_lance_0014): ONLY triggers when an actual heal proc occurs!
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[2].round() as usize).clamp(1, 8);
            let ctrl = world.current_controller_slot() as usize;
            for tidx in 0..squad.len() {
                if target_controller_only && tidx != ctrl {
                    continue;
                }
                let wrt = &mut world.slots[tidx].weapon_rt;
                wrt.yaoye_step_val = wrt.yaoye_step_val.max(wp.vals[0]);
                wrt.yaoye_stacks.add_stack(max_st, now, now + dur);
            }
        }
        WeaponProcKind::Knight if is_combo && wp.vals[0] > 0.0 => {
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                healer_slot as u8,
                &BuffRequest::shared_gear(
                    "wpn_knight_team_atk",
                    "骑士精神全队攻刃",
                    BuffKind::TeamAtk,
                    ElemFilter::All,
                    wp.vals[0],
                    dur,
                ),
            );
        }
        _ => {}
    }
}

fn trigger_arts_burst_gear(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
) {
    let now = world.clock.combat_ms;
    let s = &squad[slot_idx];
    let slot_u8 = slot_idx as u8;

    if s.panel.suit_passive.kind == SuitProcKind::Xianguan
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
        WeaponProcKind::Hanye => {
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_hanye_arts",
                        "寒夜源石技艺",
                        BuffKind::SelfArts,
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
                        "wpn_hanye_spell",
                        "寒夜法术增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::Meteor if elem == Elem::Natural => {
            if wp.vals[1] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_meteor_spell",
                        "流星法伤",
                        BuffKind::TeamDmg,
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
                        "wpn_meteor_nat",
                        "流星自然增伤",
                        BuffKind::TeamDmg,
                        ElemFilter::Exact(Elem::Natural),
                        wp.vals[2],
                        15_000,
                    ),
                );
            }
        }
        WeaponProcKind::Kunan if elem == Elem::Natural => {
            let val = wp.vals[0] + wp.vals[1];
            if val > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "wpn_kunan_nat",
                        "苦难自然增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Natural),
                        val,
                        15_000,
                    ),
                );
            }
        }
        // 甜心契约 (sk_wpn_lance_0017) Clause 2: Wearer triggers Arts Burst -> team Spell DMG%
        WeaponProcKind::Sweetdeal => {
            if wp.vals[1] > 0.0 {
                let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_sweetdeal_spell",
                        "甜心契约全队法伤",
                        BuffKind::TeamDmg,
                        ElemFilter::AllSpell,
                        wp.vals[1],
                        dur,
                    ),
                );
            }
        }
        _ => {}
    }
}

fn trigger_weapon_on_arts_inflict_consumed(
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
        WeaponProcKind::Luocao => {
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
                            "wpn_luocao_cryst",
                            "落草寒冷增伤",
                            BuffKind::SelfDmg,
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
                            "wpn_luocao_vuln",
                            "落草法术易伤",
                            BuffKind::EnemyVuln,
                            ElemFilter::AllSpell,
                            wp.vals[1],
                            15_000,
                        ),
                    );
                }
            }
        }
        WeaponProcKind::Guzhou => {
            let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            world.slots[slot_idx]
                .weapon_rt
                .stacks
                .add_stack(3, now, now + dur);
        }
        WeaponProcKind::Shiming if wp.vals[0] + wp.vals[1] > 0.0 => {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_shiming_team",
                    "使命必达全队法伤",
                    BuffKind::TeamDmg,
                    ElemFilter::AllSpell,
                    wp.vals[0] + wp.vals[1],
                    15_000,
                ),
            );
        }
        WeaponProcKind::Tonglei if now >= world.slots[slot_idx].weapon_rt.tonglei_cd_until_ms => {
            let cd = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            world.slots[slot_idx].weapon_rt.tonglei_cd_until_ms = now + cd;
            if wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_tonglei_vuln",
                        "同类相食易伤",
                        BuffKind::EnemyVuln,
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

#[inline]
fn mirror_extra_forced_anomaly(
    world: &mut WorldState,
    kind: ArtsAnomalyKind,
    dur_ms: u64,
    scope: TargetScope,
) {
    if world.target.target_count <= 1 || scope != TargetScope::Aoe {
        return;
    }
    let now = world.clock.combat_ms;
    match kind {
        ArtsAnomalyKind::Burning => {
            world.target.extra_burning_until_ms =
                world.target.extra_burning_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::Conduct => {
            world.target.extra_conduct_until_ms =
                world.target.extra_conduct_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::Frozen => {
            world.target.extra_frozen_until_ms =
                world.target.extra_frozen_until_ms.max(now + dur_ms.max(6_000));
        }
        ArtsAnomalyKind::Corrupt => {
            world.target.extra_corrupt_until_ms =
                world.target.extra_corrupt_until_ms.max(now + dur_ms);
        }
        ArtsAnomalyKind::NaturalBurst => {}
    }
}

#[inline]
fn mirror_extra_arts_infliction(world: &mut WorldState, elem: Elem, scope: TargetScope) {
    if world.target.target_count <= 1 || scope != TargetScope::Aoe {
        return;
    }
    if world.target.extra_inflict_stacks == 0 || world.target.extra_inflict_elem.is_none() {
        world.target.extra_inflict_elem = Some(elem);
        world.target.extra_inflict_stacks = 1;
        return;
    }
    if world.target.extra_inflict_elem == Some(elem) {
        world.target.extra_inflict_stacks = (world.target.extra_inflict_stacks + 1).min(4);
        return;
    }
    // Cross-element Arts Anomaly on extra targets (status-only mirror; no extra damage/facts)
    world.target.extra_inflict_elem = None;
    world.target.extra_inflict_stacks = 0;
    let (anom_kind, dur_ms) = match elem {
        Elem::Fire => (ArtsAnomalyKind::Burning, 10_000),
        Elem::Pulse => (ArtsAnomalyKind::Conduct, 10_000),
        Elem::Cryst => (ArtsAnomalyKind::Frozen, 6_000),
        _ => (ArtsAnomalyKind::Corrupt, 12_000),
    };
    mirror_extra_forced_anomaly(world, anom_kind, dur_ms, TargetScope::Aoe);
}

pub fn trigger_forced_arts_anomaly(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    kind: ArtsAnomalyKind,
    dur_ms: u64,
    enh_rate: f64,
    extra_levels: u8,
    from_battle: bool,
    scope: TargetScope,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    mirror_extra_forced_anomaly(world, kind, dur_ms, scope);
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    let em = world.runtime_arts_intensity(slot_idx, squad);
    let enh = arts_anomaly_enhance(em);
    let wp = &s.panel.weapon_passive;

    if kind == ArtsAnomalyKind::NaturalBurst {
        trigger_arts_burst_gear(world, slot_idx, squad, Elem::Natural);
        pending_facts.push(CombatFact::ArtsAnomalyApplied {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::NaturalBurst,
            levels: 1,
        });
        let hit = HitOrder::new(
            Elem::Natural,
            1.6 * enh_rate,
            HitSkillKind::Other,
            "法术爆发",
            0.0,
        );
        return deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts);
    }

    match kind {
        ArtsAnomalyKind::Burning => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            world.target.burning_until_ms = world.target.burning_until_ms.max(now + dur_ms);
            world.target.burning_vuln = 0.12 * (1.0 + enh);
            if s.panel.suit_passive.kind == SuitProcKind::Donghuoyong {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_donghuo_fire",
                        "动火用灼热增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Fire),
                        s.panel.suit_passive.val1,
                        10_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::Baiyexinxing {
                let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
                if wp.vals[0] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_baiye_spell",
                            "白夜新星法伤",
                            BuffKind::SelfDmg,
                            ElemFilter::AllSpell,
                            wp.vals[0],
                            bdur,
                        ),
                    );
                }
                if wp.vals[1] > 0.0 {
                    upsert_buff(
                        world,
                        slot_u8,
                        &BuffRequest::new(
                            "wpn_baiye_arts",
                            "白夜新星技艺",
                            BuffKind::SelfArts,
                            ElemFilter::All,
                            wp.vals[1],
                            bdur,
                        ),
                    );
                }
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Burning,
                levels: 1,
            });
            let hit = HitOrder::new(
                Elem::Fire,
                2.2 * enh_rate,
                HitSkillKind::Other,
                "燃烧反应",
                0.0,
            );
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Conduct => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.conduct_until_ms > now;
            world.target.conduct_level = if was_active {
                (world.target.conduct_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world.target.conduct_until_ms = world.target.conduct_until_ms.max(now + dur_ms);
            world.target.conduct_vuln =
                (0.12 + 0.04 * ((world.target.conduct_level - 1) as f64)) * (1.0 + enh);

            if s.panel.suit_passive.kind == SuitProcKind::Maichongshi {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_maichong_pulse",
                        "脉冲式电磁增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Pulse),
                        s.panel.suit_passive.val1,
                        10_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::Mishihuangye && wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_mishi_phys",
                        "迷失荒野物伤",
                        BuffKind::TeamDmg,
                        ElemFilter::Exact(Elem::Physical),
                        wp.vals[0],
                        15_000,
                    ),
                );
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_mishi_pulse",
                        "迷失荒野电伤",
                        BuffKind::TeamDmg,
                        ElemFilter::Exact(Elem::Pulse),
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if wp.kind == WeaponProcKind::Huanyue && wp.vals[0] > 0.0 {
                let bdur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_huanyue_atk",
                        "幻月全队攻刃",
                        BuffKind::TeamAtk,
                        ElemFilter::All,
                        wp.vals[0],
                        bdur,
                    ),
                );
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Conduct,
                levels: world.target.conduct_level,
            });
            let hit = HitOrder::new(Elem::Pulse, 1.4, HitSkillKind::Other, "导电反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Frozen => {
            world.target.frozen_until_ms =
                world.target.frozen_until_ms.max(now + dur_ms.max(6_000));
            if wp.kind == WeaponProcKind::Hongyuan && wp.vals[0] > 0.0 {
                let bdur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
                let wrt = &mut world.slots[slot_idx].weapon_rt;
                wrt.hongyuan_bonus = wp.vals[0];
                wrt.hongyuan_until_ms = now + bdur;
                wrt.hongyuan_armed_at_ms = now;
            }
            if from_battle && wp.kind == WeaponProcKind::Zhulin && wp.vals[0] > 0.0 {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::shared_gear(
                        "wpn_zhulin_vuln",
                        "竹林寒冷脆弱",
                        BuffKind::EnemyVuln,
                        ElemFilter::Exact(Elem::Cryst),
                        wp.vals[0],
                        15_000,
                    ),
                );
            }
            if s.panel.suit_passive.kind == SuitProcKind::Maichongshi {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_maichong_cryst",
                        "脉冲式寒冷增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Cryst),
                        s.panel.suit_passive.val2,
                        10_000,
                    ),
                );
            }
            pending_facts.push(CombatFact::TargetControlApplied {
                source_slot: slot_u8,
            });
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Frozen,
                levels: 1,
            });
            let hit = HitOrder::new(Elem::Cryst, 1.5, HitSkillKind::Other, "冻结反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
        ArtsAnomalyKind::Corrupt | ArtsAnomalyKind::NaturalBurst => {
            world.slots[slot_idx].stats.anomaly_procs += 1;
            let step_lv = (1 + extra_levels).max(1);
            let was_active = world.target.corrupt_until_ms > now;
            if !was_active {
                world.target.corrupt_shred = 0.0;
            }
            world.target.corrupt_level = if was_active {
                (world.target.corrupt_level + step_lv).min(4)
            } else {
                step_lv.min(4)
            };
            world.target.corrupt_until_ms = world.target.corrupt_until_ms.max(now + dur_ms);
            world.target.corrupt_shred = world
                .target
                .corrupt_shred
                .max((12.0 * (1.0 + enh) * enh_rate).round());
            if s.panel.suit_passive.kind == SuitProcKind::Donghuoyong {
                upsert_buff(
                    world,
                    slot_u8,
                    &BuffRequest::new(
                        "suit_donghuo_nat",
                        "动火用自然增伤",
                        BuffKind::SelfDmg,
                        ElemFilter::Exact(Elem::Natural),
                        s.panel.suit_passive.val2,
                        10_000,
                    ),
                );
            }
            pending_facts.push(CombatFact::ArtsAnomalyApplied {
                source_slot: slot_u8,
                kind: ArtsAnomalyKind::Corrupt,
                levels: world.target.corrupt_level,
            });
            let hit = HitOrder::new(Elem::Natural, 1.4, HitSkillKind::Other, "腐蚀反应", 0.0);
            deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts)
        }
    }
}

pub fn apply_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    elem: Elem,
    from_battle: bool,
    scope: TargetScope,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    mirror_extra_arts_infliction(world, elem, scope);
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    world.target.last_arts_elem = Some(elem);

    // Weapon on-arts-infliction hooks (deduped with on_buff_applied_gear_hooks per cast!)
    let wp = &s.panel.weapon_passive;
    let active_cast = world.slots[slot_idx].weapon_rt.active_cast_kind;
    if wp.kind == WeaponProcKind::Lianjiedian
        && active_cast == Some(HitSkillKind::Combo)
        && !world.slots[slot_idx].weapon_rt.cast_triggered_lianjiedian
    {
        world.slots[slot_idx].weapon_rt.cast_triggered_lianjiedian = true;
        world.slots[slot_idx]
            .weapon_rt
            .stacks
            .add_stack(2, now, now + 20_000);
    }
    if wp.kind == WeaponProcKind::Yaowang {
        if wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_yaowang_team_dmg",
                    "遥望全队增伤",
                    BuffKind::TeamDmg,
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
                    "wpn_yaowang_arts",
                    "遥望源石技艺",
                    BuffKind::SelfArts,
                    ElemFilter::All,
                    wp.vals[1],
                    15_000,
                ),
            );
        }
    }

    if world.target.inflict_stacks == 0 || world.target.inflict_elem.is_none() {
        world.target.inflict_elem = Some(elem);
        world.target.inflict_stacks = 1;
        pending_facts.push(CombatFact::ArtsInflictionApplied {
            source_slot: slot_u8,
            elem,
            new_stacks: 1,
        });
        return 0.0;
    }

    if world.target.inflict_elem == Some(elem) {
        let new_stacks = (world.target.inflict_stacks + 1).min(4);
        world.target.inflict_stacks = new_stacks;
        pending_facts.push(CombatFact::ArtsInflictionApplied {
            source_slot: slot_u8,
            elem,
            new_stacks,
        });
        pending_facts.push(CombatFact::SpellBurstTriggered {
            source_slot: slot_u8,
            elem,
            stacks: new_stacks,
        });
        if s.panel.suit_passive.kind == SuitProcKind::Chaoyong && new_stacks >= 2 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "suit_chaoyong_spell",
                    "潮涌法术增伤",
                    BuffKind::SelfDmg,
                    ElemFilter::AllSpell,
                    s.panel.suit_passive.val2,
                    15_000,
                ),
            );
        }
        trigger_arts_burst_gear(world, slot_idx, squad, elem);
        let hit = HitOrder::new(elem, 1.6, HitSkillKind::Other, "法术爆发", 0.0);
        return deal_hit_damage(world, slot_idx, squad, &hit, true, pending_facts);
    }

    // Cross-element Arts Anomaly! Consumes existing infliction stacks and triggers anomaly of `elem`
    let prev_elem = world.target.inflict_elem.unwrap_or(elem);
    let consumed = world.target.inflict_stacks;
    world.target.inflict_elem = None;
    world.target.inflict_stacks = 0;

    pending_facts.push(CombatFact::ArtsInflictionApplied {
        source_slot: slot_u8,
        elem,
        new_stacks: 0,
    });
    pending_facts.push(CombatFact::ArtsInflictionConsumed {
        source_slot: slot_u8,
        elem: prev_elem,
        consumed_stacks: consumed,
    });
    trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);

    let (anom_kind, dur_ms) = match elem {
        Elem::Fire => (ArtsAnomalyKind::Burning, 10_000),
        Elem::Pulse => (ArtsAnomalyKind::Conduct, 10_000),
        Elem::Cryst => (ArtsAnomalyKind::Frozen, 6_000),
        _ => (ArtsAnomalyKind::Corrupt, 12_000),
    };
    trigger_forced_arts_anomaly(
        world,
        slot_idx,
        squad,
        anom_kind,
        dur_ms,
        1.0,
        consumed.saturating_sub(1),
        from_battle,
        TargetScope::Single,
        pending_facts,
    )
}

pub fn consume_arts_infliction(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    filter: Option<Elem>,
    max_stacks: u8,
    emit_consume_fact: bool,
    scope: TargetScope,
    pending_facts: &mut Vec<CombatFact>,
) {
    let mut extra_consumed = 0u8;
    let mut extra_elem_consumed: Option<Elem> = None;
    if world.target.target_count > 1
        && scope == TargetScope::Aoe
        && world.target.extra_inflict_stacks > 0
        && let Some(e_elem) = world.target.extra_inflict_elem
        && filter.is_none_or(|f| f == e_elem)
    {
        extra_consumed = world
            .target
            .extra_inflict_stacks
            .saturating_mul(world.target.target_count.saturating_sub(1));
        extra_elem_consumed = Some(e_elem);
        world.target.extra_inflict_stacks = 0;
        world.target.extra_inflict_elem = None;
    }

    let mut primary_consumed = 0u8;
    let mut primary_elem_consumed: Option<Elem> = None;
    if world.target.inflict_stacks > 0
        && let Some(cur_elem) = world.target.inflict_elem
        && filter.is_none_or(|f| f == cur_elem)
    {
        primary_consumed = if max_stacks == 0 || max_stacks >= world.target.inflict_stacks {
            let c = world.target.inflict_stacks;
            world.target.inflict_stacks = 0;
            world.target.inflict_elem = None;
            c
        } else {
            world.target.inflict_stacks -= max_stacks;
            max_stacks
        };
        primary_elem_consumed = Some(cur_elem);
    }

    let total_consumed = primary_consumed.saturating_add(extra_consumed);
    if total_consumed == 0 {
        return;
    }
    trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
    if emit_consume_fact
        && let Some(elem) = primary_elem_consumed.or(extra_elem_consumed)
    {
        pending_facts.push(CombatFact::ArtsInflictionConsumed {
            source_slot: slot_idx as u8,
            elem,
            consumed_stacks: total_consumed.min(4),
        });
    }
}

pub fn consume_arts_anomalies(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    burning: bool,
    conduct: bool,
    frozen: bool,
    corrupt: bool,
    _from_battle: bool,
    pending_facts: &mut Vec<CombatFact>,
) {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;

    if burning && world.target.burning_until_ms > now {
        world.target.burning_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::Burning,
            levels: 1,
        });
    }
    if conduct && world.target.conduct_until_ms > now {
        let lv = world.target.conduct_level.max(1);
        world.target.conduct_until_ms = 0;
        world.target.conduct_level = 0;
        world.buffs.retain(|b| b.kind != BuffKind::TargetConductOmni);
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        if squad[slot_idx].panel.suit_passive.kind == SuitProcKind::Rangliu {
            let st = &mut world.slots[slot_idx].suit_rt.stacks;
            for _ in 0..lv {
                st.add_stack(3, now, now + 25_000);
            }
        }
        let wp = &squad[slot_idx].panel.weapon_passive;
        if wp.kind == WeaponProcKind::Huanyue && wp.vals[1] > 0.0 {
            let bdur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_huanyue_pulse",
                    "幻月电磁增伤",
                    BuffKind::SelfDmg,
                    ElemFilter::Exact(Elem::Pulse),
                    wp.vals[1],
                    bdur,
                ),
            );
        }
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::Conduct,
            levels: lv,
        });
    }
    if frozen && world.target.frozen_until_ms > now {
        world.target.frozen_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::Frozen,
            levels: 1,
        });
    }
    if corrupt && world.target.corrupt_until_ms > now {
        let lv = world.target.corrupt_level.max(1);
        world.target.corrupt_until_ms = 0;
        world.target.corrupt_level = 0;
        world.target.corrupt_shred = 0.0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        if squad[slot_idx].panel.suit_passive.kind == SuitProcKind::Rangliu {
            let st = &mut world.slots[slot_idx].suit_rt.stacks;
            for _ in 0..lv {
                st.add_stack(3, now, now + 25_000);
            }
        }
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::Corrupt,
            levels: lv,
        });
    }
}

pub fn apply_phys_anomaly(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    kind: PhysAnomalyKind,
    applied_cc: bool,
    from_battle: bool,
    crush_mult_scale: f64,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let s = &squad[slot_idx];
    let wp = &s.panel.weapon_passive;
    let enh = arts_anomaly_enhance(world.runtime_arts_intensity(slot_idx, squad));

    // Weapon on-phys-anomaly hooks
    if wp.kind == WeaponProcKind::Gangtieyuyin {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        let icd = (wp.vals[3].max(0.05) * 1000.0).round() as u64;
        if now >= wrt.stacks.icd_until_ms {
            wrt.stacks.icd_until_ms = now + icd;
            let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
            let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
            wrt.stacks.add_stack(max_st, now, now + dur);
        }
    }
    if wp.kind == WeaponProcKind::Huanxiang {
        let dur = (wp.vals[1].max(5.0) * 1000.0).round() as u64;
        let max_st = (wp.vals[2].round() as usize).clamp(1, 5);
        world.slots[slot_idx]
            .weapon_rt
            .stacks
            .add_stack(max_st, now, now + dur);
    }

    if applied_cc {
        pending_facts.push(CombatFact::TargetControlApplied {
            source_slot: slot_u8,
        });
    }

    let mut total_dmg = 0.0;

    // 1. Shatter if target is Frozen
    if world.target.frozen_until_ms > now {
        world.target.frozen_until_ms = 0;
        trigger_weapon_on_arts_inflict_consumed(world, slot_idx, squad);
        pending_facts.push(CombatFact::ArtsAnomalyConsumed {
            source_slot: slot_u8,
            kind: ArtsAnomalyKind::Frozen,
            levels: 1,
        });
        let shatter_hit = HitOrder::new(Elem::Physical, 2.4, HitSkillKind::Other, "碎冰反应", 0.0);
        total_dmg += deal_hit_damage(world, slot_idx, squad, &shatter_hit, true, pending_facts);
    }

    // 2. Originium Crystal shatter (handled by operator listener via OriginiumCrystalShattered fact!)
    let crystal_bit = TargetEntityKind::OriginiumCrystal.bit();
    let had_crystal = (world.target.entities_mask & crystal_bit) != 0;
    if had_crystal {
        world.target.entities_mask &= !crystal_bit;
        pending_facts.push(CombatFact::OriginiumCrystalShattered {
            breaker_slot: slot_u8,
        });
    }

    // 3. Official rule: 0-Break enemy hit by ANY physical anomaly enters 1 stack Break
    if kind == PhysAnomalyKind::Break || world.target.break_stacks == 0 {
        let new_stacks = (world.target.break_stacks + 1).min(4);
        world.target.break_stacks = new_stacks;

        if s.panel.suit_passive.kind == SuitProcKind::Qingchaoyu {
            world.slots[slot_idx]
                .suit_rt
                .stacks
                .add_stack(4, now, now + 15_000);
        }
        if wp.kind == WeaponProcKind::Mingri && wp.vals[0] > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::shared_gear(
                    "wpn_mingri_team",
                    "明日全队增伤",
                    BuffKind::TeamDmg,
                    ElemFilter::All,
                    wp.vals[0],
                    20_000,
                ),
            );
        }
        if from_battle && wp.kind == WeaponProcKind::Fushan && wp.vals[1] > 0.0 {
            let dur = (wp.vals[3].max(5.0) * 1000.0).round() as u64;
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_fushan_break_attr",
                    "扶山全属性",
                    BuffKind::SelfAllAttrPct,
                    ElemFilter::All,
                    wp.vals[1],
                    dur,
                ),
            );
        }

        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Break,
            new_break_stacks: new_stacks,
            consumed_break_stacks: 0,
            applied_cc,
        });

        total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
        return total_dmg;
    }

    // 4. Consuming existing Break stacks (`Crush` or `Fracture`)
    let consumed = world.target.break_stacks.max(1);
    world.target.break_stacks = 0;

    if wp.kind == WeaponProcKind::Xianhe && (wp.vals[0] > 0.0 || wp.vals[1] > 0.0) {
        let self_val = wp.vals[0] + wp.vals[1] * (consumed as f64);
        let dur = (wp.vals[2].max(5.0) * 1000.0).round() as u64;
        if self_val > 0.0 {
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_xianhe_self_atk",
                    "显赫自身攻刃",
                    BuffKind::SelfAtk,
                    ElemFilter::All,
                    self_val,
                    dur,
                ),
            );
            upsert_buff(
                world,
                slot_u8,
                &BuffRequest::new(
                    "wpn_xianhe_others_atk",
                    "显赫队友攻刃",
                    BuffKind::TeamOthersAtk,
                    ElemFilter::All,
                    self_val * 0.5,
                    dur,
                ),
            );
        }
    }

    if s.panel.suit_passive.kind == SuitProcKind::Jiufeng {
        let has_sp =
            world.target.stagger_until_ms > now || had_crystal || world.has_phys_vuln_active();
        let val = s.panel.suit_passive.val1
            * (consumed as f64)
            * if has_sp {
                s.panel.suit_passive.val2
            } else {
                1.0
            };
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "suit_jiufeng_phys",
                "旧锋物理增伤",
                BuffKind::SelfDmg,
                ElemFilter::Exact(Elem::Physical),
                val,
                20_000,
            ),
        );
    }

    if kind == PhysAnomalyKind::Fracture {
        world.slots[slot_idx].stats.anomaly_procs += 1;
        world.target.fracture_until_ms = now + 15_000;
        world.target.fracture_vuln = (0.12 + 0.04 * ((consumed - 1) as f64)) * (1.0 + enh);
        pending_facts.push(CombatFact::PhysAnomalyApplied {
            source_slot: slot_u8,
            kind: PhysAnomalyKind::Fracture,
            new_break_stacks: 0,
            consumed_break_stacks: consumed,
            applied_cc,
        });
        let frac_hit = HitOrder::new(
            Elem::Physical,
            0.5 * (1.0 + consumed as f64),
            HitSkillKind::Other,
            "碎甲反应",
            0.0,
        );
        total_dmg += deal_hit_damage(world, slot_idx, squad, &frac_hit, true, pending_facts);
        total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
        return total_dmg;
    }

    // Crush (`猛击`)
    if wp.kind == WeaponProcKind::Chiying && (wp.vals[2] > 0.0 || wp.vals[3] > 0.0) {
        let bonus = wp.vals[2] + wp.vals[3] * (consumed as f64);
        let dur = (wp.vals[4].max(5.0) * 1000.0).round() as u64;
        upsert_buff(
            world,
            slot_u8,
            &BuffRequest::new(
                "wpn_chiying_phys",
                "赤影物理增伤",
                BuffKind::SelfDmg,
                ElemFilter::Exact(Elem::Physical),
                bonus,
                dur,
            ),
        );
    }

    pending_facts.push(CombatFact::PhysAnomalyApplied {
        source_slot: slot_u8,
        kind: PhysAnomalyKind::Crush,
        new_break_stacks: 0,
        consumed_break_stacks: consumed,
        applied_cc,
    });

    let mut extra_crush_scale = 1.0_f64;
    let mut had_crush_scale = false;
    for b in &world.buffs {
        if b.expires_combat_ms > now && b.kind == BuffKind::NextCrushScale {
            extra_crush_scale = extra_crush_scale.max(b.value);
            had_crush_scale = true;
        }
    }
    if had_crush_scale {
        world.buffs.retain(|b| b.kind != BuffKind::NextCrushScale);
    }

    let crush_m =
        1.5 * (1.0 + consumed as f64) * crush_mult_scale.max(0.1) * extra_crush_scale.max(1.0);
    let crush_hit = HitOrder::new(
        Elem::Physical,
        crush_m,
        HitSkillKind::Other,
        "猛击反应",
        0.0,
    );
    total_dmg += deal_hit_damage(world, slot_idx, squad, &crush_hit, true, pending_facts);
    total_dmg += trigger_extra_phys_anomaly_hits(world, slot_idx, squad, pending_facts);
    total_dmg
}

fn trigger_extra_phys_anomaly_hits(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    let now = world.clock.combat_ms;
    let s = &squad[slot_idx];
    let mut dmg = 0.0;

    if s.panel.weapon_passive.kind == WeaponProcKind::Xiaoyong
        && s.panel.weapon_passive.vals[0] > 0.0
    {
        let hit = HitOrder::new(
            Elem::Physical,
            s.panel.weapon_passive.vals[0],
            HitSkillKind::Other,
            "骁勇追击",
            0.0,
        );
        dmg += deal_hit_damage(world, slot_idx, squad, &hit, false, pending_facts);
    }

    if s.panel.suit_passive.kind == SuitProcKind::Zhongzhuang
        && now >= world.slots[slot_idx].suit_rt.zhongzhuang_cd_until_ms
    {
        world.slots[slot_idx].suit_rt.zhongzhuang_cd_until_ms = now + 8_000;
        let hit = HitOrder::new(
            Elem::Physical,
            s.panel.suit_passive.val1,
            HitSkillKind::Other,
            "重装震击",
            s.panel.suit_passive.val2,
        );
        dmg += deal_hit_damage(world, slot_idx, squad, &hit, false, pending_facts);
    }
    dmg
}
