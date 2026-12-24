use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveDescriptor, OperatorId,
    OperatorKit, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect,
    WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    freeze_ready_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleHookFreeze,
    ComboReel,
    UltTidalCast,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    layer_atbs: [f64; 4],
    self_freeze_usp: f64,
    ally_freeze_usp: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    rare_mult: f64,
    chance: f64,
    chance_per_ten: f64,
    chance_cap: f64,
    rare_atb: f64,
    rare_atk: f64,
    rare_duration_ms: u64,
    kill_atb: f64,
    atb_cap: f64,
    execute_scale: f64,
    combo_guaranteed_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_atb: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Alesh;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p1_sp = bb_val(&bbb, "potential_1_atb", 0.0);
        let ally_u = view.talent_val(0, "usp", 0.0);
        let self_u = view.talent_val(0, "usp_self", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 4.5),
            layer_atbs: [
                bb_val(&bbb, "atb_1", 15.0) + p1_sp,
                bb_val(&bbb, "atb_2", 25.0) + p1_sp,
                bb_val(&bbb, "atb_3", 35.0) + p1_sp,
                bb_val(&bbb, "atb_4", 45.0) + p1_sp,
            ],
            self_freeze_usp: ally_u + self_u,
            ally_freeze_usp: ally_u,
            combo_cd_ms: view.combo_base_cd_ms(),
            rare_mult: cbb["atk_scale_display_ex"],
            chance: cbb["prob"],
            chance_per_ten: view.talent_val(1, "prob_add", 0.0),
            chance_cap: view.talent_val(1, "prob_max", 0.0),
            rare_atb: cbb["atb_sp"],
            rare_atk: bb_val(&cbb, "atk_up", 0.0),
            rare_duration_ms: (bb_val(&cbb, "Duration", 0.0) * 1000.0) as u64,
            kill_atb: ubb["atb_up"],
            atb_cap: ubb["atb_max"],
            execute_scale: bb_val(&ubb, "atk_up", 1.0),
            combo_mult: bb_val(&cbb, "atk_scale_display", 3.0),
            combo_guaranteed_atb: bb_val(&cbb, "atb", 15.0),
            combo_usp: bb_val(&cbb, "usp_normal", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 9.8),
            ult_atb: bb_val(&ubb, "atb", 25.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsInflictOrAnomalyOrCrystalConsumed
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
        let has_cryst =
            view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0;
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            280,
            820,
            Cue::BattleHookFreeze,
            view.sp_block(100_000),
        );
        battle.consumes_team_reaction_for_self = false;
        if has_cryst {
            battle.cue_hint_key = "consume_cryst_freeze_sp";
            battle.visual_tag = "frozen";
            battle.elem_hint = Some(Elem::Cryst);
        } else {
            battle.cue_hint_key = "phys_hook";
        }
        out.push(battle);

        let combo_block =
            view.combo_prompt_block(ComboTriggerKind::ArtsInflictOrAnomalyOrCrystalConsumed, 0);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboReel,
            combo_block,
        );
        combo.cue_hint_key = "followup_sp_gain";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1250,
            840,
            [(300, Cue::UltTidalCast)],
            view.ult_block(),
        );
        ult.cue_hint_key = "inflict_cryst_sp";
        ult.visual_tag = "inflict";
        ult.elem_hint = Some(Elem::Cryst);
        ult.fuels_charge_loop = true;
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
            Cue::BattleHookFreeze => {
                if view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0 {
                    let idx = (view.target_inflict_stacks.clamp(1, 4) - 1) as usize;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: Some(Elem::Cryst),
                        emit_consume_fact: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.layer_atbs[idx] * 1000.0).round() as i64,
                    });
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        duration: None,
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboReel => {
                let chance = self.chance
                    + (f64::from(view.runtime_wisd / 10) * self.chance_per_ten)
                        .min(self.chance_cap);
                let mult = self.combo_mult + chance * (self.rare_mult - self.combo_mult);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_guaranteed_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::ExpectedSkillSp {
                    sp_milli: (chance * self.rare_atb * 1000.0).round() as i64,
                });
                if self.rare_atk > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk(
                        "alesh_rare_fish",
                        chance * self.rare_atk,
                        self.rare_duration_ms,
                    )));
                }
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltTidalCast => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Cryst,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_mult
                        * if view.conditions.target_below_half_hp {
                            self.execute_scale
                        } else {
                            1.0
                        },
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: ((self.ult_atb
                        + if view.conditions.allow_target_kill {
                            self.kill_atb * f64::from(view.target_count)
                        } else {
                            0.0
                        })
                    .min(self.atb_cap)
                        * 1000.0)
                        .round() as i64,
                });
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
        let amount = match *fact {
            CombatFact::ArtsAnomalyConsumed { .. }
            | CombatFact::AttachmentConsumed {
                key: "originium_crystal",
                ..
            } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: self.combo_trigger(),
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
                return;
            }
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Frozen,
                source_slot,
                ..
            } if source_slot == view.my_slot => self.self_freeze_usp,
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Frozen,
                ..
            }
            | CombatFact::AttachmentApplied {
                key: "originium_crystal",
            } => self.ally_freeze_usp,
            _ => return,
        };
        if amount > 0.0 && view.combat_ms >= state.freeze_ready_ms {
            state.freeze_ready_ms = view.combat_ms + 3000;
            fx.emit(WorldEffect::GrantSelfEnergy {
                amount_milli: (amount * 1000.0) as i64,
                flat: false,
                source: EnergySourceTag::TalentFlat,
            });
        }
    }
}
