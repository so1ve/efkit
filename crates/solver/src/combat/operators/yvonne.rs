use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TacticalContract,
    TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub instant_heavy_armed: bool,
    pub shooter_expires_ms: u64,
    pub shooter_volleys_done: u8,
    pub shooter_stacks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleBomb,
    ComboDeviceTick(u8),
    ComboDeviceBoom,
    UltEnterShooter,
    ShooterFinisher,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_freeze_label: &'static str,
    combo_tick_label: &'static str,
    combo_boom_label: &'static str,
    ult_volley_label: &'static str,
    ult_finisher_label: &'static str,
    base_chain: AttackChainSpec,
    instant_heavy_chain: AttackChainSpec,
    shooter_volley_chain: AttackChainSpec,
    battle_no_consume_mult: f64,
    battle_consume_base_mult: f64,
    battle_per_layer_mult: f64,
    usp_base: f64,
    usp_per_layer: f64,
    sp_return: f64,
    combo_cd_ms: u64,
    combo_tick_mult: f64,
    combo_boom_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
    ult_shot_mult: f64,
    ult_finisher_mult: f64,
    ult_frozen_bonus_mult: f64,
    cryst_crit_dmg: f64,
    ult_p5_crit_dmg: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Yvonne;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let instant_dmg_up = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("dmg_up"))
            .copied()
            .unwrap_or(0.0);
        let cryst_crit_dmg = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("inflict_up"))
            .copied()
            .unwrap_or(0.0)
            + if view.potential >= 3 { 0.1 } else { 0.0 };

        let dummy_stage = AttackStageSpec {
            duration_combat_ms: 950,
            hit_offset_combat_ms: 560,
            elem: Elem::Cryst,
            mult: (atk_m * 0.75).max(2.2),
            poise: atk_p,
            sp_gain_milli: (atk_atb * 1000.0).round() as i64,
            is_final_strike: true,
            extra_dmg_bonus: instant_dmg_up,
            hit_segments: 1,
        };
        let instant_stages = [dummy_stage; 6];

        let shot_m = bb_val(&ubb, "atk_scale1", 0.2);
        let volley_stage = AttackStageSpec {
            duration_combat_ms: 1550,
            hit_offset_combat_ms: 920,
            elem: Elem::Cryst,
            mult: shot_m * 8.0,
            poise: 8.0,
            sp_gain_milli: 12_000,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 8,
        };
        let shooter_stages = [volley_stage; 6];

        Self {
            skills: view.skill_labels(),
            battle_freeze_label: view.battle_sub("爆破"),
            combo_tick_label: view.combo_sub("脉冲"),
            combo_boom_label: view.combo_sub("自爆"),
            ult_volley_label: view.ult_sub("连射"),
            ult_finisher_label: view.ult_sub("重击"),
            base_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Cryst,
            ),
            instant_heavy_chain: AttackChainSpec {
                stages: instant_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            shooter_volley_chain: AttackChainSpec {
                stages: shooter_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            battle_no_consume_mult: bb_val(&bbb, "atk_scale", 2.5),
            battle_consume_base_mult: bb_val(&bbb, "atk_scale", 2.5)
                + bb_val(&bbb, "atk_scale2", 1.5),
            battle_per_layer_mult: bb_val(&bbb, "atk_scale_layer", 2.0),
            usp_base: bb_val(&bbb, "usp_base", 10.0),
            usp_per_layer: bb_val(&bbb, "usp_layer", 30.0),
            sp_return: bb_val(&bbb, "atb_return", if view.potential >= 4 { 10.0 } else { 0.0 }),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_tick_mult: bb_val(&cbb, "atk_scale_tick", 1.0),
            combo_boom_mult: bb_val(&cbb, "atk_scale_boom", 2.0),
            combo_usp: bb_val(&cbb, "usp", 10.0) + bb_val(&cbb, "usp_extra", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 7.0) * 1000.0).round() as u64,
            ult_shot_mult: shot_m,
            ult_finisher_mult: bb_val(&ubb, "atk_scale2", 3.0),
            ult_frozen_bonus_mult: bb_val(&ubb, "atk_scale_extra", 6.0),
            cryst_crit_dmg,
            ult_p5_crit_dmg: bb_val(&ubb, "crit_dmg_up", if view.potential >= 5 { 0.3 } else { 0.0 }),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, state: &Self::State, view: WorldView<'_>) -> AttackChainSpec {
        if state.shooter_expires_ms > view.combat_ms {
            let mut spec = self.shooter_volley_chain;
            let st = state.shooter_stacks as f64;
            spec.stages[0].extra_dmg_bonus = 0.03 * st;
            spec
        } else if state.instant_heavy_armed {
            self.instant_heavy_chain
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
        let can_freeze = matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
            && view.target_inflict_stacks > 0;
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            320,
            880,
            Cue::BattleBomb,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if can_freeze {
            "消冰冻结回能"
        } else {
            "挂寒冷附着"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("速冻仔 υ37尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需目标处于冻结状态时打出重击触发速冻仔 υ37")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            740,
            Cue::ComboDeviceTick(1),
            combo_block,
        );
        combo.cue_hint = "冻结重击按";
        out.push(combo);

        let in_ult = state.shooter_expires_ms > view.combat_ms;
        let ult_block = if in_ult {
            Some("冷冻射手状态持续中")
        } else {
            view.ult_block_reason()
        };
        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1400,
            500,
            [(160, Cue::UltEnterShooter)],
            ult_block,
        );
        ult.can_off_field = false;
        ult.cue_hint = "开速射核爆";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let cold_crit = self.extra_cryst_crit_dmg(view);
        match cue {
            Cue::BattleBomb => {
                if self.sp_return > 0.0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.sp_return * 1000.0).round() as i64,
                    });
                }
                let can_consume =
                    matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
                        && view.target_inflict_stacks > 0;
                if can_consume {
                    let layers = view.target_inflict_stacks;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: None,
                        emit_consume_fact: true,
                    });
                    if state.shooter_expires_ms <= view.combat_ms {
                        state.instant_heavy_armed = true;
                    }
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        dur_ms: 6_000,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: true,
                    });
                    let mult =
                        self.battle_consume_base_mult + (layers as f64) * self.battle_per_layer_mult;
                    let mut hit = HitOrder::new(
                        Elem::Cryst,
                        mult,
                        HitSkillKind::Battle,
                        self.battle_freeze_label,
                        10.0,
                    );
                    hit.extra_crit_dmg = cold_crit.max(self.cryst_crit_dmg * 2.0);
                    fx.emit(WorldEffect::DealHit(hit));
                    let usp = self.usp_base + (layers as f64) * self.usp_per_layer;
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                } else {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Cryst,
                        from_battle: true,
                    });
                    let mut hit = HitOrder::new(
                        Elem::Cryst,
                        self.battle_no_consume_mult,
                        HitSkillKind::Battle,
                        self.skills.battle,
                        10.0,
                    );
                    hit.extra_crit_dmg = cold_crit;
                    fx.emit(WorldEffect::DealHit(hit));
                }
            }
            Cue::ComboDeviceTick(idx) => {
                if idx == 1 {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        dur_ms: 6_000,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: false,
                    });
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.combo_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Combo,
                    });
                }
                let mut tick_hit = HitOrder::new(
                    Elem::Cryst,
                    self.combo_tick_mult,
                    HitSkillKind::Combo,
                    self.combo_tick_label,
                    2.0,
                );
                tick_hit.extra_crit_dmg = self.cryst_crit_dmg * 2.0;
                fx.emit(WorldEffect::DealHit(tick_hit));
                if idx < 4 {
                    fx.schedule_cue(750, Cue::ComboDeviceTick(idx + 1));
                } else {
                    fx.schedule_cue(650, Cue::ComboDeviceBoom);
                }
            }
            Cue::ComboDeviceBoom => {
                let mut boom = HitOrder::new(
                    Elem::Cryst,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    self.combo_boom_label,
                    10.0,
                );
                boom.extra_crit_dmg = cold_crit;
                fx.emit(WorldEffect::DealHit(boom));
            }
            Cue::UltEnterShooter => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.shooter_expires_ms = until;
                state.shooter_volleys_done = 0;
                state.shooter_stacks = 5;
                state.instant_heavy_armed = false;
                fx.emit(WorldEffect::SetForcedController {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                // Schedule automatic finisher near end of 7s shooter window
                fx.schedule_cue(self.ult_dur_ms.saturating_sub(650), Cue::ShooterFinisher);
            }
            Cue::ShooterFinisher => {
                if state.shooter_expires_ms > 0 {
                    state.shooter_expires_ms = 0;
                    state.shooter_stacks = 10;
                    let has_frozen = view.target_frozen;
                    if has_frozen {
                        fx.emit(WorldEffect::ConsumeArtsAnomalies {
                            burning: false,
                            conduct: false,
                            frozen: true,
                            corrupt: false,
                            from_battle: false,
                        });
                    }
                    let mut pre_volley = HitOrder::new(
                        Elem::Cryst,
                        self.ult_shot_mult * 4.0,
                        HitSkillKind::Attack,
                        self.ult_volley_label,
                        0.0,
                    );
                    pre_volley.hit_segments = 4;
                    pre_volley.extra_crit_rate = 0.60;
                    pre_volley.extra_crit_dmg = 0.30 + self.ult_p5_crit_dmg + cold_crit;
                    pre_volley.extra_dmg_bonus = 0.30;
                    fx.emit(WorldEffect::DealHit(pre_volley));

                    let fin_mult = self.ult_finisher_mult
                        + if has_frozen {
                            self.ult_frozen_bonus_mult
                        } else {
                            0.0
                        };
                    let mut fin = HitOrder::new(
                        Elem::Cryst,
                        fin_mult,
                        HitSkillKind::Ultimate,
                        self.ult_finisher_label,
                        20.0,
                    );
                    fin.is_anchor_payoff = true;
                    fin.extra_crit_rate = 0.60;
                    fin.extra_crit_dmg = 0.30 + self.ult_p5_crit_dmg + cold_crit;
                    fx.emit(WorldEffect::DealHit(fin));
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
        if let CombatFact::FinalStrikeImpact { controller_slot, .. } = *fact {
            if controller_slot == view.my_slot && state.instant_heavy_armed {
                state.instant_heavy_armed = false;
            }
            if view.target_frozen {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "冻结状态下重击触发速冻仔 υ37",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Cryst),
                });
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.shooter_expires_ms > view.combat_ms {
            let rem = (state.shooter_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "速射".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "ult".to_string(),
                stacks: Some(state.shooter_stacks),
                max_stacks: Some(10),
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
            });
        } else if state.instant_heavy_armed {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "瞬重击".to_string(),
                value_text: "就绪".to_string(),
                icon_slot: "attack".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: None,
                total_sec: None,
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnFinalStrike {
                final_strikes_needed: 1,
                requires_battle_arm: false,
            },
        });
        out.push(TacticalContract::ConsumesInflictionForAnomaly {
            action: InstructionActionKind::Battle,
            elem: Elem::Cryst,
            anomaly: ArtsAnomalyKind::Frozen,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Cryst,
                first_hit_combat_ms: 400,
                last_hit_combat_ms: self.ult_dur_ms as u32,
                is_takeover_window_ms: Some(self.ult_dur_ms),
                requires_inflict_consume: Some((Elem::Cryst, 3)),
                requires_anomaly_on_target: Some(ArtsAnomalyKind::Frozen),
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: 1000,
            });
        }
    }
}

impl Kit {
    fn extra_cryst_crit_dmg(&self, view: WorldView<'_>) -> f64 {
        if self.cryst_crit_dmg <= 0.0 {
            0.0
        } else if view.target_frozen {
            self.cryst_crit_dmg * 2.0
        } else if view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0 {
            self.cryst_crit_dmg
        } else {
            0.0
        }
    }
}
