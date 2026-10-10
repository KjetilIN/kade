//! Ports `WebdriverIO`'s `button=Text`/`button*=Partial`/`aria/Label` selector
//! sugar to raw `XPath`, since the embedded driver's wire protocol only
//! understands plain css/xpath/link-text/tag-name strategies. Logic ported
//! from `WebdriverIO` v10's "xpath extended" case and `getAriaXPathSelector`,
//! trimmed to the case-sensitive, no-class/id/attribute-combo forms this
//! suite uses.

// Compiled fresh into every tests/e2e_*.rs binary — not every fn is used by
// every spec file.
#![allow(dead_code)]

/// `tag=text` — exact text match, e.g. `text_exact("button", "×")`. Pass
/// `"*"` as `tag` for the bare `*=text` wildcard form.
pub fn text_exact(tag: &str, text: &str) -> String {
    format!(
        r#".//{tag}[normalize-space(text()) = "{text}"] | .//{tag}[not(.//{tag}[normalize-space(text()) = "{text}"]) and normalize-space() = "{text}"]"#
    )
}

/// `tag*=partial` — substring text match, e.g.
/// `text_partial("button", "Open project")`.
pub fn text_partial(tag: &str, text: &str) -> String {
    format!(r#".//{tag}[contains(., "{text}") and not(.//{tag})]"#)
}

/// `aria/Label` — W3C accessible-name computation, e.g. `aria("Run query")`.
pub fn aria(label: &str) -> String {
    [
        format!(
            r#".//*[@aria-labelledby][id(@aria-labelledby)[normalize-space(text()) = "{label}"]]"#
        ),
        format!(
            r#".//*[@aria-describedby][id(@aria-describedby)[normalize-space(text()) = "{label}"]]"#
        ),
        format!(r#".//*[@aria-label = "{label}"]"#),
        format!(r#".//input[@id][@id = (//label[normalize-space() = "{label}"]/@for)]"#),
        format!(r#".//textarea[@id][@id = (//label[normalize-space() = "{label}"]/@for)]"#),
        format!(r#".//input[ancestor::label[normalize-space(text()) = "{label}"]]"#),
        format!(r#".//textarea[ancestor::label[normalize-space(text()) = "{label}"]]"#),
        format!(r#".//input[@placeholder="{label}"]"#),
        format!(r#".//textarea[@placeholder="{label}"]"#),
        format!(r#".//input[@aria-placeholder="{label}"]"#),
        format!(r#".//textarea[@aria-placeholder="{label}"]"#),
        format!(r#".//*[not(self::label)][@title="{label}"]"#),
        format!(r#".//img[@alt="{label}"]"#),
        format!(r#".//*[not(self::label)][normalize-space(text()) = "{label}"]"#),
    ]
    .join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_exact_builds_dual_path_xpath() {
        assert_eq!(
            text_exact("button", "×"),
            r#".//button[normalize-space(text()) = "×"] | .//button[not(.//button[normalize-space(text()) = "×"]) and normalize-space() = "×"]"#
        );
    }

    #[test]
    fn text_partial_excludes_nested_same_tag_matches() {
        assert_eq!(
            text_partial("button", "Open project"),
            r#".//button[contains(., "Open project") and not(.//button)]"#
        );
    }

    #[test]
    fn aria_includes_the_direct_label_clause() {
        assert!(aria("Run query").contains(r#".//*[@aria-label = "Run query"]"#));
    }
}
