
## Unreleased

- Made Windows release checksum generation independent of the optional
  `Get-FileHash` PowerShell cmdlet, allowing self-hosted runners with a reduced
  module path to finish staging installers. (`.gitea/workflows/`)
- Fixed the remote/WSL completion directory-listing command to follow symlinks
  consistently. The August 22 regression coverage exposed that the shared
  command still omitted `find -L`, so symlinked directories could be
  misclassified even though the guest-listing path was intended to support
  them.
- Prepared the `v0.2.0` stability release candidate and completed the August 22
  upstream intake through `e2a08021`. The curated pass prevents workflow-preview
  UTF-8 panics, bounds completion and gitignore caches, separates filesystem-only
  watchers from Git polling, cancels generator process groups, fixes Windows CPU
  sampling, WSL symlink completion, shell/PowerShell edge cases, colon-bearing
  grep paths, stale block cursors, unknown AI citations, and GPOS text placement.
  Inactive prompt/agent surfaces no longer run hidden context-chip commands, and
  typed input, source outlines, and request-bearing conversion failures are no
  longer serialized into failure logs. Hosted growth, billing, Warp Agent TUI,
  and unrelated product changes remain excluded. (`app/`, `crates/ai/`,
  `crates/repo_metadata/`, `crates/warp_completer/`, `crates/warpui/`)
- Removed the anonymous "Local account" placeholder from Account settings and
  made both local and OSS launchers use one hosted-services-disabled channel
  configuration, preventing the developer `warp.exe` artifact from loading
  Warp-hosted defaults. Qwen Coding Plan keys (`sk-sp-...`) now select the
  dedicated international Coding Plan endpoint and supported model template,
  while standard Qwen keys continue to use the normal DashScope endpoint.
  (`app/src/bin/`, `app/src/settings_view/`, `app/src/ai/`,
  `crates/warp_core/src/channel/`)
- Completed a full-app stability QA pass. Directory imports now sort filesystem
  entries before constructing their tree, keeping imported notebooks and
  workflows deterministic across filesystems. Windows integration tests now
  isolate app data under each test profile and avoid verbatim `\\?\` home paths
  that broke PowerShell bootstrap; stale SSH Manager, settings, environment,
  worktree, history, cloud-provider, logger-rotation, and command-palette tests
  were also made hermetic and aligned with current behavior. Strict Clippy
  cleanup simplified synchronous SFTP refresh handling and removed unused
  onboarding-example theme code. (`app/src/drive/import/`,
  `app/src/sftp_manager/`, `crates/integration/`, `crates/warp_core/`,
  `crates/warpui_core/`)
- Applied the first August security and stability intake. Upgraded the
  vulnerable `serde_with` dependency and its required command-signatures
  closure, updated `h2` to fix a debug-build panic, fixed debug-WASM absolute
  path handling, prevented disconnected virtual-list and cross-window stream
  callbacks from crashing or degrading terminals, restored `Ctrl-/` PTY
  encoding, made PowerShell history reads both parser-safe and quote-safe,
  restored macOS Quake-window focus across monitors, and fixed Vim `%`
  operator motions in the code editor. Hosted enterprise, Warp Agent TUI, and
  unrelated product-feature changes remain excluded from this curated pass.
  (`Cargo.toml`, `Cargo.lock`, `app/src/terminal/model/session.rs`,
  `app/src/util/bindings.rs`, `app/src/code/editor/`,
  `crates/warp_terminal/`, `crates/warp_util/`, `crates/warpui/`,
  `crates/warpui_core/`)
- Remediated additional RustSec findings exposed by the catch-up audit by
  updating `crossbeam-epoch`, `quinn-proto`, `plist`/`quick-xml`,
  `wayland-scanner`, `cynic`/`rkyv`, `byte-unit`/`rust_decimal`, and the Windows
  notification crate. Three findings in the legacy AWS `rustls-webpki` chain
  remain tracked because the first SDK release that removes that chain requires
  Rust 1.94.1 while Loom is pinned to Rust 1.92; the remaining audit hits are
  unused optional dependencies or crates.io name collisions with Loom crates.
  (`Cargo.lock`)
- Completed the platform-focused portion of the August stability intake. Loom
  now recognizes case-insensitive `wsl$` and `wsl.localhost` UNC paths, routes
  internal Git commands through the matching WSL distribution, accepts
  uppercase mounted-drive paths, dismisses stale slow-bootstrap warnings,
  enables Wayland IME input without KDE cursor-area update loops, and encodes
  Cmd/Option editing keys correctly under the Kitty keyboard protocol.
  Windows OSC 7 handling was not imported because Loom does not yet contain
  the upstream block-working-directory metadata pipeline.
  (`app/src/terminal/view/`, `crates/repo_metadata/`,
  `crates/warp_terminal/`, `crates/warp_util/`, `crates/warpui/`)
- Completed the isolated second August stability pass. Repository indexing and
  watcher tree walks are now owned by their repository, aborted during teardown,
  and protected from stale completions without importing upstream's unrelated
  repository architecture. Recursive watchers also avoid directory symlink
  targets while preserving explicitly included paths. Font loading now detects,
  caches, and removes faces whose simple `glyf` flags use reserved bit 7,
  preventing corrupted CJK fallback fonts from poisoning outline rendering.
  (`crates/repo_metadata/`, `crates/warpui/src/windowing/winit/fonts.rs`)

## v0.1.9 — 2026-07-11

- Released the curated July security and stability intake with local-first
  routing improvements. This release includes Windows subscription-CLI process
  suppression, ready-model fallback routing, safer prompt-chip commands and
  WASM links, terminal crash/focus fixes, repository watcher stabilization,
  local-agent file/context stabilization, and Unix startup resilience.
  Canonical release state is published to Gitea; the scrubbed public GitHub
  mirror remains a separate publication workflow.
- Improved the SFTP file manager navigation controls. The toolbar now includes
  a direct "Go to path" action for jumping to absolute or relative remote paths
  instead of walking one directory at a time, plus an explicit native local file
  picker action for upload selection; upload picking now supports selecting
  multiple local files where the platform picker allows it.
  (`app/src/sftp_manager/`)
- Cleaned up the agent-footer working-directory picker so root directories no
  longer show a useless parent-directory action or Windows servicing/recycle
  folders such as `$Recycle.Bin` and `$WINDOWS.~BT`, while preserving normal
  child-directory browsing and the native file-picker shortcut.
  (`app/src/context_chips/`)
- Prevented Project Explorer and agent file-context fallback indexing from
  treating broad Windows roots such as the user profile, AppData/cache roots,
  drive roots, or system install directories as standalone workspaces. This
  keeps restored home-directory sessions from recursively watching noisy browser
  caches or system trees while preserving normal git repo detection and
  explicit child-folder browsing.
  (`crates/repo_metadata/src/local_model.rs`)
- Improved local-model tool-call compatibility without changing the standard
  OpenAI or Hermes paths. Loom still prefers native OpenAI-compatible
  `tool_calls`, preserves dedicated Hermes `<tool_call>` parsing, and now
  recognizes the common Qwen-style fallback where a known Loom tool call is
  emitted as JSON inside a Markdown fence. Detection is syntax-driven instead
  of tied to model names, accepts direct and OpenAI `function` wrappers, and
  ignores non-JSON fences or JSON that does not name a supported Loom tool.
  (`app/src/ai/agent/api/local_llm.rs`)
- Reduced expected debug-log noise in local/public builds by downgrading
  non-actionable watcher deletes outside indexed repositories and cloud
  preference creation attempts before a personal drive is available.
  (`crates/repo_metadata/src/local_model.rs`,
  `app/src/settings/cloud_preferences_syncer.rs`)
- Hardened Windows PowerShell generator/bootstrap startup by avoiding the
  unsupported `-Login` flag on `powershell.exe` and suppressing benign
  missing-PSReadLine removal errors during the first init hook.
  (`app/src/terminal/model/session/command_executor/local_command_executor.rs`,
  `app/assets/bundled/bootstrap/pwsh_init_shell.ps1`)
- Improved local tool and model routing resilience. Stale deserialized model
  defaults now fall back to the first available choice instead of panicking;
  disabled explicit/default selections now route to the first ready model in
  Loom's local-first choice order (including Local AI, BYOK, and subscription
  CLIs), while retaining the original default only when every choice is disabled;
  Project Explorer's Attach as context action now targets an open CLI-agent
  rich-input composer before falling back to PTY input; and direct Windows
  Cargo builds use Cargo's `PROFILE` when no bundle-specific profile is set.
  (`app/src/ai/llms.rs`, `app/src/terminal/view.rs`, `app/build.rs`)
- Hardened WASM link handling and shared-block embeds. Browser tab opens now
  allow only HTTP(S), email, and Loom channel schemes; browser redirects allow
  only HTTP(S); new tabs use `noopener,noreferrer`; and copied iframe attributes
  escape untrusted link and title text. Untrusted script-capable, file, data,
  blob, and malformed links are rejected before reaching browser APIs. (`crates/warpui/`,
  `app/src/uri/browser_url_handler.rs`,
  `app/src/terminal/share_block_modal.rs`)
- Prevented subscription-backed Claude Code, Codex, and Gemini CLI sessions
  from opening a foreground command window on Windows. Background model requests
  and validation checks now launch with `CREATE_NO_WINDOW`; the explicitly
  requested interactive Setup shell remains visible for login and installation.
  (`app/src/ai/agent/api/subprocess_llm.rs`,
  `app/src/settings_view/ai_page.rs`, `app/src/util/mod.rs`)
- Fixed DECSET 1004 focus reporting for normal-screen terminal applications.
  Focus-in and focus-out escape sequences now follow the terminal mode regardless
  of whether the alternate screen is active. (`app/src/terminal/view.rs`)
- Hardened prompt display-chip command execution against shell injection. Git
  branches, new branch names, directories, Node versions, and fixed messages now
  remain typed until the active shell is known, then use Loom's existing
  shell-specific argument quoting for Bash, Zsh, Fish, and PowerShell. No visual
  chip behavior or styling changed. (`app/src/context_chips/`,
  `app/src/terminal/input.rs`)
- Prevented ignored-directory filesystem events from rebuilding entire gitignored
  subtrees. Ignored directories without a registered path interest are now kept as
  unloaded placeholders, avoiding Windows background-work starvation and repeated
  indexing of build output such as `target/`. (`crates/repo_metadata/src/entry.rs`,
  `crates/repo_metadata/src/local_model.rs`)
- Fixed a terminal crash path where a no-reflow column shrink could retain the
  leading half of a wide character after truncating its spacer cell. The invalid
  boundary cell is now reset while preserving its background color.
  (`app/src/terminal/model/grid/grid_storage/resize.rs`)
- Hardened AI command denylist matching against leading environment-variable
  assignments. Commands such as `X=1 rm file.txt`, including nested and chained
  forms, are now checked against deny rules as `rm file.txt`; allowlist matching
  intentionally keeps its existing exact-command semantics. Added focused parser
  and app-level permission regressions. (`crates/warp_completer/src/parsers/simple/`,
  `app/src/ai/blocklist/permissions.rs`)
- Removed Unix shell-startup panics when the current UID has no password-database
  entry or the lookup fails. Loom now falls back through the process environment
  and standard shell/home defaults, while recording a safe diagnostic, instead of
  aborting terminal startup. (`app/src/terminal/local_tty/shell.rs`,
  `app/src/terminal/local_tty/unix.rs`)

## v0.1.7 — 2026-06-29

- Refreshed the committed per-channel release `settings_schema.json` files
  (dev/local/oss/preview/stable). They had drifted from the live settings
  definitions since 2026-06-19 — from an upstream main change, not the v0.1.7
  feature work — and were failing the release pipeline's schema-verification
  gate (which skipped the Windows/macOS bundle jobs). The only real delta is one
  default: `show_hidden_files` now defaults to `true` (added by the show-hidden-
  files toggle, `d6a2adc7`). The schema is generated on the Linux CI runner, so
  it must be patched/regenerated against Linux values — it includes the
  Linux-only `force_x11` setting, and `hide_window_when_unfocused` is platform-
  conditional (`true` on Windows, `false` on Linux) and must stay `false` here.
  (`script/loom/release_settings_schema/`)
- Fixed Claude Code subscription "Validate" always failing with `Input must be
  provided ... when using --print`. The validation command passed `--tools ""`,
  but Claude Code's `--tools` flag is variadic (`--tools <tools...>`), so the
  empty value greedily consumed the trailing prompt positional as a tool name,
  leaving claude with no prompt. Removed the `--tools ""` pair so the prompt
  stays the trailing positional argument. (`app/src/settings_view/ai_page.rs`)
- Fixed input being trapped in the shell during an active agent conversation
  (typing e.g. `hi` after switching models or running a command would execute in
  PowerShell/the shell instead of going to the agent). Two causes:
  - When the agent view is active, the empty-input baseline now defaults to AI
    for both edits and command completions; previously `UserCommandCompleted`
    always reset the baseline to Shell, so once a short query was mis-submitted
    as a shell command before the asynchronous input autodetector finished, the
    baseline re-armed to Shell and the user got stuck. (`app/src/terminal/view.rs`)
  - Input autodetection short-circuited to Shell whenever the buffer closely
    matched a shell-history entry, *before* the natural-language classifier ran.
    A recognized one-off greeting (`hi`, `hello`, …) that the user had also run
    as a shell command therefore got routed to the shell forever. The history
    short-circuit now exempts one-off natural-language words.
    (`app/src/ai/blocklist/input_model.rs`)
  Autodetection still flips to Shell for clear shell commands.
- Fixed native BYOK requests sending a duplicate `Content-Type` header. The
  executor built the request with reqwest's `.json()` (which sets its own
  `Content-Type: application/json`) *and* then re-applied the explicit
  `content-type` header from the prepared request, so two Content-Type headers
  went out. Lenient gateways (e.g. Ollama Cloud) ignored it, but strict ones
  (Sakana/Fugu) rejected the request with a generic `422 Validation Error` —
  which made Sakana models detect-but-never-complete in chat. The executor now
  serializes the body and sets it as raw bytes so the single explicit
  Content-Type header stands. Added a mock-server regression test asserting
  exactly one Content-Type header is sent. (`app/src/ai/native_provider_router.rs`)
- Added Sakana (Fugu) as a first-class BYOK provider. Sakana AI's API is
  OpenAI-compatible (`https://api.sakana.ai/v1`, Bearer auth, models `fugu` /
  `fugu-ultra`), so it routes through the existing native OpenAI-compatible
  provider path. Adds a dedicated `sakana` API-key field (stored in the local
  secure key vault), a "Sakana (Fugu) API Key" editor in Settings → AI → API
  Keys, the `known_provider_protocol`/`api_key_for_provider_id` registry entries
  (aliases `sakana` / `sakana-ai` / `fugu`), and BYOK model discovery against
  `/v1/models`. Wired with full parity to the other native BYOK providers
  (groq/mistral/cohere); no `LLMProvider` enum variant, so it renders with the
  generic BYOK treatment and is correctly recognized as a "covered" default by
  the default-model switch flow. (`crates/ai/src/api_keys.rs`,
  `app/src/ai/provider_protocols.rs`, `app/src/ai/byok_model_discovery.rs`,
  `app/src/settings_view/ai_page.rs`)
