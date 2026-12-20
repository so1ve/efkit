use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove,
    PhysAnomalyKind, ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect,
    WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub unit_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleDeployUnit,
    BattleCancelUnit,
    ComboFocusFire,
    UltDirectSnipe,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    deploy_label: &'static str,
    cancel_label: &'static str,
    attack_chain: AttackChainSpec,
    deploy_mult: f64,
    cancel_mult: f64,
    cancel_amp: f64,
    cancel_poise: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_unit_det_mult: f64,
    combo_unit_amp: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    vuln_base: f64,
    vuln_per_will: f64,
    vuln_cap: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Mimino;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            skills: view.skill_labels(),
            deploy_label: view.battle_sub("区域标记"),
            cancel_label: crate::combat::catalog::intern_label("区域肃清"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            deploy_mult: bb_val(&b1, "atk_scale", 1.0),
            cancel_mult: bb_val(&b2, "atk_scale", 1.0),
            cancel_amp: bb_val(&b2, "physical_enhance", 0.07),
            cancel_poise: bb_val(&b2, "poise", 10.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.2),
            combo_unit_det_mult: bb_val(&b1, "atk_scale2", 2.0),
            combo_unit_amp: bb_val(&b1, "physical_enhance2", 0.10),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 2.4) + bb_val(&ubb, "display_atk_scale", 13.2),
            vuln_base: bb_val(&ubb, "vulnerable_physical", 0.10),
            vuln_per_will: bb_val(&ubb, "will_up", 0.0002),
            vuln_cap: bb_val(&ubb, "vulnerable_physical", 0.10) + bb_val(&ubb, "will_max", 0.12),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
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
        let unit_live = state.unit_expires_ms > view.combat_ms;
        let mut deploy = LocalMoveSpec::battle(
            "battle",
            self.deploy_label,
            100_000,
            260,
            740,
            Cue::BattleDeployUnit,
            if unit_live {
                Some("场上已有守备单元，可触发连携或施放区域肃清")
            } else {
                view.sp_block_reason(100_000)
            },
        );
        deploy.cue_hint = "返半格布雷";
        out.push(deploy);

        let mut cancel = LocalMoveSpec::battle(
            "mimino_cancel",
            self.cancel_label,
            50_000,
            260,
            720,
            Cue::BattleCancelUnit,
            if !unit_live {
                Some("需场上存在存活的守备单元方可施放区域肃清")
            } else {
                view.sp_block_reason(50_000)
            },
        );
        cancel.icon_kind = "battle_sub1";
        cancel.cue_hint = "半格挂物增";
        cancel.short_label = "肃清";
        cancel.derived_policy_key = Some("mimino_unit_detonate");
        cancel.ergonomics_cost = 14;
        out.push(cancel);

        let cc_active =
            view.active_combo_prompt.is_some() || view.target_frozen || view.target_immobilized;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("逐次集中射击尚在冷却中")
        } else if !unit_live {
            Some("需场上有存活的便携式守备单元")
        } else if !cc_active {
            Some("需目标受击飞、倒地、冻结或定身控制触发逐次集中射击")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            260,
            720,
            Cue::ComboFocusFire,
            combo_block,
        );
        combo.cue_hint = "受控爆单元";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            880,
            [(300, Cue::UltDirectSnipe)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "破防挂物脆";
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
            Cue::BattleDeployUnit => {
                state.unit_expires_ms = view.combat_ms + 15_000;
                fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.deploy_mult,
                    HitSkillKind::Battle,
                    self.deploy_label,
                    10.0,
                )));
            }
            Cue::BattleCancelUnit => {
                state.unit_expires_ms = 0;
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "mimino_phys_amp",
                    label: "守备区物理增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Physical),
                    value: self.cancel_amp,
                    dur_combat_ms: 15_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.cancel_mult,
                    HitSkillKind::Battle,
                    self.cancel_label,
                    self.cancel_poise,
                )));
            }
            Cue::ComboFocusFire => {
                fx.emit(WorldEffect::TriggerComboLaunchWeaponProc);
                let mut mult = self.combo_mult;
                if state.unit_expires_ms > view.combat_ms {
                    state.unit_expires_ms = 0;
                    mult += self.combo_unit_det_mult;
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "mimino_phys_amp",
                        label: "强化守备物理增幅",
                        kind: BuffKind::TeamAmp,
                        elem_filter: ElemFilter::Exact(Elem::Physical),
                        value: self.combo_unit_amp,
                        dur_combat_ms: 15_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: false,
                        crush_mult_scale: 1.0,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    5.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDirectSnipe => {
                let vul = (self.vuln_base + (view.runtime_will as f64) * self.vuln_per_will)
                    .min(self.vuln_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "mimino_ult_phys_vuln",
                    label: "直接瞄准物理脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::Exact(Elem::Physical),
                    value: vul,
                    dur_combat_ms: 12_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: Some(false),
                }));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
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
        if state.unit_expires_ms <= view.combat_ms {
            return;
        }
        match *fact {
            CombatFact::TargetControlApplied { .. }
            | CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Frozen,
                ..
            }
            | CombatFact::PhysAnomalyApplied {
                applied_cc: true, ..
            } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "守备单元在场且敌人受控触发连携",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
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
        if state.unit_expires_ms > view.combat_ms {
            let rem = (state.unit_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "守备".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: Some(rem),
                total_sec: Some(15.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnTargetControlledAfterBattleArm,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Battle,
            net_sp_gain_milli: 50_000,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Combo,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Combo,
            form_id: "combo",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 15_000,
            is_damage_pool: false,
            value_weight: 160,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Battle,
            follow_action: InstructionActionKind::Battle,
            follow_form_id: "mimino_cancel",
            policy_key: "mimino_unit_detonate",
            ergonomics_cost: 14,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 12_000,
            is_damage_pool: false,
            value_weight: 220,
        });
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "mimino_unit_detonate".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 区域肃清主动回收单元", Self::OP.zh_name()),
            detail: "无受控触发时可花费 0.5 格技力施放区域肃清立即造成破防并获得 7% 物理增幅。".to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mimino_cancel",
            label: "肃清",
        });
    }
}
