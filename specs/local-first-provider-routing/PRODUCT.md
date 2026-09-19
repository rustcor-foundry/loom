# Local-First Provider Routing

## Summary

Loom should treat local models as the default AI path, external BYOK and CLI providers as first-class configured providers, and cloud models as explicit escalation paths. Cloud options stay available, but Loom should never make hosted inference feel like the invisible default.

## Problem

The fork now supports local AI, BYOK providers, CLI backends, and hosted/cloud paths, but some UI copy, readiness checks, fallback behavior, and deep agent assumptions still imply that hosted cloud inference is the center of the system. This makes Loom feel less vendor-agnostic than its actual capabilities and makes it harder for users to understand when a request may leave their machine.

## Goals

1. Make provider priority understandable: local first, user-configured BYOK/CLI next, cloud escalation only when selected or approved.
2. Keep cloud providers and hosted collaboration features available without making them required for local/BYOK AI.
3. Make every AI surface explain which provider handled a request and why fallback happened.
4. Preserve Loom-owned tool approval, context redaction, MCP access, and tool-result rendering across all provider types.
5. Keep the work incremental so each phase can ship safely and be validated independently.

## Non-Goals

1. Do not remove Loom-hosted or other cloud model options.
2. Do not remove account-backed collaboration surfaces such as Loom Drive, session sharing, teams, or cloud sync.
3. Do not rename deep compatibility surfaces such as `warp://`, `.warp`, internal crate names, or binary names as part of this provider-routing work.
4. Do not silently migrate user credentials or provider choices.

## Figma

Figma: none provided.

## Behavior

1. Loom presents AI execution as a provider choice rather than as a single built-in cloud model path.

2. Provider priority is:
   1. Local models: Ollama, llama.cpp, LM Studio, and generic local OpenAI-compatible endpoints.
   2. BYOK providers: OpenAI, Anthropic, Google/Gemini, OpenRouter, Groq, Together, DeepSeek, xAI, Mistral, Cohere, Alibaba/Qwen/DashScope, and generic OpenAI-compatible providers configured with locally stored credentials.
   3. CLI providers: authenticated local CLIs such as Codex, Claude Code, and future Aider-style backends.
   4. Cloud escalation: Loom-hosted or other hosted fallback only when selected, profile-enabled, or approved for the current request.

3. If a local provider is configured and healthy, Loom routes eligible AI requests to it by default unless the active profile explicitly selects another provider.

4. If the selected provider is unavailable, Loom explains the failure and offers clear next actions. It does not silently move to cloud inference unless the user has enabled cloud fallback for the relevant profile or approves the escalation at the time of request.

5. Cloud fallback is explicit. When enabled, the UI describes:
   - Which provider may be used.
   - Which local/BYOK provider it falls back from.
   - Whether Loom credits, hosted account quota, or third-party provider quota may be consumed.
   - Whether request context may leave the machine.

6. Every AI surface that can route through multiple provider types shows enough context to answer "what handled this?" after the fact. This includes main agent conversations, Active AI helpers, Next Command, title generation, git-writing helpers, code review helpers, computer/browser use, MCP-backed tools, and orchestration flows.

7. Provider readiness is setup-oriented, not upsell-oriented. Missing local models, missing API keys, unavailable CLIs, expired credentials, and unreachable cloud providers each render actionable setup states.

8. Local/BYOK/CLI providers receive the same Loom-controlled tool contracts as cloud providers whenever their protocol supports tools. Tool access remains mediated by Loom approvals, permissions, redaction, and result rendering.

9. A provider that cannot support a needed capability reports that limitation clearly. Loom may suggest a different configured provider or a cloud escalation, but the user remains in control of the switch.

10. Account-backed collaboration features remain separate from inference provider routing. Signing into a hosted account may enable Loom Drive, session sharing, teams, cloud sync, and hosted cloud agents, but it must not be required for local/BYOK model execution.

11. Existing users keep their working cloud setup. The migration should change defaults, labels, readiness, and fallback behavior carefully without breaking existing explicit cloud model choices.

12. Loom documentation consistently describes the model as local-first, provider-agnostic, and cloud-capable by explicit escalation.
