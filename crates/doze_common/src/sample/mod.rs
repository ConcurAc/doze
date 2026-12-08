use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Sub, SubAssign};

use bytemuck::Pod;

/// Numeric primitive traits and cast conversions.
pub mod primitive;
pub use primitive::{Primitive, PrimitiveCast};

/// Types supporting in-place `+` and `+=`.
pub trait AddSelf: Sized + Add<Self, Output = Self> + AddAssign<Self> {}
impl<T: Add<Self, Output = Self> + AddAssign<Self>> AddSelf for T {}

/// Types supporting in-place `-` and `-=`.
pub trait SubSelf: Sized + Sub<Self, Output = Self> + SubAssign<Self> {}
impl<T: Sub<Self, Output = Self> + SubAssign<Self>> SubSelf for T {}

/// Types supporting in-place `*` and `*=`.
pub trait MulSelf: Sized + Mul<Self, Output = Self> + MulAssign<Self> {}
impl<T: Mul<Self, Output = Self> + MulAssign<Self>> MulSelf for T {}

/// Types supporting in-place `/` and `/=`.
pub trait DivSelf: Sized + Div<Self, Output = Self> + DivAssign<Self> {}
impl<T: Div<Self, Output = Self> + DivAssign<Self>> DivSelf for T {}

/// Types supporting all four in-place arithmetic operators on themselves.
pub trait OpsSelf: AddSelf + SubSelf + MulSelf + DivSelf {}
impl<T: AddSelf + SubSelf + MulSelf + DivSelf> OpsSelf for T {}

/// An audio sample: a primitive, `Pod` numeric type with in-place arithmetic.
pub trait Sample: Primitive + OpsSelf + Pod {}
impl<T: Primitive + OpsSelf + Pod> Sample for T {}
