use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    refund: bool,
    freeze_ready_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleIceLance,
    ComboShatterThrust,
    UltPierce,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_base_mult: f64,
    combo_frozen_mult: f64,
    combo_vuln: f64,
    combo_vuln_dur_ms: u64,
    combo_usp: f64,
    shatter_sp_gain: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_poise: f64,
    freeze_energy: bool,
    first_bonus: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Estella;
    const SELF_REACTION_FORMS: u16 = FormId::COMBO.local_bit();
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: super::SelfPanelView<'_>, panel: &mut super::PanelAccum) {
        if let Some(bb) = view.catalog_op.talent_bb(1, view.elite) {
            panel.damage_taken_pct[Elem::Cryst.idx()] = bb["dmg_down"];
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let sp_on_shatter = view.talent_val(0, "atb", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 3.5),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_base_mult: bb_val(&cbb, "atk_scale", 3.6),
            combo_frozen_mult: bb_val(&cbb, "atk_scale2", 6.3),
            combo_vuln: bb_val(&cbb, "rate", 0.15),
            combo_vuln_dur_ms: ((bb_val(&cbb, "duration", 6.0) + bb_val(&cbb, "rate_plus", 0.0))
                * 1000.0)
                .round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            shatter_sp_gain: sp_on_shatter,
            ult_cd_ms: view.ult_cd_ms(),
            ult_poise: ubb["poise"],
            freeze_energy: view.potential >= 5,
            first_bonus: bb_val(&bbb, "dmg_up", 0.0),
            ult_mult: bb_val(&ubb, "atk_scale", 11.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetFrozen
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        out.push(MoveEntry::battle(
            100_000,
            280,
            800,
            Cue::BattleIceLance,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(self.combo_trigger(), 0);
        let combo = MoveEntry::combo(
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboShatterThrust,
            combo_block,
        );

        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            840,
            [(300, Cue::UltPierce)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::battle("inflict_cryst")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "shatter",
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::combo("shatter_phys_vuln")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("phys_launch_pierce"),
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleIceLance => {
                if std::mem::take(&mut state.refund) {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.shatter_sp_gain * 1000.0) as i64,
                    });
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                );
                hit.extra_dmg_bonus = self.first_bonus;
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboShatterThrust => {
                let frozen_at_impact = view.target_frozen;
                if frozen_at_impact {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "estella_phys_vuln",
                        ElemFilter::Exact(Elem::Physical),
                        self.combo_vuln,
                        self.combo_vuln_dur_ms,
                    )));
                }
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    forced: true,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    from_battle: false,
                });
                let mult = if frozen_at_impact {
                    self.combo_frozen_mult
                } else {
                    self.combo_base_mult
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPierce => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                if view.target_has_vuln(Elem::Physical) {
                    fx.emit(WorldEffect::PhysicalControl {
                        kind: super::PhysicalControl::Launch,
                        forced: true,
                        duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                        from_battle: false,
                    });
                }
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
        if matches!(*fact,CombatFact::Shattered { source_slot } if source_slot == view.my_slot)
            && self.shatter_sp_gain > 0.0
        {
            state.refund = true;
        }
        if matches!(
            fact,
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Frozen,
                ..
            }
        ) {
            if self.freeze_energy && view.combat_ms >= state.freeze_ready_ms {
                state.freeze_ready_ms = view.combat_ms + 1000;
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: 5000,
                    source: EnergySourceTag::TalentScaled,
                });
            }
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetFrozen,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Cryst),
            });
        }
    }
}