- Fixed a critical local-AI routing regression that broke BYOK and CLI agent
  models whenever Local AI was enabled. Enabling Local AI populates the Ollama
  endpoint by default, which made `local_llm::from_request` treat *every* request
  as local and — because it is dispatched before the subprocess and native
  provider-template handlers — silently reroute CLI-subscription
  (`claude-code`/`codex`/`gemini`) and BYOK (`byop:`) models to generic Ollama
  with the fallback model `qwen2.5-coder:7b`. A user on `byop:api_key:ollama:<model>`
  saw the agent fail with `404` from `localhost:11434` because the fallback model
  isn't pulled. `from_request` now declines models owned by another backend so
  they fall through to the correct handler. Also tightened
  `SubprocessConfig::from_model_id` to match only an exact `<prefix>` or
  `<prefix>:<model>` (so a hosted id like `gemini-2.5-pro` is no longer misrouted
  to the Gemini CLI), and added regression tests covering both behaviors.
  (`app/src/ai/agent/api/local_llm.rs`, `subprocess_llm.rs`)
- Fixed a `cargo build/clippy --workspace` break (`E0599`): removed the dead
  `encrypt_openai_api_key_secret` binding in `managed_secrets_wasm`, which called
  a `ManagedSecretValue::openai_api_key` constructor that never existed. No OpenAI
  managed-secret type exists server-side and nothing referenced the binding. The
  break was invisible to `cargo build -p warp` because the crate isn't a default
  workspace member.
- Hardened `MCPServer::fill_environment_variables` to log-and-skip on corrupt
  persisted MCP env-var JSON instead of `unwrap()`-panicking the MCP launch
  surface. (`app/src/ai/mcp/mod.rs`)

- Adapted upstream `dd6eb69f`: after saving a BYO API key in Settings → AI,
  Loom now offers to switch the default Agent Mode model to one the new key can
  serve when the current default isn't backed by a credential you have. Reworked
  to be local-first and account-free: coverage treats local models
  (`LLMProvider::Local` — Ollama / llama.cpp / custom OpenAI-compatible
  endpoints) and BYO-keyed providers as covered, drops Warp's free-plan
  billing/credits gate and "won't work without Warp credits" copy, and covers
  Loom's provider set including Nvidia. Adds modal hosting to the AI settings
  page (which had none). Both triggers landed: saving a provider key (off the
  ApiKeyManager subscription) and adding a manual BYOK provider — Loom's analogue
  of an upstream custom endpoint — which plumbs the new model id from the child
  ModelCatalogView up to the page via `ModelCatalogViewEvent::ManualProviderAdded`.
  Only the cosmetic Tab/Shift-Tab key-field focus polish remains unported.
- Adapted upstream `ebe8be84`: Loom no longer blocks system-initiated
  termination (logout, shutdown, scheduled OS update). Threads a
  `TerminationRequestSource` (User/System) through the app-termination callback
  so a system-initiated quit complies immediately instead of showing a
  confirmation. Cross-platform code is validated on Windows; the macOS native
  path (`mac/app.rs` + `objc/app.{h,m}`) compiles only under cfg(macos) and is
  pending a build/QA pass on Apple hardware.
- Curated upstream intake 2026-06-26 (baseline `c0c6cead` → `2e4da932`, 187
  commits reviewed). Landed 7 P0 + 12 P1/P2 safe correctness/security fixes:
  CRLF command-paste normalization for POSIX shells, markdown delimiter-run u8
  overflow crash, OSC 1337 missing-parameter panic, file-link detection across
  wrapped lines, trailing-sentence-period file links, startup inline-image
  rendering, `@babel/core` GHSA-4x5r-pxfx-6jf8 bump, non-ASCII editor
  find/replace, natural-order file-tree sort, macOS window-chrome/version/RPATH
  fixes, and several input/test-infra fixes. Validated with
  `cargo check -p warp --tests`. Careful-integration (tab-drag cluster, agent
  UI, BYOK default-model, onboarding) and rejected hosted/account-gating items
  are recorded in `ops/upstream-intake/reports/2026-06-26-intake-plan.md`.
- Curated upstream intake 2026-06-26 (careful-integration pass, owner-approved).
  Adapted 4 more commits to Loom: MCP literal-secret save now respects Loom's
  user-level secret-redaction toggle and enterprise flag (`a59c4b8a`); fixed the
  Agent Mode reject-then-Enter command-approval crash (`6903db03`); local-file
  images in AI blocks now invalidate on disk change via a content-version key
  (`da6066b7`); and added the Settings → Code "Show hidden files" toggle plus its
  backward-compat fix (`81d06dae`). Validated with `cargo check -p warp --tests`.
  On inspection several owner-approved candidates were inapplicable to Loom's
  divergence and were dropped (not merged): the Codex marketplace-install fix and
  CodexPlugin "promote to stable" (Loom stubs the Warp marketplace and ungates
  Codex), the local-subagent icon fix (Loom removed the Oz cloud-icon path), the
  Ctrl-C stream cancel (already present in Loom), AsyncFind-on-Preview (Loom has
  no AsyncFind flag), and the Stop-takeover LRC cancel (needs upstream
  prerequisites Loom lacks). The BYOK default-model suggestion (`dd6eb69f`) and
  macOS system-termination fix (`ebe8be84`) are deferred with notes in
  `deferrals.toml` (too entangled with rewritten AI settings / unverifiable
  macOS objc divergence on this host).
- Removed optional Windows Terminal/ConPTY `.pdb` debug-symbol assets from the
  tracked source tree and dropped stale Git LFS attributes so fresh Gitea clones
  no longer fail while instance-level LFS is disabled.
- Bounded Local AI, Active AI, native BYOK, local model discovery, and
  models.dev catalog HTTP requests so stalled local or provider endpoints fail
  instead of hanging indefinitely. Added SHA-256 verification for the pinned
  `protoc` helper downloads used by Loom runner bootstrap scripts.
- Added build-helper validation wrappers so Unix desktop checks catch Loom
  shell-helper syntax and the Gitea release uploader's Python syntax before
  compiling, while Windows desktop checks parse Loom PowerShell helpers without
  depending on WSL/Git Bash.
- Completed the manual Gitea release-build path for Linux, Windows, and macOS:
  release builds now accept a release-tag input, support preview/stable channel
  choices, clean stale self-hosted-runner outputs, stage consistently named
  platform artifacts with SHA-256 manifests, publish only that staged set to
  Gitea releases, target the concrete `macos-arm64` runner for unsigned macOS
  ARM64 DMGs, and fail release upload if two staged files would collide by
  basename.
- Replaced cross-runner Actions artifact handoff in the release-build workflow
  with checked-in generated settings schemas that Linux verifies during release
  runs; each platform now uploads its staged release files directly to the Gitea
  release, avoiding self-hosted runner Node TLS trust issues.
- Added macOS release-runner bootstrap for pinned `create-dmg` v1.2.3 so
  unsigned ARM64 DMG packaging does not depend on mutable runner PATH, a
  manually preinstalled Homebrew package, or Homebrew being present at all.
- Fixed Rust toolchain bootstrap PATH ordering so self-hosted runners reuse an
  existing `$HOME/.cargo/bin/rustup` instead of reinstalling/updating rustup and
  emitting setup warnings on every job.
- Taught macOS plist version stamping to accept Loom semver release tags such
  as `v0.1.6`, removing the dated Warp tag-format warning from release builds.
- Downgraded the expected OSS-only missing adaptive `.icon` bundle message from
  a warning to informational output while keeping non-OSS missing icon bundles
  as hard failures.
- Skipped Finder AppleScript DMG layout on headless Gitea macOS release
  runners, avoiding create-dmg timeouts while keeping local/signed packaging
  behavior opt-in and unchanged.
- Fixed Windows bundle action outputs to append UTF-8 without BOM so Gitea does
  not fail an otherwise successful installer/upload job on UTF-16 NUL bytes.
