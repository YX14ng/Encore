//! Signing in and out of YouTube Music: from the sign-in window, a browser's cookies or a
//! cookies.txt file, and the saved session restored at start.

use crate::effect::Effect;

use crate::account::{self, Event};
use crate::library::{self, Account};
use crate::sidebar::NavItem;
use crate::{App, Message, session, sign_in_window};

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
                return Effect::perform(library::sign_in_with_browser(client, browser), |result| {
                    Message::Account(Event::SignedIn(result))
                });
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
                return Effect::perform(library::sign_in_with_cookie(client, cookie), |result| {
                    Message::Account(Event::SignedIn(result))
                });
            }
            Event::CookiePathChanged(path) => self.cookie_path = path,
            Event::ImportCookies => {
                let Some(client) = self.online.client() else {
                    return Effect::none();
                };
                self.account = Account::SigningIn;
                self.signing_in_from_window(false);
                let cookies = account::read_from_file(&self.cookie_path);
                return Effect::perform(library::sign_in(client, cookies), |result| {
                    Message::Account(Event::SignedIn(result))
                });
            }
            Event::SignedIn(result) => {
                if result.is_err() {
                    return self.library_loaded(result);
                }
                let from_window = self.signed_in_from_window();
                self.session_log.signed_in(session::now(), from_window);
                self.session_log.save();
                self.session_expired = false;
                let renew = self.start_renewal();
                return Effect::batch([self.library_loaded(result), renew]);
            }
            Event::Restored(Ok(data)) => {
                self.session_log.working(session::now());
                self.session_log.save();
                self.session_expired = false;
                let renew = self.start_renewal();
                return Effect::batch([self.library_loaded(Ok(data)), renew]);
            }
            Event::Restored(Err(library::RestoreError::Expired)) => {
                return self.session_rejected();
            }
            Event::SilentSignIn(run, result) => return self.silent_sign_in_done(run, result),
            Event::Restored(Err(library::RestoreError::NoSession)) => {
                self.account = Account::SignedOut;
                library::clear_cache();
            }
            Event::Restored(Err(library::RestoreError::Failed(_))) => {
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
