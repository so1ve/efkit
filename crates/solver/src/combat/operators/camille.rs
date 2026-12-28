use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry,
    MoveFlags, MovePresentation, OperatorId, OperatorKit, PaletteExtraMove, ScopedEffectEmitter,
    StartView, TargetScope, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

const FORM_HUNT: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub hunt_expires_ms: u64,
    pub blood_stacks: u8,
    blood_until: u64,
    pub mark_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleBatMark,
    BatBurst,
    BattleFreeHunt,
    ComboSiphon,
    UltCrimsonJudgment,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    fire_vuln: f64,
    mark_ms: u64,
    weak: f64,
    heal: f64,
    heal_scale: f64,
    link_ms: u64,
    blood_ms: u64,
    share: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_mark_bonus_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    hunt_mult: f64,
    hunt_atb: f64,
    hunt_usp: f64,
    hunt_poise: f64,
    blood_self_per_stack: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_atb: f64,
    hunt_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Camille;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FORM_HUNT,
        super::DerivedPolicyFormMeta::start("camille_hunt"),
    )];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[(FORM_HUNT, "camille_hunt")];
    const FORM_ALIASES: &'static [(FormId, &'static [&'static str])] = &[(FORM_HUNT, &["hunt"])];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let c1 = view.bb(SkillSlotKey::Combo, 0);
        let c2 = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let blood_base = view.talent_val(1, "atk_up", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Fire),
            battle_mult: bb_val(&bbb, "atk_scale", 2.0),
            mark_ms: (bbb["bat_duration"] * 1000.0) as u64,
            weak: bbb["weak_scale"],
            heal: view.talent_val(0, "heal_base", 0.0),
            heal_scale: view.talent_val(0, "heal_sub_multi", 0.0),
            link_ms: (view.talent_val(0, "combo_duration", 0.0) * 1000.0) as u64,
            blood_ms: (view.talent_val(1, "duration", 0.0) * 1000.0) as u64,
            share: view.talent_val(1, "teammate_rate", 0.0),
            fire_vuln: bb_val(&bbb, "vulnerable_scale", 0.07),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: c1["atk_scale_1_1"] + c1["atk_scale_1_2"] + c1["atk_scale_1_3"],
            combo_mark_bonus_mult: bbb["bat_atk_scale"],
            combo_atb: bb_val(&c1, "atb", 20.0),
            combo_usp: bb_val(&c1, "usp", 10.0),
            hunt_mult: c2["atk_scale_2_1"]
                + c2["atk_scale_2_2"]
                + c2["atk_scale_2_3"]
                + c2["atk_scale_2_4"],
            hunt_atb: bb_val(&c2, "atb", 20.0) + bb_val(&c2, "atb_ex", 20.0),
            hunt_usp: bb_val(&c2, "usp", 10.0),
            hunt_poise: bb_val(&c2, "display_poise_ex", 20.0),
            blood_self_per_stack: blood_base
                + if view.potential >= 5 && blood_base > 0.0 {
                    0.06
                } else {
                    0.0
                },
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "display_atk_scale", 6.0),
            ult_atb: bb_val(&ubb, "atb", 40.0),
            hunt_dur_ms: (bb_val(&ubb, "duration", 15.0) * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FireInflictConsumed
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
        hash_remain_bucket(state.hunt_expires_ms, now_ms, hasher);
        state.blood_stacks.hash(hasher);
        hash_remain_bucket(state.blood_until, now_ms, hasher);
        hash_remain_bucket(state.mark_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let hunt_live = state.hunt_expires_ms > view.combat_ms;
        out.push(MoveEntry::battle(
            100_000,
            280,
            800,
            Cue::BattleBatMark,
            if hunt_live {
                Some(MoveBlock::AlreadyInStance {
                    key: "camille_hunt",
                })
            } else {
                view.sp_block(100_000)
            },
        ));

        let mut hunt = MoveEntry::battle(
            0,
            260,
            700,
            Cue::BattleFreeHunt,
            if hunt_live {
                None
            } else {
                Some(MoveBlock::NeedsPriorState {
                    key: "camille_ult_hunt",
                })
            },
        )
        .with_form(FORM_HUNT);
        hunt.mv.flags.insert(MoveFlags::COUNTS_AS_COMBO);

        out.push(hunt);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FireInflictConsumed, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            700,
            Cue::ComboSiphon,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            840,
            [(300, Cue::UltCrimsonJudgment)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Fire),
                ..MovePresentation::battle("inflict_fire_vuln")
            },
            FORM_HUNT => MovePresentation {
                variant_key: Some("camille_hunt"),
                followup_parent_action: Some(InstructionActionKind::Ultimate),
                window_remain_ms: Some((state.hunt_expires_ms.saturating_sub(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("camille_hunt"),
                ..MovePresentation::new("camille_hunt", "combo_icon", "free_hunt_sp")
            },
            FormId::COMBO => MovePresentation::combo("followup_sp_gain"),
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Fire),
                ..MovePresentation::ultimate("inflict_fire_open_hunt")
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
            Cue::BattleBatMark => {
                state.mark_expires_ms = view.combat_ms + self.mark_ms;
                fx.emit(WorldEffect::Weaken {
                    rate: self.weak,
                    duration_ms: self.mark_ms,
                });
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Fire,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                    "camille_fire_vuln",
                    ElemFilter::Exact(Elem::Fire),
                    self.fire_vuln,
                    self.mark_ms,
                )));
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::BattleFreeHunt | Cue::ComboSiphon => {
                let hunt = cue == Cue::BattleFreeHunt;
                let marked = state.mark_expires_ms > view.combat_ms;
                let (scale, key, poise, atb, usp) = if hunt {
                    state.hunt_expires_ms = 0;
                    (
                        self.hunt_mult,
                        "camille_hunt",
                        self.hunt_poise,
                        self.hunt_atb,
                        self.hunt_usp,
                    )
                } else {
                    (
                        self.combo_mult,
                        "combo",
                        10.0,
                        self.combo_atb,
                        self.combo_usp,
                    )
                };
                let mut hit = HitOrder::new(Elem::Fire, scale, HitSkillKind::Combo, key, poise);
                hit.hit_segments = if hunt { 4 } else { 3 };
                fx.emit(WorldEffect::DealHit(hit));
                if marked {
                    fx.schedule_cue(200, Cue::BatBurst);
                }
                if (hunt || marked) && self.heal > 0.0 {
                    fx.emit(WorldEffect::Heal {
                        target: super::HealTarget::Slot(view.my_slot),
                        amount: self.heal + self.heal_scale * f64::from(view.runtime_wisd),
                        extra_ratio: 0.0,
                        source: super::HitSkillKind::Combo,
                    });
                    fx.emit(WorldEffect::GainLink {
                        duration_ms: self.link_ms,
                    });
                }
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::BatBurst => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Fire,
                self.combo_mark_bonus_mult,
                HitSkillKind::Battle,
                "camille_bat_burst",
                0.0,
            ))),
            Cue::UltCrimsonJudgment => {
                state.hunt_expires_ms = view.combat_ms + self.hunt_dur_ms;
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Fire,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    15.0,
                );
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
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
        if let CombatFact::Healed {
            source_slot,
            slot,
            was_full,
        } = *fact
            && source_slot == view.my_slot
            && slot == view.my_slot
            && self.blood_self_per_stack > 0.0
        {
            if state.blood_until <= view.combat_ms {
                state.blood_stacks = 0;
            }
            state.blood_until = view.combat_ms + self.blood_ms;
            state.blood_stacks = (state.blood_stacks + 1 + u8::from(was_full)).min(5);
            let bonus = self.blood_self_per_stack * f64::from(state.blood_stacks);
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg(
                "camille_self_fire",
                ElemFilter::Exact(Elem::Fire),
                bonus,
                self.blood_ms,
            )));
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::other_allies_dmg(
                "camille_team_fire",
                ElemFilter::Exact(Elem::Fire),
                bonus * self.share,
                self.blood_ms,
            )));
        }
        if matches!(
            fact,
            CombatFact::ArtsInflictionConsumed {
                elem: Elem::Fire,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FireInflictConsumed,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Fire),
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.hunt_expires_ms > view.combat_ms {
            let rem = (state.hunt_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Fire,
                badge_key: "camille_hunt".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.hunt_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "camille_hunt".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "camille_hunt",
            variant_key: "camille_hunt",
            cue_hint_key: "free_hunt_sp",
        });
    }
}
