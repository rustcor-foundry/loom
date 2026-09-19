# Windows Release QA

Use this checklist for manual signoff on a candidate `stable` Windows installer.
The goal is to confirm that Loom installs cleanly, launches without account
lock-in, and preserves the local-first experience shipped in recent changes.

## Test setup

- Install from a freshly built `LoomSetup.exe` artifact.
- Prefer a clean Windows user profile or a machine where Loom/Warp is not
  already installed.
- If a previous build is present, uninstall it first and confirm the install
  directory and Start Menu entry are removed before continuing.

## Installer checks

- The installer name is `LoomSetup.exe` and the app name shown in the wizard is
  `Loom`.
- The installer completes without requiring sign-in, account creation, or any
  hosted-only gating.
- Default install flow succeeds without manual workarounds.
- Start Menu and desktop shortcuts, if selected, are created with Loom naming.
- The installation path and Add/Remove Programs entry use Loom branding rather
  than Warp branding.

## First launch checks

- Loom launches successfully from the installer finish action.
- Loom launches successfully from the Start Menu after the installer exits.
- Only one main app window opens and it stays running.
- No CLI help text or console-only behavior appears when launching the GUI app.
- The final onboarding/auth screen thanks the user for using Loom and makes the
  cloud connection optional.
- The skip path continues into the app successfully.

## Local-first product checks

- Core terminal functionality works without signing in.
- Local AI and BYOK setup remain accessible without an account.
- The AI settings page exposes NVIDIA as a named provider.
- The AI settings page still allows a manual OpenAI-compatible provider with
  endpoint, model, and API key fields.
- Saved manual provider settings persist across an app restart.
- Local/CLI-backed providers remain selectable without any hosted account gate.

## Packaging and branding checks

- The installed executable is Loom-branded for the stable channel.
- Window title, Start Menu entry, and Add/Remove Programs entry all say `Loom`.
- No `LoomLocal`, `Warp`, or mismatched channel naming is shown in the stable
  installer flow.
- Third-party license output is bundled successfully during packaging.
- Packaging logs are free of known avoidable warnings, including the old
  `Unknown channel 'local'` schema warning.

## Upgrade and uninstall checks

- Installing a newer stable build over an existing stable install succeeds.
- User settings needed for normal reuse persist across an upgrade.
- Uninstall removes the main app registration cleanly.
- After uninstall, Loom no longer launches from the Start Menu shortcut.

## Signoff

Record the following with each candidate:

- Installer artifact path and timestamp
- Git commit under test
- Windows version / environment used for QA
- Pass/fail result for each section above
- Any follow-up issues required before release
