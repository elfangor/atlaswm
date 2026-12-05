//! `wp_security_context_v1` (SEC-11). A sandbox (Flatpak) creates a
//! listening socket for its app through this protocol, and every client that
//! connects there is tagged with the context. The privileged globals
//! (screencopy, data-control, layer-shell, session-lock, the security-context
//! manager itself) are hidden from tagged clients, and their
//! keyboard-shortcut inhibitors are never activated.

use std::os::unix::net::UnixStream;
use std::sync::Arc;

use smithay::reexports::calloop::{
    self, EventSource, Poll, PostAction, Readiness, Token, TokenFactory,
};
use smithay::reexports::wayland_server::Client;
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
};

use crate::state::{AtlasState, ClientState};

/// Whether a client connected through a security context (a sandboxed app).
/// XWayland carries no `ClientState` and is never sandboxed.
pub fn is_sandboxed(client: &Client) -> bool {
    client.get_data::<ClientState>().is_some_and(|c| c.security_context.is_some())
}

/// Whether a client may see the privileged globals: every client that is
/// not sandboxed. Passed as the filter of those globals.
pub fn may_use_privileged(client: &Client) -> bool {
    !is_sandboxed(client)
}

impl SecurityContextHandler for AtlasState {
    fn context_created(&mut self, source: SecurityContextListenerSource, context: SecurityContext) {
        tracing::info!(
            engine = ?context.sandbox_engine,
            app = ?context.app_id,
            "security context created"
        );
        let inserted =
            self.loop_handle.insert_source(DropOnError(source), move |stream, _, state| {
                let client_state =
                    ClientState { security_context: Some(context.clone()), ..Default::default() };
                if let Err(err) = state.display_handle.insert_client(stream, Arc::new(client_state))
                {
                    tracing::warn!("failed to accept a sandboxed client: {err}");
                }
            });
        if let Err(err) = inserted {
            tracing::warn!("cannot listen on the security context's socket: {err}");
        }
    }
}

/// Smithay's listener source returns `accept()` errors to calloop, and that
/// ends the event loop (as the Wayland socket's did, SEC-10). This wrapper
/// logs the error and drops the listener instead: the sandboxed app keeps
/// its open connections but can't open new ones.
struct DropOnError(SecurityContextListenerSource);

impl EventSource for DropOnError {
    type Event = UnixStream;
    type Metadata = ();
    type Ret = ();
    type Error = std::io::Error;

    fn process_events<F>(
        &mut self,
        readiness: Readiness,
        token: Token,
        callback: F,
    ) -> std::io::Result<PostAction>
    where
        F: FnMut(UnixStream, &mut ()),
    {
        self.0.process_events(readiness, token, callback).or_else(|err| {
            tracing::warn!("security context listener failed, closing it: {err}");
            Ok(PostAction::Remove)
        })
    }

    fn register(&mut self, poll: &mut Poll, factory: &mut TokenFactory) -> calloop::Result<()> {
        self.0.register(poll, factory)
    }

    fn reregister(&mut self, poll: &mut Poll, factory: &mut TokenFactory) -> calloop::Result<()> {
        self.0.reregister(poll, factory)
    }

    fn unregister(&mut self, poll: &mut Poll) -> calloop::Result<()> {
        self.0.unregister(poll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay::reexports::wayland_server::Display;

    #[test]
    fn only_clients_of_a_security_context_are_sandboxed() {
        let display: Display<AtlasState> = Display::new().expect("display");
        let mut dh = display.handle();
        let (_peer, ours) = UnixStream::pair().expect("socket pair");
        let plain = dh.insert_client(ours, Arc::new(ClientState::default())).expect("client");
        assert!(!is_sandboxed(&plain));

        let context = SecurityContext {
            sandbox_engine: Some("org.flatpak".into()),
            app_id: Some("org.example.App".into()),
            instance_id: Some("1".into()),
            creator_client_id: plain.id(),
        };
        let (_peer2, ours2) = UnixStream::pair().expect("socket pair");
        let state = ClientState { security_context: Some(context), ..Default::default() };
        let sandboxed = dh.insert_client(ours2, Arc::new(state)).expect("client");
        assert!(is_sandboxed(&sandboxed));
    }
}
