use crate::combat::api::{Elem, InstructionActionKind};

use super::LocalCueEnum;
use super::types::{MoveBlock, MoveExecutionLocus, MoveTacticalRole, StanceMetadata};

#[derive(Clone, Copy, Debug)]
pub struct InlineCues<C: Copy> {
    buf: [Option<(u32, C)>; 8],
    len: u8,
}

impl<C: Copy> Default for InlineCues<C> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<C: Copy> InlineCues<C> {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            buf: [None; 8],
            len: 0,
        }
    }

    #[inline]
    pub const fn single(offset_ms: u32, cue: C) -> Self {
        let mut buf = [None; 8];
        buf[0] = Some((offset_ms, cue));
        Self { buf, len: 1 }
    }

    #[inline]
    pub fn push(&mut self, item: (u32, C)) {
        let idx = self.len as usize;

        self.buf[idx] = Some(item);
        self.len += 1;
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (u32, C)> + '_ {
        self.buf[..(self.len as usize)].iter().filter_map(|&x| x)
    }

    #[inline]
    pub fn map_into<U: Copy>(&self, wrap: fn(C) -> U) -> InlineCues<U> {
        let mut out = InlineCues::empty();
        for i in 0..(self.len as usize) {
            if let Some((off, c)) = self.buf[i] {
                out.buf[i] = Some((off, wrap(c)));
            }
        }
        out.len = self.len;
        out
    }
}

impl<C: Copy> From<Vec<(u32, C)>> for InlineCues<C> {
    fn from(v: Vec<(u32, C)>) -> Self {
        let mut out = Self::empty();
        for item in v {
            out.push(item);
        }
        out
    }
}

