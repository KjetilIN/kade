use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceTokens {
    pub bg: String,
    pub surface: String,
    pub border: String,
    pub backdrop: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundTokens {
    pub fg: String,
    pub fg_muted: String,
    pub fg_faint: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusTokens {
    pub success: String,
    pub success_border: String,
    pub error: String,
    pub error_border: String,
}

/// Mirrors the `--color-syntax-*` tokens added for SQL syntax highlighting
/// (#41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxTokens {
    pub keyword: String,
    pub identifier: String,
    pub string: String,
    pub number: String,
    pub operator: String,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontTokens {
    pub display: String,
    pub sans: String,
    pub mono: String,
}

/// The accent fill color itself isn't part of a theme — it already varies
/// independently per `AccentColor` preset (General/Appearance settings) —
/// so a theme only names the border color that pairs with whichever accent
/// is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccentSlotTokens {
    pub border: String,
}

/// The full set of design tokens a theme must provide. Every built-in theme
/// (and, eventually, a user-authored one) is data conforming to this shape
/// rather than its own ad-hoc Tailwind token block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeTokens {
    pub surface: SurfaceTokens,
    pub foreground: ForegroundTokens,
    pub status: StatusTokens,
    pub syntax: SyntaxTokens,
    pub font: FontTokens,
    pub accent: AccentSlotTokens,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub tokens: ThemeTokens,
}

impl Theme {
    /// The current (and currently only shipped) built-in theme — exact
    /// values from `tailwind.css`'s `@theme {}` block.
    pub fn dark() -> Self {
        Self {
            name: "Dark".to_string(),
            tokens: ThemeTokens {
                surface: SurfaceTokens {
                    bg: "#15140F".to_string(),
                    surface: "#1E1C16".to_string(),
                    border: "#332F24".to_string(),
                    backdrop: "#0A0906".to_string(),
                },
                foreground: ForegroundTokens {
                    fg: "#EDE8DD".to_string(),
                    fg_muted: "#B3AC9B".to_string(),
                    fg_faint: "#726C5C".to_string(),
                },
                status: StatusTokens {
                    success: "#7FA876".to_string(),
                    success_border: "#3B4E35".to_string(),
                    error: "#C9634A".to_string(),
                    error_border: "#6B3A2C".to_string(),
                },
                syntax: SyntaxTokens {
                    keyword: "#E8A33D".to_string(),
                    identifier: "#EDE8DD".to_string(),
                    string: "#7FA876".to_string(),
                    number: "#5B8AA6".to_string(),
                    operator: "#B3AC9B".to_string(),
                    comment: "#726C5C".to_string(),
                },
                font: FontTokens {
                    display: "Space Grotesk".to_string(),
                    sans: "Archivo".to_string(),
                    mono: "Space Mono".to_string(),
                },
                accent: AccentSlotTokens {
                    border: "#4A4432".to_string(),
                },
            },
        }
    }

    /// Placeholder only — real values are Batch 3's #101 ("Add a light
    /// theme alongside the existing dark theme"). This exists so the schema
    /// itself is exercised by a second theme now, without this batch
    /// guessing at a palette that issue is explicitly tasked with designing.
    pub fn light_stub() -> Self {
        Self {
            name: "Light (placeholder)".to_string(),
            tokens: ThemeTokens {
                surface: SurfaceTokens {
                    bg: "#TODO".to_string(),
                    surface: "#TODO".to_string(),
                    border: "#TODO".to_string(),
                    backdrop: "#TODO".to_string(),
                },
                foreground: ForegroundTokens {
                    fg: "#TODO".to_string(),
                    fg_muted: "#TODO".to_string(),
                    fg_faint: "#TODO".to_string(),
                },
                status: StatusTokens {
                    success: "#TODO".to_string(),
                    success_border: "#TODO".to_string(),
                    error: "#TODO".to_string(),
                    error_border: "#TODO".to_string(),
                },
                syntax: SyntaxTokens {
                    keyword: "#TODO".to_string(),
                    identifier: "#TODO".to_string(),
                    string: "#TODO".to_string(),
                    number: "#TODO".to_string(),
                    operator: "#TODO".to_string(),
                    comment: "#TODO".to_string(),
                },
                font: FontTokens {
                    display: "Space Grotesk".to_string(),
                    sans: "Archivo".to_string(),
                    mono: "Space Mono".to_string(),
                },
                accent: AccentSlotTokens {
                    border: "#TODO".to_string(),
                },
            },
        }
    }
}

/// Where a theme's token data comes from. `Custom` is the extension point
/// for user-authored themes (a future milestone's custom-theme UX: a theme
/// file dropped in the app's config directory, picked up the same way
/// `SettingsState` already loads `~/.kade/settings.json`, then selectable
/// from Settings > Appearance next to the built-in presets) — intentionally
/// unimplemented for now, so it's stubbed rather than wired to anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeSource {
    BuiltinDark,
    BuiltinLight,
    Custom(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_token_strings(tokens: &ThemeTokens) -> Vec<&str> {
        vec![
            &tokens.surface.bg,
            &tokens.surface.surface,
            &tokens.surface.border,
            &tokens.surface.backdrop,
            &tokens.foreground.fg,
            &tokens.foreground.fg_muted,
            &tokens.foreground.fg_faint,
            &tokens.status.success,
            &tokens.status.success_border,
            &tokens.status.error,
            &tokens.status.error_border,
            &tokens.syntax.keyword,
            &tokens.syntax.identifier,
            &tokens.syntax.string,
            &tokens.syntax.number,
            &tokens.syntax.operator,
            &tokens.syntax.comment,
            &tokens.font.display,
            &tokens.font.sans,
            &tokens.font.mono,
            &tokens.accent.border,
        ]
        .into_iter()
        .map(String::as_str)
        .collect()
    }

    #[test]
    fn dark_theme_has_no_empty_tokens() {
        let theme = Theme::dark();
        assert_eq!(theme.name, "Dark");
        for value in all_token_strings(&theme.tokens) {
            assert!(
                !value.is_empty(),
                "expected every dark theme token to be set"
            );
        }
    }

    #[test]
    fn dark_theme_matches_tailwind_css_values() {
        let theme = Theme::dark();
        assert_eq!(theme.tokens.surface.bg, "#15140F");
        assert_eq!(theme.tokens.foreground.fg, "#EDE8DD");
        assert_eq!(theme.tokens.status.error, "#C9634A");
        assert_eq!(theme.tokens.syntax.keyword, "#E8A33D");
        assert_eq!(theme.tokens.font.mono, "Space Mono");
        assert_eq!(theme.tokens.accent.border, "#4A4432");
    }

    #[test]
    fn light_stub_conforms_to_the_same_schema_as_dark() {
        let dark = Theme::dark();
        let light = Theme::light_stub();
        // Same shape (the point of a schema): both produce the same number
        // of leaf token strings, just with different (or placeholder)
        // values.
        assert_eq!(
            all_token_strings(&dark.tokens).len(),
            all_token_strings(&light.tokens).len()
        );
        assert_ne!(dark.name, light.name);
    }

    #[test]
    fn theme_source_custom_stub_holds_a_path() {
        let source = ThemeSource::Custom(PathBuf::from("/tmp/my-theme.json"));
        let ThemeSource::Custom(path) = source else {
            panic!("expected a Custom variant");
        };
        assert_eq!(path, PathBuf::from("/tmp/my-theme.json"));
    }
}
