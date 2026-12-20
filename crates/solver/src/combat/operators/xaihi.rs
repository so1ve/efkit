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
    pub crystal_charges: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleArmCrystals,
    ComboCrystPulse,
    UltAmpField,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_amp: f64,
    battle_amp_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    combo_cryst_vuln: f64,
    ult_cd_ms: u64,
    ult_amp_base: f64,
    ult_amp_per_wisd: f64,
    ult_amp_cap: f64,
    ult_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Xaihi;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let cryst_vuln = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("cryst_up"))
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
                Elem::Cryst,
            ),
            battle_amp: bb_val(&bbb, "atk_up", 0.15),
            battle_amp_dur_ms: (bb_val(&bbb, "duration", 20.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 4.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            combo_cryst_vuln: cryst_vuln,
            ult_cd_ms: view.ult_cd_ms(),
            ult_amp_base: bb_val(&ubb, "atk_up", 0.24),
            ult_amp_per_wisd: bb_val(&ubb, "wisd_up", 0.0003),
            ult_amp_cap: bb_val(&ubb, "wisd_max", 0.36),
            ult_dur_ms: (bb_val(&ubb, "duration", 12.0) * 1000.0).round() as u64,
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            220,
            640,
            Cue::BattleArmCrystals,
            view.sp_block_reason(100_000),
        );
        battle.preserves_controller_chain = true;
        battle.cue_hint = "挂2重击晶球";
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("压力测试尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            if state.crystal_charges > 0 {
                Some("需主控重击耗尽晶球触发压力测试")
            } else {
                Some("需先施放分布式拒绝服务并耗尽晶球触发压力测试")
            }
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            660,
            Cue::ComboCrystPulse,
            combo_block,
        );
        combo.cue_hint = "耗球挂冰易伤";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1200,
            640,
            [(200, Cue::UltAmpField)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂寒自增幅";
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
            Cue::BattleArmCrystals => {
                state.crystal_charges = 2;
            }
            Cue::ComboCrystPulse => {
                if self.combo_cryst_vuln > 0.0
                    && (view.target_inflict_elem == Some(Elem::Cryst) || view.target_frozen)
                {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "xaihi_cryst_vuln",
                        label: "启动进程寒冷脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::Exact(Elem::Cryst),
                        value: self.combo_cryst_vuln,
                        dur_combat_ms: 5_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: true,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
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
            Cue::UltAmpField => {
                let amp_v = (self.ult_amp_base
                    + (view.runtime_wisd as f64) * self.ult_amp_per_wisd)
                    .min(self.ult_amp_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "xaihi_ult_cryst_amp",
                    label: "圣域寒冷增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Cryst),
                    value: amp_v,
                    dur_combat_ms: self.ult_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "xaihi_ult_nat_amp",
                    label: "圣域自然增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Natural),
                    value: amp_v,
                    dur_combat_ms: self.ult_dur_ms,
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
        if matches!(fact, CombatFact::FinalStrikeImpact { .. }) && state.crystal_charges > 0 {
            state.crystal_charges -= 1;
            fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                key: "xaihi_spell_amp",
                label: "晶球法术增幅",
                kind: BuffKind::TeamAmp,
                elem_filter: ElemFilter::AllSpell,
                value: self.battle_amp,
                dur_combat_ms: self.battle_amp_dur_ms,
                triggers_changxi: true,
                triggers_spell_vuln_wpn: false,
                triggers_phys_vuln_wpn_from_battle: None,
            }));
            fx.emit(WorldEffect::TriggerHealProc {
                is_combo: false,
                target_controller_only: true,
            });
            if state.crystal_charges == 0 {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "晶球耗尽触发压力测试",
                    dur_combat_ms: 4000,
                    consumed_stacks: 2,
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
        if state.crystal_charges > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "晶球".to_string(),
                value_text: format!("{}/2", state.crystal_charges),
                icon_slot: "battle".to_string(),
                stacks: Some(state.crystal_charges),
                max_stacks: Some(2),
                remain_sec: None,
                total_sec: None,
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
            rule: ComboTriggerRule::OnFinalStrike {
                final_strikes_needed: 2,
                requires_battle_arm: true,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Combo,
            elem: Elem::Cryst,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::AllSpell,
            dur_combat_ms: self.battle_amp_dur_ms,
            is_damage_pool: false,
            value_weight: 160,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Cryst),
            dur_combat_ms: self.ult_dur_ms,
            is_damage_pool: false,
            value_weight: 320,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Natural),
            dur_combat_ms: self.ult_dur_ms,
            is_damage_pool: false,
            value_weight: 320,
        });
    }
}
