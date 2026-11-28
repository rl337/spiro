//! Qualified binding keys (pyiv ``Key`` + ``Named``).

/// Closed set of binding qualifiers, analogous to pyiv's named providers.
///
/// These labels select exact keys; they do not change acceptance mode, enable
/// loader features, or choose environment configuration. Arbitrary string
/// qualifiers are not currently supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Named {
    /// Unqualified/default label.
    Default,
    /// Deterministic acceptance label.
    Ci,
    /// Live integration label.
    Live,
    /// Server composition label.
    Serve,
}

impl Named {
    /// Return the lowercase diagnostic label without allocation.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Ci => "ci",
            Self::Live => "live",
            Self::Serve => "serve",
        }
    }
}

/// Identifies a binding by its exact service type and qualifier.
///
/// Pass this key to [`crate::Binder::bind`] and [`crate::Injector::get`].
/// A concrete type and a trait it implements are distinct service types.
#[derive(Debug)]
pub struct Key<T: ?Sized> {
    /// Qualifier selecting this binding.
    pub name: Named,
    _marker: std::marker::PhantomData<fn(*mut T) -> *mut T>,
}

impl<T: ?Sized> Key<T> {
    /// Key used by the existing typed binding and resolution methods.
    pub const DEFAULT: Self = Self {
        name: Named::Default,
        _marker: std::marker::PhantomData,
    };

    /// Construct a key with an explicit qualifier. Creating a key does not bind a provider.
    ///
    /// Keys can be constants and are copyable even when the service itself is
    /// not `Clone`. The qualifier is part of lookup identity, not an instruction
    /// to construct a live or CI implementation:
    ///
    /// ```
    /// use uie_core::MemoryBudget;
    /// use uie_iv::{Key, Named};
    /// const LIVE_MEMORY: Key<dyn MemoryBudget> = Key::named(Named::Live);
    /// let first = LIVE_MEMORY;
    /// let second = first;
    /// assert_eq!(first.name, second.name);
    /// assert_eq!(Key::<dyn MemoryBudget>::DEFAULT.name, Named::Default);
    /// ```
    pub const fn named(name: Named) -> Self {
        Self {
            name,
            _marker: std::marker::PhantomData,
        }
    }
}

// Keys are copyable even when T is a non-Clone trait object. The invariant marker
// prevents subtyping from changing the exact service type represented by a key.
impl<T: ?Sized> Copy for Key<T> {}

impl<T: ?Sized> Clone for Key<T> {
    fn clone(&self) -> Self {
        *self
    }
}
