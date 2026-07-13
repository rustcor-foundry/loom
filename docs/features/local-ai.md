# Local AI - Ollama, llama.cpp, and Hermes Agent

Run AI agents entirely on your own machine with no cloud calls, no account required, and no data leaving your device.

## Supported backends

| Backend | Default port | Notes |
|---------|-------------|-------|
| [Ollama](https://ollama.com) | `11434` | Easiest setup; pulls and manages models automatically |
| [llama.cpp](https://github.com/ggerganov/llama.cpp) | `8080` | Maximum control; run any GGUF model directly |
| Hermes Agent | `8642` | External local agent runtime with an OpenAI-compatible API server |
| Any OpenAI-compatible server | configurable | LM Studio, Jan, vLLM, text-generation-webui, etc. |

## Quick start with Ollama

1. Install Ollama from [ollama.com](https://ollama.com)
2. Pull a model:
   ```
   ollama pull qwen2.5-coder:7b
   ```
3. Start the Ollama server (runs automatically after install on most systems):
   ```
   ollama serve
   ```
4. In Loom, open **Settings -> AI** and enable **Local AI**. Keep **Enable Ollama** on. The default Ollama endpoint (`http://localhost:11434/v1`) works out of the box.

## Quick start with llama.cpp

1. Build or install `llama-server` from the [llama.cpp releases](https://github.com/ggerganov/llama.cpp/releases)
2. Download a GGUF model (e.g. from [Hugging Face](https://huggingface.co))
3. Start the server:
   ```
   llama-server -m your-model.gguf --port 8080
   ```
4. In Loom **Settings -> AI**, enable **Local AI**, keep **Enable llama.cpp** on, and set the llama.cpp endpoint to `http://localhost:8080/v1` or the port you started.

## Quick start with Hermes Agent

1. Install Hermes Agent and make sure the `hermes` command is on `PATH`.
2. Start the OpenAI-compatible API server:
   ```powershell
   $env:API_SERVER_ENABLED = 'true'
   $env:API_SERVER_HOST = '127.0.0.1'
   $env:API_SERVER_PORT = '8642'
   hermes gateway
   ```
3. If you require bearer auth, set the same value in Hermes and Loom:
   ```powershell
   $env:API_SERVER_KEY = 'change-me-local-dev'
   ```
4. In Loom, open **Settings -> AI**, enable **Local AI**, enable **Hermes Agent**, and keep the default endpoint `http://localhost:8642/v1`.

On Windows, Loom includes a verification helper:

```powershell
script/loom/verify_hermes_agent.ps1 -Endpoint http://localhost:8642/v1
```

If Hermes uses a bearer token:

```powershell
script/loom/verify_hermes_agent.ps1 -Endpoint http://localhost:8642/v1 -ApiKey change-me-local-dev
```

## Settings

Found under **Settings -> AI -> Local AI**.

| Setting | Default | Description |
|---------|---------|-------------|
| Enable Local AI | off | Master toggle |
| Enable Ollama | on | Discover and route `ollama:<model>` entries through the Ollama endpoint |
| Ollama endpoint | `http://localhost:11434/v1` | Base URL of the Ollama OpenAI-compatible API |
| Enable llama.cpp | on | Discover and route `llama.cpp:<model>` entries through the llama.cpp endpoint |
| llama.cpp endpoint | `http://localhost:8080/v1` | Base URL of the llama.cpp OpenAI-compatible API |
| Enable Hermes Agent | off | Discover and route `hermes-agent:<profile>` entries through the Hermes Agent endpoint |
| Hermes Agent endpoint | `http://localhost:8642/v1` | Base URL of the Hermes Agent OpenAI-compatible API server |
| Hermes Agent API key | _(empty)_ | Optional bearer token if the Hermes Agent API server requires auth |
| Custom endpoint | _(empty)_ | Optional OpenAI-compatible endpoint for `local:<model>` entries |
| API Key | _(empty)_ | Optional - only needed if your custom server requires auth |

Loom accepts common shorthand endpoint values. For example, `localhost:11434` and `http://localhost:11434` are normalized to `http://localhost:11434/v1` before model discovery or chat requests.

Settings are stored in the local app config file under the `[local_ai]` section:

```toml
[local_ai]
enabled = true
endpoint = "" # optional custom OpenAI-compatible endpoint
# api_key = "optional-key"

[local_ai.ollama]
enabled = true
endpoint = "http://localhost:11434/v1"

[local_ai.llama_cpp]
enabled = true
endpoint = "http://localhost:8080/v1"

[local_ai.hermes_agent]
enabled = false
endpoint = "http://localhost:8642/v1"
# api_key = "optional-key"
```

The Local AI section also checks common local servers:

| Backend | Probe endpoint | Setup guidance |
|---------|----------------|----------------|
| Ollama | configured Ollama endpoint + `/models` | Install Ollama, run `ollama pull qwen2.5-coder:7b`, then `ollama serve` |
| llama.cpp | configured llama.cpp endpoint + `/models` | Start `llama-server -m <model.gguf> --port 8080` |
| Hermes Agent | configured Hermes Agent endpoint + `/models` | Set `API_SERVER_ENABLED=true`, run `hermes gateway`, then refresh models |

When a server is reachable, Loom shows the detected models. Ollama models appear as `ollama:<model>`, llama.cpp models appear as `llama.cpp:<model>`, Hermes Agent models appear as `hermes-agent:<profile>`, and custom endpoint models appear as `local:<model>`. These prefixes preserve the backend route used for chat.

The Hermes Agent row in Settings can copy a PowerShell setup command, copy a verification command that checks `/models` and `/chat/completions`, and open the upstream API-server docs. These helpers do not start Hermes automatically; they keep the server process explicit and local.

If no Ollama models are installed yet, the setup helper can open the Ollama model library, accept a pasted model ID such as `qwen2.5-coder:7b`, run `ollama pull <model>`, enable the Ollama endpoint, and refresh model discovery.

On Windows, the helper looks for `ollama` in `PATH` and in Ollama's default per-user install location under `%LOCALAPPDATA%\Programs\Ollama\ollama.exe`.

## Loom context available to local models

Local models receive Loom-side request context as prompt context, including current directory, shell/session metadata, selected terminal text, attached terminal blocks, file attachments, project rules, git context, available skills, and MCP server/resource/tool metadata when present.

Discovered local models are available in both the Base Agent model picker and the Full Terminal Use model picker. This lets a profile use the same local Ollama/llama.cpp model for ordinary agent responses and for the full-terminal-use agent entry point.

Local models can request Loom tool calls through OpenAI-compatible `tool_calls`. Loom converts those local tool calls into the same client-side action messages used by cloud models, so the existing approval, blocklist, terminal execution, file read, code search, diff application, and MCP execution paths stay in control. Native `tool_calls` remain the preferred standard. Some Ollama-hosted models return a tool request as JSON in the assistant `content` field instead; Loom recognizes both a bare JSON call and the common Qwen-style Markdown-fenced JSON fallback when the payload clearly names a supported Loom tool. The fenced compatibility path accepts direct `{ name, arguments }` and OpenAI `{ function: { name, arguments } }` shapes while leaving ordinary JSON examples and non-JSON code fences untouched. Hermes-style `<tool_call>{...}</tool_call>` blocks retain their dedicated parser and are converted to Loom tool calls while preserving any surrounding assistant text.

The supported local tool-call bridge covers shell commands, long-running command input/output, transfer-to-user for interactive commands, file reads, grep, file glob, codebase search, file diffs, MCP resource reads, MCP tool calls, skill reads, user clarification questions, conversation fetches, prompt/new-conversation suggestions, project/code-review openers, document read/create/edit actions, computer-use permission requests, and direct computer-use actions. Computer and browser actions are only advertised to local models when Loom's computer-use capability is enabled for the session, and they still run through Loom's normal approval and client-side executor paths.

When the Conductor MCP preset is enabled, local AI receives Conductor guidance for context packs, presence, claim leases, handoffs, journal evidence, and review gates through the same MCP tool path. Conductor state-changing actions remain visible MCP tool calls rather than hidden local prompt behavior.

Next Command, natural-language command search, natural-language prompt autosuggestions, Prompt Suggestions, and shared block title generation can also use Local AI for their LLM fallback. Loom still prefers fast local history, shell-completer suggestions, and static prompt suggestions first where those exist; when they cannot produce a suggestion and Local AI is enabled or the selected helper model is local/BYOK-backed, Loom asks that configured model before the hosted endpoint.

Execution profiles can now choose separate models for these helper paths. The **Active AI model** powers natural-language command search, prompt autosuggestions, Prompt Suggestions, shared block title generation, workflow command metadata generation, Relevant Files fallback, and git-writing helpers; the **Next Command model** powers inline command completion and zero-state command suggestions. Both inherit the profile's base model unless set explicitly, so users can pair a high-quality base model with a smaller low-latency local helper model.

AI settings also include a **Model catalog** backed by [`models.dev`](https://models.dev/). It can refresh and search provider/model metadata, compare candidates by context limits, tool support, reasoning support, modalities, and cost, and quick-add supported paths. Local providers such as Ollama can enable/prefill Local AI endpoints; OpenAI, Anthropic, Google, DeepSeek, OpenRouter, Groq, Together, Alibaba/Qwen, xAI, Mistral, and Cohere results can enable API-key setup and open provider docs when available. Quick-add also saves a local provider template with non-secret setup metadata and explicit protocol metadata when known, and ready BYOK templates are offered as native provider choices without storing API keys. When supported provider keys are saved, Loom also polls provider model-list endpoints, stores discovered non-secret provider templates locally, and refreshes the model pickers. Ollama is split by route: stock local Ollama stays on the local OpenAI-compatible endpoint at `http://localhost:11434/v1`, while an Ollama API key first polls Ollama Cloud at `https://ollama.com/api/tags` and saves cloud templates that route native chat requests to `https://ollama.com/api/chat`. Paste only the raw Ollama API key in Settings; Loom also strips common wrappers such as `Bearer`, `Authorization: Bearer`, `OLLAMA_API_KEY=`, or `$env:OLLAMA_API_KEY=` before sending Cloud requests. Loom keeps `*-cloud` names for display when Ollama reports them, but sends the direct API model ID without that suffix. The API Keys section has a **Refresh models** button for manual polling and an **Available BYOK models** list that shows each discovered entry's readiness. Large provider lists are capped per provider to keep Settings and model pickers responsive.

The native provider router is currently staged as an explicit BYOK path: Loom can turn saved provider templates into non-secret wire plans and protocol-specific JSON request bodies for Anthropic Messages, Gemini Generate Content, DeepSeek Chat Completions, OpenAI Responses, Ollama Cloud native chat, Ollama OpenAI-compatible chat, and generic OpenAI-compatible chat completions, select existing secure-store keys for supported BYOK providers, prepare redacted executable HTTP request shapes with explicit setup errors, execute prepared requests through a standalone async helper, then parse the matching text response shapes. Saved API-key provider templates appear in the Base Agent and Full Terminal Use model pools as `byop:` entries after Model Catalog quick-add or provider model discovery. The local secure-store key fields currently cover OpenAI, Anthropic, Google/Gemini, Ollama, OpenRouter, DeepSeek, Groq, Together, Alibaba/Qwen/DashScope, xAI, Mistral, and Cohere. Known OpenAI-compatible provider templates include default base URLs so quick-add and discovered entries can route without manual config-file edits.

The provider router also translates Loom's Local AI tool schemas into provider-specific request formats for OpenAI Responses, OpenAI-compatible chat, Anthropic Messages, and Gemini Generate Content. Returned native tool-call shapes are normalized into a shared internal `{ id, name, arguments }` record, then compatible calls reuse the Local AI converter to become Loom client-side tool calls. Follow-up turns preserve assistant tool calls and tool results in each provider's native continuation shape where the protocol supports it. This preserves the existing approval and execution bridge across Local AI and native BYOK providers.

Saved BYOK entries in the Base Agent and Full Terminal Use pickers are readiness-aware. If API keys are disabled, a provider key is missing, or an endpoint cannot be planned, the model entry is marked unavailable and its description names the missing setup step. Picker rows also show concise setup labels such as `keys off`, `key missing`, or `endpoint missing`. Updating API keys or toggling API-key support refreshes those picker entries immediately, and **Refresh models** in the API Keys section reloads saved BYOK entries before polling providers again. Ollama discovery also tries the local unauthenticated model list, so the normal local Ollama setup does not need a synthetic API key.

Execution profiles now expose local-only prompt template editors for Agent system prompt, Active AI prompt, and Next Command prompt. Local Agent, Active AI, and Next Command calls render the relevant templates, then append Loom's built-in local-agent or JSON/output contract so tool-facing behavior stays controlled by the app. Templates accept only allowlisted variables and fall back to built-in prompts when invalid. Cloud agent system prompts remain server-owned and unchanged.

Relevant Files also has a local-first fallback for repository awareness. Loom still prefers the native full-source codebase index when it is available; if it has to use outline-based file ranking while offline or while Local AI is the active path, it ranks candidate files locally from path and symbol matches instead of requiring hosted ranking. When hosted ranking is used and fails, the same local ranker is used as a graceful fallback.

Code review git-writing helpers can also run on Local AI or native BYOK provider templates. Commit-message drafts and PR title/body generation use the selected Active AI helper model when it is local/BYOK-backed; otherwise they keep using the existing hosted path. PR creation still falls back to `gh pr create --fill` if generated title/body content is empty or generation fails.

Local models can also use Loom-native orchestration tools when orchestration is enabled. The `start_agent` bridge starts a local child agent through Loom's existing child-agent executor and hidden child conversation flow, and `send_message_to_agent` coordinates with child agents through Loom's normal orchestration messaging. Child agents inherit the active Loom AI profile/model by default; optional local harness IDs are treated as an escape hatch for existing Loom harness support rather than a requirement.

When web search is enabled for the active profile, Loom can expose local web research tools through WSKY Distiller. Packaged builds look first for bundled binaries under `app/assets/bundled/wsky-distiller/<platform>/`, then fall back to `LOOM_WSKY_DISTILLER_DIR`, then to commands installed on `PATH`. The bridge detects either `wsky-distill`/`wsky-render` aliases or the upstream `distill`/`distill-render` binaries from [`rustcor-foundry/wsky-distiller`](https://github.com/rustcor-foundry/wsky-distiller). `distill_web_page` fetches ordinary pages and returns clean Markdown through Loom's read-only shell tool-result flow; `render_web_page` uses the render helper for JavaScript-heavy pages before distilling to Markdown. General web search still requires the cloud multi-agent tool loop or a CLI/MCP backend that implements search itself.

To refresh the bundled WSKY tools for a local package build on Windows:

```powershell
script/prepare_bundled_wsky_distiller.ps1
```

That script clones the pinned [`rustcor-foundry/wsky-distiller`](https://github.com/rustcor-foundry/wsky-distiller) revision, builds it, and copies `distill`/`distill-render` into the platform resource folder that Loom searches at runtime.

External coding tools such as Aider or GitNexus are best treated as CLI/tool adapters instead of hard-coded local model behavior. The local model bridge should keep emitting Loom-native tool calls; specialized engines can be added as separate backends or MCP/CLI tools when they provide capabilities Loom does not already cover.

GitNexus is now the first built-in Repo Intelligence Provider preset. It appears in MCP Servers as a local MCP option for symbol context, related-code lookup, code-impact analysis, execution-flow analysis, file history, commit analysis, and branch comparison. Installing the preset only adds the `npx -y gitnexus@latest mcp` server command; Loom does not run `gitnexus setup` or index repositories automatically. MCP settings show read-only diagnostics for Node/`npx` availability, whether the GitNexus MCP preset is installed/running with discovered tools, whether a local GitNexus registry exists, and whether the active local repository is indexed without printing registry paths, repository names, or repository paths. The status card includes a copy action for `npx gitnexus analyze` so indexing remains an explicit terminal action in default builds. QA/opt-in builds with `gitnexus_mutating_actions` enabled can also run or cancel the index command from the active repository root after an explicit confirmation, with elapsed time, live activity text, last stdout/stderr output, retained output tail, timeout handling, and a finish summary shown in the card. Any in-app setup, indexing, or refactor action that can mutate files must stay behind that feature gate, a visible user control, and per-run confirmation that names the command and repository path. When the GitNexus MCP server is running, Loom includes repo-intelligence guidance in the MCP context so local/BYOK/cloud agents know to use GitNexus for graph, symbol, impact, and change-analysis questions while keeping direct file work on Loom's native tools. Local OpenAI-compatible and native BYOK tool schemas also expose friendly GitNexus wrappers: `list_indexed_repositories`, `find_related_code`, `get_symbol_context`, `analyze_code_impact`, and `detect_change_impact`; each wrapper still routes through the normal MCP tool-call path with the active GitNexus `server_id`. See `specs/repo-intelligence-providers/PRODUCT.md` and `specs/repo-intelligence-providers/TECH.md` for the focused integration scope, plus `specs/network-shares/PRODUCT.md` and `specs/network-shares/TECH.md` for how this fits beside Network Shares without replacing Loom's native context engine.

Conductor is the first built-in local orchestration fabric preset. It appears in MCP Servers as a local MCP option for repo cards, working context, task packs, live actors, claim leases, handoffs, journal evidence, review verdicts, and review requests. Installing the preset only adds the `conductor mcp serve` server command; Loom does not auto-enter repositories, create claims, write handoffs, start optional providers, or request reviews on startup. MCP settings show read-only diagnostics for the `conductor` binary, Conductor config, and MCP tool discovery. When the Conductor MCP server is running, Loom includes orchestration guidance in MCP context so local/BYOK/cloud agents know to use Conductor for coordination state while keeping direct file work on Loom's native tools. See `docs/features/conductor.md` and `specs/conductor-first-class-integration/` for the integration boundary.

## Environment variable overrides

Environment variables take priority over settings, useful for scripting or CI:

| Variable | Effect |
|----------|--------|
| `LOOM_LOCAL_AI_ENABLED=1` | Enable local AI (also accepts `true`, `yes`, `on`) |
| `LOOM_LOCAL_AI_BASE_URL=<url>` | Override endpoint URL |
| `LOOM_LOCAL_AI_MODEL=<name>` | Override model name |
| `LOOM_LOCAL_AI_API_KEY=<key>` | Override API key |

The older inherited environment variable names still work as compatibility
fallbacks, but new setup should use the `LOOM_*` names above.

## Choosing a model in the prompt

You can target a specific model directly in the model picker using a prefix - no settings change needed:

| Prefix | Backend | Example |
|--------|---------|---------|
| `ollama:<model>` | Configured Ollama endpoint | `ollama:qwen2.5-coder:7b` |
| `llama.cpp:<model>` | Configured llama.cpp endpoint | `llama.cpp:hermes-3` |
| `hermes-agent:<profile>` | Configured Hermes Agent endpoint | `hermes-agent:assistant` |
| `local:<model>` | Uses your configured endpoint | `local:mistral` |

## Recommended models

| Use case | Model | Pull command |
|----------|-------|-------------|
| General chat / coding | qwen2.5-coder:7b | `ollama pull qwen2.5-coder:7b` |
| Better reasoning | llama3.1:8b | `ollama pull llama3.1:8b` |
| Function calling / agents | hermes-3 | `ollama pull hermes3` |
| Code generation | qwen2.5-coder:7b | `ollama pull qwen2.5-coder:7b` |
| Larger context | mistral | `ollama pull mistral` |

## Troubleshooting

**AI shows an error or falls back to cloud**
- Confirm the server is running: `curl http://localhost:11434/v1/models`
- Check the endpoint in Settings matches your server's address
- Make sure "Enable Local AI" is toggled on

**Slow responses**
- llama.cpp and Ollama both benefit from GPU acceleration. See their respective docs for CUDA/Metal setup.
- Smaller models (3B-7B) respond much faster than larger ones on CPU.

**`connection refused` error**
- The model server isn't running. Start it before using Loom AI.
