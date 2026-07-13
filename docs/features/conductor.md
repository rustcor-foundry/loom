# Conductor Integration

Loom integrates Rustcor Conductor as a local orchestration fabric for multi-agent coding work.
Conductor is expected to run locally and expose its tool surface through MCP with:

```json
{
  "Conductor": {
    "command": "conductor",
    "args": ["mcp", "serve"]
  }
}
```

The built-in Conductor MCP preset is available from MCP Servers settings. Loom treats Conductor as
local infrastructure, not as a cloud-synced team server by default.

The Conductor status card also includes a copy action for `conductor mcp serve`. That action is only
setup assistance; it does not start Conductor or modify Conductor state.

## What Conductor Owns

Conductor remains the source of truth for:

- repo cards, working context, and task packs
- actor presence and live coordination state
- claim leases and soft overlap detection
- journaled handoffs and evidence
- review verdicts and review-request events

Loom remains the source of truth for terminal UI, panes, model selection, local/BYOK/cloud routing,
direct file reads and edits, shell commands, computer/browser use, and the visible tool approval path.

GitNexus remains the code graph provider. Conductor may use GitNexus through its own oracle config,
but Loom can also expose GitNexus directly.

## Safety Model

Loom detection is read-only. It can check whether the `conductor` binary is on `PATH` and inspect
the Conductor config at the platform config path, but it does not start providers, create identity
files, write journals, enter repos, claim paths, or request reviews during detection.

Conductor tools that change coordination state, including `enter`, `claim`, `release`, `handoff`,
`submit_handoff`, `request_review`, and `exit`, are surfaced as normal MCP tool calls. Agents do not
silently synthesize those writes outside Loom's usual tool display and approval flow.

## Live Multi-Agent Workflow

The intended production workflow is a real multi-pane session:

1. Open multiple Loom panes for agents such as Codex, Claude Code, and Aider.
2. Start the Conductor TUI in another pane.
3. Enable the Conductor MCP preset.
4. Ask each agent to work on a distinct task.
5. Agents use Conductor to inspect context, enter presence, claim paths with leases, record handoffs,
   and request review gates while continuing to use Loom native tools for exact file and terminal
   work.

For launch-readiness, the demo must be a real recorded workflow. It should not depend on mocked
presence, simulated journal events, or hard-coded agent output.