impl<C: Copy, const N: usize> From<[(u32, C); N]> for InlineCues<C> {
    fn from(arr: [(u32, C); N]) -> Self {
        let mut out = Self::empty();
        for item in arr {
            out.push(item);
        }
        out
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MoveDescriptor<C: Copy = LocalCueEnum> {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub form_aliases: &'static [&'static str],
    pub action_key: &'static str,
    pub variant_key: Option<&'static str>,
    pub icon_kind: &'static str,
    pub cue_hint_key: &'static str,
    pub visual_tag: &'static str,
    pub elem_hint: Option<Elem>,
    pub sp_cost_milli: i64,
    pub spends_ult_energy: bool,
    pub fuels_charge_loop: bool,
    pub consumes_combo_prompt: bool,
    pub starts_combo_cd_ms: Option<u64>,
    pub starts_ult_cd_ms: Option<u64>,
    pub can_off_field: bool,
    pub preserves_controller_chain: bool,
    pub continues_controller_swing: bool,
    pub cinematic_stop_ms: u32,
    pub actor_occupy_combat_ms: u32,
    pub input_lock_elapsed_ms: u32,
    pub derived_policy_key: Option<&'static str>,
    pub ergonomics_cost: u16,
    pub consumes_team_reaction_for_self: bool,
    pub is_armed_payoff: bool,
    pub waits_for_inflight_damage: bool,
    pub opens_damage_pool: bool,
    pub guards_controller: bool,
    pub counter: Option<C>,
    pub counts_as_combo: bool,
    pub execution_locus: MoveExecutionLocus,
    pub opens_enhanced_stance: Option<StanceMetadata>,
    pub opens_aerial_volley: Option<(&'static str, u8, u32)>,
    pub channeled_duration_ms: Option<u32>,
    pub opens_final_strike_window: Option<(&'static str, u8, u32)>,
    pub is_precise_followup: bool,
    pub followup_window: Option<(&'static str, Option<u32>)>,
    pub followup_parent_action: Option<InstructionActionKind>,
    pub followup_parent_form: Option<&'static str>,
    pub tactical_role: MoveTacticalRole,
    pub block: Option<MoveBlock>,
    pub cues: InlineCues<C>,
}

impl<C: Copy> MoveDescriptor<C> {
    #[inline]
    pub const fn opens_enhanced_basic_stance_ms(&self) -> Option<u32> {
        match self.opens_enhanced_stance {
            Some(meta) => Some(meta.duration_combat_ms),
            None => None,
        }
    }

    #[inline]
    pub const fn takes_forced_control(&self) -> bool {
        match self.opens_enhanced_stance {
            Some(meta) => meta.takes_forced_control,
            None => false,
        }
    }

    /// A follow-up completes the chain already started by its first derived move.
    pub fn policy_start(&self) -> Option<&'static str> {
        self.derived_policy_key
            .filter(|_| self.tactical_role != MoveTacticalRole::ChainContinuation)
    }

    pub fn battle(
        form_id: &'static str,
        action_key: &'static str,
        sp_cost_milli: i64,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Battle,
            form_id,
            form_aliases: &[],
            action_key,
            variant_key: None,
            icon_kind: "battle",
            cue_hint_key: if sp_cost_milli >= 100_000 {
                "spend_1_sp"
            } else if sp_cost_milli > 0 {
                "ready_sp"
            } else {
                "free_followup"
            },
            visual_tag: "",
            elem_hint: None,
            sp_cost_milli,
            spends_ult_energy: false,
            fuels_charge_loop: false,
            consumes_combo_prompt: false,
            starts_combo_cd_ms: None,
            starts_ult_cd_ms: None,
            can_off_field: true,
            preserves_controller_chain: false,
            continues_controller_swing: false,
            cinematic_stop_ms: 0,
            actor_occupy_combat_ms: occupy_ms,
            input_lock_elapsed_ms: 170,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            is_armed_payoff: false,
            waits_for_inflight_damage: false,
            opens_damage_pool: false,
            guards_controller: false,
            counter: None,
            counts_as_combo: false,
            execution_locus: MoveExecutionLocus::Caster,
            opens_enhanced_stance: None,
            opens_aerial_volley: None,
            channeled_duration_ms: None,
            opens_final_strike_window: None,
            is_precise_followup: false,
            followup_window: None,
            followup_parent_action: None,
            followup_parent_form: None,
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn combo(
        form_id: &'static str,
        action_key: &'static str,
        base_cd_ms: u64,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Combo,
            form_id,
            form_aliases: &[],
            action_key,
            variant_key: None,
            icon_kind: "combo",
            cue_hint_key: "on_prompt",
            visual_tag: "",
            elem_hint: None,
            sp_cost_milli: 0,
            spends_ult_energy: false,
            fuels_charge_loop: false,
            consumes_combo_prompt: true,
            starts_combo_cd_ms: Some(base_cd_ms),
            starts_ult_cd_ms: None,
            can_off_field: true,
            preserves_controller_chain: true,
            continues_controller_swing: false,
            cinematic_stop_ms: 0,
            actor_occupy_combat_ms: occupy_ms,
            input_lock_elapsed_ms: 150,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            is_armed_payoff: false,
            waits_for_inflight_damage: false,
            opens_damage_pool: false,
            guards_controller: false,
            counter: None,
            counts_as_combo: false,
            execution_locus: MoveExecutionLocus::Caster,
            opens_enhanced_stance: None,
            opens_aerial_volley: None,
            channeled_duration_ms: None,
            opens_final_strike_window: None,
            is_precise_followup: false,
            followup_window: None,
            followup_parent_action: None,
            followup_parent_form: None,
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn ultimate(
        form_id: &'static str,
        action_key: &'static str,
        ult_cd_ms: u64,
        cinematic_stop_ms: u32,
        occupy_combat_ms: u32,
        cues: impl Into<InlineCues<C>>,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Ultimate,
            form_id,
            form_aliases: &[],
            action_key,
            variant_key: None,
            icon_kind: "ult",
            cue_hint_key: "burst_window",
            visual_tag: "",
            elem_hint: None,
            sp_cost_milli: 0,
            spends_ult_energy: true,
            fuels_charge_loop: false,
            consumes_combo_prompt: false,
            starts_combo_cd_ms: None,
            starts_ult_cd_ms: Some(ult_cd_ms),
            can_off_field: true,
            preserves_controller_chain: false,
            continues_controller_swing: false,
            cinematic_stop_ms,
            actor_occupy_combat_ms: occupy_combat_ms,
            input_lock_elapsed_ms: 180,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            is_armed_payoff: false,
            waits_for_inflight_damage: false,
            opens_damage_pool: false,
            guards_controller: false,
            counter: None,
            counts_as_combo: false,
            execution_locus: MoveExecutionLocus::Caster,
            opens_enhanced_stance: None,
            opens_aerial_volley: None,
            channeled_duration_ms: None,
            opens_final_strike_window: None,
            is_precise_followup: false,
            followup_window: None,
            followup_parent_action: None,
            followup_parent_form: None,
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: cues.into(),
        }
    }

    #[inline]
    pub fn map_cues<U: Copy>(self, wrap: fn(C) -> U) -> MoveDescriptor<U> {
        MoveDescriptor {
            action: self.action,
            form_id: self.form_id,
            form_aliases: self.form_aliases,
            action_key: self.action_key,
            variant_key: self.variant_key,
            icon_kind: self.icon_kind,
            cue_hint_key: self.cue_hint_key,
            visual_tag: self.visual_tag,
            elem_hint: self.elem_hint,
            sp_cost_milli: self.sp_cost_milli,
            spends_ult_energy: self.spends_ult_energy,
            fuels_charge_loop: self.fuels_charge_loop,
            consumes_combo_prompt: self.consumes_combo_prompt,
            starts_combo_cd_ms: self.starts_combo_cd_ms,
            starts_ult_cd_ms: self.starts_ult_cd_ms,
            can_off_field: self.can_off_field,
            preserves_controller_chain: self.preserves_controller_chain,
            continues_controller_swing: self.continues_controller_swing,
            cinematic_stop_ms: self.cinematic_stop_ms,
            actor_occupy_combat_ms: self.actor_occupy_combat_ms,
            input_lock_elapsed_ms: self.input_lock_elapsed_ms,
            derived_policy_key: self.derived_policy_key,
            ergonomics_cost: self.ergonomics_cost,
            consumes_team_reaction_for_self: self.consumes_team_reaction_for_self,
            is_armed_payoff: self.is_armed_payoff,
            waits_for_inflight_damage: self.waits_for_inflight_damage,
            opens_damage_pool: self.opens_damage_pool,
            guards_controller: self.guards_controller,
            counter: self.counter.map(wrap),
            counts_as_combo: self.counts_as_combo,
            execution_locus: self.execution_locus,
            opens_enhanced_stance: self.opens_enhanced_stance,
            opens_aerial_volley: self.opens_aerial_volley,
            channeled_duration_ms: self.channeled_duration_ms,
            opens_final_strike_window: self.opens_final_strike_window,
            is_precise_followup: self.is_precise_followup,
            followup_window: self.followup_window,
            followup_parent_action: self.followup_parent_action,
            followup_parent_form: self.followup_parent_form,
            tactical_role: self.tactical_role,
            block: self.block,
            cues: self.cues.map_into(wrap),
        }
    }
}

#[derive(Default)]
pub struct MoveList {
    pub items: Vec<MoveDescriptor>,
}

pub struct LocalMoveBuilder<'a, C: Copy> {
    out: &'a mut MoveList,
    wrap: fn(C) -> LocalCueEnum,
}

impl<'a, C: Copy> LocalMoveBuilder<'a, C> {
    pub fn new(out: &'a mut MoveList, wrap: fn(C) -> LocalCueEnum) -> Self {
        Self { out, wrap }
    }

    #[inline]
    pub fn push(&mut self, desc: MoveDescriptor<C>) {
        self.out.items.push(desc.map_cues(self.wrap));
    }
}
