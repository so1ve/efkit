use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation,
    OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope,
    TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    vortex_ends: [u64; 2],
    pub graphic_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleTornado,
    ComboVortex,
    UltOpenField,
    FieldTick,
    Tornado { count: u8, plunge: bool, left: u8 },
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    water_mult: f64,
    tornado_mult: f64,
    sp_return_1: f64,
    sp_return_2: f64,
    vuln_1: f64,
    vuln_2: f64,
    vuln_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    vortex_dur_ms: u64,
    ult_cd_ms: u64,
    ult_field_mult: f64,
    natural_wave_mult: f64,
    plunge_wave_mult: f64,
    plunge_poise: f64,
    graphic_dur_ms: u64,
    plunge_tornado_scale: f64,
    slow_linger: u64,
    tornado_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Tangtang;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let talent_wave_up = view.modified_talent(1, SkillSlotKey::Ultimate, "dmg_up_water_ult");
        let tornado = view.bb(SkillSlotKey::Battle, 1);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            water_mult: bbb["atk_scale_1"] * 5.0,
            tornado_mult: tornado["normalskill_atk_scale01"],
            sp_return_1: bb_val(&bbb, "atb_return", 20.0),
            sp_return_2: bb_val(&bbb, "atb_return_02", 40.0)
                + if view.potential >= 1 { 10.0 } else { 0.0 },
            vuln_1: bb_val(&bbb, "rate_spellvulnerable", 0.05),
            vuln_2: bb_val(&bbb, "rate_spellvulnerable_02", 0.10),
            vuln_dur_ms: (bb_val(&bbb, "duration_spellvulnerable", 15.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.4),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            vortex_dur_ms: (bb_val(&cbb, "duration_water", 30.0) * 1000.0).round() as u64,
            ult_cd_ms: view.ult_cd_ms(),
            ult_field_mult: ubb["atk_scale_1"],
            natural_wave_mult: bb_val(&ubb, "atk_scale_2", 4.0),
            plunge_wave_mult: bb_val(&ubb, "atk_scale_3", 7.0),
            plunge_poise: bb_val(&ubb, "poise3", 20.0),
            graphic_dur_ms: (bb_val(&ubb, "display_duration", 4.0) * 1000.0).round() as u64,
            plunge_tornado_scale: if talent_wave_up > 0.0 {
                1.0 + talent_wave_up
            } else {
                0.0
            },
            tornado_ms: (bbb["duration_tornado"] * 1000.0) as u64,
            slow_linger: (view.talent_val(0, "duration_talent1buff", 0.0) * 1000.0) as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::CrystInflictOrSpellBurst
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
        for end in state.vortex_ends {
            hash_remain_bucket(end, now_ms, hasher);
        }
        hash_remain_bucket(state.graphic_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            340,
            920,
            Cue::BattleTornado,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::CrystInflictOrSpellBurst, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            280,
            780,
            Cue::ComboVortex,
            combo_block,
        ));

        let ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            820,
            [(240, Cue::UltOpenField)],
            view.ult_block(),
        );

        out.push(ult);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let live_vortex = state.count(view.combat_ms);
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::battle(if live_vortex >= 2 {
                    "two_vortex_sp"
                } else if live_vortex == 1 {
                    "one_vortex_sp"
                } else {
                    "inflict_cryst"
                })
            },
            FormId::COMBO => MovePresentation::combo("spawn_vortex"),
            FormId::ULTIMATE => MovePresentation::ultimate("open_water_field"),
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
            Cue::BattleTornado => {
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.water_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                );
                hit.hit_segments = 5;
                fx.emit(WorldEffect::DealHit(hit));
                self.start_tornadoes(state, view, false, fx);
            }
            Cue::Tornado {
                count,
                plunge,
                left,
            } => {
                let mult = self.tornado_mult
                    * f64::from(count)
                    * if plunge {
                        self.plunge_tornado_scale
                    } else {
                        1.0
                    };
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Battle,
                    if plunge {
                        "tangtang_plunge_tornado"
                    } else {
                        "tangtang_tornado"
                    },
                    0.0,
                );
                hit.hit_segments = count;
                fx.emit(WorldEffect::DealHit(hit));
                if left > 1 {
                    fx.schedule_cue(
                        self.tornado_ms / 12,
                        Cue::Tornado {
                            count,
                            plunge,
                            left: left - 1,
                        },
                    );
                }
            }
            Cue::ComboVortex => {
                state.vortex_ends.rotate_left(1);
                state.vortex_ends[1] = view.combat_ms + self.vortex_dur_ms;
                if self.slow_linger > 0 {
                    fx.emit(WorldEffect::SetTargetControl {
                        immobilize_ms: 0,
                        slow_ms: self.vortex_dur_ms + self.slow_linger,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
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
            Cue::UltOpenField => {
                state.graphic_expires_ms = view.combat_ms + self.graphic_dur_ms;

                fx.emit(WorldEffect::OpenField {
                    key: "water_field",
                    visual_tag: "water_field",
                    dur_combat_ms: self.graphic_dur_ms,
                    consume_on_plunge: true,
                    plunge_policy_key: Some("tangtang_plunge"),
                });
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 3000,
                    slow_ms: 0,
                });
                fx.schedule_named_cue(0, self.graphic_dur_ms / 8, Cue::FieldTick);
            }
            Cue::FieldTick => {
                self.field_hit(fx);
                let interval = self.graphic_dur_ms / 8;
                if view.combat_ms + interval < state.graphic_expires_ms {
                    fx.schedule_named_cue(0, interval, Cue::FieldTick);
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
        match *fact {
            CombatFact::ArtsInflictionApplied {
                elem: Elem::Cryst, ..
            }
            | CombatFact::SpellBurstTriggered { .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::CrystInflictOrSpellBurst,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Cryst),
                });
            }
            CombatFact::PlungeImpact {
                consumed_field_key, ..
            } => {
                if (consumed_field_key == Some("water_field") || view.has_field("water_field"))
                    && state.graphic_expires_ms > 0
                {
                    state.graphic_expires_ms = 0;
                    fx.cancel_named_cue(0);
                    let mut hit = HitOrder::new(
                        Elem::Cryst,
                        self.plunge_wave_mult,
                        HitSkillKind::Ultimate,
                        "tangtang_ult_plunge_wave",
                        self.plunge_poise,
                    );
                    hit.is_anchor_payoff = true;
                    hit.finishes_ultimate = true;
                    fx.emit(WorldEffect::DealHit(hit));
                    if self.plunge_tornado_scale > 0.0 {
                        self.start_tornadoes(state, view, true, fx);
                    }
                }
            }
            CombatFact::FieldExpired {
                owner_slot,
                key: "water_field",
            } if owner_slot == view.my_slot && state.graphic_expires_ms > 0 => {
                state.graphic_expires_ms = 0;
                self.field_hit(fx);
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.natural_wave_mult,
                    HitSkillKind::Ultimate,
                    "tangtang_ult_wave",
                    15.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        let count = state.count(view.combat_ms);
        if count > 0 {
            let rem = (state.vortex_ends[2 - usize::from(count)] - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "tangtang_vortex".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(count),
                max_stacks: Some(2),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.vortex_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
        if view.has_field("water_field") && state.graphic_expires_ms > view.combat_ms {
            let rem = (state.graphic_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "water_field".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.graphic_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "tangtang_plunge".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }
}

impl State {
    fn count(&self, now: u64) -> u8 {
        self.vortex_ends.iter().filter(|&&end| end > now).count() as u8
    }
}

impl Kit {
    fn field_hit(&self, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        fx.emit(WorldEffect::DealHit(HitOrder::new(
            Elem::Cryst,
            self.ult_field_mult,
            HitSkillKind::Ultimate,
            "tangtang_ult_field",
            0.0,
        )));
    }
    fn start_tornadoes(
        &self,
        state: &mut State,
        view: WorldView<'_>,
        plunge: bool,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let count = state.count(view.combat_ms);
        state.vortex_ends = [0; 2];
        if count > 0 {
            if self.slow_linger > 0 {
                fx.emit(WorldEffect::ClearTargetControl {
                    slow: true,
                    immobilize: false,
                });
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: self.slow_linger,
                });
            }
            if !plunge {
                let refund = if count == 2 {
                    self.sp_return_2
                } else {
                    self.sp_return_1
                };
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (refund * 1000.0) as i64,
                });
            }
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                "tangtang_spell_vuln",
                ElemFilter::AllSpell,
                if count == 2 { self.vuln_2 } else { self.vuln_1 },
                self.vuln_dur_ms,
            )));
        }
        fx.emit(WorldEffect::ApplyArtsInfliction {
            reaction_override: None,
            elem: Elem::Cryst,
            from_battle: !plunge,
            scope: TargetScope::AllTargets,
        });
        fx.schedule_cue(
            self.tornado_ms / 12,
            Cue::Tornado {
                count: count + 1,
                plunge,
                left: 12,
            },
        );
    }
}
