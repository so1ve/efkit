//! Incremental neighborhoods over the equipped finalist's live prefix.
use crate::api::{
    CueConditionKind as Cue, GearScope, InstructionActionKind as Action,
    ProgramInstruction as Inst, ScenarioMode, SectionKind as Section, TierKey,
};
use crate::engine::scheduler::SimStepper;
use crate::operators::{FormId, MoveBlock, MoveList, SimMoveList};
use crate::plan::beam::{
    ActionSpace, allows_burst_ultimate, cast_edge, make_program_instruction,
    pure_support_wastes_link,
};
use rustc_hash::FxHashSet;
use smallvec::SmallVec;

use super::eval::{Search, Selection, Trial, segment};
use super::finalize::{is_clean_report, is_periodic_report};

const WIDTH: usize = 4;

struct Shortlist {
    repeat_repairs: Vec<Trial>,
    main: Vec<Trial>,
    charge_repairs: Vec<Trial>,
}

impl Shortlist {
    fn new() -> Self {
        Self {
            repeat_repairs: Vec::new(),
            main: Vec::new(),
            charge_repairs: Vec::new(),
        }
    }

    fn push_capped(bucket: &mut Vec<Trial>, cap: usize, candidate: Trial) {
        let i = bucket.partition_point(|t| t.score >= candidate.score);
        if i < cap {
            bucket.insert(i, candidate);
            bucket.truncate(cap);
        }
    }

    fn insert(&mut self, candidate: Trial, charge_repair: bool) {
        if charge_repair {
            Self::push_capped(&mut self.charge_repairs, 4, candidate);
        } else {
            Self::push_capped(&mut self.main, 12, candidate);
        }
    }

    fn insert_repeat_repair(&mut self, candidate: Trial) {
        Self::push_capped(&mut self.repeat_repairs, 8, candidate);
    }

    fn into_iter(self) -> impl Iterator<Item = Trial> {
        self.repeat_repairs
            .into_iter()
            .chain(self.main)
            .chain(self.charge_repairs)
    }
}

