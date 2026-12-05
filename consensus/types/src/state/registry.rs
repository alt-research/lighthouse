//! Borrowed registry views keep shared state processing separate from fork-specific wire types.
use milhouse::progressive_list::{ProgressiveListIter, ProgressiveListIterCow};
use milhouse::{
    AnyList, AnyListIter, AnyListIterCow, AnyListMut, AnyListRef, Cow, Error, ProgressiveList,
    UpdateMap, Value,
};
use serde::{Deserialize, Serialize, Serializer};
use std::ops::Deref;
use typenum::Unsigned;

pub trait LegacyRecord<P: Value>: Value {
    fn view(&self) -> &P;
    fn view_mut(&mut self) -> &mut P;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RegistryEntry<L, P> {
    Legacy(L),
    Pq(P),
}
impl<L: LegacyRecord<P>, P: Value> Deref for RegistryEntry<L, P> {
    type Target = P;
    fn deref(&self) -> &P {
        match self {
            Self::Legacy(v) => v.view(),
            Self::Pq(v) => v,
        }
    }
}

pub enum RegistryRef<
    'a,
    L: LegacyRecord<P>,
    P: Value,
    N: Unsigned,
    UL: UpdateMap<L>,
    UP: UpdateMap<P>,
> {
    Legacy(AnyListRef<'a, L, N, UL>),
    Pq(&'a ProgressiveList<P, UP>),
}
impl<L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>> Copy
    for RegistryRef<'_, L, P, N, UL, UP>
{
}
impl<L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>> Clone
    for RegistryRef<'_, L, P, N, UL, UP>
{
    fn clone(&self) -> Self {
        *self
    }
}
impl<'a, L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>>
    RegistryRef<'a, L, P, N, UL, UP>
{
    pub fn len(self) -> usize {
        match self {
            Self::Legacy(v) => v.len(),
            Self::Pq(v) => v.len(),
        }
    }
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
    pub fn get(self, index: usize) -> Option<&'a P> {
        match self {
            Self::Legacy(v) => v.get(index).map(L::view),
            Self::Pq(v) => v.get(index),
        }
    }
    pub fn get_legacy(self, index: usize) -> Option<&'a L> {
        match self {
            Self::Legacy(v) => v.get(index),
            Self::Pq(_) => None,
        }
    }
    pub fn entry(self, index: usize) -> Option<RegistryEntry<L, P>> {
        match self {
            Self::Legacy(v) => v.get(index).cloned().map(RegistryEntry::Legacy),
            Self::Pq(v) => v.get(index).cloned().map(RegistryEntry::Pq),
        }
    }
    pub fn iter(self) -> RegistryIter<'a, L, P, UL, UP> {
        match self {
            Self::Legacy(v) => RegistryIter::Legacy(v.iter()),
            Self::Pq(v) => RegistryIter::Pq(v.iter()),
        }
    }
    pub fn iter_from(self, index: usize) -> Result<RegistryIter<'a, L, P, UL, UP>, Error> {
        match self {
            Self::Legacy(v) => v.iter_from(index).map(RegistryIter::Legacy),
            Self::Pq(v) => v.iter_from(index).map(RegistryIter::Pq),
        }
    }
    pub fn has_pending_updates(self) -> bool {
        match self {
            Self::Legacy(v) => v.has_pending_updates(),
            Self::Pq(v) => v.has_pending_updates(),
        }
    }
    pub fn to_vec(self) -> Vec<RegistryEntry<L, P>> {
        match self {
            Self::Legacy(v) => v.iter().cloned().map(RegistryEntry::Legacy).collect(),
            Self::Pq(v) => v.iter().cloned().map(RegistryEntry::Pq).collect(),
        }
    }
    pub fn to_owned_list(self) -> RegistryOwned<L, P, N, UL, UP> {
        match self {
            Self::Legacy(v) => RegistryOwned::Legacy(v.to_owned_list()),
            Self::Pq(v) => RegistryOwned::Pq(v.clone()),
        }
    }
    pub fn tree_hash_root(self) -> crate::Hash256
    where
        L: Send + Sync,
        P: Send + Sync,
    {
        use tree_hash::TreeHash;
        match self {
            Self::Legacy(v) => v.tree_hash_root(),
            Self::Pq(v) => v.tree_hash_root(),
        }
    }
}
impl<
    L: LegacyRecord<P> + Serialize,
    P: Value + Serialize,
    N: Unsigned,
    UL: UpdateMap<L>,
    UP: UpdateMap<P>,