- Added explicit first-party Linux package copyright metadata and filtered the
  known `linuxdeploy` false-positive copyright lookup warnings for Loom's own
  staged AppImage binary/icons while leaving real dependency warnings visible.
- Enabled vendored OpenSSL for the macOS `warp_sftp` dependency path so macOS
  CI and release builds do not require a Homebrew OpenSSL/pkg-config setup,
  while Windows and Linux keep using the existing non-vendored build path.
- Added a guarded macOS release-runner cleanup step that removes stale Gitea
  work directories before macOS packaging to prevent repeated release jobs from
  exhausting the Mac runner disk.
- Switched unsigned Gitea macOS DMG release jobs to a `release-ci` cargo
  profile without debug symbols and with reduced optimization via
  `LOOM_MACOS_CARGO_PROFILE`, cap macOS cargo concurrency, and clean the
  check-only target output before packaging, so constrained self-hosted runners
  can complete local release builds without weakening signed/symbolicated
  release defaults.
- Added pinned `cargo-about` release-dependency bootstrap checks to the Linux,
  Windows, and macOS Gitea release lanes so bundled license generation does not
  depend on mutable runner PATH state.
- Added Linux release-tool bootstrap for `linuxdeploy` and exports
  `~/.local/bin` plus `APPIMAGE_EXTRACT_AND_RUN=1` into the Gitea job
  environment before AppImage packaging.
- Added generated AppStream metadata to Linux app package staging and pass it
  to `linuxdeploy` so AppImage packaging no longer warns about missing upstream
  metadata.
- Removed Gitea release-build reliance on Actions artifact upload/download for
  release payloads; platform jobs publish their staged assets directly to the
  release after a successful build.
- Aligned the OSS macOS bundle metadata with the release script's `LoomOss.app`
  contract and added explicit post-`cargo bundle` assertions for the expected
  app bundle and `warp-oss` executable before rpath/plist/DMG mutation.
- Reused the already-built platform cargo target when generating bundled
  settings schemas on macOS and Windows, avoiding an extra host-target release
  tree during release packaging on constrained self-hosted runners.
- Removed duplicate check-only package passes from the Gitea release-build
  workflow so the actual Linux AppImage, Windows installer, and macOS DMG
  builds are the release gate without compiling the same target twice.
- Split bundled settings-schema generation from the main bundle cargo profile,
  and pre-generate the macOS schema before `cargo bundle` in the same platform
  cargo target so constrained release runners do not create an additional
  post-bundle target tree during DMG resource packaging.
- Added bounded release job timeouts and a 15-minute bundled third-party
  license generation timeout so stalled release tooling fails clearly instead
  of holding Gitea release lanes indefinitely.
- Added workspace publish/license metadata to `warp_sftp` so bundled
  third-party license attribution can pass cleanly after the macOS SFTP build
  path began exercising that crate in release packaging.
- Moved macOS release settings-schema input to the checked-in pregenerated
  schema, keeping the space-constrained macOS runner focused on the app/DMG
  build instead of compiling the schema generator as a second app-shaped binary.
- Reused the Windows release bundle's generated settings schema for macOS
  release builds when both platforms are enabled, avoiding a duplicate
  Windows-lane schema compile while keeping a standalone schema job for
  macOS-only release dispatches.
- Added a Windows bundle cargo-profile override and set unsigned Gitea Windows
  installer jobs to the lean `release-ci` profile with bounded cargo
  concurrency, matching the constrained-runner strategy used by macOS release
  jobs.
- Taught the Windows release dependency bootstrap to find or install Inno
  Setup's `ISCC` compiler, add it to the Gitea job PATH, and extended the
  Windows installer timeout so successful cold builds have enough time to
  package and upload artifacts.
- Pre-generate the Windows bundled settings schema before the main installer
  bundle step and copy it during resource preparation, avoiding a late duplicate
  schema compile that could exhaust the Windows release job after the app build
  had already completed.
- Cleaned release-build warnings from debug-only UI binding validation,
  scrollable validation helpers, rectangle creation tracking, and terminal grid
  index processing so Windows release logs are easier to triage.
- Hardened Windows installer packaging by preflighting the Inno Setup script,
  binary, resources, and output directory, invoking the resolved `ISCC.exe`
  from the installer script directory, and passing explicit output switches so
  Gitea runner path issues surface as actionable missing-path errors.
- Updated the Windows Inno Setup script to use current architecture identifiers
  and helper APIs, removing non-actionable installer compiler warnings.
- Routed Windows runner paths through `Sysnative` for Inno Setup so its 32-bit
  compiler can read Gitea workspaces under `System32\config\systemprofile`.
- Added `oss` handling to the settings schema/default-settings generators so
  release artifacts use release-channel settings instead of falling back to dev
  when packaging Loom OSS.
- Moved release settings-schema verification to the Linux runner and made
  Windows consume the checked-in generated schema, cutting the Windows release
  lane below the runner's practical wall-time limit.
- Added Loom Browser Shell product and technical specs plus a gated
  `loom_browser_shell`/`FeatureFlag::LoomBrowserShell` foundation for the
  VS Code/browser-inspired local agent workspace redesign. Added the initial
  workspace browser-shell scaffold with safe resource/status primitives,
  resource URI redaction tests, and an implementation plan for incremental
  provider feedback, status, activity-rail, resource-chrome, dock, and
  navigation slices.
- Added the first Loom Browser Shell provider-feedback slice in AI settings:
  Local model refresh, BYOK model refresh, and subscription CLI setup/validation
  now show inline running/success/failure feedback near the controls being used,
  while preserving existing provider setup toasts.
- Added the first gated compact Browser Shell provider status surface to AI
  settings. When `LoomBrowserShell` is enabled, the full AI, Cloud AI, and Local
  AI settings views show compact status chips for Active route, Local, BYOK,
  CLI, and Cloud readiness using the browser-shell status primitives.
- Added the first gated Browser Shell activity-rail polish pass. The existing
  left-panel toolbelt now shows small status cues for SSH Manager, populated
  agent conversations, and active Mission Control state while preserving the
  default workspace layout and panel routing.
- Added the first gated Browser Shell resource-chrome slice. The workspace tab
  bar can now show a compact read-only location pill for the active repo/root,
  display only safe basenames, and copy a synthetic redacted URI without
  exposing full private local paths.
- Added the first gated Browser Shell bottom-dock slice. The workspace now has
  a collapsed/expanded status dock for provider, Local AI, BYOK, diagnostics,
  and active Mission health summaries without persisting dock state or
  launching background work from the dock.
- Added the first gated Browser Shell controlled-navigation slice. Loom-owned
  synthetic routes are parsed and validated before dispatching to existing
  workspace surfaces, the resource chrome opens safe routes on click while
  keeping right-click copy, and expanded dock cards navigate through the same
  fail-closed route handler.
- Added the second gated Browser Shell controlled-navigation slice. Resource
  chrome now has disabled-aware back/forward controls backed by non-persisted
  session history capped at 32 redacted synthetic routes, with direct route
  opens recorded and history replay kept side-effect-free.
- Added the third gated Browser Shell navigation/layout slice. Browser Shell
  builds now include Mission Control, expose a right-side rocket entry point in
  the top chrome, route Mission Control and `mission://active` into a dedicated
  non-persisted right-side panel, suppress the vertical tab stack in favor of
  top tabs while preserving the stored setting, and make the Status Dock header
  the expand/collapse target instead of a tiny edge button.
- Updated the default `Loom Bridge` theme away from the blue-heavy palette to a
  darker neutral operator-console base with cyan primary accents, green ready
  states, and amber warning contrast while keeping `Loom Classic` unchanged.
- Added first-class Ollama Cloud/Pro BYOK support. Saved Ollama keys now poll
  `https://ollama.com/api/tags`, discovered cloud models are stored as native
  Ollama templates that require the Ollama key, and selected models route
  non-streaming chat requests to `https://ollama.com/api/chat`; local Ollama
  continues to use the local OpenAI-compatible `/v1` endpoint without requiring
  a key.
- Normalized Ollama Cloud `*-cloud` display names to the direct API model IDs
  expected by `https://ollama.com/api/chat`, and made Ollama Cloud HTTP 401
  failures explain that the public model list can appear even when the saved
  API key is invalid or lacks direct API access.
- Normalized common pasted Ollama API key wrappers such as `Bearer ...`,
  `Authorization: Bearer ...`, `OLLAMA_API_KEY=...`, and PowerShell
  `$env:OLLAMA_API_KEY=...` before sending Ollama Cloud BYOK requests.
- Bumped the Loom public development version to `v0.1.6` across app metadata,
  About-page fallback text, and embedded macOS plist metadata for the
  2026-06-13 weekly upstream intake.
- Updated the Gitea release-build workflow for `v0.1.6` so manual release
  builds publish Linux, Windows, and macOS artifacts directly as durable Gitea
  release assets.
- Added Ollama to the named API key providers. The key stays local, can satisfy
  Ollama provider-template readiness, and is passed to `ollama:<model>` local
  requests only when API keys and the Ollama local route are enabled.
- Polished BYOK setup so saved API keys can auto-discover provider model lists,
  populate local provider templates for model pickers, refresh the catalog UI
  after discovery, pass the Ollama key through Local AI model discovery, and
  show specific picker setup labels such as key missing, keys off, or endpoint
  missing instead of a generic setup state.
- Added an explicit BYOK model refresh button and an Available BYOK models
  readiness section to API Keys settings so users can see which discovered
  provider entries are ready, missing keys, or waiting on setup.
- Removed duplicate known BYOK provider cards from the Model Catalog settings
  section, leaving the readiness-aware model list under API Keys while keeping
  manual custom-provider templates editable in the catalog form.
- Surfaced subscription-backed provider choices in Local AI settings and model
  pickers: Claude Code, ChatGPT/Codex, and Gemini CLI now appear as selectable
  CLI-backed models with setup states, while Grok/xAI is shown through Loom's
  local BYOK path until a provider-supported local subscription flow is safe.
- Added setup and validation actions for subscription CLI providers and fixed
  Codex CLI invocation so approval policy is passed as a global flag before
  `exec`, matching current Codex CLI argument parsing.
- Fixed subscription-provider polish issues from debug testing: Codex
  subprocess responses no longer require a pre-existing task, Claude Code
  subscription calls avoid `--bare` so OAuth/keychain auth can work, setup and
  validation clicks show immediate toast feedback, and local model refreshes no
  longer drop Ollama Cloud/BYOK model-picker entries.
- Tightened Gemini CLI subscription setup by adding `--skip-trust` to Loom's
  headless plan-mode calls and validation probes, and by translating missing
  Gemini auth configuration into a setup-oriented message instead of raw CLI
  JSON. The Gemini setup shell now offers to save Gemini's non-secret
  `security.auth.selectedType` preference before launching the provider auth
  flow, leaves final verification to the in-app Validate action, and bounds
  Gemini subprocess requests/validation so a stalled CLI cannot leave Loom
  unresponsive.
- Ran a BYOK/API setup QA pass and fixed two edge cases: named provider API
  keys now trim whitespace and treat blank values as unset before storage or
  legacy request forwarding, and the Provider readiness Local models card no
  longer counts Ollama Cloud BYOK entries as local model availability.
- Capped large BYOK provider discovery results, batch-replaced discovered
  provider templates, and allowed Ollama model discovery to poll local
  unauthenticated `/models` endpoints so OpenRouter cannot flood the UI and
  stock Ollama works without inventing an API key. Native Ollama BYOK requests
  now use optional bearer auth, omitting the auth header when no key is saved.
