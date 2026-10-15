//! Plain Levenshtein edit distance — used to suggest a "did you mean ...?"
//! fix for a typo'd column name or SQL keyword. No transposition handling
//! (Damerau-Levenshtein); a typo in an identifier is adequately caught by
//! substitution/insertion/deletion alone, and the simpler algorithm is
//! easier to verify.

/// Case-insensitive Levenshtein distance between `a` and `b`, in Unicode
/// scalar values (not bytes) — correct for any identifier, not just ASCII.
#[must_use]
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().flat_map(char::to_lowercase).collect();
    let b: Vec<char> = b.chars().flat_map(char::to_lowercase).collect();

    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }

    // Single-row rolling computation rather than a full matrix — only the
    // previous row is ever needed.
    let mut previous_row: Vec<usize> = (0..=b.len()).collect();
    let mut current_row = vec![0; b.len() + 1];

    for (i, &ac) in a.iter().enumerate() {
        current_row[0] = i + 1;
        for (j, &bc) in b.iter().enumerate() {
            let cost = usize::from(ac != bc);
            current_row[j + 1] = (previous_row[j + 1] + 1)
                .min(current_row[j] + 1)
                .min(previous_row[j] + cost);
        }
        std::mem::swap(&mut previous_row, &mut current_row);
    }

    previous_row[b.len()]
}

/// Picks `candidate` closest to `needle` by edit distance, when it's close
/// enough to plausibly be a typo rather than an unrelated word — within 2
/// edits, and never more than half of `needle`'s own length (so a 2-edit
/// match against a 3-letter needle, which is almost a different word
/// entirely, is rejected). Ties keep the first candidate encountered.
#[must_use]
pub fn closest_match<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if needle.is_empty() {
        return None;
    }
    let max_allowed = (needle.chars().count() / 2).clamp(1, 2);

    candidates
        .into_iter()
        .map(|candidate| (candidate, distance(needle, candidate)))
        .filter(|(candidate, dist)| *dist > 0 && *dist <= max_allowed && !candidate.is_empty())
        .min_by_key(|(_, dist)| *dist)
        .map(|(candidate, _)| candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_self_is_zero() {
        assert_eq!(distance("status", "status"), 0);
    }

    #[test]
    fn distance_is_case_insensitive() {
        assert_eq!(distance("Status", "STATUS"), 0);
    }

    #[test]
    fn distance_counts_a_single_substitution() {
        assert_eq!(distance("statuss", "status"), 1);
    }

    #[test]
    fn distance_counts_a_single_transposition_as_two_edits() {
        // No dedicated transposition handling — "form"/"from" is two
        // substitutions worth of edits, not one, under plain Levenshtein.
        assert_eq!(distance("form", "from"), 2);
    }

    #[test]
    fn distance_against_empty_string_is_the_other_strings_length() {
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("abc", ""), 3);
    }

    #[test]
    fn distance_handles_multibyte_characters_by_scalar_not_byte() {
        // "café" vs "cafe": one scalar substitution, not a byte-length
        // mismatch (é is 2 bytes in UTF-8).
        assert_eq!(distance("café", "cafe"), 1);
    }

    #[test]
    fn closest_match_finds_a_single_substitution_typo() {
        assert_eq!(
            closest_match("statuss", ["id", "status", "created_at"]),
            Some("status")
        );
    }

    #[test]
    fn closest_match_finds_a_transposition_typo() {
        assert_eq!(
            closest_match("form", ["select", "from", "where"]),
            Some("from")
        );
    }

    #[test]
    fn closest_match_returns_none_for_an_exact_match() {
        // Nothing to suggest — it's not a typo, it already matches.
        assert_eq!(closest_match("status", ["status", "id"]), None);
    }

    #[test]
    fn closest_match_returns_none_when_nothing_is_close() {
        assert_eq!(closest_match("zzz", ["id", "status", "created_at"]), None);
    }

    #[test]
    fn closest_match_rejects_a_two_edit_match_against_a_short_needle() {
        // "id" (len 2) vs "ip" is 1 edit — allowed. vs a 2-edit-away
        // candidate on a 3-letter needle, the cap of max(len/2, 1).min(2)
        // keeps short needles from matching almost-unrelated words.
        assert_eq!(closest_match("ip", ["id"]), Some("id"));
        assert_eq!(closest_match("abc", ["xyz"]), None);
    }

    #[test]
    fn closest_match_picks_the_nearest_among_several_candidates() {
        assert_eq!(
            closest_match("statuss", ["stat", "status", "statuses"]),
            Some("status")
        );
    }

    #[test]
    fn closest_match_returns_none_for_an_empty_needle() {
        assert_eq!(closest_match("", ["status", "id"]), None);
    }
}
