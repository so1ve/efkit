use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, BuffStat, BuffTarget, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, PhysAnomalyKind,
    ScenarioRequirements, ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub oath_charges: u8,
    pub sp_bank_milli: i64,
    oath_end: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStart,
    BattleFracture,
    ComboBanner(u8, u8),
    UltOathRush,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: [f64; 2],
    battle_sp: [f64; 4],
    battle_poise: f64,
    combo_poise: [f64; 4],
    oath_ms: u64,
    oath_sp: [f64; 2],
    rush_poise: f64,
    final_poise: f64,
    battle_sp_return: f64,
    combo_cd_ms: u64,
    combo_layer_mults: [f64; 4],
    combo_layer_atbs: [f64; 4],
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_rush_mult: f64,
    oath_hit_mult: f64,
    oath_final_mult: f64,
    banner_threshold_milli: i64,
    banner_max_stacks: u8,
    banner_atk_per_stack: f64,
    banner_arts_per_stack: f64,
    teach_ally_buff_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Pogranichnik;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p5_atb = bb_val(&cbb, "atb_ratio", 1.0);
        let banner_atk = view.talent_val(0, "atk_up", 0.0);
        let banner_em = view.talent_val(0, "physpell_up", 0.0);
        let teach_dur = view.talent_val(1, "duration", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: [bbb["atk_scale"], bbb["atk_scale2"]],
            battle_poise: bbb["poise"],
            battle_sp: ["atb1", "atb2", "atb3", "atb4"].map(|k| bbb[k]),
            battle_sp_return: bb_val(&bbb, "atb_return", 0.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_layer_mults: ["atk_scale", "atk_scale2", "atk_scale3", "atk_scale4"]
                .map(|k| cbb[k]),
            combo_layer_atbs: ["atb1", "atb2", "atb3", "atb4"].map(|k| cbb[k] * p5_atb),
            combo_poise: ["poise1", "poise1", "poise3", "poise4"].map(|k| cbb[k]),
            oath_ms: (ubb["duration"] * 1000.0) as u64,
            oath_sp: [ubb["atb_trigger"], ubb["atb_final"]],
            rush_poise: ubb["poise_rush"],
            final_poise: ubb["poise_final"],
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_rush_mult: bb_val(&ubb, "atk_scale_rush", 3.0),
            oath_hit_mult: bb_val(&ubb, "atk_scale_trigger", 1.0),
            oath_final_mult: bb_val(&ubb, "atk_scale_final", 4.5),
            banner_threshold_milli: if view.potential >= 3 { 60_000 } else { 80_000 },
            banner_max_stacks: if view.potential >= 3 { 5 } else { 3 },
            banner_atk_per_stack: banner_atk,
            banner_arts_per_stack: banner_em,
            teach_ally_buff_ms: (teach_dur * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArmorBreakConsumed
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        state.oath_charges.hash(hasher);
        state.sp_bank_milli.hash(hasher);
        hash_remain_bucket(state.oath_end, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            300,
            840,
            Cue::BattleStart,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::ArmorBreakConsumed, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            740,
            Cue::ComboBanner(view.active_combo_prompt.map_or(0, |p| p.consumed_stacks), 1),
            combo_block,
        ));

        let ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            820,
            [(280, Cue::UltOathRush)],
            view.ult_block(),
        );

        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "fracture",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle(if view.target_break_stacks >= 3 {
                    "consume_break_fracture"
                } else {
                    "fracture_or_break"
                })
            },
            FormId::COMBO => MovePresentation::combo("followup_sp_gain"),
            FormId::ULTIMATE => MovePresentation::ultimate("iron_oath_sp_gain"),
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
            Cue::BattleStart => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult[0],
                    HitSkillKind::Battle,
                    "pogranichnik_slash",
                    self.battle_poise,
                )));
                if view.target_count >= 2 && self.battle_sp_return > 0.0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.battle_sp_return * 1000.0) as i64,
                    });
                }
                fx.schedule_cue(300, Cue::BattleFracture);
            }
            Cue::BattleFracture => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult[1],
                    HitSkillKind::Battle,
                    "battle",
                    self.battle_poise,
                )));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Fracture,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                if view.target_break_stacks > 0 {
                    self.recover(
                        state,
                        self.battle_sp[usize::from(view.target_break_stacks - 1)],
                        fx,
                    );
                }
            }
            Cue::ComboBanner(layers, n) => {
                let i = if n == 3 && layers == 4 {
                    3
                } else {
                    usize::from(n - 1)
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_layer_mults[i],
                    HitSkillKind::Combo,
                    "combo",
                    self.combo_poise[i],
                )));
                self.recover(state, self.combo_layer_atbs[i], fx);
                self.trigger_oath(state, view.my_slot, view, fx);
                if n < layers.min(3) {
                    fx.schedule_cue(180, Cue::ComboBanner(layers, n + 1));
                } else {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.combo_usp * 1000.0) as i64,
                        source: EnergySourceTag::Combo,
                    });
                }
            }
            Cue::UltOathRush => {
                state.oath_charges = 5;
                state.oath_end = view.combat_ms + self.oath_ms;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.ult_rush_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.rush_poise,
                )));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if let CombatFact::PhysAnomalyApplied {
            source_slot,
            consumed_break_stacks,
            ..
        } = *fact
        {
            if consumed_break_stacks > 0 {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::ArmorBreakConsumed,
                    dur_combat_ms: 4000,
                    consumed_stacks: consumed_break_stacks,
                    elem: None,
                });
            }
            self.trigger_oath(state, source_slot, view, fx);
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.oath_charges > 0 && state.oath_end > view.combat_ms {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "pogranichnik_oath".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: Some(state.oath_charges),
                max_stacks: Some(5),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}