impl Search<'_> {
    fn consider(&mut self, program: &mut Vec<Inst>, shortlist: &mut Shortlist, best: &Selection) {
        self.consider_with_mode(program, shortlist, best, true, false);
    }

    fn consider_structural(
        &mut self,
        program: &mut Vec<Inst>,
        shortlist: &mut Shortlist,
        best: &Selection,
    ) {
        self.consider_with_mode(program, shortlist, best, false, false);
    }

    fn consider_repeat_repair(
        &mut self,
        program: &mut Vec<Inst>,
        shortlist: &mut Shortlist,
        best: &Selection,
    ) {
        self.consider_with_mode(program, shortlist, best, false, true);
    }

    fn consider_with_mode(
        &mut self,
        program: &mut Vec<Inst>,
        shortlist: &mut Shortlist,
        best: &Selection,
        enforce_periodic_template: bool,
        repeat_repair: bool,
    ) {
        if program.is_empty() || self.steps_left == 0 {
            return;
        }
        let eq = self.eq;
        segment(program, &eq.squad, &self.ult_profiles, eq.ctx.req.scenario);
        let old = &self.tape.program;
        let cut = old
            .iter()
            .zip(program.iter())
            .take_while(|(a, b)| a == b)
            .count();
        if cut == old.len() && cut == program.len() {
            return;
        }
        // Honor each round's setup priority and the periodic template in Easy.
        if eq.ctx.req.scenario == ScenarioMode::Sustained {
            if enforce_periodic_template
                && (eq.tier == TierKey::Easy
                    || eq.tier == TierKey::Standard
                        && (self.eq.ctx.req.gear_scope == GearScope::LockedOnly
                            || best.report.charge_repeat_count == 2))
                && is_periodic_report(&best.report)
            {
                let original = old
                    .iter()
                    .take_while(|p| p.section != Section::BurstPayoff)
                    .count();
                if cut < original && old[cut].section == Section::ChargeLoop {
                    // Edit the template once, then expand it back into complete rounds.
                    if old[cut].loop_round != 1 {
                        return;
                    }
                    let from = old
                        .iter()
                        .position(|p| p.section == Section::ChargeLoop)
                        .unwrap();
                    let end = old
                        .iter()
                        .position(|p| p.loop_round == 2)
                        .unwrap_or(original);
                    let width = (end - from) as isize + program.len() as isize - old.len() as isize;
                    if width <= 0 || from + width as usize > program.len() {
                        return;
                    }
                    let to = from + width as usize;
                    if program[to..] != old[end..] {
                        return;
                    }
                    let round = program[from..to].to_vec();
                    let mut replacement = Vec::new();
                    for r in 1..=best.report.charge_repeat_count {
                        replacement.extend(round.iter().cloned().map(|mut step| {
                            step.loop_round = r;
                            step
                        }));
                    }
                    program.splice(from..to + original - end, replacement);
                }
            }
            for (d, s) in eq.squad.iter().enumerate() {
                if self.setup[d].is_none() {
                    continue;
                }
                let setup = |p: &Inst| {
                    p.action == Action::Battle && p.slot == s.slot && p.form_id.is_none()
                };
                if old.first().is_some_and(setup)
                    && (self.setup[d] == Some(2) || self.setup.iter().flatten().count() == 1)
                    && (!setup(&program[0]) || program[0].cue != old[0].cue)
                {
                    return;
                }
                if self.setup[d] == Some(2)
                    && old.first().is_some_and(setup)
                    && program.windows(2).any(|p| {
                        p[1].section == Section::ChargeLoop
                            && p[0].loop_round == p[1].loop_round
                            && setup(&p[1])
                    })
                {
                    return;
                }
            }
        }
        use std::hash::BuildHasher;
        if !self
            .visited
            .insert(rustc_hash::FxBuildHasher.hash_one(&*program))
        {
            return;
        }
        if let Some(candidate) = self.score(cut, program, Some(best), repeat_repair) {
            if repeat_repair {
                shortlist.insert_repeat_repair(candidate);
            } else {
                let seam = best
                    .report
                    .program
                    .partition_point(|p| p.section != Section::BurstPayoff);
                let charge_repair = !best.valid && self.focus == 0 && cut < seam;
                shortlist.insert(candidate, charge_repair);
            }
        }
    }

    fn edges(&self, sim: &SimStepper<'_>, next: Option<&Inst>, rebuilding: bool) -> Vec<Inst> {
        let mut moves = SimMoveList::default();
        let mut edges = Vec::new();
        let space = ActionSpace::at(sim, &mut moves);
        let section = next.map_or(Section::BurstPayoff, |p| p.section);
        for (i, slot) in sim.squad().iter().enumerate() {
            sim.describe_slot_moves(i, sim.world.has_plunge_field(), &mut moves);
            for mv in moves.iter() {
                if space.reachable_forms_mask & mv.form.mask_bit(i as u8) == 0 {
                    continue;
                }
                let Some(raw) = cast_edge(sim, i, mv, section, &self.policies) else {
                    continue;
                };
                if section == Section::BurstPayoff
                    && mv.form == FormId::ULTIMATE
                    && raw.preferred_policy.is_none()
                    && pure_support_wastes_link(sim, i, mv.form)
                {
                    continue;
                }
                let special = raw.preferred_policy.is_some() || mv.form.explicit().is_some();
                let ult = mv.form == FormId::ULTIMATE;
                if ult
                    && (self
                        .tape
                        .program
                        .iter()
                        .any(|p| p.slot == slot.slot && p.is_base_ult())
                        && !rebuilding
                        || rebuilding
                            && sim.world.active_slots()[i].stats.ult_casts > 0
                            && !allows_burst_ultimate(sim, i, &self.ult_profiles[i])
                        || matches!(mv.block, Some(MoveBlock::InsufficientEnergy { .. }))
                            && !sim.has_pending_active_cues()
                            && !self.eq.ctx.req.auto_consumables
                            && sim.scenario() != ScenarioMode::Timed)
                {
                    continue;
                }
                if !special
                    && !ult
                    && !rebuilding
                    && section != Section::BurstPayoff
                    && mv.block.is_some()
                {
                    continue;
                }
                if !special
                    && matches!(mv.block,Some(MoveBlock::SkillCooldown { remain_combat_ms, .. }) if remain_combat_ms > 2000)
                {
                    continue;
                }
                if !rebuilding
                    && mv.form == FormId::BATTLE
                    && self.setup[i].is_some()
                    && mv.block.is_some()
                    && section != Section::BurstPayoff
                {
                    continue;
                }
                let inst =
                    make_program_instruction(sim.squad(), &raw, next.map_or(0, |p| p.loop_round));
                edges.push(inst);
            }
        }
        edges
    }

    fn insert_unlocked(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        let seam = p.partition_point(|p| p.section != Section::BurstPayoff);
        for i in (self.focus..=p.len()).rev() {
            if i + 4 < seam
                && self.eq.ctx.req.scenario == ScenarioMode::Sustained
                && !self.eq.ctx.has_preferences()
                && p[i].action != Action::Combo
                && (i == 0 || p[i - 1].action != Action::Battle)
            {
                continue;
            }
            let st = &self.tape.checkpoints[i];
            let mut edges = self.edges(st, p.get(i), false);
            if i > 0 && p[i - 1].action == Action::Battle && st.has_pending_active_cues() {
                for (d, slot) in self.eq.squad.iter().enumerate() {
                    if self.staged & (1 << d) == 0
                        && !p.get(i).is_some_and(|next| {
                            next.action == Action::Combo && next.slot == slot.slot
                        })
                    {
                        edges.push(Inst {
                            slot: slot.slot,
                            operator_id: slot.operator_id.to_owned(),
                            action: Action::Combo,
                            cue: Cue::OnReady,
                            cue_value: 0,
                            form_id: None,
                            hold_kind: None,
                            hold_ms: None,
                            section: p[i - 1].section,
                            loop_round: p[i - 1].loop_round,
                        });
                    }
                }
            }
            if self.refine
                && (self.eq.tier == TierKey::Standard
                    || (self.eq.tier == TierKey::Easy && i >= seam))
                && i >= seam.saturating_sub(3)
                && (st.has_pending_active_cues() || i == p.len())
            {
                let (dest_section, dest_round) =
                    p.get(i).map_or((Section::BurstPayoff, 0), |next| {
                        (next.section, next.loop_round)
                    });
                for slot in st.squad() {
                    for action in [Action::Battle, Action::Combo] {
                        edges.push(Inst {
                            slot: slot.slot,
                            operator_id: slot.operator_id.to_owned(),
                            action,
                            cue: Cue::OnReady,
                            cue_value: 0,
                            form_id: None,
                            hold_kind: None,
                            hold_ms: None,
                            section: dest_section,
                            loop_round: dest_round,
                        });
                    }
                }
            }
            let mut unique = FxHashSet::default();
            for inst in edges {
                if !unique.insert((inst.action, inst.slot, inst.form_id.clone())) {
                    continue;
                }
                let mut trial = p.clone();
                trial.insert(i, inst);
                self.consider(&mut trial, shortlist, best);
            }
        }
    }

    fn delete_step(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        // Removing only the setup or only its combos can leave the other
        // half blocked. Offer the whole suffix before trying single edits.
        if !best.valid
            && self.eq.ctx.req.scenario == ScenarioMode::Sustained
            && let Some(i) = p
                .iter()
                .rposition(|s| matches!(s.action, Action::Ultimate | Action::Plunge))
            && i + 1 < p.len()
        {
            let mut trial = p[..=i].to_vec();
            trial.extend(
                p[i + 1..]
                    .iter()
                    .filter(|s| s.action == Action::SwitchController)
                    .cloned(),
            );
            self.consider(&mut trial, shortlist, best);
        }
        for i in (self.focus..p.len()).rev() {
            // Deleting only a derived continuation leaves its start unpaired, while
            // deleting only the start blocks the continuation. Try removing the pair.
            if let Some((key, false)) = self.tape.steps.get(i).and_then(|s| s.policy)
                && let Some(open) = self.tape.steps[..i]
                    .iter()
                    .rposition(|s| s.policy.is_some_and(|(k, _)| k == key))
                && self.tape.steps[open].policy == Some((key, true))
            {
                let mut trial = p.clone();
                trial.remove(i);
                trial.remove(open);
                self.consider(&mut trial, shortlist, best);
            }
            let mut trial = p.clone();
            trial.remove(i);
            self.consider(&mut trial, shortlist, best);
        }
    }

    fn swap_or_relocate(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        let seam = p.partition_point(|p| p.section != Section::BurstPayoff);
        for i in (self.focus..p.len()).rev() {
            let span = if p[i].action == Action::Ultimate || best.report.cues[i].grants_link {
                seam.saturating_sub(4).min(i.saturating_sub(3))..p.len()
            } else {
                i.saturating_sub(3)..(i + 4).min(p.len())
            };
            for j in span {
                if i == j
                    || i + 1 == j
                    || (p[i].slot == p[j].slot
                        && p[i].action == p[j].action
                        && p[i].form_id == p[j].form_id
                        && i.abs_diff(j) == 1)
                {
                    continue;
                }
                let lo = i.min(j);
                let hi = i.max(j);
                let mut trial = p.clone();
                if i < j {
                    trial[lo..=hi].rotate_left(1);
                } else {
                    trial[lo..=hi].rotate_right(1);
                }
                let reset_section = |slice: &mut [Inst]| {
                    for (inst, old) in slice[lo..=hi].iter_mut().zip(&p[lo..=hi]) {
                        inst.section = old.section;
                        inst.loop_round = old.loop_round;
                    }
                };
                reset_section(&mut trial);
                if trial[j].action == Action::Ultimate {
                    trial[j].cue = Cue::OnReady;
                    trial[j].cue_value = 0;
                }
                self.consider(&mut trial, shortlist, best);
                if (2..=3).contains(&i.saturating_sub(j)) {
                    trial.clone_from(p);
                    trial.swap(i, j);
                    reset_section(&mut trial);
                    self.consider(&mut trial, shortlist, best);
                }
            }
        }
    }

    fn refine_wait(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        for (i, inst) in p.iter().enumerate().skip(self.focus).rev() {
            let sim = &self.tape.checkpoints[i];
            let mut cues = vec![(Cue::OnReady, 0)];
            if inst.cue != Cue::OnReady || inst.form_id.is_some() {
                cues.push((Cue::Immediate, 0));
            }
            if let Some(slot) = sim.squad().iter().position(|s| s.slot == inst.slot) {
                let mut probe_moves = SimMoveList::default();
                sim.describe_slot_moves(slot, true, &mut probe_moves);
                for mv in probe_moves.iter().filter(|m| {
                    m.action() == inst.action
                        && m.form.explicit().map(|f| sim.squad()[slot].kit.form_key(f))
                            == inst.form_id.as_deref()
                }) {
                    if let Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) = mv.block {
                        cues.push((Cue::AfterFinalStrike, remaining));
                    }
                }
            }
            for (cue, v) in cues {
                if (inst.cue, inst.cue_value) == (cue, v) {
                    continue;
                }
                let mut trial = p.clone();
                trial[i].cue = cue;
                trial[i].cue_value = v;
                self.consider(&mut trial, shortlist, best);
            }
        }
    }

    fn collect_unlocked_followups(
        &self,
        baseline: &SimStepper<'_>,
        after: &SimStepper<'_>,
        dest_section: Section,
        dest_round: u8,
        moves: &mut SimMoveList,
    ) -> SmallVec<[Inst; 4]> {
        let base_space = ActionSpace::at(baseline, moves);
        let mut out: SmallVec<[Inst; 4]> = SmallVec::new();
        let push_from = |st: &SimStepper<'_>,
                         from_preview: bool,
                         moves: &mut SimMoveList,
                         out: &mut SmallVec<[Inst; 4]>| {
            for d in 0..st.squad().len().min(4) {
                st.describe_slot_moves(d, st.world.has_plunge_field(), moves);
                for mv in moves.iter() {
                    if mv.form != FormId::COMBO && mv.form.explicit().is_none() {
                        continue;
                    }
                    let bit = mv.form.mask_bit(d as u8);
                    if base_space.ready_forms_mask & bit != 0 {
                        continue;
                    }
                    let ready_now = mv.block.is_none()
                        || matches!(
                            mv.block,
                            Some(MoveBlock::ActorBusy { .. })
                                | Some(MoveBlock::NeedsFinalStrikes {
                                    remaining: 1..=2,
                                    ..
                                })
                        );
                    if !ready_now {
                        continue;
                    }
                    let Some(raw) = cast_edge(st, d, mv, dest_section, &self.policies) else {
                        continue;
                    };
                    let mut inst = make_program_instruction(st.squad(), &raw, dest_round);
                    if from_preview && inst.cue == Cue::Immediate {
                        inst.cue = Cue::OnReady;
                        inst.cue_value = 0;
                    }
                    if !out.iter().any(|existing| {
                        existing.slot == inst.slot
                            && existing.action == inst.action
                            && existing.form_id == inst.form_id
                    }) {
                        out.push(inst);
                        if out.len() >= 4 {
                            return;
                        }
                    }
                }
            }
        };

        push_from(after, false, moves, &mut out);
        if out.len() < 4 && after.has_pending_active_cues() {
            let mut preview = after.clone();
            preview.advance_by_combat_ms(1_000);
            push_from(&preview, true, moves, &mut out);
            if out.len() < 4 && preview.has_pending_active_cues() {
                preview.advance_by_combat_ms(1_200);
                push_from(&preview, true, moves, &mut out);
            }
        }
        out
    }

    /// Atomically inserts 2-to-3 step causal chains (`setup -> unlocked follow-up / combo`,
    /// including setups that unlock a delayed combo only after existing trigger steps execute)
    /// so LNS can discover or recover delayed-payoff chains that look negative step-by-step.
    fn insert_causal_chain(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        let n = p.len();
        if n == 0 || self.steps_left <= n + 4 {
            return;
        }
        let seam = p
            .iter()
            .position(|inst| inst.section == Section::BurstPayoff)
            .unwrap_or(n);

        let mut positions: SmallVec<[usize; 12]> = SmallVec::new();
        let mut push_pos = |idx: usize| -> bool {
            if idx >= self.focus && idx <= n && !positions.contains(&idx) && positions.len() < 10 {
                positions.push(idx);
            }
            positions.len() < 10
        };
        if self.eq.ctx.req.scenario == ScenarioMode::Sustained
            && let Some(from) = p[..seam]
                .iter()
                .position(|s| s.section == Section::ChargeLoop)
        {
            let end_r1 = p[from..seam]
                .iter()
                .position(|s| s.loop_round != 1)
                .map_or(seam, |off| from + off);
            for idx in from..=end_r1.min(from + 4) {
                push_pos(idx);
            }
        }
        for idx in (seam.saturating_sub(2)..=seam).rev() {
            push_pos(idx);
        }
        let burst_len = n.saturating_sub(seam);
        let burst_stride = if burst_len > 6 { 2 } else { 1 };
        let mut idx = seam;
        while idx <= n {
            if !push_pos(idx) {
                break;
            }
            idx += burst_stride;
        }
        push_pos(n);

        let mut probes_left = if self.refine { 28usize } else { 16usize };
        let mut local_moves = MoveList::default();
        let mut probe_moves = SimMoveList::default();
        for i in positions {
            if probes_left == 0 || self.steps_left <= n + 4 {
                break;
            }
            let (dest_sec, dest_round) = p.get(i).map_or((Section::BurstPayoff, 0), |next| {
                (next.section, next.loop_round)
            });
            let parent = self.tape.checkpoints[i].clone();
            let setup_edges: SmallVec<[Inst; 6]> = self
                .edges(&parent, p.get(i), false)
                .into_iter()
                .filter(|inst| inst.action == Action::Battle)
                .filter(|inst| {
                    !p.get(i).is_some_and(|cur| {
                        cur.slot == inst.slot
                            && cur.action == inst.action
                            && cur.form_id == inst.form_id
                    }) && !(i > 0
                        && p[i - 1].slot == inst.slot
                        && p[i - 1].action == inst.action
                        && p[i - 1].form_id == inst.form_id)
                })
                .take(6)
                .collect();

            for s1 in setup_edges {
                if probes_left == 0 || self.steps_left <= n + 4 {
                    break;
                }
                probes_left -= 1;
                let mut sim1 = parent.clone();
                if !sim1.step_instruction(i, &s1, &mut local_moves) || sim1.any_blocked {
                    continue;
                }

                // Case A: `s1` directly (or via its delayed active cues) unlocks followups `s2 [-> s3]`.
                let direct = self.collect_unlocked_followups(
                    &parent,
                    &sim1,
                    dest_sec,
                    dest_round,
                    &mut probe_moves,
                );
                for s2 in direct.iter().take(2) {
                    let mut trial = p.clone();
                    trial.insert(i, s1.clone());
                    trial.insert(i + 1, s2.clone());
                    self.consider(&mut trial, shortlist, best);

                    let mut sim2 = sim1.clone();
                    if sim2.step_instruction(i + 1, s2, &mut local_moves) && !sim2.any_blocked {
                        let third = self.collect_unlocked_followups(
                            &sim1,
                            &sim2,
                            dest_sec,
                            dest_round,
                            &mut probe_moves,
                        );
                        if let Some(s3) = third.first() {
                            let mut trial3 = p.clone();
                            trial3.insert(i, s1.clone());
                            trial3.insert(i + 1, s2.clone());
                            trial3.insert(i + 2, s3.clone());
                            self.consider(&mut trial3, shortlist, best);
                        }
                    }
                }

                // Case B: `s1` establishes a field/device/state whose payoff combo is triggered
                // by 1..=3 existing steps `p[i..i+k]` in the same section & round.
                if i < n {
                    let mut sim_k = sim1;
                    for k in 1..=3usize {
                        if i + k > n {
                            break;
                        }
                        let existing = &p[i + k - 1];
                        if existing.section != dest_sec || existing.loop_round != dest_round {
                            break;
                        }
                        if !sim_k.step_instruction(i + k, existing, &mut local_moves)
                            || sim_k.any_blocked
                        {
                            break;
                        }
                        let baseline_k = self.tape.checkpoints[i + k].clone();
                        let triggered = self.collect_unlocked_followups(
                            &baseline_k,
                            &sim_k,
                            dest_sec,
                            dest_round,
                            &mut probe_moves,
                        );
                        if triggered.is_empty() {
                            continue;
                        }
                        for s2 in triggered.iter().take(2) {
                            if p.get(i + k).is_some_and(|next| {
                                next.slot == s2.slot
                                    && next.action == s2.action
                                    && next.form_id == s2.form_id
                            }) {
                                continue;
                            }
                            let mut trial = p.clone();
                            trial.insert(i + k, s2.clone());
                            trial.insert(i, s1.clone());
                            self.consider(&mut trial, shortlist, best);

                            let mut sim2 = sim_k.clone();
                            if sim2.step_instruction(i + k + 1, s2, &mut local_moves)
                                && !sim2.any_blocked
                            {
                                let third = self.collect_unlocked_followups(
                                    &sim_k,
                                    &sim2,
                                    dest_sec,
                                    dest_round,
                                    &mut probe_moves,
                                );
                                if let Some(s3) = third.first() {
                                    let mut trial3 = p.clone();
                                    trial3.insert(i + k, s3.clone());
                                    trial3.insert(i + k, s2.clone());
                                    trial3.insert(i, s1.clone());
                                    self.consider(&mut trial3, shortlist, best);
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    /// Explores periodic `charge_repeat_count ± 1` round adjustments so LNS is not locked
    /// into an initial sub-optimal charge round count.
    fn adjust_periodic_rounds(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        if self.eq.ctx.req.scenario != ScenarioMode::Sustained {
            return;
        }
        let p = &best.report.program;
        let seam = p
            .iter()
            .position(|inst| inst.section == Section::BurstPayoff)
            .unwrap_or(p.len());
        let Some(from) = p[..seam]
            .iter()
            .position(|s| s.section == Section::ChargeLoop)
        else {
            return;
        };
        if p[from..seam]
            .iter()
            .any(|s| s.section != Section::ChargeLoop || s.loop_round == 0)
        {
            return;
        }
        let end_r1 = p[from..seam]
            .iter()
            .position(|s| s.loop_round != 1)
            .map_or(seam, |off| from + off);
        if end_r1 <= from {
            return;
        }
        let r1 = &p[from..end_r1];
        let cur_rounds = p[from..seam]
            .iter()
            .map(|s| s.loop_round)
            .max()
            .unwrap_or(1);
        let build = |template: &[Inst], rounds: u8| -> Vec<Inst> {
            let mut out =
                Vec::with_capacity(from + template.len() * usize::from(rounds) + (p.len() - seam));
            out.extend_from_slice(&p[..from]);
            for r in 1..=rounds {
                out.extend(template.iter().cloned().map(|mut step| {
                    step.section = Section::ChargeLoop;
                    step.loop_round = r;
                    step
                }));
            }
            out.extend_from_slice(&p[seam..]);
            out
        };

        if cur_rounds >= 2 {
            let mut fewer = build(r1, cur_rounds - 1);
            self.consider_structural(&mut fewer, shortlist, best);

            // Also test shortening by 1 round while enriching round 1 with 1 additional
            // battle skill (+ its unlocked follow-up if any), e.g., 4 thin rounds -> 3 richer rounds.
            let r1_end_st = self.tape.checkpoints[end_r1].clone();
            let mut local_moves = MoveList::default();
            let mut probe_moves = SimMoveList::default();
            let extra_battles: SmallVec<[Inst; 4]> = self
                .edges(&r1_end_st, r1.last(), false)
                .into_iter()
                .filter(|inst| {
                    inst.action == Action::Battle
                        && !r1.last().is_some_and(|last| {
                            last.slot == inst.slot
                                && last.action == inst.action
                                && last.form_id == inst.form_id
                        })
                })
                .take(4)
                .collect();
            for mut extra in extra_battles {
                if self.steps_left <= p.len() + 4 {
                    break;
                }
                extra.section = Section::ChargeLoop;
                extra.loop_round = 1;
                let mut rich_r1 = r1.to_vec();
                rich_r1.push(extra.clone());
                let mut trial = build(&rich_r1, cur_rounds - 1);
                self.consider_structural(&mut trial, shortlist, best);

                let mut sim_extra = r1_end_st.clone();
                if sim_extra.step_instruction(end_r1, &extra, &mut local_moves)
                    && !sim_extra.any_blocked
                {
                    let followups = self.collect_unlocked_followups(
                        &r1_end_st,
                        &sim_extra,
                        Section::ChargeLoop,
                        1,
                        &mut probe_moves,
                    );
                    if let Some(f1) = followups.first() {
                        rich_r1.push(f1.clone());
                        let mut chain_trial = build(&rich_r1, cur_rounds - 1);
                        self.consider_structural(&mut chain_trial, shortlist, best);
                    }
                }
            }
        }
        if cur_rounds < 5 {
            let mut more = build(r1, cur_rounds + 1);
            self.consider_structural(&mut more, shortlist, best);
        }
    }

    /// Targeted repeatability-repair neighborhood for M12 Cycle-2 blocks.
    /// When Cycle 2 stalls at `best.blocked == Some(bi)` (e.g. a trailing BurstPayoff
    /// Combo/Battle leaves `p[bi].slot` on cooldown or conflicts at Cycle-2 start),
    /// directly tries deleting/relocating late BurstPayoff casts on that slot and
    /// trimming trailing non-ult casts, routing candidates into `repeat_repairs` so
    /// slightly lower Cycle-1 scores are never evicted before `self.select()` checks
    /// real Cycle-2 repeatability.
    fn repair_repeatability(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let Some(bi) = best.blocked else {
            return;
        };
        let p = &best.report.program;
        let n = p.len();
        if n <= 1 || self.steps_left == 0 {
            return;
        }
        let seam = p
            .iter()
            .position(|inst| inst.section == Section::BurstPayoff)
            .unwrap_or(n);
        let blocked_slot = p.get(bi).map(|s| s.slot);

        let try_delete_idx = |search: &mut Self, idx: usize, shortlist: &mut Shortlist| {
            if idx >= n || p[idx].is_base_ult() {
                return;
            }
            if let Some((key, false)) = search.tape.steps.get(idx).and_then(|s| s.policy)
                && let Some(open) = search.tape.steps[..idx]
                    .iter()
                    .rposition(|s| s.policy.is_some_and(|(k, _)| k == key))
                && search.tape.steps[open].policy == Some((key, true))
            {
                let mut trial = p.clone();
                trial.remove(idx);
                trial.remove(open);
                search.consider_repeat_repair(&mut trial, shortlist, best);
            } else if let Some((key, true)) = search.tape.steps.get(idx).and_then(|s| s.policy)
                && let Some(close_off) = search.tape.steps[idx + 1..]
                    .iter()
                    .position(|s| s.policy == Some((key, false)))
            {
                let mut trial = p.clone();
                trial.remove(idx + 1 + close_off);
                trial.remove(idx);
                search.consider_repeat_repair(&mut trial, shortlist, best);
            }
            let mut trial = p.clone();
            trial.remove(idx);
            search.consider_repeat_repair(&mut trial, shortlist, best);
        };

        // 1. Target late BurstPayoff casts on the slot that blocked in Cycle 2.
        if let Some(bslot) = blocked_slot {
            let mut late_indices: SmallVec<[usize; 6]> = SmallVec::new();
            for idx in (seam..n).rev() {
                if p[idx].slot == bslot && !p[idx].is_base_ult() {
                    late_indices.push(idx);
                    if late_indices.len() >= 4 {
                        break;
                    }
                }
            }
            for &idx in &late_indices {
                try_delete_idx(self, idx, shortlist);
                // Shifting a late BurstPayoff cast earlier gives its CD more time before Cycle 2.
                if idx > seam {
                    for shift in 1..=4usize {
                        if idx < seam + shift {
                            break;
                        }
                        let dst = idx - shift;
                        let mut trial = p.clone();
                        trial[dst..=idx].rotate_right(1);
                        for (inst, old) in trial[dst..=idx].iter_mut().zip(&p[dst..=idx]) {
                            inst.section = old.section;
                            inst.loop_round = old.loop_round;
                        }
                        self.consider_repeat_repair(&mut trial, shortlist, best);
                    }
                }
            }
            // If two late BurstPayoff casts on `bslot` both block Cycle 2, drop both together.
            let late_burst: SmallVec<[usize; 2]> = late_indices.iter().copied().take(2).collect();
            if late_burst.len() == 2 {
                let mut trial = p.clone();
                trial.remove(late_burst[0]);
                trial.remove(late_burst[1]);
                self.consider_repeat_repair(&mut trial, shortlist, best);
            }
        }

        // 2. Trim 1..=3 trailing non-ult BurstPayoff casts after the last Ultimate/Plunge,
        //    and also test dropping non-ult BurstPayoff Combos atomically (resolves
        //    multi-slot Cycle-2 Combo CD conflicts in one move).
        let last_anchor = p
            .iter()
            .rposition(|s| matches!(s.action, Action::Ultimate | Action::Plunge));
        if let Some(anchor) = last_anchor
            && anchor + 1 < n
        {
            for trim_start in (anchor + 1..n).rev().take(3) {
                let mut trial = p[..trim_start].to_vec();
                trial.extend(
                    p[trim_start..]
                        .iter()
                        .filter(|s| s.action == Action::SwitchController)
                        .cloned(),
                );
                self.consider_repeat_repair(&mut trial, shortlist, best);
            }
        }
        let tail_start = n.saturating_sub(6).max(seam);
        for combo_start in [tail_start, seam] {
            if combo_start >= n {
                continue;
            }
            let mut drop_combos: Vec<Inst> = p[..combo_start].to_vec();
            let mut dropped = 0usize;
            for inst in &p[combo_start..] {
                if inst.action == Action::Combo && inst.form_id.is_none() {
                    dropped += 1;
                } else {
                    drop_combos.push(inst.clone());
                }
            }
            if dropped >= 2 {
                self.consider_repeat_repair(&mut drop_combos, shortlist, best);
            }
        }

        // 3. Delete or delay the blocked Cycle-2 step `bi` itself if it is non-ult,
        //    plus atomic cross-round / cross-boundary cleanup when `bi` is inside ChargeLoop.
        if bi < n && !p[bi].is_base_ult() {
            try_delete_idx(self, bi, shortlist);
            for shift in 1..=2usize {
                if bi + shift >= n || p[bi + shift].section != p[bi].section {
                    break;
                }
                let mut trial = p.clone();
                trial[bi..=bi + shift].rotate_left(1);
                for (inst, old) in trial[bi..=bi + shift].iter_mut().zip(&p[bi..=bi + shift]) {
                    inst.section = old.section;
                    inst.loop_round = old.loop_round;
                }
                self.consider_repeat_repair(&mut trial, shortlist, best);
            }
            if bi < seam {
                let bslot = p[bi].slot;
                let baction = p[bi].action;
                let repeat_charge: SmallVec<[usize; 6]> = (bi..seam)
                    .filter(|&i| {
                        p[i].slot == bslot && p[i].action == baction && !p[i].is_base_ult()
                    })
                    .collect();
                if repeat_charge.len() >= 2 {
                    let mut drop_all_same: Vec<Inst> = p
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| !repeat_charge.contains(i))
                        .map(|(_, inst)| inst.clone())
                        .collect();
                    self.consider_repeat_repair(&mut drop_all_same, shortlist, best);
                }
                let has_burst_combo = p[seam..]
                    .iter()
                    .any(|inst| inst.action == Action::Combo && inst.form_id.is_none());
                if has_burst_combo {
                    let mut drop_bi_and_burst_combos: Vec<Inst> = p
                        .iter()
                        .enumerate()
                        .filter(|&(i, inst)| {
                            i != bi
                                && !(i >= seam
                                    && inst.action == Action::Combo
                                    && inst.form_id.is_none())
                        })
                        .map(|(_, inst)| inst.clone())
                        .collect();
                    self.consider_repeat_repair(&mut drop_bi_and_burst_combos, shortlist, best);

                    if repeat_charge.len() >= 2 {
                        let mut drop_coupled: Vec<Inst> = p
                            .iter()
                            .enumerate()
                            .filter(|&(i, inst)| {
                                !repeat_charge.contains(&i)
                                    && !(i >= seam
                                        && inst.action == Action::Combo
                                        && inst.form_id.is_none())
                            })
                            .map(|(_, inst)| inst.clone())
                            .collect();
                        self.consider_repeat_repair(&mut drop_coupled, shortlist, best);
                    }
                }
            }
        }
    }

    fn destroy_and_repair(&mut self, best: &Selection, shortlist: &mut Shortlist) {
        let p = &best.report.program;
        let n = p.len();
        let seam = p.partition_point(|p| p.section != Section::BurstPayoff);
        // Single-position rebuilds also retarget a repeated charge cast.
        for (i, inst) in p.iter().enumerate().skip(self.focus).rev() {
            if inst.action != Action::Battle || inst.form_id.is_some() {
                continue;
            }
            for (d, slot) in self.eq.squad.iter().enumerate() {
                if self.setup[d].is_none() && slot.slot != inst.slot {
                    let mut trial = p.clone();
                    trial[i].slot = slot.slot;
                    trial[i].operator_id = slot.operator_id.to_owned();
                    self.consider(&mut trial, shortlist, best);
                }
            }
        }
        // A pair of enabling steps can be valueless together even when
        // dropping either one in isolation makes the other step illegal.
        for i in (self.focus..n.saturating_sub(1)).rev() {
            for width in 2..=4.min(n - i) {
                if p[i..i + width].iter().any(Inst::is_base_ult) {
                    break;
                }
                let mut trial = p.clone();
                trial.drain(i..i + width);
                self.consider(&mut trial, shortlist, best);
            }
        }
        // Try different cast orders within the payoff without adding waits
        // or disturbing the periodic charge template.
        if self.refine
            && self.eq.ctx.req.scenario == ScenarioMode::Sustained
            && self.eq.ctx.req.gear_scope != GearScope::LockedOnly
        {
            for end in [n, n.saturating_sub(4), (seam + 4).min(n)] {
                if end < 4 || (self.eq.tier == TierKey::Easy && end - 4 < seam) {
                    continue;
                }
                let start = end - 4;
                for a in 0..4 {
                    for b in 0..4 {
                        for c in 0..4 {
                            if a == b || a == c || b == c {
                                continue;
                            }
                            let mut trial = p.clone();
                            for (i, j) in [a, b, c, 6 - a - b - c].into_iter().enumerate() {
                                let dest_section = p[start + i].section;
                                let dest_round = p[start + i].loop_round;
                                trial[start + i] = p[start + j].clone();
                                trial[start + i].section = dest_section;
                                trial[start + i].loop_round = dest_round;
                                if trial[start + i].action == Action::Ultimate {
                                    trial[start + i].cue = Cue::OnReady;
                                    trial[start + i].cue_value = 0;
                                }
                            }
                            self.consider(&mut trial, shortlist, best);
                        }
                    }
                }
            }
        }
        let mut spans = Vec::new();
        if let Some(i) = best.blocked {
            spans.push((i.saturating_sub(2), (i + 3).min(n)));
            if let Some(bslot) = p.get(i).map(|s| s.slot)
                && let Some(last_idx) = p
                    .iter()
                    .rposition(|s| s.slot == bslot && s.section == Section::BurstPayoff)
            {
                spans.push((last_idx.saturating_sub(2), (last_idx + 2).min(n)));
            }
        }
        spans.extend([
            (seam.saturating_sub(2), (seam + 3).min(n)),
            (n.saturating_sub(4), n),
        ]);
        for (start, end) in spans {
            if end <= start {
                continue;
            }
            let mut beam = vec![(0.0, self.tape.checkpoints[start].clone(), Vec::new())];
            for depth in 0..5 {
                let mut children = Vec::new();
                for (_, sim, path) in &beam {
                    let next = p
                        .get(start + depth)
                        .filter(|_| start + depth < end)
                        .or_else(|| p.get(end));
                    let mut edges = self.edges(sim, next, true);
                    if let Some(original) = next
                        && !edges.contains(original)
                    {
                        edges.push(original.clone());
                    }
                    for edge in edges {
                        if self.steps_left == 0 {
                            return;
                        }
                        self.steps_left -= 1;
                        let mut child = sim.clone();
                        if !child.step_instruction(start + depth, &edge, &mut self.moves) {
                            continue;
                        }
                        let mut branch = path.clone();
                        branch.push(edge);

                        let rank = child
                            .scenario()
                            .primary_metric(child.world.total_damage, child.world.clock.elapsed_ms)
                            + 0.1
                                * best.score
                                * branch
                                    .iter()
                                    .filter(|s| s.action == Action::Ultimate)
                                    .count() as f64;
                        children.push((rank, child, branch));
                    }
                }
                children.sort_by(|a, b| b.0.total_cmp(&a.0));
                children.truncate(WIDTH);
                for (_, _, branch) in &children {
                    let mut trial = Vec::with_capacity(n + 5);
                    trial.extend_from_slice(&p[..start]);
                    trial.extend_from_slice(branch);
                    trial.extend_from_slice(&p[end..]);
                    self.consider(&mut trial, shortlist, best);
                }
                beam = children;
            }
        }
    }

    pub(super) fn improve(
        &mut self,
        mut best: Selection,
        mut alternatives: Vec<Vec<Inst>>,
    ) -> Selection {
        let mut changed = true;
        let repair_first = self.eq.tier == TierKey::Easy
            && (self.eq.ctx.req.target.conditions.enemy_attacks
                || !is_clean_report(&best.report)
                || self.refine && best.report.charge_repeat_count == 2);
        while changed && self.steps_left > 0 {
            changed = false;
            let order: [fn(&mut Self, &Selection, &mut Shortlist); 8] = if repair_first {
                [
                    Self::repair_repeatability,
                    Self::adjust_periodic_rounds,
                    Self::destroy_and_repair,
                    Self::delete_step,
                    Self::swap_or_relocate,
                    Self::insert_causal_chain,
                    Self::insert_unlocked,
                    Self::refine_wait,
                ]
            } else if self.eq.tier == TierKey::Standard {
                if !is_clean_report(&best.report) {
                    [
                        Self::repair_repeatability,
                        Self::adjust_periodic_rounds,
                        Self::swap_or_relocate,
                        Self::delete_step,
                        Self::insert_causal_chain,
                        Self::insert_unlocked,
                        Self::destroy_and_repair,
                        Self::refine_wait,
                    ]
                } else {
                    [
                        Self::repair_repeatability,
                        Self::adjust_periodic_rounds,
                        Self::delete_step,
                        Self::swap_or_relocate,
                        Self::insert_causal_chain,
                        Self::insert_unlocked,
                        Self::destroy_and_repair,
                        Self::refine_wait,
                    ]
                }
            } else {
                [
                    Self::repair_repeatability,
                    Self::adjust_periodic_rounds,
                    Self::insert_causal_chain,
                    Self::insert_unlocked,
                    Self::delete_step,
                    Self::swap_or_relocate,
                    Self::refine_wait,
                    Self::destroy_and_repair,
                ]
            };
            for neighborhood in order {
                if self.steps_left == 0 {
                    break;
                }
                let mut shortlist = Shortlist::new();
                if !alternatives.is_empty() {
                    for mut p in std::mem::take(&mut alternatives) {
                        self.consider_structural(&mut p, &mut shortlist, &best);
                    }
                }
                neighborhood(self, &best, &mut shortlist);
                for trial in shortlist.into_iter() {
                    let cut = trial.cut;
                    let candidate = self.select(trial);
                    // For invalid candidates blocked on Cycle-2 repeatability, rank by
                    // Cycle-2 progress (`blocked` index, `None == usize::MAX`) so multi-step
                    // cooldown/prompt repairs can climb monotonically to `valid == true`.
                    let rank = |s: &Selection| {
                        (
                            s.valid,
                            s.blocked.unwrap_or(usize::MAX),
                            s.score,
                            std::cmp::Reverse(s.report.program.len()),
                        )
                    };
                    if rank(&candidate) > rank(&best) {
                        self.tape
                            .commit(cut, candidate.report.program[cut..].to_vec());
                        best = candidate;
                        changed = true;
                        break;
                    }
                }
            }
            if !best.valid
                || best.report.program.len() < 20
                || self.eq.ctx.req.scenario != ScenarioMode::Sustained
                    && self.eq.tier == TierKey::Standard
                || self.eq.tier == TierKey::Standard
                    && !self.refine
                    && self.eq.ctx.req.gear_scope != GearScope::LockedOnly
            {
                continue;
            }
            self.focus = best
                .report
                .program
                .partition_point(|p| p.section != Section::BurstPayoff)
                .saturating_sub(4);
        }
        best
    }
}
