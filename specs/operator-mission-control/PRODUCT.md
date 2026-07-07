# Operator Mission Control Product Spec

## Summary

Operator Mission Control turns Loom from a collection of powerful panes into a supervised, local-first operations workspace. A user can group terminal, SSH, SFTP, log, test, and server panes into a mission, assign each pane a role, watch mission progress, approve targeted next actions, capture incidents, and visually model SSH jump-host routes.

## Problem

Serious operator work rarely happens in one terminal. A typical recovery, deployment, migration, or feature validation flow spans code, tests, dev server, logs, database shells, SSH targets, and remote file browsing. Loom already owns many of those surfaces individually; Mission Control makes the relationship between them explicit so the user can keep situational awareness without handing execution authority to hidden automation.

## Goals

- Make multi-pane work readable at a glance.
- Keep the operator in control of every executable action.
- Reuse Loom's local AI, panes, SSH/SFTP, and command history instead of creating a separate project-management system.
- Support five v1 capabilities: mission workflows, flight-recorder replay, incident capture, SRE gutter/status, and visual jump hosts.
- Keep vault management and broad policy gating out of v1.

## Non-goals

- No autonomous background execution.
- No hidden command fan-out.
- No new hosted service dependency.
- No credential vault redesign in this phase.
- No broad policy engine in this phase, beyond explicit approval for Mission-generated commands.
- No generic ticket/project-management UI detached from live panes.

## Figma

Figma: none provided.

## Behavior

1. The user can create a Mission from the current workspace. A Mission has a name, a goal, a status, an ordered list of steps, an activity timeline, and a set of participating panes.

2. The user can add or remove live panes from a Mission without closing those panes. Supported v1 pane types are terminal panes, SSH terminal panes, SFTP browser panes, code panes, and log/long-running command panes when Loom can identify them.

3. Each Mission pane can have one role chosen from `code`, `tests`, `server`, `logs`, `db`, `ssh`, `sftp`, `jump-host`, or `scratch`. A pane can also have a short objective such as "run cargo check" or "tail production logs".

4. Loom never invents a Mission silently. A user must explicitly create a Mission, start from a suggested template, or convert selected panes into a Mission.

5. Mission templates are optional shortcuts. Initial templates should include:
   - "Implement and verify" with code, tests, server, and logs roles.
   - "Incident response" with ssh, logs, db, and notes/capture roles.
   - "Remote maintenance" with ssh, sftp, jump-host, and verification roles.

6. A Mission can be in `draft`, `active`, `waiting_for_operator`, `blocked`, `completed`, `failed`, or `paused` state. Status must be visible in the Mission surface and never require reading a chat transcript.

7. Mission steps can be `pending`, `ready`, `running`, `waiting_for_approval`, `blocked`, `completed`, `failed`, or `skipped`. A step always names its target pane or clearly says it is unassigned.

8. The Mission surface shows:
   - Mission header with goal, status, active panes, and current blocker.
   - Steps with target pane, role, status, and latest result.
   - Pane cards with role, objective, health, latest notable event, and pending action count.
   - Suggestions waiting for approval.
   - Activity timeline of observations, approvals, retries, reassignments, captures, and jump-host events.

9. Mission-generated suggestions are shown as actionable cards, not chat-only prose. A suggestion must show a title, rationale, target pane, exact command or action, expected effect, and controls to approve, edit, reject, or dismiss.

10. Only explicit approval may send a Mission-generated command to a pane. Rejecting or dismissing a suggestion must never execute anything.

11. Editing a suggestion lets the user change the command text before approval while preserving the target pane and Mission step context unless the user explicitly reassigns it.

12. A command suggestion can target one pane only in v1. Multi-host broadcast is deferred unless implemented later as an explicit separate approval flow.

13. Loom updates Mission state from observable evidence: command start/completion, exit status, command output signals, pane close/disconnect, SSH/SFTP connection state, and explicit user decisions.

14. Loom must not mark a step completed solely because it suggested a command. Completion requires command success, a user override, or a recognizable output/result signal.

15. Failed steps can be retried, skipped, or reassigned to another participating pane. The activity timeline records the choice.

