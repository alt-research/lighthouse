use crate::EthSpec;
use ssz_types::FixedVector;
use std::ops::Deref;

#[derive(Clone, Debug, PartialEq)]
pub struct PTC<E: EthSpec>(pub PtcMembers<E>);

/// Runtime view only. Each persistent state retains its own fixed SSZ vector.
#[derive(Clone, Debug, PartialEq)]
pub enum PtcMembers<E: EthSpec> {
    Historical(FixedVector<usize, E::PTCSize>),
    Pq022(FixedVector<usize, E::PTCSizePq>),
}

impl<E: EthSpec> PTC<E> {
    pub fn from_members(members: Vec<usize>, pq022: bool) -> Result<Self, ssz_types::Error> {
        Ok(Self(if pq022 {
            PtcMembers::Pq022(FixedVector::new(members)?)
        } else {
            PtcMembers::Historical(FixedVector::new(members)?)
        }))
    }
}

impl<E: EthSpec> Deref for PtcMembers<E> {
    type Target = [usize];
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Historical(members) => members.as_ref(),
            Self::Pq022(members) => members.as_ref(),
        }
    }
}

impl<E: EthSpec> IntoIterator for PtcMembers<E> {
    type Item = usize;
    type IntoIter = std::vec::IntoIter<usize>;
    fn into_iter(self) -> Self::IntoIter {
        match self {
            Self::Historical(members) => members.into_iter(),
            Self::Pq022(members) => members.into_iter(),
        }
    }
}

impl<'a, E: EthSpec> IntoIterator for &'a PTC<E> {
    type Item = &'a usize;
    type IntoIter = std::slice::Iter<'a, usize>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<E: EthSpec> IntoIterator for PTC<E> {
    type Item = usize;
    type IntoIter = std::vec::IntoIter<usize>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
