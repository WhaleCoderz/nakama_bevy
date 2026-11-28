//! A builder for the query string of a request.

/// The query pairs of one request, in the order they were added.
///
/// A `None`, an empty text and an empty list add no key. A `Some(v)` always
/// adds one, `Some(0)` and `Some(false)` included.
#[derive(Debug, Default)]
pub(crate) struct Query {
    pairs: Vec<(&'static str, String)>,
}

impl Query {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds `key` when `value` is `Some`.
    pub(crate) fn optional<T: ToString>(mut self, key: &'static str, value: Option<T>) -> Self {
        if let Some(value) = value {
            self.pairs.push((key, value.to_string()));
        }
        self
    }

    /// Adds `key` unless `value` is empty.
    pub(crate) fn text(mut self, key: &'static str, value: &str) -> Self {
        if !value.is_empty() {
            self.pairs.push((key, value.to_owned()));
        }
        self
    }

    /// Adds one `key` per element of `values`.
    #[cfg_attr(not(test), expect(dead_code, reason = "later queries use it"))]
    pub(crate) fn repeated(mut self, key: &'static str, values: &[String]) -> Self {
        self.pairs
            .extend(values.iter().map(|value| (key, value.clone())));
        self
    }

    /// The pairs, in insertion order.
    pub(crate) fn into_pairs(self) -> Vec<(&'static str, String)> {
        self.pairs
    }
}

#[cfg(test)]
mod tests {
    use super::Query;

    #[test]
    fn query_skips_none_and_empty_and_keeps_zero_and_false() {
        let pairs = Query::new()
            .optional("limit", Some(0))
            .optional("open", Some(false))
            .optional::<i32>("members", None)
            .text("name", "")
            .text("cursor", "c")
            .repeated("owner_ids", &["a".into(), "b".into()])
            .into_pairs();

        assert_eq!(
            pairs,
            [
                ("limit", "0".to_owned()),
                ("open", "false".to_owned()),
                ("cursor", "c".to_owned()),
                ("owner_ids", "a".to_owned()),
                ("owner_ids", "b".to_owned()),
            ]
        );
    }
}
