use crate::combat::api::Elem;
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AuraSourceView, BuffRequest, CombatFact, CompileView, CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveDescriptor, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, TargetScope, TeamPanelAura, TeamStaticView, WorldEffect, WorldView,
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

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            skills: view.skill_labels(),
            attack_chain: view.standard_attack_chain(Elem::Natural),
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
        let mut battle = MoveDescriptor::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattlePull,
            view.sp_block(100_000),
        );
        battle.cue_hint = "聚怪挂自然";
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Natural);
        out.push(battle);

        let combo_block = view.combo_prompt_block(
            "秘杖 矩阵位移尚在冷却中",
            "需触发法术异常解锁秘杖 矩阵位移",
            0,
        );
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboAirborne,
            combo_block,
        );
        combo.cue_hint = "击飞叠破防";
        combo.visual_tag = "airborne";
        combo.elem_hint = Some(Elem::Physical);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            840,
            [(280, Cue::UltGravityField)],
            view.ult_block(),
        );
        ult.cue_hint = "挂高额法脆";
        ult.visual_tag = "vuln";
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
                    scope: TargetScope::Aoe,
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
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln("gilberta_gravity_vuln", "重力场法术脆弱",
                    ElemFilter::AllSpell,
                    vul,
                    self.vuln_dur_ms,
                )));
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.vuln_dur_ms,
                });
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: false,
                    scope: TargetScope::Aoe,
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
                reason: "敌人被施加法术异常",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
            });
        }
    }
}
