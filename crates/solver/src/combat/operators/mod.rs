mod builder;
mod effects;
mod helpers;
mod types;

pub(crate) use self::builder::*;
pub(crate) use self::effects::*;
pub(crate) use self::helpers::*;
pub(crate) use self::types::*;
pub use self::types::{BuffTarget, ElemFilter};

use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, HudBadgeSpec};

pub(crate) trait OperatorKit: Sized {
    const OP: OperatorId;
    type State: Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;
    type Cue: Copy + Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;

    fn team_panel_aura(_view: AuraSourceView<'_>) -> Option<TeamPanelAura> {
        None
    }

    fn modify_panel(_view: SelfPanelView<'_>, _accum: &mut PanelAccum) {}

    fn stances() -> &'static [StanceSpec] {
        &[]
    }

    fn compile(view: CompileView) -> Self;

    fn accepts_team_sp_convert(&self) -> bool {
        true
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile::default()
    }

    fn combo_trigger(&self) -> ComboTriggerKind;

    fn attack_chain_spec(&self, state: &Self::State, now_ms: u64) -> AttackChainSpec;

    fn controller_final_strike_effects(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
    ) -> FinalStrikeCapability {
        FinalStrikeCapability::NONE
    }

    fn blocks_plunge(&self, _state: &Self::State, _now_ms: u64) -> bool {
        false
    }

    fn blocks_ground_footwork(&self, _state: &Self::State, _now_ms: u64) -> Option<&'static str> {
        None
    }

    fn active_enhanced_stance(
        &self,
        _state: &Self::State,
        _now_ms: u64,
    ) -> Option<(&'static str, u64, bool)> {
        None
    }

    fn incoming_modifiers(
        &self,
        _state: &Self::State,
        _now: u64,
        _is_recipient: bool,
        _modifiers: &mut IncomingModifiers,
    ) {
    }

    fn initial_state(&self, start: StartView) -> Self::State;

    fn initial_combo_opportunity(
        &self,
        _state: &Self::State,
        _start: StartView,
    ) -> Option<(ComboTriggerKind, u64, u8, Option<crate::combat::api::Elem>)> {
        None
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        _now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        std::hash::Hash::hash(state, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    );

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    );

    /// Synchronous listeners update ongoing effects before the next hit in a cue.
    fn reacts_immediately(&self, _fact: &CombatFact) -> bool {
        false
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        _fact: &CombatFact,
        _view: WorldView<'_>,
        _fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
    }

    fn hud_badges(&self, _state: &Self::State, _view: WorldView<'_>, _out: &mut Vec<HudBadgeSpec>) {
    }

    fn derived_policies(&self, _view: TeamStaticView, _out: &mut Vec<DerivedPolicyMeta>) {}

    fn extra_palette_moves(&self, _view: TeamStaticView, _out: &mut Vec<PaletteExtraMove>) {}
}

include!("registry_gen.rs");

