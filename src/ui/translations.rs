//! wxWidgets' side of the translations, which monsun-core holds.

use std::borrow::Cow;

use wxdragon::translations::{Translations, TranslationsLoader};

use crate::i18n;

/// Gives wxWidgets, which has texts of its own, the same translations.
/// On the UI thread, before the first window.
pub fn tell_wx() {
    let Some(catalog) = i18n::language().catalog() else {
        // Without a catalog it's in English, whatever the system's language.
        return;
    };
    struct Loader(&'static [u8], String);
    impl TranslationsLoader for Loader {
        fn load_catalog(&self, domain: &str, _language: &str) -> Option<Cow<'_, [u8]>> {
            (domain == i18n::DOMAIN).then_some(Cow::Borrowed(self.0))
        }
        fn available_translations(&self, domain: &str) -> Vec<String> {
            if domain == i18n::DOMAIN {
                vec![self.1.clone()]
            } else {
                Vec::new()
            }
        }
    }
    let name = i18n::language().id().replace('-', "_");
    let translations = Translations::new();
    translations.set_language_str(&name);
    translations.set_loader(Loader(catalog, name));
    if !translations.add_catalog(i18n::DOMAIN) {
        tracing::warn!("wxWidgets did not take the translations");
    }
    Translations::set_global(translations);
}
