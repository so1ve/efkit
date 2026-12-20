use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TacticalContract, TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub lances: u8,
    pub strong_lance: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleRecall,
    ComboDeploy,
    UltDropLance,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    base_mult: f64,
    per_lance_mult: f64,
    strong_lance_mult: f64,
    usp_per_lance: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_vuln: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Avywenna;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let usp_per_l = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("talent0_usp"))
            .copied()
            .unwrap_or(0.0);
        let ult_vul = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("pulse_vul_rate"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            base_mult: bb_val(&bbb, "atk_scale", 1.5),
            per_lance_mult: bb_val(&bbb, "atk_scale_lance", 1.68),
            strong_lance_mult: bb_val(&bbb, "atk_scale_lance_ult", 4.32),
            usp_per_lance: usp_per_l,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.8),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 9.5),
            ult_vuln: ult_vul,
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattleRecall,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if state.strong_lance || state.lances >= 3 {
            "召回雷枪穿刺"
        } else {
            "投枪雷击"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("雷枪 掣击尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需电磁附着或导电状态下打出重击触发雷枪 掣击")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            720,
            Cue::ComboDeploy,
            combo_block,
        );
        combo.cue_hint = "重击布3雷枪";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            880,
            [(320, Cue::UltDropLance)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "降雷枪减抗";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleRecall => {
                let total_recalled = state.lances + u8::from(state.strong_lance);
                if self.usp_per_lance > 0.0 && total_recalled > 0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: ((total_recalled as f64) * self.usp_per_lance * 1000.0)
                            .round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                }
                let lances = state.lances.max(1) as f64;
                let mult = self.base_mult
                    + lances * self.per_lance_mult
                    + if state.strong_lance {
                        self.strong_lance_mult
                    } else {
                        0.0
                    };
                if state.strong_lance {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Pulse,
                        from_battle: true,
                    });
                }
                state.lances = 0;
                state.strong_lance = false;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboDeploy => {
                state.lances = (state.lances + 3).min(6);
                let extra = if self.usp_per_lance > 0.0 {
                    3.0 * self.usp_per_lance
                } else {
                    0.0
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: ((self.combo_usp + extra) * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDropLance => {
                state.strong_lance = true;
                if self.usp_per_lance > 0.0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.usp_per_lance * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::TalentFlat,
                    });
                }
                if self.ult_vuln > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "avywenna_pulse_vuln",
                        label: "委婉手段电磁脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::Exact(Elem::Pulse),
                        value: self.ult_vuln,
                        dur_combat_ms: 10_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: true,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "avywenna_pulse_shred",
                    label: "天雷电磁减抗",
                    kind: BuffKind::EnemyResShred,
                    elem_filter: ElemFilter::Exact(Elem::Pulse),
                    value: 20.0,
                    dur_combat_ms: 8_000,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                )));
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if matches!(fact, CombatFact::FinalStrikeImpact { .. })
            && (view.target_inflict_elem == Some(Elem::Pulse) || view.target_conduct_level > 0)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "电磁或导电下重击触发雷枪 掣击",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        let total = state.lances + u8::from(state.strong_lance);
        if total > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Pulse,
                label: "雷枪".to_string(),
                value_text: format!("{total}支"),
                icon_slot: "combo".to_string(),
                stacks: Some(total),
                max_stacks: Some(7),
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
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Pulse),
            dur_combat_ms: 8_000,
            is_damage_pool: false,
            value_weight: 260,
        });
        if role == ResolvedRole::PrimaryCore {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Pulse,
                first_hit_combat_ms: 320,
                last_hit_combat_ms: 320,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: 880,
            });
        }
    }
}
