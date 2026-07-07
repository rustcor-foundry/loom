# CLI Backends - Claude Code, ChatGPT/Codex, And Gemini CLI

Use your existing Claude subscription, ChatGPT/Codex subscription, or Gemini CLI account inside Loom AI by routing requests through the official CLI tools. The CLIs manage their own authentication; Loom just drives them.

## Why CLI backends?

Some subscription and account-backed coding agents expose their full local workflow through CLI tools rather than third-party OAuth APIs. Loom can use `claude`, `codex`, and `gemini` as local command providers without storing their account credentials. Grok/xAI currently uses Loom's local BYOK path; Loom does not enable browser-session or SuperGrok OAuth plumbing until it can stay local-first and provider-supported.

## Claude Code

### Prerequisites

1. Install Claude Code CLI:
   ```
   npm install -g @anthropic-ai/claude-code
   ```
2. Authenticate with your Anthropic account:
   ```
   claude auth login
   ```
   This opens a browser to complete OAuth. Your credentials are stored by the CLI.

3. Verify it works:
   ```
   claude --print "hello"
   ```

### Using Claude Code in Loom

Select `claude-code` as the model in the Loom model picker, or type a request with the prefix to target a specific model:

| Model string | Resolves to |
|-------------|-------------|
| `claude-code` | Default model from your Claude subscription |
| `claude-code:claude-opus-4-5` | Claude Opus 4.5 |
| `claude-code:claude-sonnet-4-5` | Claude Sonnet 4.5 |
| `claude-code:claude-haiku-4-5` | Claude Haiku 4.5 |

Loom calls the CLI as:
```
claude --output-format stream-json --verbose --print "<your prompt>" [--model <model>]
```

For short helper surfaces such as Active AI prompt suggestions and Next Command, Loom uses a stricter text-only invocation:
```
claude --print --output-format stream-json --verbose --no-session-persistence --disable-slash-commands --tools "" [--model <model>] "<helper prompt>"
```
That keeps helper calls from loading project hooks, slash commands, MCP servers, or file/shell/edit tools.

### Notes

- Requires the `claude` binary in your `PATH`.
- Loom will show a clear error if the binary is not found.
- The CLI's own rate limits and subscription tier apply.
- No additional API key is needed in Loom settings.

## ChatGPT / Codex

### Prerequisites

1. Install the OpenAI Codex CLI:
   ```
   npm install -g @openai/codex
   ```
2. Authenticate with ChatGPT subscription access or an API key:
   ```
   codex login
   ```

3. Verify it works:
   ```
   codex exec "hello"
   ```

### Using ChatGPT / Codex in Loom

| Model string | Resolves to |
|-------------|-------------|
| `codex` | Default Codex model from your authenticated Codex CLI |
| `codex:gpt-4.1` | GPT-4.1 |
| `codex:o4-mini` | o4-mini |
| `codex:gpt-4o` | GPT-4o |

Loom calls the CLI as:
```
codex --ask-for-approval never exec --json --color never --sandbox workspace-write --skip-git-repo-check [--model <model>] "<your prompt>"
```

For short helper surfaces such as Active AI prompt suggestions and Next Command, Loom uses a read-only ephemeral invocation:
```
codex --ask-for-approval never exec --json --ephemeral --ignore-rules --color never --sandbox read-only --skip-git-repo-check [--model <model>] "<helper prompt>"
```
That gives Codex first-class helper access while preventing helper calls from writing to the workspace or waiting on interactive approvals.

### Notes

- Requires the `codex` binary in your `PATH`.
- Uses the authentication mode and limits managed by Codex CLI, including ChatGPT subscription sign-in when configured that way.
- Main Codex agent requests can use workspace-write sandboxing. Short helper requests use read-only sandboxing, skip execpolicy rule loading, and run with a bounded timeout.

## Gemini CLI

### Prerequisites

1. Install Gemini CLI:
   ```
   npm install -g @google/gemini-cli
   ```
2. Authenticate using Gemini CLI's normal setup flow:
   ```
   gemini --skip-trust
   ```
   Choose **Login with Google** for a Google AI Pro/Ultra subscription, or configure `GEMINI_API_KEY`/Vertex AI environment variables for headless API-key or Vertex usage. Loom's Settings **Setup** button can also write Gemini's non-secret `security.auth.selectedType` setting for `oauth-personal`, `gemini-api-key`, or `vertex-ai`.

3. Verify headless mode works:
   ```
   gemini --prompt "hello" --output-format json --skip-trust --approval-mode plan
   ```

### Using Gemini CLI in Loom

| Model string | Resolves to |
|-------------|-------------|
| `gemini` | Default Gemini CLI model |
| `gemini:pro` | Gemini CLI `pro` alias |
| `gemini:flash` | Gemini CLI `flash` alias |
| `gemini:gemini-2.5-flash` | Concrete Gemini model |

Loom calls the CLI as:
```
gemini --prompt "<your prompt>" --output-format json --skip-trust --approval-mode plan [--model <model>]
```

Short helper surfaces use the same headless JSON plan-mode invocation with a bounded timeout. Loom deliberately avoids `--yolo` for helper/model-provider calls; higher-trust Gemini modes belong in explicit terminal/harness flows where the user can see and control the agent.

### Notes

- Requires the `gemini` binary in your `PATH`.
- Uses Gemini CLI's own authentication and quota model.
- Headless Loom calls require Gemini CLI to have a selected auth method. Use the Local AI **Setup** button, `gemini --skip-trust`, or Gemini's supported environment variables before validating. Setup opens Gemini's interactive auth flow; return to Loom and click **Validate** after the CLI finishes.
- Loom times out Gemini headless probes and requests if the CLI stalls, so a stale browser login or blocked CLI startup reports as setup work instead of freezing the app.
- Plan mode is the default local provider path. Full autonomous Gemini behavior should be unlocked deliberately through visible agent/harness controls.

## Auto-detection in Settings

**Settings -> AI -> Local AI** shows subscription provider cards for Claude Code, ChatGPT/Codex, Gemini CLI, and Grok/xAI. CLI cards show whether the matching binary is detected and the model prefix to use. Use **Setup** to open a visible provider setup shell and **Validate** to run a short connection probe through the CLI. The Grok/xAI card reflects the local BYOK setup state from Cloud AI API Keys.

## How it works

Loom's subprocess backend (`app/src/ai/agent/api/subprocess_llm.rs`) intercepts model IDs with the `claude-code:`, `codex:`, or `gemini:` prefix, spawns the corresponding CLI as a child process, captures stdout, and parses the structured output back into the app's internal response format. The response appears in the Loom AI panel exactly like a cloud response.

## Troubleshooting

**"claude/codex/gemini not found in PATH"**
- Run `which claude`, `which codex`, or `which gemini` on macOS/Linux, or `where claude`, `where codex`, or `where gemini` on Windows to confirm installation.
- If missing, install the matching CLI.

**Authentication errors from the CLI**
- Re-run the matching CLI login/setup flow; your session token may have expired. For Gemini, choose an auth method in the interactive setup flow or set `GEMINI_API_KEY`/Vertex AI environment variables because headless mode exits when no auth method is configured.

**Empty or garbled responses**
- Check that the CLI itself works independently, such as `claude --print "test"`, `codex exec "test"`, or `gemini --prompt "test" --output-format json --skip-trust --approval-mode plan`.
- Ensure you are on a recent version: `claude --version`, `codex --version`, or `gemini --version`.
