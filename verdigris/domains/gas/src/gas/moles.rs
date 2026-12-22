//! Two direct lanes, the lowest other id inline, and an optional immutable
//! overflow shared with pinned frames. Mutations detach just that overflow.
use std::ops::{Index, IndexMut};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "checkpoint", derive(serde::Serialize, serde::Deserialize))]
pub struct Moles<T> {
	air: [T; 2],
	third: (u32, T),
	extra: Option<Arc<Vec<(u32, T)>>>,
}

pub trait Amount: Copy + PartialOrd + Send + Sync + 'static {
	const ZERO: Self;
	fn zero_ref() -> &'static Self;
	fn finite(self) -> bool;
}
impl Amount for f32 {
	const ZERO: Self = 0.;
	fn zero_ref() -> &'static Self {
		&0.0
	}
	fn finite(self) -> bool {
		self.is_finite()
	}
}
impl Amount for f64 {
	const ZERO: Self = 0.;
	fn zero_ref() -> &'static Self {
		&0.0
	}
	fn finite(self) -> bool {
		self.is_finite()
	}
}

impl<T: Amount> Default for Moles<T> {
	fn default() -> Self {
		Self::new()
	}
}
impl<T: Amount> Moles<T> {
	pub fn pressure_moles(&self) -> T
	where
		T: std::iter::Sum<T>,
	{
		self.entries().filter(|(id, _)| crate::gate::pressure_bearing(*id)).map(|(_, n)| n).sum()
	}

	pub const fn new() -> Self {
		Self {
			air: [T::ZERO; 2],
			third: (u32::MAX, T::ZERO),
			extra: None,
		}
	}
	fn tail(&self) -> &[(u32, T)] {
		self.extra.as_deref().map_or(&[], Vec::as_slice)
	}
	fn items(&self) -> impl Iterator<Item = (usize, &T)> {
		self.air
			.iter()
			.enumerate()
			.chain(
				std::iter::once(&self.third)
					.chain(self.tail())
					.map(|(id, v)| (*id as usize, v)),
			)
			.filter(|(_, v)| **v != T::ZERO)
	}
	pub fn entries(&self) -> impl Iterator<Item = (usize, T)> + '_ {
		self.items().map(|(i, v)| (i, *v))
	}
	pub fn iter(&self) -> impl Iterator<Item = &T> {
		self.items().map(|(_, v)| v)
	}
	pub fn pairs<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = (usize, T, T)> + 'a {
		let mut a = self.entries().peekable();
		let mut b = other.entries().peekable();
		std::iter::from_fn(move || {
			let id = a
				.peek()
				.map(|p| p.0)
				.unwrap_or(usize::MAX)
				.min(b.peek().map(|p| p.0).unwrap_or(usize::MAX));
			if id == usize::MAX {
				return None;
			}
			let x = a.next_if(|p| p.0 == id).map_or(T::ZERO, |p| p.1);
			let y = b.next_if(|p| p.0 == id).map_or(T::ZERO, |p| p.1);
			Some((id, x, y))
		})
	}
	pub fn map_values(&mut self, mut f: impl FnMut(usize, T) -> T) {
		for (i, v) in self.air.iter_mut().enumerate() {
			*v = f(i, *v)
		}
		if self.third.0 != u32::MAX {
			self.third.1 = f(self.third.0 as usize, self.third.1);
		}
		if let Some(extra) = &mut self.extra {
			for (id, v) in Arc::make_mut(extra) {
				*v = f(*id as usize, *v)
			}
		}
	}
	pub fn retain_positive(&mut self, min: T) {
		let keep = |v: T| v.finite() && v > min;
		for v in &mut self.air {
			if !keep(*v) {
				*v = T::ZERO
			}
		}
		if !keep(self.third.1) {
			self.third = (u32::MAX, T::ZERO)
		}
		if let Some(extra) = &mut self.extra {
			if self.third.0 != u32::MAX && extra.iter().all(|(_, value)| keep(*value)) {
				return;
			}
			let tail = Arc::make_mut(extra);
			tail.retain(|(_, v)| keep(*v));
			if self.third.0 == u32::MAX && !tail.is_empty() {
				self.third = tail.remove(0)
			}
			if tail.is_empty() {
				self.extra = None
			}
		}
	}
	pub fn get(&self, idx: usize) -> Option<&T> {
		if idx < 2 {
			return self.air.get(idx);
		}
		let id = u32::try_from(idx).ok()?;
		if self.third.0 == id {
			return Some(&self.third.1);
		}
		let tail = self.tail();
		tail.binary_search_by_key(&id, |p| p.0)
			.ok()
			.map(|i| &tail[i].1)
	}
}
impl<T: Amount> Index<usize> for Moles<T> {
	type Output = T;
	fn index(&self, index: usize) -> &T {
		self.get(index).unwrap_or(T::zero_ref())
	}
}
impl<T: Amount> IndexMut<usize> for Moles<T> {
	fn index_mut(&mut self, index: usize) -> &mut T {
		if index < 2 {
			return &mut self.air[index];
		}
		let id = u32::try_from(index).expect("gas index");
		if self.third.0 == u32::MAX {
			self.third.0 = id
		}
		if self.third.0 == id {
			return &mut self.third.1;
		}
		let tail = Arc::make_mut(self.extra.get_or_insert_with(Arc::default));
		if self.third.0 > id {
			tail.insert(0, self.third);
			self.third = (id, T::ZERO);
			return &mut self.third.1;
		}
		let at = tail.binary_search_by_key(&id, |p| p.0).unwrap_or_else(|i| {
			tail.insert(i, (id, T::ZERO));
			i
		});
		&mut tail[at].1
	}
}
impl<T: Amount, const N: usize> From<[T; N]> for Moles<T> {
	fn from(values: [T; N]) -> Self {
		let mut out = Self::new();
		for (i, v) in values.into_iter().enumerate() {
			if v != T::ZERO {
				out[i] = v
			}
		}
		out
	}
}
impl<T: Amount, const N: usize> From<&[T; N]> for Moles<T> {
	fn from(values: &[T; N]) -> Self {
		Self::from(*values)
	}
}
impl<T: Amount> From<&Moles<T>> for Moles<T> {
	fn from(values: &Moles<T>) -> Self {
		values.clone()
	}
}
