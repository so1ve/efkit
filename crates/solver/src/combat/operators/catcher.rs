use crate::combat::api::{ComboTriggerKind, DummyTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, CombatFact, CompileView, DefaultRoleClass, EnergySourceTag, FormId, HitOrder,
    HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId,
    OperatorKit, PhysAnomalyKind, ScenarioRequirements, ScopedEffectEmitter, StartView, StateTags,
    StatusEffectKind, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    Guard,
    BattleShieldBash,
    ComboFortify,
    UltSuppress(u8),
    Wave,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_sp_return: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: [f64; 3],
    ult_poise: [f64; 3],
    wave_mult: f64,
    waves: u8,
    bonus: bool,
    shield_base: f64,
    shield_rate: f64,
    shield_ms: u64,
    shield_refund: i64,
    weaken_rate: f64,
    weaken_ms: u64,
    shelter: f64,
    trigger_hp: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Catcher;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: super::SelfPanelView<'_>, panel: &mut super::PanelAccum) {
        if let Some(bb) = view.catalog_op.talent_bb(0, view.elite) {
            panel.defense += f64::from(view.will_val / 10) * bb["rate"];
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let extra_waves = view.talent_val(1, "talent_1", 0.0);
        let wave_scale = view.talent_val(1, "atk_scale_shockwave", 0.0);
        Self {
            wave_mult: wave_scale,
            waves: if wave_scale > 0.0 {
                extra_waves as u8 + 1
            } else {
                0
            },
            bonus: view.potential >= 1,
            shield_base: cbb["shield_base"],
            shield_rate: cbb["shield_def_rate"],
            shield_ms: ((cbb["shield_duration"] + bb_val(&cbb, "potential3_duration", 0.0))
                * 1000.0) as u64,
            shield_refund: (bb_val(&bbb, "potential5_atb", 0.0) * 1000.0) as i64,
            weaken_rate: ubb["weak_scale"],
            weaken_ms: (ubb["weak_duration"] * 1000.0) as u64,
            shelter: bbb["taken_dmg"],
            trigger_hp: cbb["trigger_hp_ratio"],
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 4.0),
            battle_sp_return: bb_val(&bbb, "atb_return_base", 30.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 0.55) + bb_val(&cbb, "atk_scale_1", 2.25),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: [ubb["atk_scale"], ubb["atk_scale_1"], ubb["atk_scale_2"]],
            ult_poise: [ubb["poise"], ubb["poise"], ubb["poise1"]],
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ENEMY_ATTACKS | ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveEnemyCharge
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        let mut battle = MoveEntry::battle(100_000, 0, 840, Cue::Guard, view.sp_block(100_000));
        battle.mv.tags.insert(StateTags::GUARDING);
        battle.counter = Some(Cue::BattleShieldBash);
        out.push(battle);

        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            700,
            Cue::ComboFortify,
            if view.conditions.enemy_attacks {
                view.combo_prompt_block(self.combo_trigger(), 0)
            } else {
                Some(MoveBlock::DummyUnsupportedTrigger {
                    trigger: DummyTriggerKind::EnemyCharge,
                })
            },
        ));

        let mut ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            860,
            [
                (180, Cue::UltSuppress(0)),
                (340, Cue::UltSuppress(1)),
                (540, Cue::UltSuppress(2)),
            ],
            view.ult_block(),
        );
        for i in 0..self.waves {
            ult.cues.push((620 + u32::from(i) * 80, Cue::Wave));
        }
        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle("break_shelter")
            },
            FormId::COMBO => MovePresentation::combo("intercept_shield"),
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("break_weaken")
            },
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::Guard => {
                fx.emit(WorldEffect::ApplyBuff(super::BuffRequest::new(
                    "catcher_shelter",
                    super::BuffTarget::AllAllies,
                    super::BuffStat::Shelter,
                    super::ElemFilter::All,
                    self.shelter,
                    840,
                )));
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_return * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: StatusEffectKind::Shelter,
                });
            }
            Cue::BattleShieldBash => {
                if view.shielded && self.shield_refund > 0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: self.shield_refund,
                    });
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    20.0,
                )));
            }
            Cue::ComboFortify => {
                fx.emit(WorldEffect::Shield {
                    amount: self.shield_base + self.shield_rate * f64::from(view.defense),
                    duration_ms: self.shield_ms,
                    attack: 0.0,
                    target: super::ShieldTarget::SelfAndAlly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltSuppress(i) => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult[i as usize],
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise[i as usize],
                );
                hit.finishes_ultimate = i == 2;
                fx.emit(WorldEffect::DealHit(hit));
                if i == 2 {
                    fx.emit(WorldEffect::PhysicalControl {
                        kind: super::PhysicalControl::Knockdown,
                        duration_ms: 0,
                        forced: false,
                        from_battle: false,
                    });
                } else {
                    fx.emit(WorldEffect::Weaken {
                        rate: self.weaken_rate,
                        duration_ms: self.weaken_ms,
                    });
                }
            }
            Cue::Wave => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                self.wave_mult,
                HitSkillKind::Ultimate,
                "catcher_wave",
                0.0,
            ))),
        }
        if self.bonus && matches!(cue, Cue::BattleShieldBash | Cue::UltSuppress(_)) {
            let mut hit = HitOrder::new(
                Elem::Physical,
                0.0,
                HitSkillKind::Other,
                "catcher_defense",
                0.0,
            );
            hit.flat_damage = 300.0 + 5.0 * f64::from(view.defense);
            fx.emit(WorldEffect::DealHit(hit));
        }
    }
    fn on_fact(
        &self,
        _state: &mut State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let trigger = match fact {
            CombatFact::EnemyCharging => self.combo_trigger(),
            CombatFact::ControllerAttacked { blocked: false, .. }
                if view.controller_hp_ratio < self.trigger_hp =>
            {
                ComboTriggerKind::ReactiveAllyLowHp
            }
            _ => return,
        };
        fx.emit(WorldEffect::OpenComboOpportunity {
            trigger,
            dur_combat_ms: 4000,
            consumed_stacks: 1,
            elem: None,
        });
    }
}
