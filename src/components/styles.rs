/// Shared Tailwind class strings for form controls.
pub const INPUT_CLASS: &str = "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_class_matches_canonical_tailwind_string() {
        assert_eq!(
            INPUT_CLASS,
            "w-full rounded-md border border-foreground/20 bg-background px-3.5 py-2.5 text-sm text-foreground outline-none transition placeholder:text-foreground/50 focus:border-foreground/60 focus:ring-2 focus:ring-foreground/10"
        );
    }
}
