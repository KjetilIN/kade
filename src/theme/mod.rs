//! The color themes, and the inline styles that apply the user's
//! appearance settings.

use std::path::PathBuf;

use crate::state::{SettingsState, ThemeMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceTokens {
    pub background: String,
    pub bg: String,
    pub surface: String,
    pub border: String,
    pub backdrop: String,
    /// The user's message bubble in the agent conversation.
    pub user_bubble: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundTokens {
    pub foreground: String,
    pub fg: String,
    pub fg_muted: String,
    pub fg_faint: String,
    /// Inline `code` inside agent replies — a lighter tint than the
    /// accent so it reads on the code pill.
    pub code_inline: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusTokens {
    pub success: String,
    pub success_border: String,
    pub error: String,
    pub error_border: String,
    /// Error-colored text, readable on the background (the fill `error`
    /// is tuned for dots and icons).
    pub error_text: String,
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
    pub steel: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub tokens: ThemeTokens,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            name: "Dark".to_string(),
            tokens: ThemeTokens {
                surface: SurfaceTokens {
                    background: "#101613".to_string(),
                    bg: "#15140F".to_string(),
                    surface: "#1E1C16".to_string(),
                    border: "#332F24".to_string(),
                    backdrop: "#0A0906".to_string(),
                    user_bubble: "#2B2821".to_string(),
                },
                foreground: ForegroundTokens {
                    foreground: "#dde6df".to_string(),
                    fg: "#EDE8DD".to_string(),
                    fg_muted: "#B3AC9B".to_string(),
                    fg_faint: "#726C5C".to_string(),
                    code_inline: "#F2D9A8".to_string(),
                },
                status: StatusTokens {
                    success: "#7FA876".to_string(),
                    success_border: "#3B4E35".to_string(),
                    error: "#C9634A".to_string(),
                    error_border: "#6B3A2C".to_string(),
                    error_text: "#D98268".to_string(),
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
                steel: "#5B8AA6".to_string(),
            },
        }
    }

    pub fn light() -> Self {
        Self {
            name: "Light".to_string(),
            tokens: ThemeTokens {
                surface: SurfaceTokens {
                    background: "#F1EFE8".to_string(),
                    bg: "#FAF7F0".to_string(),
                    surface: "#FFFEFA".to_string(),
                    border: "#928A7B".to_string(),
                    backdrop: "#201D16".to_string(),
                    user_bubble: "#EDE8DC".to_string(),
                },
                foreground: ForegroundTokens {
                    foreground: "#28261F".to_string(),
                    fg: "#28261F".to_string(),
                    fg_muted: "#625D52".to_string(),
                    fg_faint: "#6D675B".to_string(),
                    code_inline: "#7A4A0C".to_string(),
                },
                status: StatusTokens {
                    success: "#3F6B39".to_string(),
                    success_border: "#71886A".to_string(),
                    error: "#A33E2C".to_string(),
                    error_border: "#A67568".to_string(),
                    error_text: "#9A3B2A".to_string(),
                },
                syntax: SyntaxTokens {
                    keyword: "#A85D00".to_string(),
                    identifier: "#28261F".to_string(),
                    string: "#4D7045".to_string(),
                    number: "#43677B".to_string(),
                    operator: "#625D52".to_string(),
                    comment: "#6D675B".to_string(),
                },
                font: FontTokens {
                    display: "Space Grotesk".to_string(),
                    sans: "Archivo".to_string(),
                    mono: "Space Mono".to_string(),
                },
                accent: AccentSlotTokens {
                    border: "#9B896A".to_string(),
                },
                steel: "#43677B".to_string(),
            },
        }
    }

    pub fn css_variables(&self, accent: &str) -> String {
        let tokens = &self.tokens;
        format!(
            "--color-background: {}; --color-foreground: {}; \
             --color-bg: {}; --color-surface: {}; --color-border: {}; \
             --color-fg: {}; --color-fg-muted: {}; --color-fg-faint: {}; \
             --color-accent: {accent}; --color-accent-border: {}; \
             --color-success: {}; --color-success-border: {}; \
             --color-error: {}; --color-error-border: {}; --color-error-text: {}; \
             --color-steel: {}; --color-backdrop: {}; --color-user-bubble: {}; \
             --color-code-inline: {}; --color-syntax-keyword: {}; \
             --color-syntax-identifier: {}; --color-syntax-string: {}; \
             --color-syntax-number: {}; --color-syntax-operator: {}; \
             --color-syntax-comment: {};",
            tokens.surface.background,
            tokens.foreground.foreground,
            tokens.surface.bg,
            tokens.surface.surface,
            tokens.surface.border,
            tokens.foreground.fg,
            tokens.foreground.fg_muted,
            tokens.foreground.fg_faint,
            tokens.accent.border,
            tokens.status.success,
            tokens.status.success_border,
            tokens.status.error,
            tokens.status.error_border,
            tokens.status.error_text,
            tokens.steel,
            tokens.surface.backdrop,
            tokens.surface.user_bubble,
            tokens.foreground.code_inline,
            tokens.syntax.keyword,
            tokens.syntax.identifier,
            tokens.syntax.string,
            tokens.syntax.number,
            tokens.syntax.operator,
            tokens.syntax.comment,
        )
    }
}

impl SettingsState {
    /// Inline style applied to the app root so the settings take effect live.
    pub fn root_style(&self) -> String {
        let theme = match self.theme {
            ThemeMode::Dark => Theme::dark(),
            ThemeMode::Light => Theme::light(),
        };
        format!(
            "font-size: {}px; {}",
            self.font_size,
            theme.css_variables(self.accent.hex(self.theme))
        )
    }

    /// Inline style applied to the SQL editor's textarea and its
    /// syntax-highlight overlay, which must share identical font metrics to
    /// stay pixel-aligned.
    pub fn editor_style(&self) -> String {
        format!(
            "font-size: {}px; font-family: '{}', var(--font-mono);",
            self.editor_font_size, self.editor_font_family
        )
    }
}

/// Where a theme's token data comes from. `Custom` is the extension point
/// for user-authored themes (a future milestone's custom-theme UX: a theme
/// file dropped in the app's config directory, picked up the same way
/// `SettingsState` already loads `~/.kade/settings.json`, then selectable
/// from Settings > Appearance next to the built-in presets) — intentionally
/// unimplemented for now, so it's stubbed rather than wired to anything.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ThemeSource {
    BuiltinDark,
    BuiltinLight,
    Custom(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AccentColor;

    fn all_token_strings(tokens: &ThemeTokens) -> Vec<&str> {
        vec![
            &tokens.surface.background,
            &tokens.surface.bg,
            &tokens.surface.surface,
            &tokens.surface.border,
            &tokens.surface.backdrop,
            &tokens.surface.user_bubble,
            &tokens.foreground.foreground,
            &tokens.foreground.fg,
            &tokens.foreground.fg_muted,
            &tokens.foreground.fg_faint,
            &tokens.foreground.code_inline,
            &tokens.status.success,
            &tokens.status.success_border,
            &tokens.status.error,
            &tokens.status.error_border,
            &tokens.status.error_text,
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
            &tokens.steel,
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
        assert_eq!(theme.tokens.surface.background, "#101613");
        assert_eq!(theme.tokens.surface.bg, "#15140F");
        assert_eq!(theme.tokens.foreground.foreground, "#dde6df");
        assert_eq!(theme.tokens.foreground.fg, "#EDE8DD");
        assert_eq!(theme.tokens.status.error, "#C9634A");
        assert_eq!(theme.tokens.syntax.keyword, "#E8A33D");
        assert_eq!(theme.tokens.font.mono, "Space Mono");
        assert_eq!(theme.tokens.accent.border, "#4A4432");
        assert_eq!(theme.tokens.steel, "#5B8AA6");
        assert_eq!(theme.tokens.status.error_text, "#D98268");
        assert_eq!(theme.tokens.surface.user_bubble, "#2B2821");
        assert_eq!(theme.tokens.foreground.code_inline, "#F2D9A8");
    }

    #[test]
    fn light_theme_has_the_same_tokens_as_dark() {
        let dark = Theme::dark();
        let light = Theme::light();
        assert_eq!(
            all_token_strings(&dark.tokens).len(),
            all_token_strings(&light.tokens).len()
        );
        assert_ne!(dark.name, light.name);
    }

    #[test]
    fn light_theme_has_no_empty_tokens() {
        let theme = Theme::light();
        assert_eq!(theme.name, "Light");
        for value in all_token_strings(&theme.tokens) {
            assert!(!value.is_empty());
            assert!(!value.contains("TODO"));
        }
    }

    #[test]
    fn light_theme_meets_text_and_boundary_contrast_targets() {
        let theme = Theme::light();
        let background = theme.tokens.surface.bg.as_str();
        let text_tokens = [
            theme.tokens.foreground.foreground.as_str(),
            theme.tokens.foreground.fg.as_str(),
            theme.tokens.foreground.fg_muted.as_str(),
            theme.tokens.foreground.fg_faint.as_str(),
            theme.tokens.status.success.as_str(),
            theme.tokens.status.error.as_str(),
            theme.tokens.status.error_text.as_str(),
            theme.tokens.foreground.code_inline.as_str(),
            theme.tokens.syntax.keyword.as_str(),
            theme.tokens.syntax.identifier.as_str(),
            theme.tokens.syntax.string.as_str(),
            theme.tokens.syntax.number.as_str(),
            theme.tokens.syntax.operator.as_str(),
            theme.tokens.syntax.comment.as_str(),
        ];
        for color in text_tokens
            .into_iter()
            .chain(AccentColor::ALL.map(|accent| accent.hex(ThemeMode::Light)))
        {
            assert!(
                contrast_ratio(color, background) >= 4.5,
                "{color} does not meet 4.5:1 contrast on {background}"
            );
        }

        let boundary_tokens = [
            theme.tokens.surface.border.as_str(),
            theme.tokens.status.success_border.as_str(),
            theme.tokens.status.error_border.as_str(),
            theme.tokens.accent.border.as_str(),
        ];
        for color in boundary_tokens {
            assert!(
                contrast_ratio(color, background) >= 3.0,
                "{color} does not meet 3:1 contrast on {background}"
            );
        }
    }

    fn contrast_ratio(foreground: &str, background: &str) -> f64 {
        fn luminance(color: &str) -> f64 {
            let channel = |index| {
                let hex = &color[index..index + 2];
                let value = match u8::from_str_radix(hex, 16) {
                    Ok(value) => f64::from(value) / 255.0,
                    Err(error) => panic!("invalid hex color {color}: {error}"),
                };
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126_f64.mul_add(
                channel(1),
                0.7152_f64.mul_add(channel(3), 0.0722 * channel(5)),
            )
        }

        let (lighter, darker) = {
            let first = luminance(foreground);
            let second = luminance(background);
            if first > second {
                (first, second)
            } else {
                (second, first)
            }
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn theme_source_custom_stub_holds_a_path() {
        let source = ThemeSource::Custom(PathBuf::from("/tmp/my-theme.json"));
        let ThemeSource::Custom(path) = source else {
            panic!("expected a Custom variant");
        };
        assert_eq!(path, PathBuf::from("/tmp/my-theme.json"));
    }

    #[test]
    fn set_accent_updates_accent_and_root_style() {
        let mut settings = SettingsState::default();
        settings.set_accent(AccentColor::Rust);
        assert_eq!(settings.accent, AccentColor::Rust);
        assert!(settings.root_style().contains("#C9634A"));
        assert!(settings.root_style().contains("14px"));
    }

    #[test]
    fn editor_style_includes_font_size_and_family() {
        let mut settings = SettingsState::default();
        settings.set_editor_font_size_from_input("18");
        settings.set_editor_font_family("Fira Code");
        let style = settings.editor_style();
        assert!(style.contains("18px"));
        assert!(style.contains("Fira Code"));
    }

    #[test]
    fn theme_state_updates_the_root_accent_variant() {
        let mut settings = SettingsState::default();
        settings.set_accent(AccentColor::Amber);
        settings.set_theme(ThemeMode::Light);

        assert_eq!(settings.theme, ThemeMode::Light);
        assert!(settings.root_style().contains("#A85D00"));
        assert!(settings.root_style().contains("--color-bg: #FAF7F0"));
        assert!(settings.root_style().contains("--color-steel: #43677B"));
    }
}