impl CompiledKitEnum {
    pub(crate) fn controller_final_strike_effects(
        &self,
        state: &LocalStateEnum,
        view: WorldView<'_>,
    ) -> FinalStrikeCapability {
        match (self, state) {
            (Self::Endministrator(k), LocalStateEnum::Endministrator(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Perlica(k), LocalStateEnum::Perlica(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::ChenQianyu(k), LocalStateEnum::ChenQianyu(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Wulfgard(k), LocalStateEnum::Wulfgard(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Arclight(k), LocalStateEnum::Arclight(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Ember(k), LocalStateEnum::Ember(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Xaihi(k), LocalStateEnum::Xaihi(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Avywenna(k), LocalStateEnum::Avywenna(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Gilberta(k), LocalStateEnum::Gilberta(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Snowshine(k), LocalStateEnum::Snowshine(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Lifeng(k), LocalStateEnum::Lifeng(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Laevatain(k), LocalStateEnum::Laevatain(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Yvonne(k), LocalStateEnum::Yvonne(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::DaPan(k), LocalStateEnum::DaPan(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Akekuri(k), LocalStateEnum::Akekuri(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Catcher(k), LocalStateEnum::Catcher(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Estella(k), LocalStateEnum::Estella(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Fluorite(k), LocalStateEnum::Fluorite(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Antal(k), LocalStateEnum::Antal(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Alesh(k), LocalStateEnum::Alesh(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Ardelia(k), LocalStateEnum::Ardelia(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::LastRite(k), LocalStateEnum::LastRite(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Tangtang(k), LocalStateEnum::Tangtang(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Rossi(k), LocalStateEnum::Rossi(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Pogranichnik(k), LocalStateEnum::Pogranichnik(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::ZhuangFangyi(k), LocalStateEnum::ZhuangFangyi(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Mifu(k), LocalStateEnum::Mifu(s)) => k.controller_final_strike_effects(s, view),
            (Self::Arcane(k), LocalStateEnum::Arcane(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Camille(k), LocalStateEnum::Camille(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Typhoeus(k), LocalStateEnum::Typhoeus(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Liino(k), LocalStateEnum::Liino(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Si(k), LocalStateEnum::Si(s)) => k.controller_final_strike_effects(s, view),
            (Self::ArgentFlow(k), LocalStateEnum::ArgentFlow(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Purrchena(k), LocalStateEnum::Purrchena(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Mimino(k), LocalStateEnum::Mimino(s)) => {
                k.controller_final_strike_effects(s, view)
            }
            (Self::Kay(k), LocalStateEnum::Kay(s)) => k.controller_final_strike_effects(s, view),
            _ => unreachable!("mismatched kit/state variant"),
        }
    }

    pub(crate) fn blocks_plunge(&self, state: &LocalStateEnum, now_ms: u64) -> bool {
        match (self, state) {
            (Self::Endministrator(k), LocalStateEnum::Endministrator(s)) => {
                k.blocks_plunge(s, now_ms)
            }
            (Self::Perlica(k), LocalStateEnum::Perlica(s)) => k.blocks_plunge(s, now_ms),
            (Self::ChenQianyu(k), LocalStateEnum::ChenQianyu(s)) => k.blocks_plunge(s, now_ms),
            (Self::Wulfgard(k), LocalStateEnum::Wulfgard(s)) => k.blocks_plunge(s, now_ms),
            (Self::Arclight(k), LocalStateEnum::Arclight(s)) => k.blocks_plunge(s, now_ms),
            (Self::Ember(k), LocalStateEnum::Ember(s)) => k.blocks_plunge(s, now_ms),
            (Self::Xaihi(k), LocalStateEnum::Xaihi(s)) => k.blocks_plunge(s, now_ms),
            (Self::Avywenna(k), LocalStateEnum::Avywenna(s)) => k.blocks_plunge(s, now_ms),
            (Self::Gilberta(k), LocalStateEnum::Gilberta(s)) => k.blocks_plunge(s, now_ms),
            (Self::Snowshine(k), LocalStateEnum::Snowshine(s)) => k.blocks_plunge(s, now_ms),
            (Self::Lifeng(k), LocalStateEnum::Lifeng(s)) => k.blocks_plunge(s, now_ms),
            (Self::Laevatain(k), LocalStateEnum::Laevatain(s)) => k.blocks_plunge(s, now_ms),
            (Self::Yvonne(k), LocalStateEnum::Yvonne(s)) => k.blocks_plunge(s, now_ms),
            (Self::DaPan(k), LocalStateEnum::DaPan(s)) => k.blocks_plunge(s, now_ms),
            (Self::Akekuri(k), LocalStateEnum::Akekuri(s)) => k.blocks_plunge(s, now_ms),
            (Self::Catcher(k), LocalStateEnum::Catcher(s)) => k.blocks_plunge(s, now_ms),
            (Self::Estella(k), LocalStateEnum::Estella(s)) => k.blocks_plunge(s, now_ms),
            (Self::Fluorite(k), LocalStateEnum::Fluorite(s)) => k.blocks_plunge(s, now_ms),
            (Self::Antal(k), LocalStateEnum::Antal(s)) => k.blocks_plunge(s, now_ms),
            (Self::Alesh(k), LocalStateEnum::Alesh(s)) => k.blocks_plunge(s, now_ms),
            (Self::Ardelia(k), LocalStateEnum::Ardelia(s)) => k.blocks_plunge(s, now_ms),
            (Self::LastRite(k), LocalStateEnum::LastRite(s)) => k.blocks_plunge(s, now_ms),
            (Self::Tangtang(k), LocalStateEnum::Tangtang(s)) => k.blocks_plunge(s, now_ms),
            (Self::Rossi(k), LocalStateEnum::Rossi(s)) => k.blocks_plunge(s, now_ms),
            (Self::Pogranichnik(k), LocalStateEnum::Pogranichnik(s)) => k.blocks_plunge(s, now_ms),
            (Self::ZhuangFangyi(k), LocalStateEnum::ZhuangFangyi(s)) => k.blocks_plunge(s, now_ms),
            (Self::Mifu(k), LocalStateEnum::Mifu(s)) => k.blocks_plunge(s, now_ms),
            (Self::Arcane(k), LocalStateEnum::Arcane(s)) => k.blocks_plunge(s, now_ms),
            (Self::Camille(k), LocalStateEnum::Camille(s)) => k.blocks_plunge(s, now_ms),
            (Self::Typhoeus(k), LocalStateEnum::Typhoeus(s)) => k.blocks_plunge(s, now_ms),
            (Self::Liino(k), LocalStateEnum::Liino(s)) => k.blocks_plunge(s, now_ms),
            (Self::Si(k), LocalStateEnum::Si(s)) => k.blocks_plunge(s, now_ms),
            (Self::ArgentFlow(k), LocalStateEnum::ArgentFlow(s)) => k.blocks_plunge(s, now_ms),
            (Self::Purrchena(k), LocalStateEnum::Purrchena(s)) => k.blocks_plunge(s, now_ms),
            (Self::Mimino(k), LocalStateEnum::Mimino(s)) => k.blocks_plunge(s, now_ms),
            (Self::Kay(k), LocalStateEnum::Kay(s)) => k.blocks_plunge(s, now_ms),
            _ => unreachable!("mismatched kit/state variant"),
        }
    }

    pub(crate) fn blocks_ground_footwork(
        &self,
        state: &LocalStateEnum,
        now_ms: u64,
    ) -> Option<&'static str> {
        match (self, state) {
            (Self::Endministrator(k), LocalStateEnum::Endministrator(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Perlica(k), LocalStateEnum::Perlica(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::ChenQianyu(k), LocalStateEnum::ChenQianyu(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Wulfgard(k), LocalStateEnum::Wulfgard(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Arclight(k), LocalStateEnum::Arclight(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Ember(k), LocalStateEnum::Ember(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Xaihi(k), LocalStateEnum::Xaihi(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Avywenna(k), LocalStateEnum::Avywenna(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Gilberta(k), LocalStateEnum::Gilberta(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Snowshine(k), LocalStateEnum::Snowshine(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Lifeng(k), LocalStateEnum::Lifeng(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Laevatain(k), LocalStateEnum::Laevatain(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Yvonne(k), LocalStateEnum::Yvonne(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::DaPan(k), LocalStateEnum::DaPan(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Akekuri(k), LocalStateEnum::Akekuri(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Catcher(k), LocalStateEnum::Catcher(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Estella(k), LocalStateEnum::Estella(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Fluorite(k), LocalStateEnum::Fluorite(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Antal(k), LocalStateEnum::Antal(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Alesh(k), LocalStateEnum::Alesh(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Ardelia(k), LocalStateEnum::Ardelia(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::LastRite(k), LocalStateEnum::LastRite(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Tangtang(k), LocalStateEnum::Tangtang(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Rossi(k), LocalStateEnum::Rossi(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Pogranichnik(k), LocalStateEnum::Pogranichnik(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::ZhuangFangyi(k), LocalStateEnum::ZhuangFangyi(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Mifu(k), LocalStateEnum::Mifu(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Arcane(k), LocalStateEnum::Arcane(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Camille(k), LocalStateEnum::Camille(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Typhoeus(k), LocalStateEnum::Typhoeus(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Liino(k), LocalStateEnum::Liino(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Si(k), LocalStateEnum::Si(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::ArgentFlow(k), LocalStateEnum::ArgentFlow(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Purrchena(k), LocalStateEnum::Purrchena(s)) => {
                k.blocks_ground_footwork(s, now_ms)
            }
            (Self::Mimino(k), LocalStateEnum::Mimino(s)) => k.blocks_ground_footwork(s, now_ms),
            (Self::Kay(k), LocalStateEnum::Kay(s)) => k.blocks_ground_footwork(s, now_ms),
            _ => unreachable!("mismatched kit/state variant"),
        }
    }

    pub(crate) fn active_enhanced_stance(
        &self,
        state: &LocalStateEnum,
        now_ms: u64,
    ) -> Option<(&'static str, u64, bool)> {
        match (self, state) {
            (Self::Endministrator(k), LocalStateEnum::Endministrator(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Perlica(k), LocalStateEnum::Perlica(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::ChenQianyu(k), LocalStateEnum::ChenQianyu(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Wulfgard(k), LocalStateEnum::Wulfgard(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Arclight(k), LocalStateEnum::Arclight(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Ember(k), LocalStateEnum::Ember(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Xaihi(k), LocalStateEnum::Xaihi(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Avywenna(k), LocalStateEnum::Avywenna(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Gilberta(k), LocalStateEnum::Gilberta(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Snowshine(k), LocalStateEnum::Snowshine(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Lifeng(k), LocalStateEnum::Lifeng(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Laevatain(k), LocalStateEnum::Laevatain(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Yvonne(k), LocalStateEnum::Yvonne(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::DaPan(k), LocalStateEnum::DaPan(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Akekuri(k), LocalStateEnum::Akekuri(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Catcher(k), LocalStateEnum::Catcher(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Estella(k), LocalStateEnum::Estella(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Fluorite(k), LocalStateEnum::Fluorite(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Antal(k), LocalStateEnum::Antal(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Alesh(k), LocalStateEnum::Alesh(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Ardelia(k), LocalStateEnum::Ardelia(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::LastRite(k), LocalStateEnum::LastRite(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Tangtang(k), LocalStateEnum::Tangtang(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Rossi(k), LocalStateEnum::Rossi(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Pogranichnik(k), LocalStateEnum::Pogranichnik(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::ZhuangFangyi(k), LocalStateEnum::ZhuangFangyi(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Mifu(k), LocalStateEnum::Mifu(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Arcane(k), LocalStateEnum::Arcane(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Camille(k), LocalStateEnum::Camille(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Typhoeus(k), LocalStateEnum::Typhoeus(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Liino(k), LocalStateEnum::Liino(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Si(k), LocalStateEnum::Si(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::ArgentFlow(k), LocalStateEnum::ArgentFlow(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Purrchena(k), LocalStateEnum::Purrchena(s)) => {
                k.active_enhanced_stance(s, now_ms)
            }
            (Self::Mimino(k), LocalStateEnum::Mimino(s)) => k.active_enhanced_stance(s, now_ms),
            (Self::Kay(k), LocalStateEnum::Kay(s)) => k.active_enhanced_stance(s, now_ms),
            _ => unreachable!("mismatched kit/state variant"),
        }
    }

    pub(crate) fn initial_combo_opportunity(
        &self,
        state: &LocalStateEnum,
        start: StartView,
    ) -> Option<(ComboTriggerKind, u64, u8, Option<crate::combat::api::Elem>)> {
        match (self, state) {
            (Self::Endministrator(k), LocalStateEnum::Endministrator(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Perlica(k), LocalStateEnum::Perlica(s)) => k.initial_combo_opportunity(s, start),
            (Self::ChenQianyu(k), LocalStateEnum::ChenQianyu(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Wulfgard(k), LocalStateEnum::Wulfgard(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Arclight(k), LocalStateEnum::Arclight(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Ember(k), LocalStateEnum::Ember(s)) => k.initial_combo_opportunity(s, start),
            (Self::Xaihi(k), LocalStateEnum::Xaihi(s)) => k.initial_combo_opportunity(s, start),
            (Self::Avywenna(k), LocalStateEnum::Avywenna(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Gilberta(k), LocalStateEnum::Gilberta(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Snowshine(k), LocalStateEnum::Snowshine(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Lifeng(k), LocalStateEnum::Lifeng(s)) => k.initial_combo_opportunity(s, start),
            (Self::Laevatain(k), LocalStateEnum::Laevatain(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Yvonne(k), LocalStateEnum::Yvonne(s)) => k.initial_combo_opportunity(s, start),
            (Self::DaPan(k), LocalStateEnum::DaPan(s)) => k.initial_combo_opportunity(s, start),
            (Self::Akekuri(k), LocalStateEnum::Akekuri(s)) => k.initial_combo_opportunity(s, start),
            (Self::Catcher(k), LocalStateEnum::Catcher(s)) => k.initial_combo_opportunity(s, start),
            (Self::Estella(k), LocalStateEnum::Estella(s)) => k.initial_combo_opportunity(s, start),
            (Self::Fluorite(k), LocalStateEnum::Fluorite(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Antal(k), LocalStateEnum::Antal(s)) => k.initial_combo_opportunity(s, start),
            (Self::Alesh(k), LocalStateEnum::Alesh(s)) => k.initial_combo_opportunity(s, start),
            (Self::Ardelia(k), LocalStateEnum::Ardelia(s)) => k.initial_combo_opportunity(s, start),
            (Self::LastRite(k), LocalStateEnum::LastRite(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Tangtang(k), LocalStateEnum::Tangtang(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Rossi(k), LocalStateEnum::Rossi(s)) => k.initial_combo_opportunity(s, start),
            (Self::Pogranichnik(k), LocalStateEnum::Pogranichnik(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::ZhuangFangyi(k), LocalStateEnum::ZhuangFangyi(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Mifu(k), LocalStateEnum::Mifu(s)) => k.initial_combo_opportunity(s, start),
            (Self::Arcane(k), LocalStateEnum::Arcane(s)) => k.initial_combo_opportunity(s, start),
            (Self::Camille(k), LocalStateEnum::Camille(s)) => k.initial_combo_opportunity(s, start),
            (Self::Typhoeus(k), LocalStateEnum::Typhoeus(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Liino(k), LocalStateEnum::Liino(s)) => k.initial_combo_opportunity(s, start),
            (Self::Si(k), LocalStateEnum::Si(s)) => k.initial_combo_opportunity(s, start),
            (Self::ArgentFlow(k), LocalStateEnum::ArgentFlow(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Purrchena(k), LocalStateEnum::Purrchena(s)) => {
                k.initial_combo_opportunity(s, start)
            }
            (Self::Mimino(k), LocalStateEnum::Mimino(s)) => k.initial_combo_opportunity(s, start),
            (Self::Kay(k), LocalStateEnum::Kay(s)) => k.initial_combo_opportunity(s, start),
            _ => unreachable!("mismatched kit/state variant"),
        }
    }
}
