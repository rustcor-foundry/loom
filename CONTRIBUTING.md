# Contributing to Loom

Thanks for helping improve Loom. This fork is developed in Gitea on the
`main` branch while `master` is retained as the upstream open-source base
reference.

## Branch Rules

- Do not commit directly to `master`.
- Put Loom work on `main` or a short-lived feature branch based on it.
- Before starting a new feature or bugfix, update `main` from Gitea:

```powershell
git switch main
git pull --ff-only origin main
```

Do not fetch or merge upstream as part of ordinary feature work. Upstream
updates are reviewed in the scheduled Friday intake lane after the public
project's usual Thursday update cadence. Use
[ops/upstream-intake/README.md](ops/upstream-intake/README.md) for that review,
cherry-pick, deferral, and cleanup process.

## Development Checklist

For code changes:

Run formatting and the focused desktop check described in [AGENTS.md](AGENTS.md)
before pushing code changes.

Add focused tests when changing behavior. For broader UI or agent behavior,
prefer tests that exercise the real surface rather than only snapshotting helper
functions.

For docs-only changes, make sure the affected docs are internally consistent and
that [docs/development/changelog.md](docs/development/changelog.md) records any
meaningful project change.

Include proof of manual testing for changes that can be manually tested. For
small visual changes, include before/after screenshots when practical. For
broader interactive changes, include the scenario tested and any relevant
screen recording or debug notes.

## Specs

Use `specs/` for work that needs product or technical agreement before
implementation. A good spec describes:

- The user-visible behavior or workflow.
- Important non-goals.
- A grounded implementation plan with relevant files.
- Validation steps and known risks.

Current Loom-specific specs include Network Shares and Open Model Platform
planning. Prefer adding new local-first work beside those rather than burying it
inside unrelated upstream spec folders.

## Pull Requests

Use Gitea pull requests for active Loom work. Keep PRs focused and include:

- What changed.
- Why it changed.
- How it was validated.
- Proof of manual testing when the change has a manual path.
- Any known follow-up work.

The upstream `.github` templates and workflows remain in the repository for a
possible future GitHub mirror/build lane, but they are not the primary review
workflow for Loom.

## Documentation

Keep these docs current:

- [docs/features/local-ai.md](docs/features/local-ai.md)
- [docs/features/cli-backends.md](docs/features/cli-backends.md)
- [docs/features/account-free-ai.md](docs/features/account-free-ai.md)
- [docs/development/gitea-ci.md](docs/development/gitea-ci.md)
- [docs/development/changelog.md](docs/development/changelog.md)

When behavior differs from the upstream base, say so directly. The goal is for a
new developer to understand what is inherited compatibility and what is
Loom-owned.

## Coding Agents

This repository includes agent-readable guidance in [AGENTS.md](AGENTS.md), the
inherited agent-instructions file, `.agents/skills`, and `specs/`. Coding
agents are welcome,
but generated code is held to the same quality bar as hand-written code:
small diffs, clear ownership, tests where risk warrants them, and no unrelated
format churn.

## Security

Do not report security vulnerabilities in public issues. See
[SECURITY.md](SECURITY.md).