- Tightened the BYOK/Ollama discovery path so API-key changes also refresh
  Local AI model discovery and Ollama model polling retries without bearer auth
  when authenticated `/models` probes fail.
- Redacted GitNexus Settings diagnostics so the status card no longer prints
  local registry paths, repository names, repository paths, or Node/npm install
  paths while still reporting availability and indexed/not-indexed state.
- Completed the 2026-06-13 weekly upstream intake planning pass and landed a
  curated security/stability and local-useful P1/P2 batch on
  `codex/upstream-curated-2026-06-13-pass-01`: external-editor argument
  escaping, disabled iTerm non-inline file writes, Firebase token-log removal,
  safer markdown/file-link opening, remote SSH command quoting, shell-safe
  `is_file_path`/`is_git_repository` probes, PTY write and run-command race
  fixes, localized PowerShell command discovery, remote-server bash 3.2 tilde
  expansion and socket-path hardening, and Metal AIR bytecode target pinning.
  Added the safe second-pass items that fit Loom's local-first model:
  hardened interactive shell PATH capture against rc startup output, tab-config
  picker Space handling, `script/macos/run` Sentry framework copy, markdown
  header alignment, Code Editor format-on-save control, recursive MCP integer
  coercion, Vim `zz` centering in the code editor, filterable dropdown empty
  state sizing, and shared-session task-store root-id aliasing.
  Deferred the remote SSH editor-corruption patch because its upstream target
  buffer subsystem has been deleted or substantially refactored in Loom and
  needs a separate Loom-native review; also left Warp-branded Nix packaging,
  optional notebook/vertical-tabs UI polish, missing-prerequisite SSH SCP
  fallback, deleted orchestration pill/card files, and hosted/Oz/cloud-only
  fixes for separate Loom-native passes.
- Added regression coverage for account-free AI enablement so Local AI and
  BYOK API keys remain available when no hosted account is signed in.
- Cleaned warning noise from the curated intake branch by making tracked remote
  ref watcher updates live, exposing standing-query traversal helpers, gating a
  Mission Control-only import, and marking the dormant SSH OneKey loader as
  intentionally parked.
- Surfaced SSH Manager as a first-class left-panel tool with a standard
  toolbelt entry and "Show SSH Manager" command-palette action so saved SSH
  servers, jump routes, and SFTP entry points are discoverable.
- Fixed Mission Control active-Mission rendering so the embedded replay search,
  incident passphrase, and command editors receive finite width constraints
  instead of crashing the app during Rocket/Mission Control layout.
- Fixed Mission Control left-panel startup so opening the Rocket/Mission Control
  tool initializes the local Mission model when needed instead of crashing on a
  missing singleton, and tightened left-panel test setup for the Loom SSH/SFTP
  browser singletons and database schema.
- Enabled the local Loom Agent surface in OSS builds by default so
  `warp-oss` honors Local AI and Agent default-session settings without
  requiring hosted channel feature flags.
- Added product and technical specs for Operator Mission Control, a Loom-native
  plan for supervised multi-pane operator workflows, approval-gated suggestions,
  Flight Recorder replay, Incident Capture, SRE status, and visual SSH jump
  hosts while explicitly deferring vault management and broad policy gates.
  Landed the first gated implementation slice with Mission state transitions,
  app-level Mission model registration, approval-returned command actions,
  pane observer signals, Mission/pane overview summaries, incident preview
  state, standard templates, retry/skip/reassign transitions, local incident
  markdown generation, structured Mission evidence, read-only replay
  filtering/search, local incident-capture bundle payload generation, versioned
  Mission snapshot/restore semantics that mark stale live panes unavailable
  after restart, feature-gated SQLite Mission snapshot storage and startup
  restore wiring, model mutation-triggered snapshot saves with SQLite batch
  coalescing, a workspace dispatch hook that resolves approved Mission command
  actions back to live terminal panes before using the existing terminal command
  path, canonical Mission live-pane target helpers, active Mission persistence,
  and command-palette backed workspace actions to create an Operator Mission
  from the focused terminal or add the focused terminal pane to the active
  Mission, plus a gated left-panel Mission Control surface with active Mission
  summaries, active Mission switching, create/add-focused-pane/copy-incident
  controls, Show Mission Control and Capture Mission Incident command-palette
  entries, active Mission pane inventory and step status detail, read-only
  replay search with pane/step scoping and UTC recorded timestamps for new
  evidence, compact SRE pane-health summaries with pending approval and
  blocked-step counts, approval-gated SSH-target metrics probes that parse
  source-labeled CPU, memory, and disk snapshots from observed output, activity
  previews from Mission evidence, pending approval rows with inline command editing plus
  approve/reject/dismiss controls that route approved commands through the
  workspace dispatch hook, all-pane incident markdown clipboard export, local
  incident-capture bundle filesystem export with path-traversal checks, and SSH
  jump-route validation, preview, SQLite persistence, repository CRUD helpers,
  OpenSSH `ProxyJump` command generation, and SSH config `ProxyJump` import
  candidates with idempotent confirmed-save route resolution, SSH Manager
  candidate route previews, route-save affordances, and saved route rows that
  show resolved hop-by-hop roles, notes, generated command previews, and open
  proxy-jump terminals, plus an operator Mission affordance that opens a saved
  route terminal and links it to the active Mission as a jump-host pane with the
  route id attached, behind the
  `operator_mission_control` feature.
  Split the remaining deferred roadmap into Phase 1 route/replay/UI-test and
  Incident Capture hardening through encrypted bundles, followed by Phase 2
  multi-host broadcast, vault/policy, and collaboration work.
  Started Phase 1 route management polish with inline saved-route delete
  confirmation, quick rename, and manual hop/notes route editing in SSH
  Manager with focused route-editor helper coverage, plus replay time-window
  filtering with compact latest-window cycling and a read-only Incident Capture
  review in Mission Control, plus passphrase-encrypted `.loom-incident.enc`
  bundle generation and Mission panel encrypted-bundle clipboard copy for
  existing incident bundle payloads, plus Mission panel/action coverage for
  replay filters, SRE/status labels, approval controls, metrics, and capture
  actions.
- Adapted a second Zap/OpenWarp follow-up pass with small cross-platform
  stability fixes: adaptive PNG filtering for clipboard bitmaps, resizer
  dragbar event interception before child rows can start ghost drags, zsh
  bracketed-paste reset during bootstrap command submission, and duplicate IME
  preedit suppression for KDE Plasma/Wayland feedback loops. Deferred Zap's
  larger SSH/SFTP/cloud-sync/provider feature lanes for separate Loom-native
  review.
- Adapted the first deferred agent-UX follow-up from the 2026-06-05 intake:
  enabled the `/queue` slash command in default builds, kept it available
  during long-running-command control, avoided queueing into empty
  conversations, and added a command-palette action to jump back to the latest
  agent message. Left upstream-only orchestration secret-picker and
  ask-question speedbump patches parked because their target UI modules are not
  present in Loom's current tree.
- Bumped the Loom public development version to `v0.1.5` across app metadata,
  About-page fallback text, macOS plist metadata, Windows installer/resource
  defaults, Gitea release-build tag, and release docs for the 2026-06-05
  weekly upstream intake.
- Finished the SSH Manager follow-up intake and added a Loom-branded SFTP file
  manager pane for saved SSH servers, including the renamed `warp_sftp`
  protocol crate, SSH panel entry points, pane registration, transfer UI,
  integration coverage, and English user-facing labels/errors.
- Completed the 2026-06-05 weekly upstream intake pass with a curated
  security/stability/repo-correctness scope: adopted MCP log rotation and
  secret-redaction warning fixes, terminal storage/redaction/navigation fixes,
  repo metadata watcher and large-repo performance fixes, Code Review git
  status fixes, SVG rasterization cleanup, and security disclosure wording
  while deferring hosted/Oz/cloud orchestration and broad remote-file UI
  migrations.
- Refreshed Local AI model discovery during normal LLM preference startup and
  whenever Local AI backend settings change, so `ollama:<model>`,
  `llama.cpp:<model>`, and `hermes-agent:<profile>` selections are available
  outside the Settings page and active sessions are notified when discovered
  local models appear or disappear.
- Changed the Local AI fallback Ollama model and setup guidance from
  `llama3.2` to `qwen2.5-coder:7b`, matching Loom's local-first default and
  avoiding 404s when restored helper paths have not yet received an explicit
  model selection.
- Added Hermes Agent setup helpers in Local AI settings plus a Windows
  verification script that checks the configured Hermes `/models` and
  `/chat/completions` endpoints with optional bearer-token auth.
- Split the Agents settings navigation into focused Local AI and Cloud AI
  subpages so local backend setup is separate from hosted/BYOK provider setup.
- Tightened the weekly QA pass by updating Loom Linux package-name regression
  tests, keeping the visible `Environments` settings label parseable, and
  removing stale Warp wording from touched update-path diagnostics.
- Bumped the Loom public development version to `v0.1.3` across app metadata,
  About-page fallback text, macOS plist metadata, Windows installer/resource
  defaults, Gitea release-build tag, and release docs after the Warp naming and
  hosted-infrastructure QA pass.
- Clarified Loom debug-channel binaries in the developer guide and added a
  Windows debug launcher that distinguishes inherited Cargo target names from
  bundled Loom executable names, selecting `warp.exe` only when
  `warp-channel-config` is available and otherwise falling back to
  `warp-oss.exe` with explicit startup logs.
- Removed newly surfaced Warp-hosted endpoints from Loom OSS/default channel
  config, renamed Linux package-update command generation to Loom package and
  repo names, and gated Warp-owned CLI notification plugin install/update
  instructions until Loom-owned plugin distribution exists.
- Disabled fallback channel configs, app-shipped cloud-agent skills, Linux
  repository setup templates, and bundled SSH tmux downloads that still pointed
  at Warp-owned infrastructure; these now either use Loom-owned metadata or
  remain explicit Loom placeholders until public infrastructure exists.
- Adapted the highest-value deferred upstream AI reliability fixes in
  Loom-native form: local AI missing-model failures now report advertised
  models, shared third-party/CLI agent viewers sync into agent view when
  session state arrives, and AI conversation ownership now transfers cleanly
  between panes so stale duplicate blocks are removed from the previous owner.
- Completed the 2026-05-23 weekly upstream intake pass with the new
  local-first decision lanes: adopted safe stability/build/runtime fixes,
  useful local UX improvements, and a small set of carefully integrated agent
  fixes while deferring hosted/Oz/cloud-dependent and high-conflict AI plumbing
  to focused Loom-native follow-up passes.
- Added Hermes Agent as a disabled-by-default Local AI backend with its own
  endpoint, optional bearer token, model-discovery status, quick-add handling,
  and `hermes-agent:<profile>` routing. Local AI now also recognizes
  Hermes-style `<tool_call>{...}</tool_call>` assistant content and converts it
  into Loom tool calls through the existing approval and execution bridge.
- Split Local AI backend configuration so Ollama and llama.cpp each have their
  own enable toggle and endpoint, while the custom OpenAI-compatible endpoint
  remains available for `local:<model>`. Local model discovery now publishes
  provider-prefixed model IDs (`ollama:<model>` and `llama.cpp:<model>`) so
  chat routing uses the backend that discovered the model instead of whichever
  single endpoint happened to be saved last.
- Added a Loom build-artifact cleanup script at `script/loom/clean_build_artifacts.ps1`
  and changed the workspace VS Code settings to stop rust-analyzer from
  keeping a separate `target/rust-analyzer` tree, reducing repeated local disk
  bloat during upgrade and QA passes.
