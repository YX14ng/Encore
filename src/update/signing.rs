//! Signing in and out of YouTube Music: from the sign-in window, a browser's cookies or a
//! cookies.txt file, and the saved session restored at start.

use crate::effect::Effect;

use crate::account::{self, Event};
use crate::library::{self, Account};
use crate::sidebar::NavItem;
use crate::{App, Message, sign_in_window};

impl App {
    pub(super) fn account_event(&mut self, event: Event) -> Effect {
        match event {
            Event::Open => return self.select(NavItem::Account),
            Event::SignInWith(browser) => {
                let Some(client) = self.online.client() else {
                    return Effect::none();
                };
                self.account = Account::SigningIn;
                self.signing_in_from_window(false);
                let session = self.sign_outs;
                return Effect::perform(
                    library::sign_in_with_browser(client, browser),
                    move |result| Message::Account(Event::SignedIn(session, result)),
                );
            }
            Event::OpenWindow => {
                self.account = Account::Waiting;
                return Effect::perform(sign_in_window::sign_in(), |result| {
                    Message::Account(Event::WindowClosed(result))
                });
            }
            Event::WindowClosed(Err(error)) => self.account = Account::Failed(error),
            Event::WindowClosed(Ok(cookie)) => {
                let Some(client) = self.online.client() else {
                    return Effect::none();
                };
                crate::notes::session("signed in with the window");
                // Loading the library takes a few seconds; say so as soon as the window is gone.
                self.account = Account::SigningIn;
                self.signing_in_from_window(true);
                let session = self.sign_outs;
                return Effect::perform(
                    library::sign_in_with_cookie(client, cookie),
                    move |result| Message::Account(Event::SignedIn(session, result)),
                );
            }
            Event::CookiePathChanged(path) => self.cookie_path = path,
            Event::PickCookies => return pick_cookies(),
            Event::CookiesPicked(None) => {}
            Event::CookiesPicked(Some(path)) => {
                self.cookie_path = path;
                return self.account_event(Event::ImportCookies);
            }
            Event::ImportCookies => {
                let Some(client) = self.online.client() else {
                    return Effect::none();
                };
                self.account = Account::SigningIn;
                self.signing_in_from_window(false);
                let cookies = account::read_from_file(&self.cookie_path);
                let session = self.sign_outs;
                return Effect::perform(library::sign_in(client, cookies), move |result| {
                    Message::Account(Event::SignedIn(session, result))
                });
            }
            // Signed out while it loaded: its library must not sign the user back in.
            Event::SignedIn(session, _) | Event::Restored(session, _)
                if session != self.sign_outs =>
            {
                crate::notes::session("a library loaded after signing out was dropped");
                // A sign-in saves its session before it loads the library, which may have
                // been after the sign-out removed the one before: it goes again. Not when
                // the user is signing in anew, whose session it would take.
                if matches!(self.account, Account::SignedOut)
                    && let Some(client) = self.online.client()
                {
                    return Effect::perform(library::sign_out(client), |()| {
                        Message::Account(Event::SignedOut)
                    });
                }
            }
            Event::SignedIn(_, result) => {
                if result.is_err() {
                    return self.library_loaded(result);
                }
                let from_window = self.signed_in_from_window();
                self.session_log
                    .signed_in(crate::unix_time::seconds(), from_window);
                self.session_log.save();
                self.session_expired = false;
                let renew = self.start_renewal();
                return Effect::batch([self.library_loaded(result), renew]);
            }
            Event::Restored(_, Ok(data)) => {
                self.session_log.working(crate::unix_time::seconds());
                self.session_log.save();
                self.session_expired = false;
                let renew = self.start_renewal();
                return Effect::batch([self.library_loaded(Ok(data)), renew]);
            }
            Event::Restored(_, Err(library::RestoreError::Expired)) => {
                return self.session_rejected();
            }
            Event::SilentSignIn(run, result) => return self.silent_sign_in_done(run, result),
            Event::Restored(_, Err(library::RestoreError::NoSession)) => {
                self.account = Account::SignedOut;
                library::clear_cache();
            }
            Event::Restored(_, Err(library::RestoreError::Failed(_))) => {
                // Probably offline: keep showing the saved library if there is one.
                if !matches!(self.account, Account::SignedIn(_)) {
                    self.account = Account::SignedOut;
                }
                // The session still needs renewing once the network is back; renewing tries
                // again by itself while it is not.
                return self.start_renewal();
            }
            Event::SignOut => {
                self.stop_renewal();
                crate::notes::session("signed out");
                crate::sign_in_window::forget_profile();
                self.session_log.signed_out();
                self.session_log.save();
                self.session_expired = false;
                self.account = Account::SignedOut;
                self.sign_outs += 1;
                library::clear_cache();
                if let Some(client) = self.online.client() {
                    return Effect::perform(library::sign_out(client), |()| {
                        Message::Account(Event::SignedOut)
                    });
                }
            }
            Event::SignedOut => {}
        }
        Effect::none()
    }
}

