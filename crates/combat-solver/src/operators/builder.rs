use crate::api::{Elem, InstructionActionKind};
use arrayvec::ArrayVec;

use super::{
    ActionButton, BlockDisposition, FormId, LocalCueEnum, MoveBlock, StanceMetadata, StateTags,
};

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default)]
    pub struct MoveFlags: u8 {
        const SPENDS_ULT = 1 << 0;
        const CONSUMES_COMBO_PROMPT = 1 << 1;
        const OPENS_DAMAGE_POOL = 1 << 2;
        const COUNTS_AS_COMBO = 1 << 3;
        const SETTLES_DAMAGE_POOL = 1 << 4;
        const TRIGGERS_CONTROLLER_FINAL_STRIKE = 1 << 5;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SimMove {
    pub button: ActionButton,
    pub form: FormId,
    pub sp_cost_milli: i32,
    pub cd_ms: u32,
    pub occupy_ms: u16,
    pub input_lock_ms: u16,
    pub cinematic_ms: u16,
    pub flags: MoveFlags,
    pub tags: StateTags,
    pub requires_tags: StateTags,
    pub blocked_by_tags: StateTags,
    pub block: Option<MoveBlock>,
    pub precise_subwindow_ms: Option<u32>,
}

impl SimMove {
    pub fn action(&self) -> InstructionActionKind {
        self.button.action(self.form)
    }

    pub fn is_derived_ult(&self) -> bool {
        self.button == ActionButton::Ultimate && self.form != FormId::ULTIMATE
    }

    pub fn disposition(&self) -> BlockDisposition {
        self.block
            .as_ref()
            .map_or(BlockDisposition::Ready, MoveBlock::disposition)
    }

    pub fn allowed_by(&self, world_tags: StateTags) -> bool {
        !world_tags.intersects(self.blocked_by_tags) && world_tags.contains(self.requires_tags)
    }

    pub fn open_stance(&mut self, takes_control: bool) {
        self.tags.insert(StateTags::ENHANCED_BASIC);
        self.tags.set(StateTags::TAKES_CONTROL, takes_control);
        self.blocked_by_tags
            .set(StateTags::LOCK_SWITCH, takes_control);
    }

    pub fn ground_footwork(&mut self) {
        self.tags.remove(StateTags::ALLOW_OFF_FIELD);
        self.tags.insert(StateTags::GROUND_FOOTWORK);
        self.blocked_by_tags.insert(StateTags::LOCK_GROUND_MOVE);
    }
}

#[derive(Clone, Debug)]
pub struct MoveEntry<C = LocalCueEnum> {
    pub mv: SimMove,
    pub cues: ArrayVec<(u32, C), 8>,
    pub counter: Option<C>,
}

impl<C> MoveEntry<C> {
    pub fn new(
        button: ActionButton,
        form: FormId,
        occupy_ms: u16,
        input_lock_ms: u16,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            mv: SimMove {
                button,
                form,
                occupy_ms,
                input_lock_ms,
                block,
                sp_cost_milli: 0,
                cd_ms: 0,
                cinematic_ms: 0,
                flags: MoveFlags::empty(),
                tags: StateTags::empty(),
                requires_tags: StateTags::empty(),
                blocked_by_tags: StateTags::empty(),
                precise_subwindow_ms: None,
            },
            cues: ArrayVec::new(),
            counter: None,
        }
    }

    pub fn with_form(mut self, form: FormId) -> Self {
        self.mv.form = form;
        self
    }

    pub fn pickup(cue: C, block: Option<MoveBlock>) -> Self {
        let mut entry = Self::new(ActionButton::Context, FormId::PICKUP, 320, 170, block);
        entry.cues.push((160, cue));
        entry.mv.ground_footwork();
        entry
    }

    pub fn battle(
        sp_cost_milli: i32,
        hit_offset_ms: u32,
        occupy_ms: u16,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        let mut entry = Self::new(ActionButton::Battle, FormId::BATTLE, occupy_ms, 170, block);
        entry.mv.sp_cost_milli = sp_cost_milli;
        entry.mv.tags = StateTags::ALLOW_OFF_FIELD;
        entry.cues.push((hit_offset_ms, cue));
        entry
    }

    pub fn combo(
        base_cd_ms: u64,
        hit_offset_ms: u32,
        occupy_ms: u16,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        let mut entry = Self::new(ActionButton::Combo, FormId::COMBO, occupy_ms, 150, block);
        entry.mv.cd_ms = u32::try_from(base_cd_ms).expect("combo cooldown");
        entry.mv.flags = MoveFlags::CONSUMES_COMBO_PROMPT;
        entry.mv.tags = StateTags::ALLOW_OFF_FIELD | StateTags::PRESERVE_CHAIN;
        entry.cues.push((hit_offset_ms, cue));
        entry
    }

    pub fn ultimate(
        ult_cd_ms: u64,
        cinematic_ms: u16,
        occupy_ms: u16,
        cues: impl IntoIterator<Item = (u32, C)>,
        block: Option<MoveBlock>,
    ) -> Self {
        let mut entry = Self::new(
            ActionButton::Ultimate,
            FormId::ULTIMATE,
            occupy_ms,
            180,
            block,
        );
        entry.mv.cd_ms = u32::try_from(ult_cd_ms).expect("ultimate cooldown");
        entry.mv.flags = MoveFlags::SPENDS_ULT;
        entry.mv.tags = StateTags::ALLOW_OFF_FIELD;
        entry.mv.cinematic_ms = cinematic_ms;
        entry.cues.extend(cues);
        entry
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MovePresentation {
    pub action_key: &'static str,
    pub variant_key: Option<&'static str>,
    pub icon_kind: &'static str,
    pub cue_hint_key: &'static str,
    pub elem_hint: Option<Elem>,
    pub followup_parent_action: Option<InstructionActionKind>,
    pub followup_parent_form: Option<&'static str>,
    pub opens_aerial_volley: Option<(&'static str, u8, u32)>,
    pub channeled_duration_ms: Option<u32>,
    pub opens_enhanced_stance_meta: Option<StanceMetadata>,
    pub opens_final_strike_window_meta: Option<(&'static str, u8, u32)>,
    pub window_remain_ms: Option<u32>,
    pub followup_window_key: Option<&'static str>,
}

impl MovePresentation {
    pub fn new(
        action_key: &'static str,
        icon_kind: &'static str,
        cue_hint_key: &'static str,
    ) -> Self {
        Self {
            action_key,
            icon_kind,
            cue_hint_key,
            ..Self::default()
        }
    }

    pub fn battle(hint: &'static str) -> Self {
        Self::new("battle", "battle", hint)
    }
    pub fn combo(hint: &'static str) -> Self {
        Self::new("combo", "combo", hint)
    }
    pub fn ultimate(hint: &'static str) -> Self {
        Self::new("ultimate", "ult", hint)
    }
}

// Each kit emits at most five distinct forms, plus a possible plunge.
#[derive(Default)]
pub struct MoveList {
    pub items: ArrayVec<MoveEntry, 8>,
}

impl MoveList {
    pub fn iter(&self) -> impl Iterator<Item = &SimMove> {
        self.items.iter().map(|entry| &entry.mv)
    }
}

/// Compact move-availability list without cue payloads, for read-only move queries.
#[derive(Default)]
pub struct SimMoveList {
    pub items: ArrayVec<SimMove, 8>,
}

impl SimMoveList {
    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, SimMove> {
        self.items.iter()
    }
}

enum MoveOut<'a, C: Copy> {
    Full {
        out: &'a mut MoveList,
        wrap: fn(C) -> LocalCueEnum,
    },
    MovesOnly(&'a mut SimMoveList),
}

pub struct LocalMoveBuilder<'a, C: Copy> {
    out: MoveOut<'a, C>,
}

impl<'a, C: Copy> LocalMoveBuilder<'a, C> {
    pub fn new(out: &'a mut MoveList, wrap: fn(C) -> LocalCueEnum) -> Self {
        // A probe describes one slot, even when the caller reuses squad scratch.
        out.items.clear();
        Self {
            out: MoveOut::Full { out, wrap },
        }
    }

    pub fn new_moves_only(out: &'a mut SimMoveList) -> Self {
        out.items.clear();
        Self {
            out: MoveOut::MovesOnly(out),
        }
    }

    #[inline]
    pub fn push(&mut self, entry: MoveEntry<C>) {
        match &mut self.out {
            MoveOut::MovesOnly(out) => out.items.push(entry.mv),
            MoveOut::Full { out, wrap } => out.items.push(MoveEntry {
                mv: entry.mv,
                cues: entry
                    .cues
                    .into_iter()
                    .map(|(offset, cue)| (offset, (*wrap)(cue)))
                    .collect(),
                counter: entry.counter.map(*wrap),
            }),
        }
    }
}
