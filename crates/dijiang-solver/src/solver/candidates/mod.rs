mod center;
mod expand;
mod room;

pub(super) use self::center::enumerate_centers;
pub(super) use self::room::generate_room_candidates;

use crate::mask::OpMask;
use crate::physics::{RoomSpec, Timeline};
use crate::types::{CluePolicy, ResolvedOperator, Shift};

use super::{CenterCandidate, ParsedLock, SearchPass};

pub(super) struct RoomCandidateQuery<'a> {
    pub pass: &'a SearchPass<'a>,
    pub spec: &'a RoomSpec,
    pub center: &'a CenterCandidate,
    pub lock: &'a ParsedLock,
    pub allow_underfill: bool,
    pub is_paired_category: bool,
}

impl<'a> RoomCandidateQuery<'a> {
    #[inline]
    pub(super) fn ops(&self) -> &'a [ResolvedOperator] {
        self.pass.problem.ops
    }

    #[inline]
    pub(super) fn timeline(&self) -> &'a Timeline {
        &self.center.timeline
    }

    #[inline]
    pub(super) fn clue_policy(&self) -> &'a CluePolicy {
        self.pass.clue_policy
    }

    #[inline]
    pub(super) fn allow_assist(&self) -> bool {
        self.pass.problem.input.assist
    }

    #[inline]
    pub(super) fn forbidden_mask(&self) -> OpMask {
        let other_locked = self
            .pass
            .problem
            .global_locked
            .difference(self.lock.lock_a | self.lock.lock_b);
        self.center.used | other_locked
    }
}

#[derive(Clone)]
pub(super) struct CrewMember {
    pub(super) mask: OpMask,
    pub(super) fill: u8,
}

pub(super) struct SigGroup {
    pub(super) unit: f64,
    pub(super) drain: f64,
    pub(super) count: u8,
    pub(super) unit_q: i64,
    pub(super) drain_q: i64,
    pub(super) clue_sig: u32,
    pub(super) members: Vec<CrewMember>,
}

#[derive(Clone)]
pub(super) struct SigPair {
    pub(super) ga: usize,
    pub(super) gb: usize,
    pub(super) ub: f64,
    pub(super) quick_clue: f64,
    pub(super) best_h: u8,
    pub(super) assist_shift: Shift,
}

pub(super) fn enumerate_subsets(
    pool: &[usize],
    max_size: usize,
    required: OpMask,
    out: &mut Vec<OpMask>,
) {
    let req_cnt = required.len() as usize;
    if req_cnt > max_size {
        return;
    }
    let free: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| !required.contains(i))
        .collect();
    let max_add = max_size - req_cnt;
    let n = free.len();

    out.push(required);
    if max_add == 0 || n == 0 {
        return;
    }
    for i in 0..n {
        let m1 = required | OpMask::bit(free[i]);
        out.push(m1);
        if max_add >= 2 {
            for j in (i + 1)..n {
                let m2 = m1 | OpMask::bit(free[j]);
                out.push(m2);
                if max_add >= 3 {
                    for &fk in &free[(j + 1)..n] {
                        out.push(m2 | OpMask::bit(fk));
                    }
                }
            }
        }
    }
}
