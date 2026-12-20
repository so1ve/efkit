use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSurf,
    ComboSheepHit,
    ComboSheepCorrupt,
    UltStampede,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    combo_corrupt_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    vuln_rate: f64,
    vuln_dur_ms: u64,
    has_heal_talent: bool,
    combo_cd_ms: u64,
    combo_hit_mult: f64,
    combo_boom_mult: f64,
    combo_corrupt_dur_ms: u64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Ardelia;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let ticks = (bb_val(&ubb, "duration", 3.0) / bb_val(&ubb, "interval", 0.3).max(0.1)).round();

        Self {
            skills: view.skill_labels(),
            combo_corrupt_label: view.combo_sub("腐蚀"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Natural,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 3.2),
            vuln_rate: bb_val(&bbb, "rate_vul_base", 0.20),
            vuln_dur_ms: (bb_val(&bbb, "duration_vul", 30.0) * 1000.0).round() as u64,
            has_heal_talent: view.elite >= 1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_hit_mult: bb_val(&cbb, "atk_scale", 1.0),
            combo_boom_mult: bb_val(&cbb, "atk_scale_boom", 2.5),
            combo_corrupt_dur_ms: (bb_val(&cbb, "duration_corrupt", 7.0) * 1000.0).round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 1.65) * ticks.max(1.0),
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattleSurf,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if view.target_corrupt {
            "消腐蚀挂脆弱"
        } else {
            "自然冲击"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("火山蘑菇云尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需目标无破防且无法术附着时打出重击触发火山蘑菇云")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            820,
            Cue::ComboSheepHit,
            combo_block,
        );
        combo.cues = [(240, Cue::ComboSheepHit), (680, Cue::ComboSheepCorrupt)].into();
        combo.cue_hint = "重击挂腐蚀";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            1100,
            [(380, Cue::UltStampede)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "多段自然冲击";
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
            Cue::BattleSurf => {
                if view.target_corrupt {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        burning: false,
                        conduct: false,
                        frozen: false,
                        corrupt: true,
                        from_battle: true,
                    });
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "ardelia_all_vuln",
                        label: "艾尔黛拉全类脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::All,
                        value: self.vuln_rate,
                        dur_combat_ms: self.vuln_dur_ms,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: true,
                        triggers_phys_vuln_wpn_from_battle: Some(true),
                    }));
                }
                if self.has_heal_talent {
                    fx.emit(WorldEffect::TriggerHealProc {
                        is_combo: false,
                        target_controller_only: true,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboSheepHit => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_hit_mult,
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
            Cue::ComboSheepCorrupt => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Corrupt,
                    dur_ms: self.combo_corrupt_dur_ms,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    self.combo_corrupt_label,
                    5.0,
                )));
            }
            Cue::UltStampede => {
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                );
                hit.hit_segments = 6;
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
        if let CombatFact::FinalStrikeImpact {
            target_was_clean: true,
            ..
        } = *fact
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "无附着无破防目标重击触发火山蘑菇云",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
            });
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnFinalStrike {
                final_strikes_needed: 1,
                requires_battle_arm: false,
            },
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::All,
            dur_combat_ms: self.vuln_dur_ms,
            is_damage_pool: false,
            value_weight: 280,
        });
    }
}
