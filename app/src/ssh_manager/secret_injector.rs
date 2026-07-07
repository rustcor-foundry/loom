//! Automatic SSH password/passphrase injection. The injector watches terminal PTY output,
//! waits for a strict line-ending password prompt, and writes the saved secret once.

use std::sync::Arc;
use std::time::Duration;

use async_broadcast::InactiveReceiver;
use warpui::r#async::FutureExt;
use warpui::{ViewContext, WeakViewHandle};
use zeroize::Zeroizing;

use crate::ssh_manager::password_prompt::bytes_look_like_password_prompt;
use crate::terminal::TerminalView;

const INJECT_TIMEOUT: Duration = Duration::from_secs(15);
const SLIDING_WINDOW_BYTES: usize = 8 * 1024;
const BUFFER_HARD_LIMIT: usize = 16 * 1024;

pub fn spawn_password_injector<O>(
    pty_reads_rx: Option<InactiveReceiver<Arc<Vec<u8>>>>,
    terminal_view: WeakViewHandle<TerminalView>,
    secret: Zeroizing<String>,
    ctx: &mut ViewContext<O>,
) where
    O: warpui::View + 'static,
{
    let Some(rx) = pty_reads_rx else {
        log::debug!("ssh secret injector: no pty_reads_rx (non-local session) - skip");
        return;
    };
    if secret.is_empty() {
        log::debug!("ssh secret injector: empty secret - skip");
        return;
    }

    let Some(view_handle) = terminal_view.upgrade(ctx) else {
        log::debug!("ssh secret injector: terminal view dropped before spawn");
        return;
    };

    let owned_secret = secret.clone();
    let future = async move {
        match watch_for_prompt(rx).with_timeout(INJECT_TIMEOUT).await {
            Ok(true) => Some(owned_secret),
            Ok(false) | Err(_) => None,
        }
    };

    view_handle.update(ctx, |view, ctx| {
        view.set_ssh_secret_auto_injection_in_flight(true);
        ctx.spawn(future, move |view, secret_opt, ctx| {
            let Some(secret) = secret_opt else {
                log::debug!("ssh secret injector: no prompt seen within timeout");
                view.set_ssh_secret_auto_injection_in_flight(false);
                return;
            };

            let mut bytes = secret.as_bytes().to_vec();
            bytes.push(b'\n');
            view.write_to_pty(bytes, ctx);
            view.note_ssh_secret_auto_injected(ctx);
            view.set_ssh_secret_auto_injection_in_flight(false);
        });
    });
}

async fn watch_for_prompt(rx: InactiveReceiver<Arc<Vec<u8>>>) -> bool {
    let mut active = rx.activate_cloned();
    let mut buf: Vec<u8> = Vec::with_capacity(SLIDING_WINDOW_BYTES);
    while let Ok(chunk) = active.recv().await {
        buf.extend_from_slice(&chunk);
        if buf.len() > BUFFER_HARD_LIMIT {
            let drop_n = buf.len() - SLIDING_WINDOW_BYTES;
            buf.drain(..drop_n);
        }
        if bytes_look_like_password_prompt(&buf) {
            return true;
        }
    }
    false
}
