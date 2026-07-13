# Local Remote Control Technical Plan

## Current State

The existing `/remote-control` footer chip is a thin entrypoint into hosted shared sessions:

- `AgentInputFooterAction::StartRemoteControl` bubbles into `TerminalView::attempt_to_share_session`.
- The sharer network opens `/sessions/create` through `ChannelState::session_sharing_server_url()`.
- The websocket initialization sends `UserID { anonymous_id, access_token }`.
- Session links use `ChannelState::server_root_url()/session/{id}`.
- Server responses include hosted quota, user lookup, ACL, participant, and reconnect behavior.

Because of that dependency chain, enabling the current button for logged-out users would either fail with `UserNotFound` or weaken hosted session assumptions. The hosted implementation should remain gated.

## Proposed Architecture

Add a separate local remote-control backend rather than modifying hosted shared sessions in place.

1. Introduce a `RemoteControlBackend` enum with `HostedSharedSession` and `LocalPairing` variants.
2. Keep hosted flows on the existing `shared_session` protocol and account gate.
3. Add a local session manager responsible for listener lifecycle, pairing credentials, participant roles, and shutdown.
4. Reuse terminal/viewer state synchronization concepts where practical, but keep transport setup independent from hosted server URLs.
5. Gate LAN exposure behind an explicit setting and per-session confirmation.

## Transport Options

Initial implementation should prefer a conservative transport:

- Loopback websocket for same-machine browser/device testing.
- Optional LAN websocket bound to a selected interface after explicit approval.
- Future relay support can be added later, but should be provider/config driven rather than hardcoded to hosted Loom infrastructure.

TLS, mTLS, or signed pairing tokens should be evaluated before LAN mode ships broadly. Plain unauthenticated websocket control is not acceptable.

## UI Integration

- Keep the current hosted `/remote-control` chip disabled for anonymous/logged-out users.
- Update tooltip/copy later to say hosted remote control requires a Loom account.
- Add a separate local entrypoint when the backend exists, such as `Local remote control`.
- Show active local sessions in the footer and pane header with stop, copied pairing URL/code, participant count, and role status.

Current Loom builds should leave the hosted remote-control surface out of the default feature set so anonymous/local-first users do not see a disabled login-only chip. The hosted code path can remain available behind its cargo/feature flag for future hosted-account builds.

## Open Questions

- Should local remote control be available from normal terminals, CLI-agent sessions, or both in the first slice?
- Should LAN mode require an app-level setting, a per-session confirmation, or both?
- Do we want QR-code pairing for phone handoff in the first release?
- Should local remote control reuse `session_sharing_protocol`, or define a smaller local protocol and bridge it into terminal events?

## First Implementation Slice

- Add the backend abstraction and no-op local capability detection.
- Add settings/copy that distinguishes hosted and local remote control.
- Add tests proving anonymous users cannot enter hosted sharing through the footer.
- Add a local listener prototype behind a disabled feature flag, loopback-only, reader role only.
