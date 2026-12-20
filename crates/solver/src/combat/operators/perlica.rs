use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PanelAccum,
    ScopedEffectEmitter, SelfPanelView, StartView, TacticalContract, TeamStaticView, WorldEffect,
    WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub p3_stacks: u8,
    pub p3_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattlePulse,
    ComboFlash,
    UltStrike,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    conduct_dur_ms: u64,
    conduct_enh: f64,
    elite: u8,
    potential: u8,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_extra_crit: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Perlica;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: SelfPanelView<'_>, accum: &mut PanelAccum) {
        if view.elite >= 1 {
            accum.broken_dmg_bonus += if view.elite >= 2 { 0.30 } else { 0.20 };
        }
    }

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
            battle_mult: bb_val(&bbb, "atk_scale", 4.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.8),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            conduct_dur_ms: (bb_val(&cbb, "duration", 5.0) * 1000.0).round() as u64,
            conduct_enh: bb_val(&cbb, "extra_scaling", 1.0),
            elite: view.elite,
            potential: view.potential,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 10.0),
            ult_extra_crit: bb_val(&ubb, "crit", 0.0),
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
            280,
            800,
            Cue::BattlePulse,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "满1格挂电磁";
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("即时协议 闪链尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需主控重击命中触发即时协议 闪链")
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
            Cue::ComboFlash,
            combo_block,
        );
        combo.cue_hint = "重击后挂导电";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            840,
            [(320, Cue::UltStrike)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "电磁爆发落雷";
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
            Cue::BattlePulse => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboFlash => {
                let mut mult = self.combo_mult;
                if view.target_break_stacks > 0 && self.elite >= 2 {
                    mult *= 1.5;
                }
                if self.potential >= 3 {
                    let prev = if state.p3_expires_ms > view.combat_ms {
                        state.p3_stacks
                    } else {
                        0
                    };
                    state.p3_stacks = (prev + 1).min(2);
                    state.p3_expires_ms = view.combat_ms + 5_000;
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "pelica_p3_atk",
                        label: "监督重任攻刃",
                        kind: BuffKind::SelfAtk,
                        elem_filter: ElemFilter::All,
                        value: 0.20 * (state.p3_stacks as f64),
                        dur_combat_ms: 5_000,
                        triggers_changxi: false,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: self.conduct_dur_ms,
                    enh_rate: self.conduct_enh,
                    extra_levels: 0,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    mult,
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
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.extra_crit_rate = self.ult_extra_crit;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if matches!(fact, CombatFact::FinalStrikeImpact { .. }) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "主控重击触发即时协议 闪链",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnFinalStrike {
                final_strikes_needed: 1,
                requires_battle_arm: false,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Pulse,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Combo,
            form_id: "combo",
            elem_filter: ElemFilter::AllSpell,
            dur_combat_ms: self.conduct_dur_ms,
            is_damage_pool: false,
            value_weight: 180,
        });
        if role != ResolvedRole::PureSupport || view.slot0_elem == Elem::Pulse {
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
                priority: 720,
            });
        }
    }
}
