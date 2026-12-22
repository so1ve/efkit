use crate::combat::api::{AttrKey, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, CompileView,
    CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    KitBuildProfile, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TeamStaticView, TargetScope, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub enh_battle_count: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleDash,
    ComboArc,
    UltHit1,
    UltHit2,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_enh_label: &'static str,
    ult_hit1_label: &'static str,
    ult_hit2_label: &'static str,
    attack_chain: AttackChainSpec,
    base_battle_mult: f64,
    consume_battle_mult: f64,
    consume_atb: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_hit1_mult: f64,
    ult_hit2_mult: f64,
    talent_pulse_per_wisd: f64,
    talent_pulse_dur_ms: u64,
    talent_trigger_count: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Arclight;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let t1 = view.op.talent_bb(0, view.elite);
        let talent_pulse_per_wisd = t1.and_then(|t| t.get("pulse_up")).copied().unwrap_or(0.0);
        let talent_pulse_dur_ms =
            (t1.and_then(|t| t.get("duration")).copied().unwrap_or(15.0) * 1000.0).round() as u64;
        let talent_trigger_count = t1
            .and_then(|t| t.get("count"))
            .copied()
            .unwrap_or(3.0)
            .round()
            .max(1.0) as u8;

        Self {
            skills: view.skill_labels(),
            battle_enh_label: view.battle_sub("追斩"),
            ult_hit1_label: view.ult_sub("初击"),
            ult_hit2_label: view.ult_sub("终击"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            base_battle_mult: bb_val(&bbb, "atk_scale", 1.01),
            consume_battle_mult: bb_val(&bbb, "atk_scale", 1.01) + bb_val(&bbb, "atk_scale2", 4.05),
            consume_atb: bb_val(&bbb, "atb", 40.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.5),
            combo_atb: bb_val(&cbb, "atb", 10.0),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_hit1_mult: bb_val(&ubb, "atk_scale1", 3.5),
            ult_hit2_mult: bb_val(&ubb, "atk_scale2", 5.5),
            talent_pulse_per_wisd,
            talent_pulse_dur_ms,
            talent_trigger_count,
        }
    }

    fn default_role_class(&self, view: TeamStaticView<'_>) -> DefaultRoleClass {
        if view.slot0_elem == Elem::Pulse {
            DefaultRoleClass::SubCore
        } else {
            DefaultRoleClass::PureSupport
        }
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd],
            ..Default::default()
        }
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
            720,
            Cue::BattleDash,
            view.sp_block(100_000),
        );
        battle.consumes_team_reaction_for_self = view.target_conduct_level > 0;
        battle.cue_hint = if view.target_conduct_level > 0 {
            "消导电回技"
        } else {
            "快速突刺"
        };
        out.push(battle);

        let combo_block = view.combo_prompt_block(
            "鸣雷尚在冷却中",
            "需施加或消耗导电触发鸣雷",
            0,
        );
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            220,
            580,
            Cue::ComboArc,
            combo_block,
        );
        combo.cue_hint = "电击回技力";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            820,
            [(220, Cue::UltHit1), (580, Cue::UltHit2)],
            view.ult_block(),
        );
        ult.cue_hint = "消电重挂导电";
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
            Cue::BattleDash => {
                if view.target_conduct_level > 0 {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        burning: false,
                        conduct: true,
                        frozen: false,
                        corrupt: false,
                        from_battle: true,
                    });
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.consume_atb * 1000.0).round() as i64,
                    });
                    if self.talent_pulse_per_wisd > 0.0 {
                        state.enh_battle_count = state.enh_battle_count.saturating_add(1);
                        if state.enh_battle_count >= self.talent_trigger_count {
                            state.enh_battle_count = 0;
                            let pulse_bonus =
                                (view.runtime_wisd.max(0) as f64) * self.talent_pulse_per_wisd;
                            if pulse_bonus > 0.0 {
                                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                                    "arclight_wild_pulse_dmg",
                                    "荒野游人全队电伤",
                                    BuffKind::TeamDmg,
                                    ElemFilter::Exact(Elem::Pulse),
                                    pulse_bonus,
                                    self.talent_pulse_dur_ms,
                                )));
                            }
                        }
                    }
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.consume_battle_mult,
                        HitSkillKind::Battle,
                        self.battle_enh_label,
                        10.0,
                    )));
                } else {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.base_battle_mult,
                        HitSkillKind::Battle,
                        self.skills.battle,
                        5.0,
                    )));
                }
            }
            Cue::ComboArc => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    5.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHit1 => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_hit1_mult,
                    HitSkillKind::Ultimate,
                    self.ult_hit1_label,
                    10.0,
                )));
            }
            Cue::UltHit2 => {
                if view.target_inflict_elem == Some(Elem::Pulse) {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                        scope: TargetScope::Single,
                    });
                }
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: 10_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_hit2_mult,
                    HitSkillKind::Ultimate,
                    self.ult_hit2_label,
                    10.0,
                );
                hit.is_anchor_payoff = true;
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
        if matches!(
            fact,
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Conduct,
                ..
            } | CombatFact::ArtsAnomalyConsumed {
                kind: ArtsAnomalyKind::Conduct,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "施加或消耗导电",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }
}
