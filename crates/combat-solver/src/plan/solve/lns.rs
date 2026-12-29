//! Incremental neighborhoods over the equipped finalist's live prefix.
use crate::api::{
    CueConditionKind as Cue, GearScope, InstructionActionKind as Action,
    ProgramInstruction as Inst, ScenarioMode, SectionKind as Section, TierKey,
};
use crate::engine::scheduler::SimStepper;
use crate::operators::{FormId, MoveBlock, MoveList};
use crate::plan::beam::{
    ActionSpace, allows_burst_ultimate, cast_edge, make_program_instruction,
    pure_support_wastes_link,
};
use rustc_hash::FxHashSet;

use super::eval::{Search, Selection, Trial, segment};
use super::finalize::{is_clean_report, is_periodic_report};

const WIDTH: usize = 4;

struct Shortlist {
    main: Vec<Trial>,
    charge_repairs: Vec<Trial>,
}

impl Shortlist {
    fn new() -> Self {
        Self {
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

    fn into_iter(self) -> impl Iterator<Item = Trial> {
        self.main.into_iter().chain(self.charge_repairs)
    }
}

impl Search<'_> {
    fn consider(&mut self, program: &mut Vec<Inst>, shortlist: &mut Shortlist, best: &Selection) {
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
            if (eq.tier == TierKey::Easy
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
        if let Some(candidate) = self.score(cut, program, Some(best)) {
            let seam = best
                .report
                .program
                .partition_point(|p| p.section != Section::BurstPayoff);
            let charge_repair = !best.valid && self.focus == 0 && cut < seam;
            shortlist.insert(candidate, charge_repair);
        }
    }

    fn edges(&self, sim: &SimStepper<'_>, next: Option<&Inst>, rebuilding: bool) -> Vec<Inst> {
        let mut moves = MoveList::default();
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
                    && pure_support_wastes_link(sim.squad(), i, sim.world.link_stacks, mv.form)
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
                            section: Section::BurstPayoff,
                            loop_round: 0,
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
                sim.describe_slot_moves(slot, true, &mut self.moves);
                for mv in self.moves.iter().filter(|m| {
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
                                trial[start + i] = p[start + j].clone();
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
                    let next = p.get(start + depth).filter(|_| start + depth < end);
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
        mut alternative: Option<Vec<Inst>>,
    ) -> Selection {
        let mut changed = true;
        let repair_first = self.eq.tier == TierKey::Easy
            && (self.eq.ctx.req.target.conditions.enemy_attacks
                || !is_clean_report(&best.report)
                || self.refine && best.report.charge_repeat_count == 2);
        while changed && self.steps_left > 0 {
            changed = false;
            let order = if repair_first {
                [
                    Self::destroy_and_repair as fn(&mut Self, &Selection, &mut Shortlist),
                    Self::delete_step,
                    Self::swap_or_relocate,
                    Self::insert_unlocked,
                    Self::refine_wait,
                ]
            } else if self.eq.tier == TierKey::Standard {
                if !is_clean_report(&best.report) {
                    [
                        Self::swap_or_relocate as fn(&mut Self, &Selection, &mut Shortlist),
                        Self::delete_step,
                        Self::insert_unlocked,
                        Self::destroy_and_repair,
                        Self::refine_wait,
                    ]
                } else {
                    [
                        Self::delete_step as fn(&mut Self, &Selection, &mut Shortlist),
                        Self::swap_or_relocate,
                        Self::insert_unlocked,
                        Self::destroy_and_repair,
                        Self::refine_wait,
                    ]
                }
            } else {
                [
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
                if let Some(mut p) = alternative.take() {
                    self.consider(&mut p, &mut shortlist, &best);
                }
                neighborhood(self, &best, &mut shortlist);
                for trial in shortlist.into_iter() {
                    let cut = trial.cut;
                    let candidate = self.select(trial);
                    let rank = |s: &Selection| {
                        (s.valid, s.score, std::cmp::Reverse(s.report.program.len()))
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
