use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PanelAccum, PhysAnomalyKind,
    ScopedEffectEmitter, SelfPanelView, StartView, TacticalContract, TeamStaticView, WorldEffect,
    WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub link_buff_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSweep,
    ComboLink,
    UltStrike,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    vuln_rate: f64,
    vuln_max_break: u8,
    knockdown_proc_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_base_mult: f64,
    ult_link_bonus_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Lifeng;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: SelfPanelView<'_>, accum: &mut PanelAccum) {
        if view.elite >= 1 {
            let base_rate = view
                .catalog_op
                .talent_bb(0, view.elite)
                .and_then(|t| t.get("atk_up"))
                .copied()
                .unwrap_or(0.001);
            let rate = base_rate + if view.potential >= 3 { 0.0005 } else { 0.0 };
            accum.permanent_atk_pct += ((view.wisd_val + view.will_val) as f64) * rate;
        }
    }

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let kd_proc = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("atk_scale_talent2"))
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
            battle_mult: bb_val(&bbb, "atk_scale", 0.86) * 2.0 + bb_val(&bbb, "atk_scale2", 2.68),
            vuln_rate: bb_val(&bbb, "phy_resist_down", 0.12),
            vuln_max_break: bb_val(&bbb, "num", if view.potential >= 1 { 2.0 } else { 0.0 }).round()
                as u8,
            knockdown_proc_mult: kd_proc,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.05) + bb_val(&cbb, "atk_scale2", 3.75),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_base_mult: bb_val(&ubb, "atk_scale1", 4.0) + bb_val(&ubb, "atk_scale2", 4.0),
            ult_link_bonus_mult: bb_val(&ubb, "atk_scale3", 6.0),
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
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattleSweep,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if view.target_break_stacks <= self.vuln_max_break {
            "挂物脆+破防"
        } else {
            "击倒叠破防"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("忿怒相尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需目标处于物理脆弱或碎甲时打出重击触发忿怒相")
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
            Cue::ComboLink,
            combo_block,
        );
        combo.cue_hint = "重击获连击";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            880,
            [(340, Cue::UltStrike)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "连击叠2破防";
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
            Cue::BattleSweep => {
                if view.target_break_stacks <= self.vuln_max_break {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "lifeng_phys_vuln",
                        label: "黎风物理脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::Exact(Elem::Physical),
                        value: self.vuln_rate,
                        dur_combat_ms: 12_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: Some(true),
                    }));
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.battle_mult + self.knockdown_proc_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                );
                if state.link_buff_active {
                    state.link_buff_active = false;
                    hit.extra_dmg_bonus = 0.30;
                }
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboLink => {
                state.link_buff_active = true;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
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
            Cue::UltStrike => {
                let had_link = state.link_buff_active;
                state.link_buff_active = false;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mult = self.ult_base_mult
                    + if had_link {
                        self.ult_link_bonus_mult
                    } else {
                        0.0
                    }
                    + self.knockdown_proc_mult * 2.0;
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                );
                if had_link {
                    hit.extra_dmg_bonus = 0.20;
                }
                fx.emit(WorldEffect::DealHit(hit));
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
            && (view.target_fracture || view.target_has_phys_vuln)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "碎甲或物理脆弱下重击触发忿怒相",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: None,
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.link_buff_active {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "连击".to_string(),
                value_text: "强化".to_string(),
                icon_slot: "combo".to_string(),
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
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Ultimate,
            stacks_added: 2,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 12_000,
            is_damage_pool: false,
            value_weight: 120,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Physical,
                first_hit_combat_ms: 320,
                last_hit_combat_ms: 320,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    900
                } else {
                    620
                },
            });
        }
    }
}