- Kept the inherited Firebase/browser account and hosted-upgrade codepaths in
  place, but moved Loom public entrypoints behind a Loom-owned hosted-accounts
  gate so local AI, BYOK providers, and CLI backends stay first-class until
  Loom's own cloud infrastructure is ready.
- Gated the remaining team, billing, and hosted-upgrade UI entrypoints and
  replaced public upgrade nudges with local-first or BYOK guidance where Loom
  does not yet expose hosted accounts and billing.
- Removed the last hosted upgrade links from assistant out-of-credits messaging
  and prompt alerts so local-first builds no longer surface hosted-plan CTAs in
  those residual AI limit paths.
- Updated the shared-object limit modal to use local-first team-settings copy
  and actions instead of advertising hosted plan comparisons when hosted
  accounts are disabled.
- Added an opt-in local app lock for single-user setups. You can now set a
  local passphrase in Privacy settings and require it on launch without
  enabling hosted account login. The passphrase stays in secure local storage,
  the lock is off by default, and Firebase-backed account scaffolding remains
  gated for future Loom-owned account work.
- Disabled the inherited browser-based account signup, sign-in, and billing
  redirects in auth and settings surfaces so local-only Loom builds no longer
  send users into hosted Warp account flows while Loom-owned local user and
  credential-vault support is still being designed.
- Bumped the Loom public development version to `v0.1.2` across app metadata,
  About-page fallback text, macOS plist metadata, Windows installer/resource
  defaults, Gitea release-build tag, and release docs after this week's
  upstream-alignment pass.
- Clipped inline-menu headers so trailing header controls no longer overflow
  the pane bounds in narrow split panes.
- Claude harness config seeding now respects `CLAUDE_CONFIG_DIR`, so
  worker-scoped runs write `.claude.json` and settings into the configured
  Claude config directory instead of always targeting the home directory.
- Added a "Show containing folder" tooltip action for detected terminal file
  links, alongside the existing open-file actions.
- Fixed terminal background inference so transient tmux status line colors do
  not leak into alternate-screen background rendering.
- Fixed the unsaved changes dot not appearing in the single-tab code editor
  pane header, and ensured the header re-renders when only the unsaved state
  changes.
- Updated the command palette file picker to use the full available row width
  for file paths and fixed start-side ellipsis clipping so long parent paths
  no longer overlap the leading ellipsis when truncated.
- Guarded repository-detection lookups in the AI context menu and new-session
  worktree sidecar so non-`local_fs` and WASM builds no longer reach the
  `DetectedRepositories` singleton where it is not registered.
- Updated the Debian package repository maintainer scripts to respect existing
  `.sources` entries and write the repo config in DEB822 format when first
  installing, avoiding duplicate apt source entries after systems modernize
  away from legacy `.list` files.
- Reduced synchronous work when opening the command palette file picker by
  moving zero-state file ranking into the existing async search path with
  chunked yields, so large file sets no longer block the initial open as long.
- Reduced unnecessary Code Review startup git work by deferring diff metadata
  refresh and watcher-triggered invalidations until the panel is actually
  opened, while still preserving on-demand loads when the pane becomes active.
- Reduced unnecessary repo-menu startup work by deferring `/open-repo` query
  execution until the inline repos menu is actually opened, avoiding eager git
  summary commands for every persisted workspace when terminal tabs are
  constructed.
- Fixed the Linux OSS desktop launcher entry so the packaged Loom OSS menu item
  now targets `warp-terminal-oss`, matching the actual Debian/RPM/Arch wrapper
  name while preserving the existing AppImage rewrite path.
- Continued the 2026-05-16 curated upstream intake on
  `rustcor/upstream-curated-2026-05-16-pass-01`: adopted upstream fixes for
  soft-wrapped glyph indices, CLI-agent full-frame redraws, MCP capability
  discovery, Code Review repo retention, and file-based MCP cloud-scan wait
  handling. Adapted the MCP wait-set follow-up to Loom's managed-config path
  model so global Warp MCP installs still auto-start from the watched home-root
  config location. Focused validation passed for each landed slice, including
  `cargo test -p warp file_based_manager --lib`.
- Cleaned the remaining Windows packaging noise by teaching
  `generate_settings_schema` to recognize the `local` channel explicitly,
  clarifying `self_cell` licensing in `about.toml`, and bumping the pinned
  release `cargo-about` install to `0.9.0` with its CLI feature so bundled
  license generation no longer trips over deprecated GPL identifiers in
  vendored sources. Added a manual Windows release QA checklist covering
  install, first-launch, local-first AI, and uninstall/signoff expectations.
- Clarified the Loom × RustyKey product boundary in planning docs: RustyKey is
  now explicitly documented as the authority for host metadata, invite/admin
  tags, discovery-derived tags, service summaries, policy, grants, and audit,
  while Loom stays focused on host-aware operator UX, launchers, approvals,
  and agent context built on top of RustyKey MCP and managed-session surfaces.
- Cleaned random agent/loading tips so local-first AI, BYOK, CLI-backed
  providers, and explicit hosted/cloud collaboration stay clearly separated in
  user-facing copy without removing the internal Oz CLI/cloud-agent plumbing.
- Established `main` as the Loom product integration branch in the local Gitea
  repo and updated Codex/upstream-sync guidance to treat `master` only as the
  upstream open-source base reference. Followed through across README,
  contributor/Claude guidance, CI branch filters, issue-template links, and
  in-app documentation URLs so current workflow surfaces no longer point at the
  retired local-AI feature branch.
- Bumped the Loom public development version to `v0.1.1` across app metadata,
  About-page fallback text, macOS plist metadata, Windows installer/resource
  defaults, Gitea release-build tag, and release docs. Loom uses the patch
  number to track weekly upstream-alignment and minor maintenance releases.
- Added `script/loom/bump_version.ps1` so future Loom version bumps update the
  known release surfaces consistently, with dry-run and check-only modes.
- Simplified the quick settings gear menu to local-safe entries only: Settings,
  Keyboard Shortcuts, View Loom logs, and Slack. Hid the hosted signup/upgrade
  entries, feedback/docs links, and What's New links until Loom has native
  account and documentation surfaces.
- Cleaned the Windows installer surface for Loom: packaged executables and
  PATH helper scripts now use `loom*` names, installer registry/AppUserModelID
  values use Rustcor/Loom identifiers, the single-instance mutex is Loom-named,
  and inherited Warp installer wizard artwork was removed pending Loom-specific
  replacements.
- Curated the first P0 upstream intake batch on
  `rustcor/upstream-p0-curated-2026-05-08`, cherry-picking security,
  terminal/input, IME, repo/git chip, linked-worktree, and CLI-agent
  permission-state fixes without merging the full upstream branch. Deferred the
  upstream OSS `.desktop` launcher change until Loom packaging command names are
  reviewed. Validation: `cargo fmt --check`, `cargo check -p warp`, and
  `cargo test -p warp open_file_command_converts_wsl_paths_to_host_paths`.
- Extended the curated upstream intake with low-blast P1 security/stability
  fixes: `actix-http`, `diesel`, and `rand` security updates; Page Up/Down
  prompt scrolling; Code Review PR lookup throttling; `.command` and AI
  code-fence syntax highlighting; narrow-pane warping chip clipping; MCP slash
  command label clarity; inline image-extension handling; and stale agent-event
  retry hardening adapted to Loom's `orchestration_event_poller`. Deferred MCP
  auto-spawn until it has explicit local-first controls and skipped obsolete
  spawned-agent card indentation code that no longer exists in Loom's tree.
- Added upstream-sync process scaffolding for recurring decisions: no-no zone
  definitions, a machine-readable deferral ledger with an audit script,
  an inspirations log for upstream ideas we should not directly merge, and an
  idempotent Loom branding helper with dry-run and reverse-preview modes.
- Continued the curated upstream pass with smaller non-hosted follow-ups:
  C++ header syntax highlighting, terminal Meta/Option key escape fixes, CLI
  `--version` support, agent history-menu event gating, and Directory Tab
  Colors in the default build. Promoted remaining earlier prose-only deferrals
  into `deferrals.toml` with clearer revisit triggers and captured selected
  no-no-zone ideas in `inspirations.md`.
- Completed triage for the remaining brief-listed UI polish candidates by
  marking obsolete upstream patches whose target code paths no longer exist in
  Loom: orchestration pill avatar sizing, stale orchestration hover-card hiding,
  and the old white cloud status-badge background.
- Locked the remaining upstream deferral decisions: left the Linux desktop
  `Exec=` packaging item open, rejected hosted/Oz credential and run-cloud
  patches as direct merges, and promoted accepted ideas into
  `ops/upstream-intake/future-work.md` with P0/P1/P2 priorities, Loom intent,
  and success criteria.
- Phase 4 skeleton: orchestration::conductor_routing module with
  `EscalationDecision` enum and `ConductorRoutingConfig`. Feature is
  off by default; dispatcher hook in `ai::agent::api::impl` is in
  place but no behavior change yet. The MCP-wire slice will turn the
  hook on. See `specs/conductor-first-class-integration/PHASE4-TECH.md`.
- Ran a hot-spot QA/doc alignment pass over the upstream-intake, branch,
  installer, quick-settings, versioning, GitNexus, local-model, CLI-backend,
  and Conductor surfaces. CI now treats `main` as the active Loom branch only;
  `master` remains a historical upstream-base snapshot. Deferral audits now
  support a `last_reviewed_upstream` watermark so reviewed-but-open deferrals
  only re-alert when upstream moves again.
- Updated working guidance for the weekly upstream cadence: normal Loom work
  only updates `origin/main`, while upstream checks move to a Friday intake
  lane after the public project's usual Thursday update cadence. Intake docs now
  describe curated cherry-pick/adaptation branches instead of full upstream
  merges.
# Development Changelog

Changes made on Loom's `main` branch relative to the upstream open-source base.

---

## 2026-05-08 - Upstream sync dry-run process

### Summary

- Added `ops/upstream-intake/` as the standalone home for the upstream intake process, separate from application code.
- Added a PowerShell upstream report helper that captures merge base, upstream commit/file counts, overlap files, dry-merge conflicts, recent commits, upstream `CHANGELOG-*` entries, priority scoring, subject-based important-change signals, high-risk path history, and a human-friendly decision brief.
- Added an intake plan template so each upstream sync can be scoped by priority, subsystem, expected Loom outcome, and validation before code review starts.
- Created `rustcor/warp-upstream` as a Gitea pull mirror of the public Warp repository, configured for 12-hour GitHub syncs, and documented the preferred remote layout.
- Updated Codex guidance so upstream audits happen through the scheduled intake lane, with explicit high-conflict areas for Loom's local-first AI, provider routing, MCP, orchestration, settings, onboarding, and branding work.

---

## 2026-05-07 - Loom forward-facing sanitation pass

### Summary

- Continued the surface-brand cleanup across repo docs, CI workflows, Settings, onboarding/help text, update prompts, shell-integration copy, issue links, CLI telemetry descriptions, and local-provider environment guidance.
- Added `script/loom/*` CI helper wrappers so Gitea workflow labels and commands no longer expose inherited package names except where Cargo package names remain required.
- Switched primary local AI and wsky-distiller environment variables to `LOOM_*` names while preserving legacy `WARP_*` fallbacks for existing users.
- Replaced the inherited app-channel icon assets with the Loom icon artwork across Windows/Linux bundle icons, macOS DockTile resources, and About/auth/welcome logo surfaces.
- Replaced the inherited Oz/ambient agent glyphs with Loom scarab icons while preserving the existing monochrome icon rendering pipeline.
- Set the public development version to `v0.1.0` across Windows resource metadata, README/docs, and Gitea release-build artifacts.
- Left compatibility identifiers in place where they are still functional contracts: Cargo package names, `.warp` config paths, `WARP.md`, protocol/internal enum names, and inherited CLI plugin package IDs.

