//! Prompts before filling a saved root password for `su root` inside an SSH session.

use std::sync::Arc;
use std::time::Duration;

use async_broadcast::InactiveReceiver;
use async_stream::stream;
use lazy_static::lazy_static;
use regex::bytes::Regex;
use warpui::r#async::FutureExt;
use warpui::{ViewContext, WeakViewHandle};
use zeroize::Zeroizing;

use crate::ssh_manager::shell_prompt::bytes_look_like_shell_prompt;
use crate::terminal::TerminalView;

const SLIDING_WINDOW_BYTES: usize = 8 * 1024;
const BUFFER_HARD_LIMIT: usize = 16 * 1024;
const SHELL_READY_TIMEOUT: Duration = Duration::from_secs(30);

lazy_static! {
    static ref PASSWORD_PROMPT_REGEX: Regex =
        Regex::new(r"(?im)(?:(?:password|passphrase|密码)[^\n]*(?::|：)\s*$|输入密码\s*$)")
            .expect("su password prompt regex must compile");
    static ref SU_ROOT_CMD_REGEX: Regex =
        Regex::new(r"(?m)\bsu(?:\s+(?:-l?|--login|-))*(?:\s+root)?\s*$")
            .expect("su root command regex must compile");
}

pub fn spawn_su_password_injector<O>(
    pty_reads_rx: Option<InactiveReceiver<Arc<Vec<u8>>>>,
    terminal_view: WeakViewHandle<TerminalView>,
    root_password: Zeroizing<String>,
    ctx: &mut ViewContext<O>,
) where
    O: warpui::View + 'static,
{
    let Some(rx) = pty_reads_rx else {
        log::debug!("ssh su password injector: no pty_reads_rx - skip");
        return;
    };
    if root_password.is_empty() {
        log::debug!("ssh su password injector: empty root password - skip");
        return;
    }

    let Some(view_handle) = terminal_view.upgrade(ctx) else {
        log::debug!("ssh su password injector: terminal view dropped before spawn");
        return;
    };

    let prompt_stream = stream! {
        let mut active = rx.activate_cloned();
        let mut buf: Vec<u8> = Vec::with_capacity(SLIDING_WINDOW_BYTES);

        loop {
            match active.recv().with_timeout(SHELL_READY_TIMEOUT).await {
                Ok(Ok(chunk)) => {
                    append_with_limit(&mut buf, &chunk);
                    if bytes_look_like_shell_prompt(&buf) {
                        break;
                    }
                }
                _ => return,
            }
        }

        buf.clear();
        while let Ok(chunk) = active.recv().await {
            append_with_limit(&mut buf, &chunk);
            if PASSWORD_PROMPT_REGEX.is_match(&buf) && is_su_to_root(&buf) {
                buf.clear();
                yield ();
            }
        }
    };

    view_handle.update(ctx, |view, ctx| {
        view.set_ssh_secret_auto_injection_in_flight(true);
        let root_password = root_password.clone();
        let _ = ctx.spawn_stream_local(
            prompt_stream,
            move |view, (), ctx| {
                view.su_root_password = Some(root_password.clone());
                view.show_su_root_confirm_menu(ctx);
                view.set_ssh_secret_auto_injection_in_flight(false);
            },
            move |view, _| {
                view.set_ssh_secret_auto_injection_in_flight(false);
            },
        );
    });
}

fn append_with_limit(buf: &mut Vec<u8>, chunk: &[u8]) {
    buf.extend_from_slice(chunk);
    if buf.len() > BUFFER_HARD_LIMIT {
        let drop_n = buf.len() - SLIDING_WINDOW_BYTES;
        buf.drain(..drop_n);
    }
}

fn is_su_to_root(buf: &[u8]) -> bool {
    SU_ROOT_CMD_REGEX.is_match(buf)
}

#[cfg(test)]
#[path = "su_password_injector_tests.rs"]
mod tests;
