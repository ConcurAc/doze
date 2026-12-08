use rapidhash::{RapidHashMap, RapidHashSet};

/// Hash map with a rapid, deterministic hasher.
pub type HashMap<K, V> = RapidHashMap<K, V>;
/// Extension trait for [`HashMap`].
pub use rapidhash::HashMapExt;

/// Hash set with a rapid, deterministic hasher.
pub type HashSet<K> = RapidHashSet<K>;
/// Extension trait for [`HashSet`].
pub use rapidhash::HashSetExt;

/// Insertion-ordered map/set backed by `indexmap`.
pub use indexmap::{IndexMap, IndexSet};
