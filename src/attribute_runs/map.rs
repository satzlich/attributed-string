/// A complete, cloneable map of attributes for a text run.
///
/// Equality compares all key-value associations, independent of iteration
/// order. Stored keys and values must remain stable.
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
