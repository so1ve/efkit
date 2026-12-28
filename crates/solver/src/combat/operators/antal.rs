use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation,
    OperatorId, OperatorKit, PhysAnomalyKind, ScenarioRequirements, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    focus_until: u64,
    boost_at: u64,
    echo: Option<Echo>,
    heal_ready: [u32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Echo {
    Arts(Elem),
    Physical(PhysAnomalyKind, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    FocusBoost,
    BattleFocusVuln,
    ComboEcho(Option<Echo>),
    UltOverclock,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_vuln: f64,
    focus_delay: u64,
    focus_bonus: f64,
    kill_refund: i64,
    heal: f64,
    heal_rate: f64,
    heal_cd: u64,
    evade_heal: f64,
    evade_rate: f64,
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

    fn modify_panel(view: super::SelfPanelView<'_>, panel: &mut super::PanelAccum) {
        if let Some(t) = view.catalog_op.talent_bb(1, view.elite) {
            panel.immunity[0] = t["probability"];
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Pulse),
            battle_mult: bb_val(&bbb, "atk_scale", 2.0),
            focus_delay: (bb_val(&bbb, "delay_time", 0.0) * 1000.0) as u64,
            focus_bonus: bb_val(&bbb, "potential_5_rate", 0.0),
            kill_refund: (bb_val(&bbb, "potential_3_atb", 0.0) * 1000.0) as i64,
            heal: view.talent_val(0, "healvalue", 0.0),
            heal_rate: view.talent_val(0, "multiplier", 0.0),
            heal_cd: (view.talent_val(0, "cd", 0.0) * 1000.0) as u64,
            evade_heal: view.talent_val(1, "healvalue", 0.0),
            evade_rate: view.talent_val(1, "heal_scale", 0.0),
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

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ALLOW_TARGET_KILL
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsInflictOrBreakOnFocus
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        out.push(MoveEntry::battle(
            100_000,
            260,
            740,
            Cue::BattleFocusVuln,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::ArtsInflictOrBreakOnFocus, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            680,
            Cue::ComboEcho(state.echo),
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1200,
            650,
            [(200, Cue::UltOverclock)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "vuln",
                ..MovePresentation::battle("apply_pulse_fire_vuln")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "inflict",
                elem_hint: if let Some(Echo::Arts(e)) = state.echo {
                    Some(e)
                } else {
                    None
                },
                ..MovePresentation::combo("copy_inflict")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "amp",
                ..MovePresentation::ultimate("apply_pulse_fire_amp")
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
            Cue::BattleFocusVuln | Cue::FocusBoost => {
                if cue == Cue::BattleFocusVuln {
                    if state.focus_until <= view.combat_ms && self.focus_bonus > 0.0 {
                        state.boost_at = view.combat_ms + self.focus_delay;
                        fx.schedule_named_passive_cue(0, self.focus_delay, Cue::FocusBoost);
                    }
                    state.focus_until = view.combat_ms + self.battle_vuln_dur_ms;
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.battle_mult,
                        HitSkillKind::Battle,
                        "battle",
                        0.0,
                    )));
                }
                if state.focus_until > view.combat_ms {
                    let rate = self.battle_vuln
                        + if view.combat_ms >= state.boost_at {
                            self.focus_bonus
                        } else {
                            0.0
                        };
                    for (key, elem) in [
                        ("antal_pulse_vuln", Elem::Pulse),
                        ("antal_fire_vuln", Elem::Fire),
                    ] {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                            key,
                            ElemFilter::Exact(elem),
                            rate,
                            state.focus_until - view.combat_ms,
                        )));
                    }
                }
            }
            Cue::ComboEcho(echo) => {
                match echo.expect("focus prompt requires an echo") {
                    Echo::Arts(elem) => fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem,
                        from_battle: false,
                        scope: TargetScope::PrimaryOnly,
                    }),
                    Echo::Physical(kind, applied_cc) => fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind,
                        applied_cc,
                        from_battle: false,
                        crush_mult_scale: 1.0,
                    }),
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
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
            Cue::UltOverclock => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "antal_ult_pulse_amp",
                    ElemFilter::Exact(Elem::Pulse),
                    self.ult_amp,
                    self.ult_amp_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "antal_ult_fire_amp",
                    ElemFilter::Exact(Elem::Fire),
                    self.ult_amp,
                    self.ult_amp_dur_ms,
                )));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let now = view.combat_ms;
        match *fact {
            CombatFact::AmplifiedSkillHit { source_slot }
                if self.heal > 0.0 && now >= u64::from(state.heal_ready[source_slot as usize]) =>
            {
                state.heal_ready[source_slot as usize] = (now + self.heal_cd) as u32;
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Slot(source_slot),
                    amount: self.heal + self.heal_rate * f64::from(view.runtime_str),
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Other,
                });
            }
            CombatFact::AttackEvaded { slot } if slot == view.my_slot => {
                fx.emit(WorldEffect::Heal {
                    target: super::HealTarget::Slot(slot),
                    amount: self.evade_heal + self.evade_rate * f64::from(view.runtime_str),
                    extra_ratio: 0.0,
                    source: super::HitSkillKind::Other,
                });
            }
            _ if now >= state.focus_until => {}
            CombatFact::TargetDefeated => {
                state.focus_until = 0;
                state.echo = None;
                fx.emit(WorldEffect::CloseComboOpportunity);
                if self.kill_refund > 0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: self.kill_refund,
                    });
                }
                for key in ["antal_pulse_vuln", "antal_fire_vuln"] {
                    fx.emit(WorldEffect::RemoveBuff { key });
                }
            }
            _ => {
                let (echo, trigger, elem) = match *fact {
                    CombatFact::ArtsInflictionApplied {
                        primary: true,
                        elem,
                        new_stacks: 1..,
                    } => (
                        Echo::Arts(elem),
                        ComboTriggerKind::ArtsInflictOnFocus,
                        Some(elem),
                    ),
                    CombatFact::PhysAnomalyApplied {
                        kind, applied_cc, ..
                    } => (
                        Echo::Physical(kind, applied_cc),
                        ComboTriggerKind::PhysAnomalyOnFocus,
                        None,
                    ),
                    _ => return,
                };
                state.echo = Some(echo);
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger,
                    dur_combat_ms: (state.focus_until - now).min(4000),
                    consumed_stacks: 1,
                    elem,
                });
            }
        }
    }
}
