use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    /// 1 = Arts infliction trigger, 2 = Phys anomaly trigger
    pub last_trigger_kind: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFocusVuln,
    ComboEcho,
    UltOverclock,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_vuln: f64,
    battle_vuln_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_amp: f64,
    ult_amp_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Antal;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Pulse,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 2.0),
            battle_vuln: bb_val(&bbb, "rate", 0.10),
            battle_vuln_dur_ms: (bb_val(&bbb, "duration", 60.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.4),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_amp: bb_val(&ubb, "rate", 0.20),
            ult_amp_dur_ms: (bb_val(&ubb, "duration", 12.0) * 1000.0).round() as u64,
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
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            260,
            740,
            Cue::BattleFocusVuln,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "挂电火脆弱";
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("磁暴试验场尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需施加法术附着或物理破防触发磁暴试验场")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            680,
            Cue::ComboEcho,
            combo_block,
        );
        combo.cue_hint = "复刻附着按";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1200,
            650,
            [(200, Cue::UltOverclock)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂电火增幅";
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
            Cue::BattleFocusVuln => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "antal_pulse_vuln",
                    label: "焦点电磁脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::Exact(Elem::Pulse),
                    value: self.battle_vuln,
                    dur_combat_ms: self.battle_vuln_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: true,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "antal_fire_vuln",
                    label: "焦点灼热脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::Exact(Elem::Fire),
                    value: self.battle_vuln,
                    dur_combat_ms: self.battle_vuln_dur_ms,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    5.0,
                )));
            }
            Cue::ComboEcho => {
                if state.last_trigger_kind == 2 && view.target_inflict_elem.is_none() {
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: false,
                        crush_mult_scale: 1.0,
                    });
                } else {
                    let copy_elem = view
                        .target_inflict_elem
                        .or(view.target_last_arts_elem)
                        .unwrap_or(Elem::Pulse);
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: copy_elem,
                        from_battle: false,
                    });
                }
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
            Cue::UltOverclock => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "antal_ult_pulse_amp",
                    label: "超频电磁增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Pulse),
                    value: self.ult_amp,
                    dur_combat_ms: self.ult_amp_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "antal_ult_fire_amp",
                    label: "超频灼热增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Fire),
                    value: self.ult_amp,
                    dur_combat_ms: self.ult_amp_dur_ms,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match *fact {
            CombatFact::ArtsInflictionApplied { elem, .. } => {
                state.last_trigger_kind = 1;
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "法术附着触发磁暴试验场",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(elem),
                });
            }
            CombatFact::PhysAnomalyApplied { .. } => {
                state.last_trigger_kind = 2;
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "物理异常触发磁暴试验场",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
            }
            _ => {}
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionApplied {
                elem_filter: ElemFilter::AllSpell,
                min_stacks: 1,
            },
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::Exact(Elem::Pulse),
            dur_combat_ms: self.battle_vuln_dur_ms,
            is_damage_pool: false,
            value_weight: 100,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::Exact(Elem::Fire),
            dur_combat_ms: self.battle_vuln_dur_ms,
            is_damage_pool: false,
            value_weight: 100,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Pulse),
            dur_combat_ms: self.ult_amp_dur_ms,
            is_damage_pool: false,
            value_weight: 220,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Fire),
            dur_combat_ms: self.ult_amp_dur_ms,
            is_damage_pool: false,
            value_weight: 220,
        });
    }
}
