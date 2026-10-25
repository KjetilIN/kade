//! The theme and accent color.

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Accent color presets offered on the General page.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AccentColor {
    #[default]
    Amber,
    Steel,
    Green,
    Rust,
}

impl AccentColor {
    pub const ALL: [Self; 4] = [Self::Amber, Self::Steel, Self::Green, Self::Rust];

    const fn palette(self) -> AccentPalette {
        match self {
            Self::Amber => AccentPalette {
                dark: "#E8A33D",
                light: "#A85D00",
            },
            Self::Steel => AccentPalette {
                dark: "#5B8AA6",
                light: "#43677B",
            },
            Self::Green => AccentPalette {
                dark: "#7FA876",
                light: "#4D7045",
            },
            Self::Rust => AccentPalette {
                dark: "#C9634A",
                light: "#92351F",
            },
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Amber => "Amber",
            Self::Steel => "Steel",
            Self::Green => "Green",
            Self::Rust => "Rust",
        }
    }

    pub const fn hex(self, theme: ThemeMode) -> &'static str {
        let palette = self.palette();
        match theme {
            ThemeMode::Dark => palette.dark,
            ThemeMode::Light => palette.light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AccentPalette {
    dark: &'static str,
    light: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_palettes_keep_dark_values_and_use_distinct_light_values() {
        assert_eq!(AccentColor::Amber.hex(ThemeMode::Dark), "#E8A33D");
        assert_eq!(AccentColor::Steel.hex(ThemeMode::Dark), "#5B8AA6");
        assert_eq!(AccentColor::Green.hex(ThemeMode::Dark), "#7FA876");
        assert_eq!(AccentColor::Rust.hex(ThemeMode::Dark), "#C9634A");
        assert_eq!(AccentColor::Amber.hex(ThemeMode::Light), "#A85D00");
        assert_eq!(AccentColor::Steel.hex(ThemeMode::Light), "#43677B");
        assert_eq!(AccentColor::Green.hex(ThemeMode::Light), "#4D7045");
        assert_eq!(AccentColor::Rust.hex(ThemeMode::Light), "#92351F");
    }

    #[test]
    fn every_accent_has_a_label() {
        let labels: Vec<_> = AccentColor::ALL
            .iter()
            .map(|accent| accent.label())
            .collect();
        assert_eq!(labels, ["Amber", "Steel", "Green", "Rust"]);
    }
}
