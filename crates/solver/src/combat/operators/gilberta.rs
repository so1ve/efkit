use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AuraSourceView, BuffRequest, BuffStackMode, CombatFact,
    CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind,
    LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId, OperatorKit, ScenarioRequirements,
    ScopedEffectEmitter, StartView, TargetScope, TeamPanelAura, TeamStaticView, WorldEffect,
    WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    gravity_until_ms: u64,
    extra_break: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattlePull,
    BattleExplosion,
    ComboAirborne,
    UltGravityField,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    pull_mult: f64,
    heal: f64,
    heal_scale: f64,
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

impl Kit {
    fn refresh_vulnerability(
        &self,
        state: &State,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let layers = (view.target_break_stacks + state.extra_break).min(4);
        let per_break = self.vuln_per_break * (1.0 + f64::from(state.extra_break));
        let value = self.vuln_base * (1.0 + f64::from(layers) * per_break);
        fx.emit(WorldEffect::ApplyBuff(
            BuffRequest::enemy_vuln(
                "gilberta_gravity_vuln",
                ElemFilter::AllSpell,
                value,
                state.gravity_until_ms - view.combat_ms,
            )
            .with_stack_mode(BuffStackMode::Recalculate),
        ));
    }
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
            attack_chain: view.standard_attack_chain(Elem::Natural),
            battle_mult: bbb["atk_scale_explosion"],
            pull_mult: bbb["display_atk_scale_pull"] / 4.0,
            heal: view.talent_val(1, "heal_const", 0.0),
            heal_scale: view.talent_val(1, "heal_scale", 0.0),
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

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsAnomalyApplied
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    // Field timers do not distinguish rotation search candidates.
    fn state_dedup_hash(&self, _: &State, _: u64, _: &mut rustc_hash::FxHasher) {}

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle =
            MoveEntry::battle(100_000, 300, 840, Cue::BattlePull, view.sp_block(100_000));
        battle.cues = [
            (140, Cue::BattlePull),
            (280, Cue::BattlePull),
            (420, Cue::BattlePull),
            (560, Cue::BattlePull),
            (760, Cue::BattleExplosion),
        ]
        .into_iter()
        .collect();
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::ArtsAnomalyApplied, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboAirborne,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            840,
            [(280, Cue::UltGravityField)],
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
                elem_hint: Some(Elem::Natural),
                ..MovePresentation::battle("gather_inflict_natural")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "airborne",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("launch_stack_break")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "vuln",
                ..MovePresentation::ultimate("apply_high_spell_vuln")
            },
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
            Cue::BattlePull => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.pull_mult,
                    HitSkillKind::Battle,
                    "battle",
                    0.0,
                )));
            }
            Cue::BattleExplosion => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Natural,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboAirborne => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    from_battle: false,
                    forced: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltGravityField => {
                state.gravity_until_ms = view.combat_ms + self.vuln_dur_ms;
                state.extra_break = u8::from(self.potential >= 2);
                if view.target_airborne {
                    fx.emit(WorldEffect::ExtendAirborne {
                        until_ms: state.gravity_until_ms,
                    });
                }
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                    "gilberta_gravity_vuln",
                    ElemFilter::AllSpell,
                    self.vuln_base,
                    self.vuln_dur_ms,
                )));
                if view.target_break_stacks + state.extra_break > 0 {
                    self.refresh_vulnerability(state, view, fx);
                }
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.vuln_dur_ms,
                });
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Natural,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
        if matches!(cue, Cue::BattleExplosion | Cue::ComboAirborne)
            && view.target_count >= 2
            && self.heal > 0.0
        {
            fx.emit(WorldEffect::Heal {
                target: super::HealTarget::ControllerOrLowest,
                amount: self.heal + self.heal_scale * f64::from(view.runtime_wisd),
                extra_ratio: 0.0,
                source: if cue == Cue::ComboAirborne {
                    super::HitSkillKind::Combo
                } else {
                    super::HitSkillKind::Battle
                },
            });
        }
    }

    fn reacts_immediately(&self, fact: &CombatFact) -> bool {
        matches!(
            fact,
            CombatFact::PhysAnomalyApplied { .. } | CombatFact::TargetLaunched
        )
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if state.gravity_until_ms > view.combat_ms {
            match fact {
                CombatFact::PhysAnomalyApplied { .. } => {
                    self.refresh_vulnerability(state, view, fx)
                }
                CombatFact::TargetLaunched => fx.emit(WorldEffect::ExtendAirborne {
                    until_ms: state.gravity_until_ms,
                }),
                _ => {}
            }
        }
        if let CombatFact::ArtsAnomalyApplied { kind, .. } = *fact
            && !matches!(kind, ArtsAnomalyKind::NaturalBurst)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::ArtsAnomalyApplied,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
            });
        }
    }
}
