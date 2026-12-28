use std::ops::{BitAnd, BitOr, BitOrAssign};

use endfield_operators::OperatorId;

use crate::types::ResolvedOperator;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub(crate) struct OpMask(u64);

impl OpMask {
    pub(crate) const EMPTY: Self = Self(0);

    #[cfg(test)]
    pub(crate) const fn from_raw(bits: u64) -> Self {
        Self(bits)
    }

    #[inline]
    pub(crate) const fn bit(idx: usize) -> Self {
        Self(1u64 << idx)
    }

    #[inline]
    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub(crate) const fn len(self) -> u32 {
        self.0.count_ones()
    }

    #[inline]
    pub(crate) const fn contains(self, idx: usize) -> bool {
        (self.0 & (1u64 << idx)) != 0
    }

    #[inline]
    pub(crate) const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    #[inline]
    pub(crate) const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }

    #[inline]
    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub(crate) const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    #[inline]
    pub(crate) fn insert(&mut self, idx: usize) {
        self.0 |= 1u64 << idx;
    }

    #[inline]
    pub(crate) const fn iter(self) -> OpMaskIter {
        OpMaskIter(self.0)
    }

    pub(crate) fn to_ids(self, ops: &[ResolvedOperator]) -> Vec<OperatorId> {
        self.iter().map(|idx| ops[idx].id).collect()
    }
}

impl BitOr for OpMask {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        self.union(rhs)
    }
}

impl BitOrAssign for OpMask {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for OpMask {
    type Output = Self;

    #[inline]
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

pub(crate) struct OpMaskIter(u64);

impl Iterator for OpMaskIter {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        if self.0 == 0 {
            return None;
        }
        let idx = self.0.trailing_zeros() as usize;
        self.0 &= self.0 - 1;
        Some(idx)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.0.count_ones() as usize;
        (n, Some(n))
    }
}

impl ExactSizeIterator for OpMaskIter {}

impl IntoIterator for OpMask {
    type Item = usize;
    type IntoIter = OpMaskIter;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[inline]
pub(crate) fn round_scaled(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}
