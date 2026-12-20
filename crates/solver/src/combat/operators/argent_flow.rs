use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub enhanced_expires_ms: u64,
    pub yinlei_stacks: u8,
    pub yinlei_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleNormal,
    BattleEnhanced,
    ComboStarShift,
    UltDash,
    UltPulseCrush,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    benting_label: &'static str,
    ult_dash_label: &'static str,
    ult_crush_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    enhanced_mult: f64,
    conduct_dur_ms: u64,
    yinlei_mult: f64,
    yinlei_crush_scale: f64,
    arts_yinlei_rate: f64,
    team_arts: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dash_mult: f64,
    ult_crush_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ArgentFlow;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let dur_add = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("duration_add"))
            .copied()
            .unwrap_or(0.0);
        let yinlei_m = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_scale"))
            .copied()
            .unwrap_or(0.0);
        let crush_dmg_up = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("crush_damage"))
            .copied()
            .unwrap_or(0.0);
        let team_arts = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("yuanshi_add"))
            .copied()
            .unwrap_or(0.0)
            + if view.potential >= 5 && view.elite >= 2 {
                15.0
            } else {
                0.0
            };
        let arts_rate = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("damage_up"))
            .copied()
            .unwrap_or(0.0)
            * if view.potential >= 5 { 1.2 } else { 1.0 };

        Self {
            skills: view.skill_labels(),
            benting_label: crate::combat::catalog::intern_label("奔霆"),
            ult_dash_label: view.ult_sub("澄锋"),
            ult_crush_label: view.ult_sub("猛击"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&b1, "display_atk_scale", 3.5),
            enhanced_mult: bb_val(&b2, "display_atk_scale", 7.0),
            conduct_dur_ms: ((10.0 + dur_add) * 1000.0).round() as u64,
            yinlei_mult: yinlei_m,
            yinlei_crush_scale: 1.0 + crush_dmg_up,
            arts_yinlei_rate: arts_rate,
            team_arts,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.6),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dash_mult: bb_val(&ubb, "display_atk_scale", 1.75) + bb_val(&ubb, "atk_scale2", 5.0),
            ult_crush_mult: bb_val(&ubb, "atk_scale3", 7.5),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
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
        if state.enhanced_expires_ms > view.combat_ms {
            let mut enh = LocalMoveSpec::battle(
                "argent_flow_benting",
                self.benting_label,
                100_000,
                320,
                880,
                Cue::BattleEnhanced,
                view.sp_block_reason(100_000),
            );
            enh.short_label = "奔霆";
            enh.icon_kind = "battle_sub1";
            enh.cue_hint = "消电全导电";
            out.push(enh);
        } else {
            let mut battle = LocalMoveSpec::battle(
                "battle",
                self.skills.battle,
                100_000,
                300,
                840,
                Cue::BattleNormal,
                view.sp_block_reason(100_000),
            );
            battle.cue_hint = "击飞挂破防";
            out.push(battle);
        }

        let can_combo = view.active_combo_prompt.is_some() || view.target_break_stacks >= 1;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("星移尚在冷却中")
        } else if !can_combo {
            Some("需目标处于破防状态触发星移")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            280,
            740,
            Cue::ComboStarShift,
            combo_block,
        );
        combo.cue_hint = "破防按挂电";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            960,
            [(240, Cue::UltDash), (680, Cue::UltPulseCrush)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂电接猛击";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleNormal => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::BattleEnhanced => {
                state.enhanced_expires_ms = 0;
                if self.team_arts > 0.0 {
                    fx.emit(WorldEffect::ApplyAllAlliesSelfArts {
                        key: "argent_flow_team_arts",
                        label: "霆曦技艺加成",
                        value: self.team_arts,
                        dur_combat_ms: 20_000,
                    });
                }
                let consumed_pulse = if view.target_inflict_elem == Some(Elem::Pulse) {
                    view.target_inflict_stacks
                } else {
                    0
                };
                if consumed_pulse > 0 {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                    });
                    if self.potential >= 3 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "argent_flow_p3_pulse",
                            label: "明河潜能电磁增伤",
                            kind: BuffKind::SelfDmg,
                            elem_filter: ElemFilter::Exact(Elem::Pulse),
                            value: (0.06 * (consumed_pulse as f64)).min(0.36),
                            dur_combat_ms: 25_000,
                            triggers_changxi: false,
                            triggers_spell_vuln_wpn: false,
                            triggers_phys_vuln_wpn_from_battle: None,
                        }));
                    }
                }
                let until = view.combat_ms + self.conduct_dur_ms;
                fx.emit(WorldEffect::SetTargetConductOmni {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: self.conduct_dur_ms,
                    enh_rate: 1.0,
                    extra_levels: consumed_pulse,
                    from_battle: true,
                });
                if consumed_pulse > 0 {
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: true,
                        crush_mult_scale: 1.0,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.enhanced_mult,
                    HitSkillKind::Battle,
                    self.benting_label,
                    10.0,
                )));
            }
            Cue::ComboStarShift => {
                state.enhanced_expires_ms = view.combat_ms + 15_000;
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDash => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_dash_mult,
                    HitSkillKind::Ultimate,
                    self.ult_dash_label,
                    0.0,
                )));
            }
            Cue::UltPulseCrush => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_crush_mult,
                    HitSkillKind::Ultimate,
                    self.ult_crush_label,
                    10.0,
                )));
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
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Break,
                new_break_stacks,
                ..
            } if new_break_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "破防触发星移",
                    dur_combat_ms: 4000,
                    consumed_stacks: new_break_stacks,
                    elem: None,
                });
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind: ArtsAnomalyKind::Conduct,
                levels,
            } if source_slot == view.my_slot && self.yinlei_mult > 0.0 => {
                let prev = if state.yinlei_expires_ms > view.combat_ms {
                    state.yinlei_stacks
                } else {
                    0
                };
                state.yinlei_stacks = (prev + levels).min(12);
                state.yinlei_expires_ms = view.combat_ms + 60_000;
                fx.emit(WorldEffect::SetTargetYinleiCrushScale {
                    scale: self.yinlei_crush_scale,
                    until_combat_ms: state.yinlei_expires_ms,
                });
            }
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Crush,
                consumed_break_stacks,
                ..
            } if consumed_break_stacks > 0
                && state.yinlei_stacks > 0
                && state.yinlei_expires_ms > view.combat_ms =>
            {
                let cnt = state.yinlei_stacks;
                state.yinlei_stacks = 0;
                state.yinlei_expires_ms = 0;
                let mult = (cnt as f64)
                    * self.yinlei_mult
                    * (1.0 + view.runtime_arts_intensity * self.arts_yinlei_rate);
                if mult > 0.0 {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        mult,
                        HitSkillKind::Other,
                        "殷雷 猛击引爆",
                        0.0,
                    )));
                }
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
        if state.yinlei_stacks > 0 && state.yinlei_expires_ms > view.combat_ms {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Pulse,
                label: "殷雷".to_string(),
                value_text: format!("{}/12", state.yinlei_stacks),
                icon_slot: "battle".to_string(),
                stacks: Some(state.yinlei_stacks),
                max_stacks: Some(12),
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
            rule: ComboTriggerRule::OnPhysBreakApplied { min_stacks: 1 },
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Combo,
            elem: Elem::Pulse,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Ultimate,
            elem: Elem::Pulse,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Pulse,
                first_hit_combat_ms: 240,
                last_hit_combat_ms: 680,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 1,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    955
                } else {
                    880
                },
            });
        }
    }
}