---

## 2026-05-07 - Settings cleanup and runtime decoupling notes

### Summary

- Cleaned repository-facing docs and issue templates so the active project
  surface reads as Loom and avoids hosted signup/support links.
- Fixed Gitea CI/CD release-script drift after the Loom rename: Linux and Windows bundle scripts now use `net.rustcor.Loom*` app IDs/names, release workflow boolean inputs tolerate Gitea string values, and CI-executed shell scripts are pinned to LF line endings.
- Removed remaining hosted signup/referral settings surfaces: Account now shows a local-account placeholder, Billing no longer renders an anonymous signup CTA, the Referrals settings page/menu/action stack is gone, and Loom Drive is a local-shares/cloud-services placeholder without hosted signup links.
- Exposed the two legacy bundled reward themes in the theme picker with neutral local names so they can be previewed without the removed referral unlock path.
- Added a lightweight open-model-platform follow-up for decoupling Loom's neutral agent runtime from the legacy proprietary `Oz` hosted harness naming and UI surfaces.
- Updated the account-free AI docs to reflect current onboarding, Settings cleanup, hosted-service boundaries, and Loom Drive's local-share placeholder state.

---

## 2026-05-06 - Loom local-first onboarding

### Summary

- Reworked the new onboarding path around Loom branding and local-first setup: welcome, intention, helper, and completion copy no longer point users at inherited hosted-account/hosted-AI language.
- Removed the hosted model/upgrade setup slide from the new onboarding path so users choose intent, feature surfaces, CLI/local helper defaults, and theme, then enter the app directly.
- Kept account-backed Loom Drive opt-in during onboarding instead of enabling it by default for the AI workspace, avoiding a post-theme login requirement unless the user explicitly selects that surface.
- Changed onboarding defaults so choosing the AI workspace no longer enables the hosted Loom assistant automatically; local models, BYOK providers, CLI agents, and hosted cloud escalation are configured explicitly from Settings after setup.
- Split local/BYOK AI enablement from hosted-login requirements so choosing the AI workspace enables the app's AI surfaces, local model routing, and active helper defaults without forcing hosted signup.
- Replaced the anonymous settings-page signup CTA with the normal global AI switch so local-first users can enable or disable AI without leaving Loom.
- Fixed the first post-onboarding workspace so direct session launches honor the Agent default instead of landing local-first users in a plain terminal.
- Replaced the terminal-only theme footer's hosted Terms copy with a local privacy note and changed onboarding completion labels to "Start Loom".
- Documented that the current `/remote-control` entrypoint remains a hosted shared-session feature requiring account-backed identity, with a separate local remote-control plan under `specs/local-remote-control/`.
- Removed the hosted remote-control footer/slash-command surface from the default build so local-first users do not see a disabled login-only chip while the local backend is still planned.

---

## 2026-05-06 - Local-first provider routing Phase 3 start

### Summary

- Started Phase 3 with a helper-surface routing audit across Active AI, Next Command, shared block titles, AM-query prediction, git-writing/code-review helpers, command search, and workflow metadata.
- Added focused Local Active AI request-shaping tests for prompt suggestions, AM-query prediction, and code-review content so helper parity has direct coverage alongside the existing Next Command, shared-title, command-search, and workflow-metadata coverage.
- Added a provider-neutral local tool capability regression test covering MCP resource/tool access, computer-use approval/action tools, orchestration tools, and GitNexus wrappers. Native BYOK provider schemas continue to derive from the same Loom tool bridge.
- Audited local subagent startup and documented that Loom-native child panes inherit the parent terminal view's active AI profile plus effective base model before the child conversation starts.
- Added first-class CLI helper routing for Claude Code, Codex, and Gemini CLI. Loom invokes Claude Code in bare print mode with tools disabled, no slash commands, no session persistence, and a bounded timeout; Codex uses `codex exec` with read-only sandboxing, no approvals, ephemeral sessions, skipped execpolicy rule loading, and a bounded timeout for helper calls; Gemini uses headless JSON plan mode with a bounded timeout for helper calls. Main Codex routing moved to modern non-interactive `codex exec`, and main Gemini subprocess routing uses headless JSON plan mode while higher-trust Gemini autonomy remains an explicit terminal/harness path.

---

## 2026-05-06 - Local-first provider routing Phase 2

### Summary

- Added a Provider readiness section to AI settings so local models, BYOK providers, CLI providers, and hosted cloud status are visible together before a user picks or sends through a model path.
- Renamed hosted model fallback copy to Cloud escalation fallback and clarified that it applies to BYOK errors and hosted credit usage, while local/BYOK setup remains independent.
- Updated the in-progress fallback status copy to say Cloud escalation, show the selected and fallback model names when known, and call out hosted credit/provider-processing impact.
- Added a profile-level cloud escalation fallback override. Existing profiles inherit the global setting, while edited profiles can explicitly allow or block BYOK/provider fallback to hosted cloud models.
- Kept cloud escalation off by default and routed hosted requests through the active profile's resolved fallback policy so fallback requires an explicit global default or profile override.
- Enriched fallback status provenance so the in-progress banner can show source provider/model, target provider/model, primary-provider-error reason, and hosted credit/provider-processing impact when local model metadata can resolve it.
- Centralized cloud escalation resolution and clarified that the setting only gates BYOK/provider fallback; explicitly selected hosted models remain available as deliberate cloud choices.
- Extracted provider-readiness status text into tested helpers covering local, BYOK, CLI, hosted, setup, fallback, and hosted-credit states.
- Updated the local-first provider-routing phase docs to mark readiness, language cleanup, profile-aware fallback policy, and fallback provenance complete.

---

## 2026-05-05 - Local-first provider routing Phase 1

### Summary

- Completed the Phase 1 inventory for local-first provider routing, including a provider-route matrix and server API call classification under `specs/local-first-provider-routing/`.
- Cleaned user-facing AI copy so hosted cloud agents, hosted credits, hosted model fallback, and hosted-plan gates are described explicitly instead of making cloud inference feel like the default path.
- Centralized model picker disable/readiness handling so execution profiles, inline model search, and hosted cloud agent model menus distinguish hosted plan gates from BYOK setup gaps and provider outages.
- Audited prompt-template, system guidance, and telemetry-facing surfaces; compatibility event names and inherited internals remain stable, while user/log-facing language now points to Loom/local-first/hosted concepts.

---

## 2026-05-05 - Loom surface rebrand

### Summary

- Renamed the fork's surface product identity from Loom's predecessor names to **Loom** across app display names, About copy, prompts, MCP guidance, docs, CI labels, release artifact labels, and theme display names.
- Renamed the local-first default theme from Loom Bridge's previous branding to **Loom Bridge** and the classic compatibility theme to **Loom Classic** while preserving the same palette and default look.
- Updated bundle metadata and Linux desktop metadata to use Rustcor/Loom-facing names and identifiers where this fork owns the packaging surface.
- Added vendor-agnostic AI planning notes for turning remaining deep hosted-model integrations into explicit local/BYOK/provider-template paths.
- Added a phased local-first provider-routing plan under `specs/local-first-provider-routing/` so the vendor-agnostic AI lane can be tracked without removing cloud options.

---

## 2026-05-05 - Conductor integration planning

### Summary

- Researched the Rustcor Conductor project and scoped it as a first-class local orchestration fabric, not a generic MCP gallery preset.
- Added product and technical specs under `specs/conductor-first-class-integration/` for read-only detection, local MCP setup, status surfacing, raw MCP guidance, source-of-truth boundaries, and later wrapper/presence phases.
- Added the first production slice for Conductor: a built-in local MCP preset, Conductor-aware MCP descriptions, local model guidance, read-only runtime/config/MCP status modeling, a settings status card with a copy-command action, and feature docs.

---

## 2026-05-05 - GitNexus integration scope

### Summary

- Added friendly GitNexus wrapper tools for local OpenAI-compatible and native BYOK models. `list_indexed_repositories`, `find_related_code`, `get_symbol_context`, `analyze_code_impact`, and `detect_change_impact` are exposed only when a GitNexus MCP server is present, require the server id, and translate back into the existing MCP `CallMcpTool` action.
- Hardened feature-gated GitNexus indexing with a 30-minute timeout, timeout output, richer startup context, and explicit timeout failure summaries while keeping registry refresh tied to normal status-card re-rendering.
- Follow-up QA hardened GitNexus cancel/timeout shutdown against process-exit races and aligned docs/spec wording with the implemented wrapper behavior.
- Researched current GitNexus install, indexing, storage, multi-repo, MCP tool, and MCP resource behavior.
- Promoted the repo-intelligence lane from Network Shares side notes into dedicated product and technical specs under `specs/repo-intelligence-providers/`.
- Chose an MCP-first GitNexus slice: install/status UI first, explicit manual indexing, no automatic `gitnexus setup`, no silent repository mutation, and no replacement of Loom's native `search_codebase` path.
- Added GitNexus as a Loom-local built-in MCP gallery option. The preset installs the documented `npx -y gitnexus@latest mcp` stdio server command, shows safety/setup instructions in the install modal, and keeps repository indexing/manual setup outside automatic app behavior.
- Added a read-only GitNexus repo intelligence status card to MCP settings. It checks Node/`npx` PATH availability, reports GitNexus MCP install/running/tool-discovery state from the existing MCP manager, inspects `~/.gitnexus/registry.json` without launching GitNexus, and distinguishes missing, unreadable, invalid, empty, indexed, and current-repo-not-indexed registry states.
- Added a copy action for `npx gitnexus analyze` on the GitNexus status card so users can index the current repository deliberately from a terminal without Loom auto-running mutating setup/index commands.
- Added a `gitnexus_mutating_actions` feature gate and surfaced its state in the GitNexus card. With the gate enabled, the card can run or cancel `npx gitnexus analyze` from the active repository root after a per-run confirmation and stream stdout/stderr into the settings UI; default builds remain copy-command only.
- Added honest indexing progress feedback for feature-gated GitNexus runs: a live elapsed timer, soft activity text, latest stdout/stderr line, retained output tail, output-line count, and stable completion/cancel/failure summaries.
- Added GitNexus-specific MCP context guidance so active GitNexus servers are usable by agents through the existing `call_mcp_tool` and `read_mcp_resource` path before native wrapper tools are introduced.
- Ran a focused QA cleanup over the local-first changes and fixed clippy findings in the GitNexus, local BYOK helper, provider protocol, execution-profile, and account-free onboarding paths.
- Defined follow-up phases for a repo-intelligence provider abstraction, optional native wrapper tools, and only-later provider-assisted native context after quality and permission parity are proven.

---

## 2026-05-05 - Loom project documentation cleanup

### Summary

- Rewrote the root project README, contributing guide, FAQ, and security policy so they describe Loom, Rustcor/Gitea development, and local-first AI instead of the inherited GitHub/Oz contribution flow.
- Kept upstream GitHub workflow files in place for optional future GitHub mirror/build compatibility while clarifying that active Loom CI/CD lives under `.gitea/workflows`.
- Added a local Gitea setup checklist covering repository Actions, host runner labels, Linux/Windows/FreeBSD runner registration, macOS limitations, and first verification steps.

---

## 2026-05-04 - Gitea CI/CD foundation

### Summary

