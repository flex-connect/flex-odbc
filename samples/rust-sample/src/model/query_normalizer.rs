/// Collapse whitespace and lowercase so fixture queries match regardless of
/// spacing, casing, or line breaks.
pub struct QueryNormalizer;

impl QueryNormalizer {
    pub fn normalize(query: &str) -> String {
        query
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    }
}
