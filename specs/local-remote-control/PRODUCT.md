# Local Remote Control

## Summary

Loom should eventually offer a local-first remote control mode that does not require a hosted Loom account. The existing `/remote-control` chip uses the hosted shared-session service, creates hosted session links, and depends on hosted identity/quota/ACL behavior. Keep that path login-gated until a real local backend exists.

## Goals

- Let users control a local terminal or CLI agent session from another trusted device without signing in.
- Make local remote control an explicit opt-in surface with clear active-state indicators and one-click stop.
- Support secure pairing with short-lived codes or tokens instead of public unauthenticated links.
- Keep reader and executor roles distinct so users can allow observation without granting input/control.
- Preserve the hosted shared-session path as a cloud option for account-backed collaboration.

## Non-Goals

- Removing hosted login gates from the current shared-session server flow.
- Sending unauthenticated local terminal control through Warp/Loom hosted infrastructure.
- Reusing hosted session URLs for local-only sessions.
- Enabling background remote access without an explicit user-visible session.

## User Experience

When local remote control is available, the footer should distinguish the two paths:

- **Hosted remote control**: account-backed sharing through Loom's hosted session service.
- **Local remote control**: LAN or loopback-backed pairing for trusted devices.

Starting a local session should show the bind address, pairing code, expiry, participant role, and an always-visible stop action. If the app cannot safely bind or advertise the local endpoint, it should fail closed with a clear explanation.

## Safety Requirements

- Default to loopback-only until the user explicitly allows LAN access.
- Use short-lived pairing credentials and rotate them when a session starts.
- Require an active foreground session indicator while any local remote control channel is open.
- Require explicit approval before promoting a viewer to executor.
- Stop all local listeners when the shared terminal session ends, the agent session ends, or the app exits.
- Avoid storing reusable remote-control secrets in plain text.

## Validation

- Starting local remote control without login does not contact hosted session-sharing endpoints.
- Local pairing expires and cannot be reused after stop.
- Reader sessions cannot write to the PTY or invoke control actions.
- Executor promotion requires sharer approval.
- Closing the terminal, ending the CLI agent, or stopping remote control closes network listeners.
- Hosted `/remote-control` remains login-gated until this backend is implemented.
