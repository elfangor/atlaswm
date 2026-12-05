//! xdg-activation (FUNC-04): hand-off vs attention.
//!
//! An activation request is honoured — the window is brought to the user,
//! across planes and monitors — only when it is a **hand-off from the user's
//! own input**: the token was created by the client that had keyboard focus,
//! from an input serial no older than that focus, and is used within
//! [`HANDOFF_MAX_AGE`]. That covers clicking a link in Discord (Firefox
//! comes forward) or a notification action. This is the niri/sway/KWin policy,
//! not focus stealing. Anything else — a stale token, a background app, a
//! token without a serial — only marks the window **urgent** (border colour,
//! IPC event, `focus-urgent`).

use std::time::Duration;

use smithay::{
    reexports::wayland_server::{protocol::wl_surface::WlSurface, Resource},
    wayland::{
        seat::WaylandFocus,
        xdg_activation::{
            XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
        },
    },
};

use crate::AtlasState;

/// A hand-off token is only good for this long after the click that made it.
const HANDOFF_MAX_AGE: Duration = Duration::from_secs(10);

/// Whether a token was minted by the focused client from its current input,
/// decided at creation (the focus may move before the request arrives) and
/// stored in the token's user data.
struct FromFocusedInput(bool);

/// How long a never-redeemed token is kept. Launchers and browsers mint
/// tokens freely, and smithay keeps each one until it's used. Well past
/// [`HANDOFF_MAX_AGE`], because smithay ignores requests carrying an unknown
/// token, so a pruned token can't even mark its window urgent.
const TOKEN_TTL: Duration = Duration::from_secs(10 * 60);

/// The hand-off rule: from the focused client's input, and recent enough.
fn handoff_allowed(age: Duration, from_focused_input: bool) -> bool {
    from_focused_input && age < HANDOFF_MAX_AGE
}

/// Whether an unused token of this age is still kept.
fn token_kept(age: Duration) -> bool {
    age < TOKEN_TTL
}

impl AtlasState {
    /// Drop tokens nobody redeemed within [`TOKEN_TTL`] (called from the 1 Hz tick).
    pub fn prune_activation_tokens(&mut self) {
        self.xdg_activation_state.retain_tokens(|_, data| token_kept(data.timestamp.elapsed()));
    }

    /// Was this token created by the keyboard-focused client, from an input
    /// serial no older than its current keyboard focus?
    fn token_from_focused_input(&self, data: &XdgActivationTokenData) -> bool {
        let Some((serial, _)) = &data.serial else {
            return false;
        };
        let Some(keyboard) = self.seat.get_keyboard() else {
            return false;
        };
        let fresh = keyboard.last_enter().is_some_and(|enter| serial.is_no_older_than(&enter));
        let focused_client = keyboard
            .current_focus()
            .and_then(|f| f.wl_surface().and_then(|s| s.client()))
            .map(|c| c.id());
        fresh && focused_client.is_some() && focused_client == data.client_id
    }
}

impl XdgActivationHandler for AtlasState {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let from_focus = self.token_from_focused_input(&data);
        data.user_data.insert_if_missing(|| FromFocusedInput(from_focus));
        // Keep the token (pruned after TOKEN_TTL if never used): even one
        // too old to hand off still marks its window urgent.
        true
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        token_data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        self.xdg_activation_state.remove_token(&token);
        let Some(id) = self.id_for_surface(&surface) else {
            tracing::debug!(?surface, "activation for an unmapped surface; ignored");
            return;
        };
        let from_focus = token_data.user_data.get::<FromFocusedInput>().is_some_and(|f| f.0);
        if handoff_allowed(token_data.timestamp.elapsed(), from_focus) {
            if self.trace.is_enabled() {
                self.trace.log(&format!("activation hand-off -> {}", id.raw()));
            }
            self.activate_window(id);
        } else {
            self.mark_urgent(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fresh_tokens_from_focused_input_hand_off() {
        assert!(handoff_allowed(Duration::from_millis(300), true));
        assert!(!handoff_allowed(Duration::from_millis(300), false)); // background app
        assert!(!handoff_allowed(Duration::from_secs(11), true)); // stale click
    }

    #[test]
    fn unused_tokens_are_kept_for_urgency_then_dropped() {
        // Too old to hand off, still able to mark its window urgent.
        assert!(token_kept(HANDOFF_MAX_AGE * 6));
        // Never redeemed: pruned instead of piling up all session.
        assert!(!token_kept(Duration::from_secs(60 * 60)));
    }
}
