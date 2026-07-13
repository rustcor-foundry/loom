# Loom — positioning & competitive brief

Internal marketing reference. Every claim below traces to shipped code as of
**v0.1.7**. Keep it honest: if a feature isn't real yet, it doesn't go here.

---

## Hero copy (landing page)

**Eyebrow:** loom · v0.1.7 · no account required · open source (AGPL-3.0)

**Headline:** The AI terminal that runs on your terms

**Subhead:** Run models locally with Ollama or llama.cpp, bring your own key for
16+ providers, or plug in your Claude, Codex, or Gemini subscription. One
terminal, no hosted account, and nothing leaves your machine unless you choose a
cloud provider yourself.

**Primary CTA:** Download for Windows, Linux, macOS
**Secondary CTA:** View the source

**Pillar one-liners:**
- Account-free — no login, no signup wall. AI works the moment you open it.
- Local models — Ollama, llama.cpp, Hermes, or any OpenAI-compatible endpoint.
- Bring your own key — OpenAI, Anthropic, Google, Sakana Fugu, and 12 more.
- Your CLI agents — use your Claude, Codex, or Gemini subscription, in-terminal.

---

## One-liner

Loom is a local-first AI terminal: run models on your own machine, bring your
own provider keys, or plug in your existing CLI subscriptions — with no hosted
account required. It's an open-source (AGPL-3.0) fork of Warp's terminal
foundation, re-pointed from cloud-first to local-first.

## Who it's for

- Developers who can't or won't send code/prompts to a vendor cloud (regulated,
  air-gapped, privacy-conscious, homelab/self-hosters).
- People who already pay for Claude/Codex/Gemini and want those subscriptions in
  a real terminal.
- Teams running their own inference (Ollama, llama.cpp, vLLM behind an
  OpenAI-compatible gateway) who want a terminal that talks to it natively.

## The four pillars — and the proof behind each

| Pillar | Claim | What backs it (shipped) |
|---|---|---|
| Account-free | AI works with no login/signup | `is_any_ai_enabled` returns true for local/BYOK without an account; onboarding has a no-account path |
| Local-first AI | Models run on your machine | Backends for Ollama (`ollama:`), llama.cpp (`llama.cpp:`), Hermes Agent (`hermes-agent:`), and any OpenAI-compatible endpoint (`local:`), incl. LM Studio |
| BYOK breadth | Bring your own key, 14 built-in + custom | First-class key fields for OpenAI, Anthropic, Google, NVIDIA, xAI, Groq, Mistral, Cohere, DeepSeek, OpenRouter, Together, Qwen/Alibaba, Ollama Cloud, Sakana Fugu — plus any custom OpenAI-compatible provider |
| Your CLI agents | Use existing subscriptions | Subprocess backends for Claude Code, Codex, Gemini CLI (OAuth/keychain auth, no re-billing) |

Supporting, also real: MCP server support with a secret-redaction toggle;
GitNexus repo-intelligence tools (find related code, symbol context,
change-impact analysis); optional local app lock (passphrase) + secret redaction
on AI requests; inherited Warp strengths (GPU terminal, command blocks, agent
mode, SSH/SFTP managers, workflows); Windows/Linux/macOS builds.

## Honest competitive comparison

### Loom vs Warp (the cloud-first model it forked from)

| Axis | Loom | Warp |
|---|---|---|
| Account for AI | Not required | Required |
| Local / offline models | Yes | No (hosted cloud AI) |
| BYOK providers | 14 built-in + custom | Limited in core |
| CLI agents as backends | Claude Code, Codex, Gemini | Not the model |
| Team collab / cloud sync (Warp Drive) | No — deliberately local-first | Yes |
| Hosted polish, official support, signed builds | Community, early | Mature |
| License / price | AGPL-3.0, free | Proprietary app, free + paid |

Fair framing: Warp is more polished and has real team/cloud features. Loom trades
those away for local-first, account-free, BYOK control.

### Loom vs Cursor / VS Code + Copilot (adjacent, not identical)

| Axis | Loom | Cursor / Copilot |
|---|---|---|
| Surface | Terminal | IDE/editor |
| AI location | Local or your keys | Vendor cloud |
| Account/subscription | Optional | Required |
| Deep editor integration (inline edits, tab-complete) | No | Yes |
| Runs your existing CLI agent subs | Yes | No |

Honest: for best-in-class in-editor autocomplete, Cursor/Copilot win. For
terminal-native, local-capable, key-controlled AI, Loom does what they can't.

### Loom vs single-vendor CLI agents (Claude Code / Codex / Gemini CLI)

Not a competitor — an aggregator. Loom hosts all three as backends and lets you
switch between them and local models in one session, with a shared terminal UX
and MCP. The standalone CLIs are excellent alone; Loom's value is unification +
local + a real terminal around them.

### Loom vs plain terminals (iTerm2, Windows Terminal, WezTerm, Alacritty)

They're lighter and more battle-tested with zero AI. Loom is a modern GPU
terminal with local-first AI and agent mode layered in.

### Loom vs local model runners (Ollama, LM Studio)

Those run models with a basic chat UI. Loom consumes them as backends and adds
the agentic terminal workflow, multi-provider routing, CLI agents, MCP, and repo
intelligence. Complementary, not competing.

## Where Loom is not the right call (credibility = saying this out loud)

- You want a polished, supported, signed commercial product today — Loom is
  v0.1.7, community, and the macOS DMG ships unsigned.
- You need cloud team collaboration / shared cloud agents — that's Warp's lane;
  Loom is deliberately local-first.
- You have no local GPU and no provider key — then you're back to a hosted
  product anyway.
- Local model quality is bounded by your hardware and the model you run. Loom
  routes well, but it can't make a 7B model a frontier model.

## Objection handling (talk tracks)

- "Isn't this just Warp?" — Built on Warp's open terminal core, but
  re-architected for local-first/account-free with a 14-provider BYOK layer and
  CLI-agent backends Warp doesn't have. Credit where due; the AI stack is the
  divergence.
- "Why not just use Claude Code directly?" — Use it — inside Loom, alongside
  local models and 13 other providers, with one model switcher and MCP, in a
  real terminal.
- "Is my code safe?" — With a local model, nothing leaves the machine. With
  BYOK, it goes to your provider on your key — no Loom middleman. Plus optional
  secret redaction and a local app lock.
