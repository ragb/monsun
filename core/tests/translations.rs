//! The translations are found when the app runs, under the name they're embedded with. On its own
//! here, since the language is chosen once for the whole program.

use monsun_core::i18n::{self, Language};

#[test]
fn texts_come_in_the_chosen_language() {
    i18n::start(Some("pt-PT"));
    assert_eq!(i18n::language(), Language::PortuguesePortugal);
    assert_eq!(i18n::text("Signing in…"), "A iniciar sessão…");
    assert!(Language::PortuguesePortugal.catalog().is_some());
}
