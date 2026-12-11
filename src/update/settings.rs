//! The settings screens: theme, accent, language and plugins.

use crate::effect::Effect;
use crate::{App, Screen, i18n, plugins, settings_view, themes};

impl App {
    pub(super) fn open_settings(&mut self, tab: settings_view::Tab) {
        if tab == settings_view::Tab::Audio {
            // Headphones may have been plugged in since the screen was last open.
            self.sound.devices = self.online.audio_devices();
        }
        self.go_to(Screen::Settings(tab));
    }

    pub(super) fn pick_theme(&mut self, name: String) {
        self.looks.appearance.theme = name;
        self.looks.appearance.save();
        self.apply_appearance();
    }

    pub(super) fn pick_accent(&mut self, accent: themes::Accent) {
        self.looks.appearance.accent = accent;
        self.looks.appearance.save();
        self.apply_appearance();
    }

    /// Speaks `language`, or the system's: the words on screen and the lyrics' translation.
    pub(super) fn pick_language(&mut self, language: Option<String>) -> Effect {
        i18n::apply(language.as_deref());
        self.looks.appearance.language = language;
        self.looks.appearance.save();
        self.romanize_lyrics();
        self.retranslate()
    }

    /// Turns `plugin` on or off; the lyrics follow the romanization and translation plugins.
    pub(super) fn set_plugin(&mut self, plugin: plugins::Plugin, on: bool) -> Effect {
        self.plugins.set(plugin, on);
        self.plugins.save();
        self.romanize_lyrics();
        self.retranslate()
    }

    /// Reads the custom themes again, after the user changed their files.
    pub(super) fn reload_themes(&mut self) {
        (self.looks.themes, self.looks.theme_errors) = themes::load_all();
        self.apply_appearance();
    }
}