- Added native Gitea Actions workflows under `.gitea/workflows` so Loom no longer depends on upstream GitHub-specific CI definitions for the local-first branch.
- Added push and pull-request CI for Linux and Windows host runners, including lockfile metadata validation, formatting, desktop crate checks, and focused Loom theme regression coverage.
- Added an optional FreeBSD shared-crate check lane as a visibility pass for portable crates without treating BSD as a supported desktop-app build target.
- Added a manual release-build workflow for Linux AppImage output and Windows binary output using the existing platform bundle scripts.
- Documented expected Gitea runner labels, host prerequisites, artifact scope, and the macOS limitation: native signed/notarized macOS builds still need a macOS runner and Apple signing material.

---

## 2026-05-04 - Loom Bridge UI refresh templates

### Summary

- Reviewed the Loom Bridge UI kit handoff, React reference components, and `colors_and_type.css` tokens as the visual target for the app chrome refresh.
- Started the Phase 2 UI refresh on the Model Catalog surface using native UI primitives: accent rails, monospace section labels, tone-colored icons, and status pills for Local, BYOK, catalog, cached, quick-add, and saved-template states.
- Extended the Bridge treatment into the agent composer/footer strip with a theme-driven instrument surface, accent top rule, and pill-shaped contextual message chips while preserving the existing toolbar and button components.
- Added Bridge-style rails and compact status pills to Agent View entry blocks so restored, continued, cloud, and local agent conversations share the same instrument-card vocabulary.
- Polished the settings sidebar with a Bridge surface tint, accent rail, and bordered search field while leaving existing navigation behavior and button variants intact.
- Kept the implementation theme-driven through existing theme colors, surfaces, and ANSI semantic colors instead of copying hard-coded React styles or introducing one-off button themes.
- Updated the About page to render the Loom glyph/name directly, show Rustcor publisher and copyright copy, and align bundled app metadata copyright strings with the Loom fork identity.

---

## 2026-05-04 - Loom Bridge default theme

### Summary

- Adopted the reviewed `Loom Bridge` palette as the built-in default theme.
- Restored the original mint Adeberry palette as `Loom Classic` in the old `ThemeKind::Adeberry` compatibility slot for users who prefer that look.
- Updated the app theme labels, onboarding theme definitions, and onboarding theme-name aliases so default and classic themes appear consistently.
- Added regression coverage for the default theme and classic palette values.

---

## 2026-05-04 - Local helper QA polish

### Summary

- Ran a focused QA pass over the local-first AI additions, including Local Active AI helpers, local OpenAI-compatible tool bridging, model discovery, models.dev catalog parsing, native BYOK provider routing, LLM model-pool readiness, and AI settings coverage.
- Tightened Local Active AI prompt truncation so git-diff prompts still mark `[diff truncated]` while shared terminal block title prompts now mark `[output truncated]`, avoiding misleading prompt content when local helper models see terminal output.
- Hardened workflow command metadata parsing to drop blank argument names returned by local/BYOK models before they can render as empty workflow argument chips.
- Added regression tests for both QA fixes.

---

## 2026-05-04 - Loom surface rename polish

### Summary

- Standardized app-facing brand copy on `Loom` casing across bundle names, embedded plist display names, Windows resource metadata, Linux desktop entries, About/license output, agent labels, onboarding copy, settings descriptions, telemetry/privacy copy, local model tool prompts, and "Open in Loom" UI actions.
- Retuned the default theme into an `Loom` console palette. The stored `ThemeKind::Adeberry` variant remains for settings compatibility.
- Refreshed the docs index and feature guides so the branch-level delta from the upstream base is explicit: local-first AI, local tool parity, account-free usage paths, CLI backends, WSKY Distiller, Loom branding/theme, and Network Shares planning.
- Kept internal crate/module names, binary names, URL schemes, inherited environment variables, and persistent compatibility strings stable to avoid a deep protocol/storage migration.

---

## 2026-05-04 - Repo Intelligence planning

### Summary

- Scoped Repo Intelligence Providers as adjacent planned work beside Network Shares.
- Identified GitNexus as the first candidate provider because it exposes an MCP repository knowledge graph with symbol context, related-code lookup, code-impact analysis, execution-flow analysis, file history, commit analysis, and branch comparison.
- Kept the provider lane separate from Network Shares v1: Network Shares remains the filesystem-backed sharing surface, while Repo Intelligence Providers become optional local-first code understanding tools.
- Chose an MCP-first integration path so GitNexus can use Loom's existing MCP discovery, permissions, tool calls, and local/cloud model parity before any native replacement work.
- Deferred provider-assisted `search_codebase` until explicit provider tools are proven reliable, fast, and permission-safe against Loom's native codebase index.
- Documented how Network Shares can store portable provider config and shared notes while keeping provider indexes machine-local by default unless a user explicitly opts into share persistence.

---

## 2026-05-04 - Open model research and Local AI endpoint normalization

### Summary

- Reviewed provider, prompt-template, active-AI, and models.dev roadmap/code paths from adjacent open model work for ideas worth adapting to Loom.
- Borrowed the low-risk endpoint-normalization pattern for Local AI: shorthand endpoint values such as `localhost:11434` or `http://localhost:11434` now normalize to the OpenAI-compatible `/v1` base path before discovery and chat requests.
- Started the Active AI parity lane by routing Next Command, natural-language prompt autosuggestions, and Prompt Suggestions LLM fallbacks through Local AI when local AI is enabled or the active base model is local-prefixed. History, completer, and static prompt suggestions still run first; cloud is used only when no local active-AI config is available.
- Added a quality-preserving Relevant Files fallback for local/offline repo awareness. Full-source codebase embeddings still run first; outline-based searches now use deterministic local path/symbol ranking when Local AI is active or the app is offline, and cloud ranking failures degrade to the same local ranker instead of surfacing as a hard search failure.
- Routed code-review git-writing helpers through Local AI when available. Commit-message drafts and PR title/body generation now use the active local OpenAI-compatible endpoint before falling back to the existing Loom AI path, while PR creation keeps the `gh pr create --fill` fallback if generation fails or returns empty content.
- Added the Open Model Platform specs for the remaining high-value open-model lane: provider catalog quick-add, native provider routing, profile-level Active AI model routing, and editable prompt templates.
- Added execution-profile model controls for Active AI and Next Command. Active AI covers prompt autosuggestions, Prompt Suggestions, Relevant Files fallback, and git-writing helpers; Next Command covers inline command completion and zero-state command suggestions. Both inherit the base model when unset and clear independently if a selected model disappears.
- Added a models.dev catalog foundation for provider/model quick-add. The new data layer can fetch, parse, cache, and search `https://models.dev/api.json` metadata, including provider/model names, IDs, tool-call/reasoning flags, context/output limits, modalities, and cost fields.
- Added a Model Catalog in AI settings. It loads cached models.dev metadata, refreshes from the catalog on demand, searches provider/model metadata, renders capability cards, and quick-adds supported setup paths: local providers prefill Local AI endpoints, while OpenAI/Anthropic/Google results enable local API-key setup and open provider docs.
- Added non-secret provider templates for Model Catalog quick-add. Selected provider/model setup metadata is saved in private user preferences, deduped by provider/model/kind, rendered back in the catalog UI as a local setup record, and used by the native provider router when the template is ready.
- Added explicit provider protocol metadata for the native-provider lane. Provider templates can now remember whether a catalog selection should route through OpenAI Responses, Anthropic Messages, Gemini native, DeepSeek Chat, Ollama OpenAI-compatible, or generic OpenAI-compatible protocol handling. Quick-add support also recognizes DeepSeek, OpenRouter, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere as BYOK setup targets.
- Added a native provider request planner. The planner turns explicit provider templates into non-secret wire plans and protocol-specific JSON request bodies for Anthropic Messages, Gemini Generate Content, DeepSeek Chat Completions, OpenAI Responses, and OpenAI-compatible chat completions, selects matching secure-store keys for supported BYOK providers, prepares redacted executable HTTP request shapes with explicit setup errors, executes prepared requests through a standalone async helper, then parses the matching text response shapes. It keeps the adapter work protocol-explicit and testable before broader user-facing dispatch changes.
- Expanded the local secure API-key store and settings UI for BYOK providers recognized by the Model Catalog: OpenRouter, DeepSeek, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere now have dedicated local credential fields alongside OpenAI, Anthropic, and Google/Gemini.
- Added default OpenAI-compatible base URLs for known BYOK catalog providers so quick-add templates for OpenRouter, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere are request-plannable without manual config edits.
- Centralized provider API-key alias and endpoint-readiness checks so native routing, saved-template cards, and model-picker readiness use the same provider metadata.
- Moved Model Catalog quick-add classification onto the same known-provider metadata, removing the separate UI provider allowlist for local-vs-BYOK setup.
- Added the first native BYOK routing surface. Saved API-key provider templates now appear in the Base Agent and Full Terminal Use model pools as explicit `byop:` model IDs, refresh immediately after Model Catalog quick-add, and are intercepted before cloud dispatch by a native provider path.
- Made saved BYOK picker entries readiness-aware. Entries are marked unavailable when API keys are disabled, a provider key is missing, or a provider endpoint cannot be planned, and key/toggle changes refresh the picker immediately.
- Added a dedicated BYOK setup-incomplete disable reason so model-picker tooltips point users to AI settings instead of describing setup gaps as generic unavailability.
- Wired native BYOK tool-call parity further. The native provider router translates Loom's Local AI tool schemas into OpenAI Responses, OpenAI-compatible chat, Anthropic Messages, and Gemini Generate Content request formats, parses each provider's returned tool-call shape into `{ id, name, arguments }`, routes compatible calls through the Local AI converter into Loom client-side tool calls, and preserves follow-up tool results in provider-native continuation formats when available.
- Added the prompt-template foundation for the Open Model Platform lane. Profile-adjacent templates can be stored locally for agent, Active AI, and Next Command prompt slots, rendered through the workspace Handlebars helper with allowlisted variables, and fall back to built-in prompts when templates are blank or reference disallowed variables. The execution profile editor now exposes local-only autosaving editors for those slots, and local agent, Active AI, and Next Command calls render the matching template with app-owned contracts appended afterward.
- Wired local Active AI and Next Command helper calls into prompt templates. Prompt Suggestions, prompt autosuggestion completion, git-writing helpers, and Next Command can now render the relevant profile template when using Local AI, while Loom appends the built-in JSON/output contract after custom text and falls back to built-in prompts for invalid templates.
- Wired the local main-agent system prompt into prompt templates with guardrails. The local OpenAI-compatible agent path renders the active profile's Agent system template, then appends Loom's required local-agent contract so tool schemas, approval behavior, and safety flow remain app-owned. Invalid templates fall back to the built-in local-agent prompt. Cloud agent system prompts remain server-owned and unchanged.
- Split the remaining open-model borrow list into three phases in `specs/open-model-platform/TECH.md`: stabilize landed foundations, polish existing parity, then reserve manual QA and net-new feature additions for the final phase.
- Started Phase 1 stabilization by removing broad dead-code suppressions from the new catalog, prompt-template, and native-provider foundations; trimming unused catalog fields; making test-only helpers explicit; tightening provider-template coverage for shared endpoint/key metadata; and refreshing stale docs language.
- Expanded Phase 1 loopback coverage for Local AI discovery and helper routing: local model discovery now verifies `/v1/models` normalization, bearer auth, and selectable `local:<model>` entries, while Local Active AI verifies OpenAI-compatible chat request shaping, prefix routing, prompt-template contract appending, and supported local model ID prefixes.
- Finished Phase 1 stabilization by adding profile model setter coverage for Active AI and Next Command selections and documenting the completed Phase 1 test/warning-clean baseline in the Open Model Platform tech spec.
- Started Phase 2 parity polish by routing Active AI and Next Command helper calls through selected saved BYOK provider templates before any cloud fallback, improving provider setup diagnostics, making catalog refresh failures keep cached metadata visible, and tightening models.dev capability labels/tests for the fields Loom consumes.
- Continued Phase 2 parity polish by routing shared block title generation and natural-language command search through the selected Active AI local/BYOK helper model before the existing Loom cloud path, with loopback coverage for the OpenAI-compatible request shapes and parsers.
- Closed Phase 2 code-level parity polish by routing workflow command metadata generation through the selected Active AI local/BYOK helper model before cloud, then auditing the remaining `AIClient`/`ServerApiProvider` call sites and classifying them as service/account surfaces or legacy AI Assistant dialogue rather than local-helper parity gaps.
- Left the remaining provider-router work as a separate scoped lane: manual provider entry, streaming, provider-specific reasoning controls, capability overrides, import/export polish, and manual QA.