> Serialize for RegistryRef<'_, L, P, N, UL, UP>
{
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Legacy(v) => v.serialize(s),
            Self::Pq(v) => v.serialize(s),
        }
    }
}
impl<'a, L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>> IntoIterator
    for RegistryRef<'a, L, P, N, UL, UP>
{
    type Item = &'a P;
    type IntoIter = RegistryIter<'a, L, P, UL, UP>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub enum RegistryIter<'a, L: LegacyRecord<P>, P: Value, UL: UpdateMap<L>, UP: UpdateMap<P>> {
    Legacy(AnyListIter<'a, L, UL>),
    Pq(ProgressiveListIter<'a, P, UP>),
}
impl<'a, L: LegacyRecord<P>, P: Value, UL: UpdateMap<L>, UP: UpdateMap<P>> Iterator
    for RegistryIter<'a, L, P, UL, UP>
{
    type Item = &'a P;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Legacy(i) => i.next().map(L::view),
            Self::Pq(i) => i.next(),
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Legacy(i) => i.size_hint(),
            Self::Pq(i) => i.size_hint(),
        }
    }
}
impl<L: LegacyRecord<P>, P: Value, UL: UpdateMap<L>, UP: UpdateMap<P>> ExactSizeIterator
    for RegistryIter<'_, L, P, UL, UP>
{
}

pub enum RegistryMut<
    'a,
    L: LegacyRecord<P>,
    P: Value,
    N: Unsigned,
    UL: UpdateMap<L>,
    UP: UpdateMap<P>,
> {
    Legacy(AnyListMut<'a, L, N, UL>),
    Pq(&'a mut ProgressiveList<P, UP>),
}
impl<'a, L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>>
    RegistryMut<'a, L, P, N, UL, UP>
{
    pub fn as_ref(&self) -> RegistryRef<'_, L, P, N, UL, UP> {
        match self {
            Self::Legacy(v) => RegistryRef::Legacy(v.as_ref()),
            Self::Pq(v) => RegistryRef::Pq(v),
        }
    }
    pub fn len(&self) -> usize {
        self.as_ref().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, index: usize) -> Option<&P> {
        self.as_ref().get(index)
    }
    pub fn get_mut(&mut self, index: usize) -> Option<&mut P> {
        match self {
            Self::Legacy(v) => v.get_mut(index).map(L::view_mut),
            Self::Pq(v) => v.get_mut(index),
        }
    }
    pub fn into_get_mut(self, index: usize) -> Option<&'a mut P> {
        match self {
            Self::Legacy(v) => v.into_get_mut(index).map(L::view_mut),
            Self::Pq(v) => v.get_mut(index),
        }
    }
    pub fn get_cow(&mut self, index: usize) -> Option<RegistryCow<'_, L, P>> {
        match self {
            Self::Legacy(v) => v.get_cow(index).map(RegistryCow::Legacy),
            Self::Pq(v) => v.get_cow(index).map(RegistryCow::Pq),
        }
    }
    pub fn into_get_cow(self, index: usize) -> Option<RegistryCow<'a, L, P>> {
        match self {
            Self::Legacy(v) => v.into_get_cow(index).map(RegistryCow::Legacy),
            Self::Pq(v) => v.get_cow(index).map(RegistryCow::Pq),
        }
    }
    pub fn push<V: Into<RegistryEntry<L, P>>>(&mut self, value: V) -> Result<(), Error> {
        match (self, value.into()) {
            (Self::Legacy(list), RegistryEntry::Legacy(v)) => list.push(v),
            (Self::Pq(list), RegistryEntry::Pq(v)) => list.push(v),
            _ => Err(Error::InvalidListUpdate),
        }
    }
    pub fn set<V: Into<RegistryEntry<L, P>>>(
        &mut self,
        index: usize,
        value: V,
    ) -> Result<(), Error> {
        let len = self.len();
        match (self, value.into()) {
            (Self::Legacy(list), RegistryEntry::Legacy(v)) => {
                *list
                    .get_mut(index)
                    .ok_or(Error::OutOfBoundsUpdate { index, len })? = v;
                Ok(())
            }
            (Self::Pq(list), RegistryEntry::Pq(v)) => {
                *list
                    .get_mut(index)
                    .ok_or(Error::OutOfBoundsUpdate { index, len })? = v;
                Ok(())
            }
            _ => Err(Error::InvalidListUpdate),
        }
    }
    pub fn apply_updates(&mut self) -> Result<(), Error> {
        match self {
            Self::Legacy(v) => v.apply_updates(),
            Self::Pq(v) => v.apply_updates(),
        }
    }
    pub fn has_pending_updates(&self) -> bool {
        self.as_ref().has_pending_updates()
    }
    pub fn pop_front(&mut self, n: usize) -> Result<(), Error> {
        match self {
            Self::Legacy(v) => v.pop_front(n),
            Self::Pq(v) => v.pop_front(n),
        }
    }
    pub fn iter_cow(&mut self) -> RegistryIterCow<'_, L, P, UL, UP> {
        match self {
            Self::Legacy(v) => RegistryIterCow::Legacy(v.iter_cow()),
            Self::Pq(v) => RegistryIterCow::Pq(v.iter_cow()),
        }
    }
}
pub enum RegistryCow<'a, L: LegacyRecord<P>, P: Value> {
    Legacy(Cow<'a, L>),
    Pq(Cow<'a, P>),
}
impl<L: LegacyRecord<P>, P: Value> Deref for RegistryCow<'_, L, P> {
    type Target = P;
    fn deref(&self) -> &P {
        match self {
            Self::Legacy(v) => v.view(),
            Self::Pq(v) => v,
        }
    }
}
impl<'a, L: LegacyRecord<P>, P: Value> RegistryCow<'a, L, P> {
    pub fn into_mut(self) -> Result<&'a mut P, Error> {
        match self {
            Self::Legacy(v) => v.into_mut().map(L::view_mut),
            Self::Pq(v) => v.into_mut(),
        }
    }
    pub fn make_mut(&mut self) -> Result<&mut P, Error> {
        match self {
            Self::Legacy(v) => v.make_mut().map(L::view_mut),
            Self::Pq(v) => v.make_mut(),
        }
    }
}
pub enum RegistryIterCow<'a, L: LegacyRecord<P>, P: Value, UL: UpdateMap<L>, UP: UpdateMap<P>> {
    Legacy(AnyListIterCow<'a, L, UL>),
    Pq(ProgressiveListIterCow<'a, P, UP>),
}
impl<L: LegacyRecord<P>, P: Value, UL: UpdateMap<L>, UP: UpdateMap<P>>
    RegistryIterCow<'_, L, P, UL, UP>
{
    pub fn next_cow(&mut self) -> Option<(usize, RegistryCow<'_, L, P>)> {
        match self {
            Self::Legacy(v) => v.next_cow().map(|(i, c)| (i, RegistryCow::Legacy(c))),
            Self::Pq(v) => v.next_cow().map(|(i, c)| (i, RegistryCow::Pq(c))),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RegistryOwned<
    L: LegacyRecord<P>,
    P: Value,
    N: Unsigned,
    UL: UpdateMap<L>,
    UP: UpdateMap<P>,
> {
    Legacy(AnyList<L, N, UL>),
    Pq(ProgressiveList<P, UP>),
}
impl<L: LegacyRecord<P>, P: Value, N: Unsigned, UL: UpdateMap<L>, UP: UpdateMap<P>>
    RegistryOwned<L, P, N, UL, UP>
{
    pub fn as_ref(&self) -> RegistryRef<'_, L, P, N, UL, UP> {
        match self {
            Self::Legacy(v) => RegistryRef::Legacy(v.as_ref()),
            Self::Pq(v) => RegistryRef::Pq(v),
        }
    }
    pub fn len(&self) -> usize {
        self.as_ref().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> RegistryIter<'_, L, P, UL, UP> {
        self.as_ref().iter()
    }
    pub fn get(&self, i: usize) -> Option<&P> {
        self.as_ref().get(i)
    }
    pub fn to_vec(&self) -> Vec<RegistryEntry<L, P>> {
        self.as_ref().to_vec()
    }
}