/// Asks for the cookies.txt to sign in with.
fn pick_cookies() -> Effect {
    let title = rust_i18n::t!("library.choose_cookies").into_owned();
    Effect::perform(
        async move {
            rfd::AsyncFileDialog::new()
                .set_title(title)
                .add_filter("cookies.txt", &["txt"])
                .pick_file()
                .await
                .map(|file| file.path().to_string_lossy().into_owned())
        },
        |path| Message::Account(Event::CookiesPicked(path)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryData;

    #[test]
    fn a_picked_cookies_file_is_used_and_a_closed_picker_changes_nothing() {
        let mut app = App::new();
        app.cookie_path = "typed.txt".to_string();
        let _ = app.account_event(Event::CookiesPicked(None));
        assert_eq!(app.cookie_path, "typed.txt");
        let picked = "/run/user/1000/doc/1a2b/cookies.txt".to_string();
        let _ = app.account_event(Event::CookiesPicked(Some(picked.clone())));
        assert_eq!(app.cookie_path, picked);
    }

    #[test]
    fn a_library_that_loads_after_signing_out_does_not_sign_back_in() {
        let mut app = App::starting();
        let before = app.sign_outs;
        let _ = app.update(Message::Account(Event::SignOut));

        // The saved session was still being checked, and a sign-in loading, when they left.
        let restored = Event::Restored(before, Ok(LibraryData::default()));
        let _ = app.update(Message::Account(restored));
        assert!(matches!(app.account, Account::SignedOut));
        let signed_in = Event::SignedIn(before, Ok(LibraryData::default()));
        let _ = app.update(Message::Account(signed_in));
        assert!(matches!(app.account, Account::SignedOut));
        let failed = Event::SignedIn(before, Err("no connection".to_string()));
        let _ = app.update(Message::Account(failed));
        assert!(matches!(app.account, Account::SignedOut), "nor its error");

        // Signing in again after that works.
        let again = Event::SignedIn(app.sign_outs, Ok(LibraryData::default()));
        let _ = app.update(Message::Account(again));
        assert!(matches!(app.account, Account::SignedIn(_)));
    }

    #[test]
    fn the_session_a_late_sign_in_saved_is_removed_unless_a_new_one_is_in_use() {
        let mut app = App::starting();
        let before = app.sign_outs;
        let _ = app.update(Message::Account(Event::SignOut));
        let late = || Event::SignedIn(before, Ok(LibraryData::default()));

        // Signed out: the sign-in that ended late may have saved its session after the
        // sign-out removed the one before.
        assert_eq!(app.account_event(late()).units(), 1, "it is removed again");

        // Signed in anew: that session is the one in use, and stays.
        let again = Event::SignedIn(app.sign_outs, Ok(LibraryData::default()));
        let _ = app.update(Message::Account(again));
        assert_eq!(app.account_event(late()).units(), 0);
        assert!(matches!(app.account, Account::SignedIn(_)));
    }
}