---

## 2026-05-03 - Network Shares planning

### Summary

Added product and technical specs for a new local-first Network Shares area:

- Defines Network Shares as a separate filesystem-backed surface from cloud Loom Drive.
- Targets OS-mounted SMB/NFS shares, mapped drives, mounted volumes, and local folders without requiring a hosted account.
- Reuses Loom Drive concepts where they fit: typed shared assets, folders, status, import/export, conflict awareness, and AI context.
- Keeps Loom Drive cloud sync, team permissions, sharing links, and account-backed collaboration unchanged.
- Proposes a new `network_shares` module with local root settings, a filesystem scanner, optional `.loom` metadata, Drive-style rows, import/export adapters, filesystem-backed editor sources, and AI context integration.
- Leaves a planned bridge for Repo Intelligence Providers to use Network Shares for portable provider configuration, shared project rules, and exported notes without making file sharing depend on repository indexing.

---

## 2026-05-03 - Local AI settings UX polish

### Summary

Polished the Local AI settings section to better match the app's existing settings quality:

- Changed the default Local AI endpoint from `http://localhost:4000/v1` to Ollama's OpenAI-compatible default, `http://localhost:11434/v1`, matching the user-facing quick start.
- Replaced ad hoc local model and CLI backend bullet text with compact status cards using existing surfaces, borders, icons, and button themes.
- Wrapped long CLI binary paths inside status cards so the settings page remains readable on narrow panes.
- Added an explicit empty state when Claude Code or Codex CLI binaries are not detected.
- Updated Local AI copy to describe Ollama, llama.cpp, LM Studio, and generic OpenAI-compatible servers instead of implying the UI is Hermes-specific.
- Added setup cards that probe Ollama and llama.cpp default endpoints, show reachable models, and guide users through the install/start commands when no server is available.
- Added endpoint adoption and an Ollama install helper: detected servers with models can populate the actual Local model picker, and empty Ollama setups can browse the Ollama library, paste a model ID, run `ollama pull`, enable the default Ollama endpoint, and refresh discovery.
- Added Local AI prompt context parity for Loom-side resources: local models now receive current session metadata, attached context, selected text, files, project rules, git context, skills, MCP metadata, and tool-result follow-ups as prompt context, with secret redaction and truncation.
- Added a Windows fallback for the Ollama install helper so it can find the default per-user Ollama CLI install even when `ollama` is not on `PATH`.
- Added discovered Local AI models to the Full Terminal Use model pool as well as the Base Agent pool, so the inline Full Terminal Use tab and execution-profile dropdown can select Ollama/llama.cpp models.
- Added an OpenAI-compatible local tool-call bridge. Local models can now emit tool calls for shell commands, file reads, grep, file glob, codebase search, file diffs, MCP resource reads, and MCP tool calls; Loom converts them into the same client-side action messages used by cloud models so existing approval and execution paths stay in control. The bridge also accepts the Ollama/Qwen-style compatibility shape where the model returns a JSON tool request in assistant `content` instead of the standard `tool_calls` field.
- Expanded the local tool-call bridge with full-terminal-use helpers and local workflow tools: reading long-running command output, writing to long-running commands, transferring command control back to the user, reading skills, asking user clarification questions, and fetching conversation tasks.
- Added more client-owned local workflow mappings: prompt suggestions, new-conversation suggestions, open code review, init project, read/create/edit documents, and request computer-use approval.
- Added direct local computer-use action mapping. Local models can now emit `use_computer` calls for mouse, keyboard, wait, text-entry, scroll, and post-action screenshot requests; Loom exposes those tools only when the same computer-use capability gates used by cloud models are enabled, and execution still goes through Loom's client-side computer-use approval/executor path.
- Added Loom-native local orchestration mappings. Local models can now emit `start_agent` and `send_message_to_agent` tool calls when orchestration is enabled; Loom converts them to the same `StartAgent`/`StartAgentV2` and `SendMessageToAgent` actions used by cloud models, with local child agents inheriting the active Loom AI profile/model by default and optional local harness IDs available as an escape hatch.
- Added optional WSKY Distiller web-fetch support for local models. When web search is enabled and Loom can resolve `wsky-distill`/`wsky-render` or the upstream `distill`/`distill-render` binaries, local models can call `distill_web_page` or `render_web_page`; Loom converts those calls to read-only shell commands so distilled Markdown returns through the normal tool-result loop.
- Added bundled WSKY Distiller support for Loom packaging. Local web research tools now resolve packaged WSKY binaries from the app resource directory before falling back to `LOOM_WSKY_DISTILLER_DIR` or `PATH`, and `script/prepare_bundled_wsky_distiller.ps1` can build/copy the pinned `rustcor-foundry/wsky-distiller` binaries into `app/assets/bundled/wsky-distiller/<platform>/`.
- Started app-facing rename work from the upstream OSS identity to Loom by updating bundle names, package descriptions, Windows resource metadata, Linux desktop display names, and embedded macOS plist display names while leaving binary names and internal module names stable.
- Removed the Build-plan gate from the API Keys settings section. BYOK is now controlled by a local **Enable API keys** toggle, provider keys are no longer cleared when a workspace plan does not advertise BYOK, and request/model availability checks use the local toggle plus stored keys instead of billing metadata.
- Kept external engines such as Aider or GitNexus as a future adapter concept rather than hard-coding them into Local AI. They should be modeled as separate CLI/MCP backends if they add capabilities beyond Loom's native toolset.

---

## 2026-05-01 — Account-Free AI, CLI Backends, Local AI UI

**Branch:** superseded by Loom `main`; originally developed on `rustcor/local-ai-ollama-llamacpp`
**Commit:** `aee3d82`

### Summary

Removed the hosted-account requirement for AI features, added full settings UI for local AI, and introduced two new AI backends (Claude Code CLI and Codex CLI) that let users leverage existing subscriptions without raw API keys.

---

### Auth gate changes

**File:** `app/src/settings/ai.rs` — `AISettings::is_any_ai_enabled()`

Previously this function returned `false` for any anonymous/logged-out user, blocking all AI features. It now has two bypass conditions checked before the auth check:

```rust
if *self.local_ai_enabled { return true; }
if ApiKeyManager::as_ref(app).keys().has_any_key() { return true; }
```

This means local AI and BYO API key users get full AI access without signing in.

**File:** `app/src/settings_view/ai_page.rs` — `ApiKeysWidget::new()`

The API key input editors were previously gated on `is_any_ai_enabled && is_byo_enabled`, creating a chicken-and-egg problem (you couldn't enter a key because you had no key). Now gated on `is_byo_enabled` only.

---

### New settings

**File:** `app/src/settings/ai.rs` — added to `define_settings_group!`

Three new settings added for local AI configuration:

| Setting field | TOML key | Type | Default |
|--------------|----------|------|---------|
| `local_ai_enabled` | `local_ai.enabled` | bool | `false` |
| `local_ai_endpoint` | `local_ai.endpoint` | String | `http://localhost:4000/v1` |
| `local_ai_api_key` | `local_ai.api_key` | String (private) | `""` |

---

### Local AI backend

**File:** `app/src/ai/agent/api/local_llm.rs` *(added in prior commit `995d857`)*

Routes model IDs with `ollama:`, `llama.cpp:`, or `local:` prefix to an OpenAI-compatible `/chat/completions` endpoint. Also responds to `LOOM_LOCAL_AI_ENABLED` environment variable.

Model prefix routing:

| Prefix | Default endpoint |
|--------|-----------------|
| `ollama:<model>` | `http://localhost:11434/v1` |
| `llama.cpp:<model>` | `http://localhost:8080/v1` |
| `local:<model>` | Uses configured settings endpoint |

Env vars (`LOOM_LOCAL_AI_BASE_URL`, `LOOM_LOCAL_AI_MODEL`, `LOOM_LOCAL_AI_API_KEY`) override settings values.

---

### Subprocess CLI backends

**File:** `app/src/ai/agent/api/subprocess_llm.rs` *(new)*

Routes model IDs with `claude-code:` or `codex:` prefix to the corresponding installed CLI binary. The CLI handles its own authentication (Claude Pro/Max subscriptions, OpenAI subscriptions).

**Claude Code invocation:**
```
claude --output-format stream-json --print "<prompt>" [--model <model>]
```
Output: newline-delimited JSON; prefers `type=result` event, falls back to `type=assistant` text blocks.

**Codex invocation:**
```
codex --full-auto --quiet [--model <model>] "<prompt>"
```
Output: JSON `type=message` events or plain text.

Binary lookup uses the `which` crate for cross-platform PATH resolution. Missing binary produces a clear error message rather than a silent fallback.

**File:** `app/src/ai/agent/api/impl.rs`

Added dispatch block after the local_llm check:
```rust
if let Some(stream) = super::subprocess_llm::try_generate_multi_agent_output(&params).await {
    return Ok(Box::pin(stream.take_until(cancellation_rx)));
}
```

**File:** `app/Cargo.toml` — added `which = "4.4.2"`

---

### Settings UI

**File:** `app/src/settings_view/ai_page.rs` — `LocalAIWidget`

Added auto-detection of installed `claude` and `codex` binaries using `which::which()` at widget construction time. Results are stored in a `Vec<DetectedCLI>` and rendered in the Local AI settings section with:
- Display name
- Model prefix syntax (`claude-code`, `claude-code:<model>`, etc.)
- Resolved binary path

Anonymous-user messaging now points users to hosted cloud AI, Local AI, or API keys without naming the upstream provider surface.

---

### Onboarding

**File:** `crates/onboarding/src/slides/intro_slide.rs`

Added **"Continue without account"** link to the intro slide. Clicking it calls `model.skip_to_local_setup()`.

**File:** `crates/onboarding/src/model.rs`

Added `skip_to_local_setup()` method that sets the step to `ThemePicker` (new flow) or `Project` (legacy flow), bypassing all account-centric slides.

---

## Prior commits on this branch

### Browser Shell follow-up — top-left SRE console entry

- In Browser Shell builds, the second top-left toolbar control now opens a
  right-side SRE Console instead of duplicating the left panel toggle.
- The SRE Console is non-persisted, mutually exclusive with the Browser Shell
  Mission panel, and starts with Active context, provider readiness, and
  diagnostics sections fed by existing local state.

### `0eb9c0a` — fix(local-ai): add missing Setting trait import; clean up unused imports

Minor build fix following the initial local AI settings integration.

### `205bd7b` — feat(local-ai): full frontend integration for local AI / Hermes sidecar

Settings UI for local AI endpoint and model configuration.

### `995d857` — Add local AI backend for Ollama and llama.cpp

Initial `local_llm.rs` backend with OpenAI-compatible HTTP client, environment variable support, and model prefix routing.
