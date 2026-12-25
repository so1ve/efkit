mod center;
mod expand;
mod room;

pub(super) use self::center::enumerate_centers;
pub(super) use self::room::generate_room_candidates;

use super::super::physics::{RoomSpec, Timeline};
use super::super::types::{CluePolicy, ResolvedOperator};
use super::ParsedLock;

pub(super) struct RoomCandidateQuery<'a> {
    pub ops: &'a [ResolvedOperator],
    pub spec: &'a RoomSpec,
    pub timeline: &'a Timeline,
    pub center_used: u64,
    pub lock: &'a ParsedLock,
    pub other_locked: u64,
    pub allow_assist: bool,
    pub allow_underfill: bool,
    pub clue_policy: &'a CluePolicy,
    pub is_paired_category: bool,
}

#[derive(Clone)]
pub(super) struct CrewMember {
    pub(super) mask: u64,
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
    pub(super) assist_on_a: bool,
}

pub(super) fn enumerate_subsets(
    pool: &[usize],
    max_size: usize,
    required: u64,
    out: &mut Vec<u64>,
) {
    let req_cnt = required.count_ones() as usize;
    if req_cnt > max_size {
        return;
    }
    let free: Vec<usize> = pool
        .iter()
        .copied()
        .filter(|&i| (required & (1u64 << i)) == 0)
        .collect();
    let max_add = max_size - req_cnt;
    let n = free.len();

    out.push(required);
    if max_add == 0 || n == 0 {
        return;
    }
    for i in 0..n {
        let m1 = required | (1u64 << free[i]);
        out.push(m1);
        if max_add >= 2 {
            for j in (i + 1)..n {
                let m2 = m1 | (1u64 << free[j]);
                out.push(m2);
                if max_add >= 3 {
                    for &fk in &free[(j + 1)..n] {
                        out.push(m2 | (1u64 << fk));
                    }
                }
            }
        }
    }
}
