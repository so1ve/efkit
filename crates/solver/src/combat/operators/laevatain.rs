use crate::combat::api::{Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, CombatFact, CompileView,
    CompiledSkillLabels, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, MoveBlock, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TeamStaticView, TargetScope, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub molten: u8,
    pub twilight_expires_ms: u64,
    pub ignore_fire_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleHit,
    ComboHit,
    UltEnterTwilight,
    AbsorbFire,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_molten_label: &'static str,
    battle_ult_label: &'static str,
    battle_finisher_label: &'static str,
    base_chain: AttackChainSpec,
    twilight_chain: AttackChainSpec,
    base_battle_mult: f64,
    molten_extra_mult: f64,
    molten_usp: f64,
    ult_battle_mult: f64,
    ult_molten_extra_mult: f64,
    burn_dur_ms: u64,
    burn_extra_scaling: f64,
    sp_return: f64,
    ignore_fire_res: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    combo_usp_2: f64,
    combo_usp_3: f64,
    ult_cd_ms: u64,
    ult_open_mult: f64,
    ult_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Laevatain;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let b_ult = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p5_atk_scale = if view.potential >= 5 { 1.2 } else { 1.0 };
        let mut u_stages = [AttackStageSpec {
            duration_combat_ms: 560,
            hit_offset_combat_ms: 340,
            elem: Elem::Fire,
            mult: 1.5,
            poise: 0.0,
            sp_gain_milli: 0,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        }; 6];
        let durs = [520u32, 580, 620, 740];
        for i in 1..=4 {
            let sub = view.bb(SkillSlotKey::Ultimate, i);
            let m = bb_val(&sub, "display_atk_scale", bb_val(&sub, "atk_scale", 2.0)) * p5_atk_scale;
            let is_last = i == 4;
            u_stages[i - 1] = AttackStageSpec {
                duration_combat_ms: durs[i - 1],
                hit_offset_combat_ms: (durs[i - 1] * 60) / 100,
                elem: Elem::Fire,
                mult: m,
                poise: if is_last {
                    bb_val(&sub, "poise", 24.0)
                } else {
                    0.0
                },
                sp_gain_milli: if is_last {
                    (bb_val(&sub, "atb", 22.0) * 1000.0).round() as i64
                } else {
                    0
                },
                is_final_strike: is_last,
                extra_dmg_bonus: 0.0,
                hit_segments: if i == 2 || i == 4 { 2 } else { 1 },
            };
        }

        let ignore_res = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("ignore_fire_resist"))
            .copied()
            .unwrap_or(-10.0)
            .abs();

        Self {
            skills: view.skill_labels(),
            battle_molten_label: view.battle_sub("满熔火"),
            battle_ult_label: view.battle_sub("强化"),
            battle_finisher_label: view.battle_sub("追加攻击"),
            base_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Fire,
            ),
            twilight_chain: AttackChainSpec {
                stages: u_stages,
                stage_count: 4,
                is_enhanced_form: true,
            },
            base_battle_mult: bb_val(&bbb, "atk_scale", 1.4)
                + bb_val(&bbb, "atk_scale_2", 0.14) * bb_val(&bbb, "count", 4.0),
            molten_extra_mult: bb_val(&bbb, "atk_scale_3", 7.7) * bb_val(&bbb, "ratio", 1.0),
            molten_usp: bb_val(&bbb, "extra_usp", 100.0),
            ult_battle_mult: bb_val(&b_ult, "atk_scale", 3.3) + bb_val(&b_ult, "atk_scale_2", 3.7),
            ult_molten_extra_mult: bb_val(&b_ult, "atk_scale_3", 9.0) * bb_val(&b_ult, "ratio", 1.0),
            burn_dur_ms: (bb_val(&b_ult, "duration", bb_val(&bbb, "duration", 5.0)) * 1000.0)
                .round() as u64,
            burn_extra_scaling: bb_val(
                &b_ult,
                "extra_scaling",
                bb_val(
                    &bbb,
                    "extra_scaling",
                    if view.potential >= 3 { 1.5 } else { 1.0 },
                ),
            ),
            sp_return: bb_val(
                &b_ult,
                "atb",
                bb_val(&bbb, "atb", if view.potential >= 1 { 20.0 } else { 0.0 }),
            ),
            ignore_fire_res: ignore_res,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 5.4),
            combo_usp: bb_val(&cbb, "usp_1_display", 25.0),
            combo_usp_2: bb_val(&cbb, "usp_2_display", 30.0),
            combo_usp_3: bb_val(&cbb, "usp_3_display", 35.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_open_mult: bb_val(&ubb, "atk_scale", 0.0),
            ult_dur_ms: (bb_val(&ubb, "duration", 15.0) * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, state: &Self::State, view: WorldView<'_>) -> AttackChainSpec {
        if state.twilight_expires_ms > view.combat_ms {
            self.twilight_chain
        } else {
            self.base_chain
        }
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let in_ult = state.twilight_expires_ms > view.combat_ms;
        let label = if state.molten >= 4 {
            if in_ult {
                self.battle_ult_label
            } else {
                self.battle_molten_label
            }
        } else if in_ult {
            self.battle_ult_label
        } else {
            self.skills.battle
        };
        let mut battle = LocalMoveSpec::battle(
            "battle",
            label,
            100_000,
            340,
            960,
            Cue::BattleHit,
            view.sp_block(100_000),
        );
        if in_ult || state.molten >= 4 {
            battle.icon_kind = "battle_sub1";
        }
        battle.cue_hint = if state.molten >= 4 {
            "满熔火强斩"
        } else {
            "叠熔火层数"
        };
        out.push(battle);

        let can_combo = view.active_combo_prompt.is_some()
            || view.burning_or_corrupt_target_count() > 0;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "沸腾尚在冷却中",
            })
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                hint: "需目标处于燃烧或腐蚀状态触发沸腾",
            })
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            280,
            720,
            Cue::ComboHit,
            combo_block,
        );
        combo.cue_hint = "追击叠熔火";
        out.push(combo);

        let ult_block = if in_ult {
            Some(MoveBlock::AlreadyActive {
                hint: "黄昏强化状态持续中",
            })
        } else {
            view.ult_block()
        };
        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1450,
            550,
            [(180, Cue::UltEnterTwilight)],
            ult_block,
        );
        ult.can_off_field = false;
        ult.cue_hint = "";
        out.push(ult);
        let _ = self.ult_open_mult;
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleHit => {
                let in_ult = state.twilight_expires_ms > view.combat_ms;
                // Official rule: 莱万汀 pauses only her own 黄昏 duration during her battle/combo execution
                if in_ult {
                    state.twilight_expires_ms += 960;
                    fx.emit(WorldEffect::SetForcedController {
                        until_combat_ms: state.twilight_expires_ms,
                    });
                    fx.emit(WorldEffect::LockSelfEnergyGain {
                        until_combat_ms: state.twilight_expires_ms,
                    });
                }
                let had_four = state.molten >= 4;
                let base_m = if in_ult {
                    self.ult_battle_mult
                } else {
                    self.base_battle_mult
                };
                let mult = if had_four {
                    state.molten = 0;
                    state.ignore_fire_expires_ms = view.combat_ms + 20_000;
                    if self.sp_return > 0.0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: (self.sp_return * 1000.0).round() as i64,
                        });
                    }
                    if !in_ult {
                        fx.emit(WorldEffect::GrantSelfEnergy {
                            amount_milli: (self.molten_usp * 1000.0).round() as i64,
                            flat: false,
                            source: EnergySourceTag::Battle,
                        });
                    }
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Burning,
                        dur_ms: self.burn_dur_ms,
                        enh_rate: self.burn_extra_scaling,
                        extra_levels: 0,
                        from_battle: true,
                        scope: TargetScope::Aoe,
                    });
                    base_m
                        + if in_ult {
                            self.ult_molten_extra_mult
                        } else {
                            self.molten_extra_mult
                        }
                } else {
                    state.molten = (state.molten + 1).min(4);
                    if state.molten >= 4 {
                        state.ignore_fire_expires_ms = view.combat_ms + 20_000;
                    }
                    base_m
                };
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    mult,
                    HitSkillKind::Battle,
                    if had_four {
                        self.battle_finisher_label
                    } else {
                        self.skills.battle
                    },
                    if had_four { 20.0 } else { 10.0 },
                );
                hit.is_anchor_payoff = in_ult || had_four;
                if state.ignore_fire_expires_ms > view.combat_ms {
                    hit.ignore_res = self.ignore_fire_res;
                }
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboHit => {
                if state.twilight_expires_ms > view.combat_ms {
                    state.twilight_expires_ms += 720;
                    fx.emit(WorldEffect::SetForcedController {
                        until_combat_ms: state.twilight_expires_ms,
                    });
                    fx.emit(WorldEffect::LockSelfEnergyGain {
                        until_combat_ms: state.twilight_expires_ms,
                    });
                }
                state.molten = (state.molten + 1).min(4);
                if state.molten >= 4 {
                    state.ignore_fire_expires_ms = view.combat_ms + 20_000;
                }
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                );
                if state.ignore_fire_expires_ms > view.combat_ms {
                    hit.ignore_res = self.ignore_fire_res;
                }
                fx.emit(WorldEffect::DealHit(hit));
                let hit_targets = view.burning_or_corrupt_target_count().max(1);
                let combo_energy = match hit_targets {
                    1 => self.combo_usp,
                    2 => self.combo_usp_2,
                    _ => self.combo_usp_3,
                };
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (combo_energy * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltEnterTwilight => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.twilight_expires_ms = until;
                state.ignore_fire_expires_ms = state.ignore_fire_expires_ms.max(until);
                fx.emit(WorldEffect::SetForcedController {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
            }
            Cue::AbsorbFire => {
                let gained = view.total_inflict_stacks_matching(Elem::Fire);
                if gained > 0 {
                    state.molten = (state.molten + gained).min(4);
                    if state.molten >= 4 {
                        state.ignore_fire_expires_ms = view.combat_ms + 20_000;
                    }
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Fire),
                        emit_consume_fact: true,
                        scope: TargetScope::Aoe,
                    });
                }
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match *fact {
            CombatFact::FinalStrikeImpact { controller_slot, .. } => {
                // In 黄昏 form, Attack Stage 3 applies Fire before Stage 4 Final Strike;
                // schedule 0ms AbsorbFire cue so Stage 3's Fire infliction resolves before 灼心 absorbs it into Molten.
                if state.twilight_expires_ms > view.combat_ms && controller_slot == view.my_slot {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Fire,
                        from_battle: false,
                        scope: TargetScope::Aoe,
                    });
                    fx.schedule_passive_expiry_cue(0, Cue::AbsorbFire);
                } else {
                    let gained = view.total_inflict_stacks_matching(Elem::Fire);
                    if gained > 0 {
                        state.molten = (state.molten + gained).min(4);
                        if state.molten >= 4 {
                            state.ignore_fire_expires_ms = view.combat_ms + 20_000;
                        }
                        fx.emit(WorldEffect::ConsumeArtsInfliction {
                            filter: Some(Elem::Fire),
                            emit_consume_fact: true,
                            scope: TargetScope::Aoe,
                        });
                    }
                }
            }
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Burning | ArtsAnomalyKind::Corrupt,
                ..
            } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "敌人进入燃烧或腐蚀",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Fire),
                });
            }
            _ => {}
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.molten > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Fire,
                label: "熔火".to_string(),
                value_text: format!("{}/4", state.molten),
                icon_slot: "battle".to_string(),
                stacks: Some(state.molten),
                max_stacks: Some(4),
                remain_sec: None,
                total_sec: None,
            });
        }
        if state.twilight_expires_ms > view.combat_ms {
            let rem = (state.twilight_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Fire,
                label: "黄昏".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
            });
        }
    }
}
