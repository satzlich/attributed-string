/// A complete map of attributes associated with a run of text.
///
/// Implementations must compare maps by all key-value associations, independent
/// of iteration order. Equality must be an equivalence relation, and a clone
/// must compare equal to its source. Mutating a map must not change the
/// observable contents of any previously cloned map.
///
/// Keys and values must remain stable while stored. Value equality used by
/// attribute queries must also be a stable equivalence relation.
pub trait AttributeMap: Clone + PartialEq {
    /// The key type used to look up an attribute.
    type Key;

    /// The value type associated with an attribute.
    type Value;

    /// Constructs a map without entries.
    fn new() -> Self;

    /// Returns the value associated with `key`, or `None` if it is absent.
    fn get(&self, key: &Self::Key) -> Option<&Self::Value>;

    /// Visits every key-value association exactly once, in unspecified order.
    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &Self::Value)>;

    /// Inserts an association, replacing any existing value for the same key.
    fn insert(&mut self, key: Self::Key, value: Self::Value);

    /// Removes the association for `key`, if one exists.
    fn remove(&mut self, key: &Self::Key);
}