16. If a target pane closes or disconnects, its Mission card becomes stale/unavailable and any pending suggestions for that pane become blocked until the user reassigns or dismisses them.

17. Mission Control includes a compact SRE gutter/status area for participating panes. It shows local status signals first: pane health, command running/idle/failure state, last output age, session recording/capture state, and connection state for SSH/SFTP panes.

18. When host metrics are available, the SRE gutter may show CPU, memory, disk, network/latency, and stale-data indicators. Metrics must clearly label whether they describe the local machine, the SSH target, or an unknown source.

19. The SRE gutter remains quiet by default. It should surface warnings and stale states without turning the entire app into a dashboard.

20. Mission Control includes a Flight Recorder view for Mission panes. It lets the user search and replay command/output timelines for the Mission without losing the live pane state.

21. Flight Recorder replay is read-only. Scrubbing or replaying history must not send input to any session, reconnect any SSH target, or mutate remote files.

22. The replay view preserves the relationship between command, output, pane, timestamp, exit status when known, and Mission step when known.

23. Incident Capture can be triggered from an active or completed Mission. The capture contains selected panes, recent command blocks, Mission steps/status, pending blockers, SRE summary, SSH/SFTP context, and a generated local summary when AI is available.

24. Incident Capture must let the user review what will be included before export. The default should avoid secrets and credentials, but v1 does not need a full policy engine.

25. Incident Capture exports to a local bundle or copied markdown summary. It must work without a hosted account.

26. Visual Jump Hosts extend the SSH Manager. The user can define a named jump route that links saved SSH servers in order, such as local to bastion to target.

27. A jump route can be opened from the SSH Manager or Mission surface. Opening a route shows a visual path with node status and offers actions to connect terminal, open SFTP for the final target when supported, or inspect route details.

28. Jump routes must be explicit saved objects. Loom must not silently infer and persist routes from arbitrary `~/.ssh/config` content without user confirmation.

29. Imported SSH config entries that use `ProxyJump` or equivalent jump-host fields may be shown as route candidates. The user chooses whether to save them as visual jump routes.

30. A jump route should make the generated SSH command understandable before connection. Users must be able to see which hosts are involved and which final host will receive the session.

31. Mission Control can use a jump route as a pane target. A remote maintenance Mission can include the jump-host route, the final SSH pane, and an SFTP pane as related participants.

32. If a jump route fails at a hop, Loom shows which hop failed when it can determine that. If it cannot determine the failing hop, it shows a general route failure and the raw terminal evidence.

33. Vault and policy gating are explicitly deferred. Mission v1 may display that a command is risky in plain language, but it must not introduce a broad configurable policy system.

34. Mission Control must remain usable with local AI disabled. Without AI, users can still create Missions, assign roles/objectives, track steps manually, use the SRE gutter, capture incidents, and use visual jump hosts.

35. When local AI is enabled, Mission Control should prefer local/BYOK routing according to Loom's existing AI settings. It must not require a hosted Loom account.

36. Mission state should be restorable after app restart when practical. If a live pane cannot be restored, the Mission should show the pane as unavailable rather than silently dropping it.

37. All Mission UI must fit Loom's operator-first style: dense, scannable, low-noise, and integrated into existing workspace surfaces rather than a marketing-like dashboard.

38. Keyboard and accessibility expectations:
   - Mission mode is reachable from command palette and left/right panel navigation.
   - Pending suggestions can be focused and approved/rejected without a mouse.
   - Approval controls expose the target pane and command text to assistive tech.
   - Replay and incident capture controls preserve focus when closing dialogs.

39. Empty states must be useful:
   - No Mission exists: offer create Mission and convert selected panes actions.
   - Mission has no panes: explain that panes can be added from the current workspace.
   - Mission has no AI suggestions: show current state, not a spinner.
   - Flight Recorder has no data: explain what data is available and whether recording/history is disabled.

40. Error states must be explicit and recoverable: AI unavailable, command approval failed, target pane unavailable, incident export failed, jump route invalid, SSH server missing, SFTP unavailable, metrics stale, and replay data missing.

