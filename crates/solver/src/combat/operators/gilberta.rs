use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AuraSourceView, BuffKind, BuffRequest, CombatFact,
    ComboTriggerRule, CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter,
    EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit,
    PhysAnomalyKind, ScopedEffectEmitter, StartView, TacticalContract, TeamPanelAura,
    TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattlePull,
    ComboAirborne,
    UltGravityField,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    vuln_base: f64,
    vuln_per_break: f64,
    vuln_dur_ms: u64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Gilberta;
    type State = State;
    type Cue = Cue;

    fn team_panel_aura(view: AuraSourceView<'_>) -> Option<TeamPanelAura> {
        if view.elite == 0 {
            return None;
        }
        let base = view
            .catalog_op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("add"))
            .copied()
            .unwrap_or(0.0);
        let extra = if view.potential >= 3 { 0.05 } else { 0.0 };
        let add = base + extra;
        if add <= 0.0 {
            return None;
        }
        let mask = (1u16 << 0) | (1u16 << 4) | (1u16 << 5);
        Some(TeamPanelAura {
            professions_mask: mask,
            ult_charge_eff_add: add,
        })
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
                Elem::Natural,
            ),
            battle_mult: bb_val(&bbb, "display_atk_scale_pull", 2.19)
                + bb_val(&bbb, "atk_scale_explosion", 1.3),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.15),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 7.5),
            vuln_base: bb_val(&ubb, "spell_vulnerable_rate", 0.30),
            vuln_per_break: bb_val(&ubb, "spell_vulnerable_perstack", 0.10),
            vuln_dur_ms: (bb_val(&ubb, "duration", 5.0) * 1000.0).round() as u64,
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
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
            Cue::BattlePull,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "聚怪挂自然";
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("秘杖 矩阵位移尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需触发法术异常解锁秘杖 矩阵位移")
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
            Cue::ComboAirborne,
            combo_block,
        );
        combo.cue_hint = "异常后挂破防";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            840,
            [(280, Cue::UltGravityField)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂高额法脆";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattlePull => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboAirborne => {
                fx.emit(WorldEffect::TriggerComboLaunchWeaponProc);
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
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
            Cue::UltGravityField => {
                let eff_stacks = if self.potential >= 2 {
                    (view.target_break_stacks + 1).min(4)
                } else {
                    view.target_break_stacks.min(4)
                };
                let per_stack = if self.potential >= 2 {
                    self.vuln_per_break * 2.0
                } else {
                    self.vuln_per_break
                };
                let vul = self.vuln_base * (1.0 + (eff_stacks as f64) * per_stack);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "gilberta_gravity_vuln",
                    label: "重力场法术脆弱",
                    kind: BuffKind::EnemyVuln,
                    elem_filter: ElemFilter::AllSpell,
                    value: vul,
                    dur_combat_ms: self.vuln_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: true,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.vuln_dur_ms,
                });
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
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
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::ArtsAnomalyApplied { kind, .. } = *fact
            && !matches!(kind, ArtsAnomalyKind::NaturalBurst)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "法术异常触发重力浮空",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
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
            rule: ComboTriggerRule::OnArtsAnomaly,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Natural,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::AllSpell,
            dur_combat_ms: self.vuln_dur_ms,
            is_damage_pool: false,
            value_weight: 380,
        });
    }
}
