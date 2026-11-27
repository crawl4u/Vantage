//! The menu style option: the Bedrock look, the Java look or the Vantage look for the title, pause and Options
//! screens. The same menus and settings back all of them; only how they are drawn changes.

use super::{SettingId, SettingsOptions, definitions::SettingChoice};

/// How the menus are drawn.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MenuStyle {
    /// Bedrock's Ore UI look.
    Bedrock,
    /// The Java Edition look, built from the player's own Java Edition files.
    Java,
    /// Vantage's own title screen over the Java screens: the look and layout of the mod menu.
    #[default]
    Vantage,
}

impl MenuStyle {
    /// Every style in the order the option shows them; each index is the saved value.
    pub const ALL: [Self; 3] = [Self::Bedrock, Self::Java, Self::Vantage];

    /// The saved value of this style.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::Bedrock => 0,
            Self::Java => 1,
            Self::Vantage => 2,
        }
    }

    /// Whether the screens behind the title are the Java ones: the Java style and the Vantage style, which
    /// restyles only the title, share them.
    #[must_use]
    pub const fn java_screens(self) -> bool {
        matches!(self, Self::Java | Self::Vantage)
    }

    /// The next style in turn, for the toggle buttons: Bedrock, Java, Vantage and round again.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Bedrock => Self::Java,
            Self::Java => Self::Vantage,
            Self::Vantage => Self::Bedrock,
        }
    }

    /// The style's name as the menus show it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bedrock => "Bedrock",
            Self::Java => "Java",
            Self::Vantage => "Vantage",
        }
    }
}

/// The option's choices, one per [`MenuStyle`] in saved-value order.
pub const CHOICES: &[SettingChoice] = &[
    SettingChoice {
        name: "menu_style_bedrock",
        label: MenuStyle::Bedrock.label(),
    },
    SettingChoice {
        name: "menu_style_java",
        label: MenuStyle::Java.label(),
    },
    SettingChoice {
        name: "menu_style_vantage",
        label: MenuStyle::Vantage.label(),
    },
];

/// The saved value of the default style.
pub const DEFAULT: i32 = MenuStyle::Vantage.value();

/// The Java menus' GUI scale choices as Java offers them: Auto, then a fixed number of physical
/// pixels per Java pixel. A fixed number stays the same windowed and fullscreen and only drops when
/// it does not fit the window; Auto is the largest that fits. The saved value is the number, with
/// zero for Auto.
pub const JAVA_GUI_SCALE_CHOICES: &[SettingChoice] = &[
    SettingChoice {
        name: "java_gui_scale_auto",
        label: "Auto",
    },
    SettingChoice {
        name: "java_gui_scale_1",
        label: "1",
    },
    SettingChoice {
        name: "java_gui_scale_2",
        label: "2",
    },
    SettingChoice {
        name: "java_gui_scale_3",
        label: "3",
    },
    SettingChoice {
        name: "java_gui_scale_4",
        label: "4",
    },
    SettingChoice {
        name: "java_gui_scale_5",
        label: "5",
    },
    SettingChoice {
        name: "java_gui_scale_6",
        label: "6",
    },
    SettingChoice {
        name: "java_gui_scale_7",
        label: "7",
    },
    SettingChoice {
        name: "java_gui_scale_8",
        label: "8",
    },
];

impl SettingsOptions {
    /// The selected menu style; an unknown saved value keeps the default.
    #[must_use]
    pub fn menu_style(&self) -> MenuStyle {
        usize::try_from(self.value(SettingId::MenuStyle))
            .ok()
            .and_then(|index| MenuStyle::ALL.get(index).copied())
            .unwrap_or_default()
    }

    /// The Java menus' fixed GUI scale, or none for Auto.
    #[must_use]
    pub fn java_gui_scale(&self) -> Option<u8> {
        match u8::try_from(self.value(SettingId::JavaGuiScale)) {
            Ok(0) | Err(_) => None,
            Ok(scale) => Some(scale),
        }
    }

    /// The menu action's setting index and value that switch to the other style.
    #[must_use]
    pub fn menu_style_switch(&self) -> (u16, i32) {
        (
            u16::try_from(SettingId::MenuStyle.index()).unwrap_or(u16::MAX),
            self.menu_style().other().value(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const _: () = assert!(CHOICES.len() == MenuStyle::ALL.len());

    #[test]
    fn every_style_has_one_choice_at_its_saved_value() {
        for style in MenuStyle::ALL {
            assert_eq!(MenuStyle::ALL[style.value() as usize], style);
            assert_eq!(CHOICES[style.value() as usize].label, style.label());
            assert_ne!(style.other(), style);
            assert_eq!(style.other().other().other(), style, "the styles take turns in a ring of three");
        }
    }

    #[test]
    fn menus_start_in_the_vantage_style_and_the_choice_survives_a_save() {
        let mut options = SettingsOptions::default();
        assert_eq!(options.menu_style(), MenuStyle::Vantage);
        let (index, value) = options.menu_style_switch();
        assert_eq!(usize::from(index), SettingId::MenuStyle.index());
        assert!(options.set(usize::from(index), value));
        let restored = SettingsOptions::decode(&serde_json::to_vec(&options).unwrap()).unwrap();
        assert_eq!(restored.menu_style(), MenuStyle::Bedrock);
        assert_eq!(restored.menu_style_switch().1, MenuStyle::Java.value());
    }

    #[test]
    fn the_java_gui_scale_is_auto_until_a_number_is_chosen_and_the_choice_survives_a_save() {
        let mut options = SettingsOptions::default();
        assert_eq!(options.java_gui_scale(), None);
        assert!(options.set(SettingId::JavaGuiScale.index(), 3));
        assert_eq!(options.java_gui_scale(), Some(3));
        let restored = SettingsOptions::decode(&serde_json::to_vec(&options).unwrap()).unwrap();
        assert_eq!(restored.java_gui_scale(), Some(3));
        assert!(options.set(SettingId::JavaGuiScale.index(), 99));
        assert_eq!(
            options.java_gui_scale(),
            Some(JAVA_GUI_SCALE_CHOICES.len() as u8 - 1)
        );
    }

    #[test]
    fn a_value_past_the_last_style_is_kept_within_the_choices() {
        let mut options = SettingsOptions::default();
        options.set(SettingId::MenuStyle.index(), 7);
        assert_eq!(options.menu_style(), MenuStyle::Vantage, "the last style");
    }
}
