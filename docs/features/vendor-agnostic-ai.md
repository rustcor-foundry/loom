# Vendor-Agnostic AI Direction

Loom should behave as a provider-neutral frontend for terminal, coding, browser/computer-use, MCP,
and orchestration workflows.

## Current Direction

Loom already supports several non-hosted paths:

- Local AI through Ollama, llama.cpp, and generic OpenAI-compatible endpoints.
- Native BYOK provider templates for OpenAI, Anthropic, Google/Gemini, DeepSeek, OpenRouter, Groq,
  Together, Alibaba/Qwen/DashScope, xAI, Mistral, Cohere, and OpenAI-compatible providers.
- CLI backends such as Codex.
- MCP tools such as GitNexus, Conductor, and custom local servers.

Cloud providers remain first-class options, including Loom-hosted cloud models where available, but
they should not be the invisible default. Loom's default posture is local-first: local models and
locally configured BYOK/CLI providers should be tried and explained before any hosted escalation.
When cloud is used, the escalation path should be explicit, user-visible, and tied to a named
provider/profile choice.

## Provider Priority

Provider routing should follow a clear local-first order:

1. **Local models**: Ollama, llama.cpp, LM Studio, or another local OpenAI-compatible endpoint.
2. **Local credentials for external providers**: BYOK provider templates with keys stored locally.
3. **CLI-backed providers**: Codex, Claude Code, Aider, or other authenticated local CLIs.
4. **Explicit cloud escalation**: Loom-hosted or other hosted provider fallback only when the user
   selected it, enabled it for a profile, or approved it for the current request.

Escalation should never be silent. The UI should make clear which provider handled the request, why
fallback happened, whether local options were unavailable, and whether credits or hosted account
quotas may be consumed.

## Product Boundary

Loom owns:

- UI, panes, terminal execution, approval gates, and tool result rendering.
- Model/profile selection and provider readiness.
- Local credential storage and redaction.
- Tool schemas and conversion into Loom client-side actions.

Providers own:

- Model inference.
- Provider-specific request/response protocols.
- Provider account billing and quotas.

No provider should get hidden access to tools or context that a local or BYOK provider cannot use
through the same Loom-controlled contract.

Cloud-specific collaboration features such as Loom Drive, session sharing, teams, account sync, and
hosted cloud agents can remain available. They should be modeled separately from the inference
provider path so local/BYOK AI does not inherit cloud-account requirements by accident.

## Follow-Up Work

1. Inventory remaining hosted-model assumptions in settings, prompts, docs, and server API routing.
2. Convert hosted-model fallback behavior into explicit provider/profile choices where possible.
3. Keep provider API keys local and clearly separated by provider.
4. Make unavailable providers show setup/readiness messages instead of upsell gates.
5. Keep cloud sync/account features optional and separate from default model execution.
6. Preserve the same tool-call path for local, BYOK, cloud, CLI, and MCP-backed models.

Detailed phased planning lives in
[`specs/local-first-provider-routing`](../../specs/local-first-provider-routing/PRODUCT.md).

## May 2026 Readiness Notes

The May 2026 local-readiness QA pass found the core local-first gates in good
shape:

- Onboarding no longer requires a hosted account for agent-first setup unless
  the user opts into account-backed surfaces such as Loom Drive.
- `AISettings::is_any_ai_enabled` treats Local AI and locally stored BYOK keys
  as enabled paths before checking hosted auth state.
- Active AI helper paths can use local/BYOK models for Next Command, prompt
  suggestions, natural-language command search, shared block titles, workflow
  metadata, relevant-files fallback, and git/code-review writing helpers.
- Settings readiness copy separates Local AI, BYOK providers, CLI providers,
  hosted models, hosted credits, and cloud escalation fallback.
- Random agent/loading tips were cleaned so hosted Oz/cloud workflows are not
  presented as the default path for local-first users.

Follow-up items from that pass:

- Internal enum and compatibility names such as `WarpAgent`, `warp_drive`, and
  Oz CLI/cloud-agent module names still exist. Treat these as compatibility
  debt unless they leak into user-facing local-first flows.
- Hosted/cloud agent setup, session sharing, schedules, secrets, and web app
  affordances should remain explicitly account/cloud scoped and should not gate
  Local AI, BYOK, CLI-backed providers, MCP, GitNexus, or Conductor.
- Keep `protoc` setup discoverable for local QA. On this checkout,
  `cargo test -p onboarding` passes when `PROTOC` points at
  `.ci-tools/protoc-25.1/bin/protoc.exe`.
- Continue using focused regression filters for local-readiness checks:
  `cargo test -p warp local_active_ai`, `cargo test -p warp readiness`, and
  onboarding with the local `PROTOC` path.