impl Kit {
    fn trigger_oath(
        &self,
        state: &mut State,
        source: u8,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if state.oath_charges == 0 || state.oath_end <= view.combat_ms {
            return;
        }
        state.oath_charges -= 1;
        let last = state.oath_charges == 0;
        let (mult, poise, key) = if last {
            (
                self.oath_final_mult,
                self.final_poise,
                "pogranichnik_oath_final",
            )
        } else {
            (self.oath_hit_mult, 0.0, "pogranichnik_oath_hit")
        };
        let mut hit = HitOrder::new(Elem::Physical, mult, HitSkillKind::Ultimate, key, poise);
        hit.finishes_ultimate = last;
        fx.emit(WorldEffect::DealHit(hit));
        self.recover(state, self.oath_sp[usize::from(last)], fx);
        if self.teach_ally_buff_ms > 0 {
            self.morale(super::BuffTarget::Slot(source), self.teach_ally_buff_ms, fx);
        }
    }
    fn recover(&self, state: &mut State, amount: f64, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let sp_milli = (amount * 1000.0).round() as i64;
        fx.emit(WorldEffect::RecoverSkillSp { sp_milli });
        if self.banner_atk_per_stack > 0.0 {
            state.sp_bank_milli += sp_milli;
            while state.sp_bank_milli >= self.banner_threshold_milli {
                state.sp_bank_milli -= self.banner_threshold_milli;
                self.morale(BuffTarget::SelfOnly, 20000, fx);
            }
        }
    }
    fn morale(&self, target: BuffTarget, duration: u64, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let own = target == BuffTarget::SelfOnly;
        for (key, stat, value) in [
            (
                if own {
                    "pogranichnik_banner_atk"
                } else {
                    "pogranichnik_ally_atk"
                },
                BuffStat::AtkPct,
                self.banner_atk_per_stack,
            ),
            (
                if own {
                    "pogranichnik_banner_arts"
                } else {
                    "pogranichnik_ally_arts"
                },
                BuffStat::ArtsIntensity,
                self.banner_arts_per_stack,
            ),
        ] {
            let mut buff = BuffRequest::new(key, target, stat, ElemFilter::All, value, duration);
            if own {
                buff.stack_mode = super::BuffStackMode::Independent {
                    max_stacks: self.banner_max_stacks,
                };
            }
            fx.emit(WorldEffect::ApplyBuff(buff));
        }
    }
}
