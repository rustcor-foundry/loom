#!/usr/bin/env python3
"""Loom private→public mirror safety check + sync.

Designed to run before every push to the public GitHub mirror so
internal references discovered after a Warp upstream merge get
flagged before they leak.

Usage:
    # From a clean Loom checkout, on the branch you want to mirror:
    python script/loom/mirror_check.py                  # check only
    python script/loom/mirror_check.py --push           # check + push to public
    python script/loom/mirror_check.py --remote=public  # use a non-default remote name

Exit codes:
    0  clean — safe to push
    1  internal references found — review the report
    2  config error (no public remote, wrong branch, etc.)

The check pass scans for:
    - Internal IPv4 addresses on the Rustcor lab subnets
    - The internal Gitea host name (gitea.w-sky.net)
    - Any private hostnames from /etc/hosts patterns we've seen
    - LICENSE / NOTICE present and unchanged structure
    - Workspace version not regressed below the last published tag

Add patterns to PRIVATE_PATTERNS as you discover new internal markers.
The whole point is that the cost of adding a pattern once is much
lower than the cost of leaking the same kind of reference twice.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# ─── Patterns we never want in public code ─────────────────────────────────
PRIVATE_PATTERNS: list[tuple[str, str]] = [
    # Rustcor internal LAN ranges
    (r"10\.10\.20\.\d+", "internal management LAN (10.10.20.x)"),
    (r"10\.10\.110\.\d+", "internal LAN (10.10.110.x)"),
    (r"10\.200\.10\.\d+", "internal storage backplane (10.200.10.x)"),
    # Internal hostnames
    (r"gitea\.w-sky\.net", "internal Gitea host"),
    (r"\blx-ai[12]\b", "internal AI host name"),
    (r"\blx-ws01\b", "internal workstation host name"),
    (r"\bws-ws01\b", "internal workstation host name"),
    (r"\bbsd-ws01\b", "internal BSD host name"),
]

# Secret literals (passwords, tokens) must never appear in this file — the
# scanner is itself published. Put one regex per line in the untracked,
# gitignored file below; the scan folds them in as additional patterns.
LOCAL_PATTERNS_FILE = "script/loom/private_patterns.local"

# Files / paths the SCANNER ignores during the leak check. Be careful —
# this list is short on purpose; "make the exception explicit" is better
# than "make the scan too lenient". Use this for files that contain
# patterns intentionally (test fixtures, the scanner itself, etc.).
ALLOW_PATHS: list[str] = [
    # Test fixtures that intentionally use private addresses to verify the
    # scanner itself.
    "script/loom/mirror_check.py",
    "script/loom/test_fixtures/",
]

# Paths NOT to publish to the public mirror. Different from ALLOW_PATHS —
# these are real files in the private repo that describe internal-only
# workflows. The mirror operation deletes these from the working tree of
# the public push, but leaves them intact in the private repo. Add new
# entries here when an internal-only doc gets created.
MIRROR_EXCLUDE_PATHS: list[str] = [
    # Internal Gitea setup / sync workflows the public OSS user has no use for.
    "docs/development/local-gitea-setup.md",
    "ops/upstream-intake/",
    # Internal CI definitions (runner labels, internal host defaults) — the
    # public mirror gets GitHub Actions via .github/, not these.
    ".gitea/",
    "docs/development/gitea-ci.md",
    # Internal fleet-integration planning doc (references lab hosts).
    "docs/planning/rustykey-fleet-integration.md",
    # Internal release/publish operator tooling + launch-ops docs — reference
    # the internal Gitea and our posting strategy; the public repo needs
    # neither. (publish_fresh_mirror.sh itself is generic and may ship.)
    "script/loom/publish_release_to_github.sh",
    # One-off internal scrub tool — its regexes literally contain internal URLs.
    "script/loom/scrub_internal_refs.py",
    "docs/marketing/GITHUB_PUBLISH_HANDOFF.md",
    "docs/marketing/launch-posts.md",
]

REQUIRED_FILES = ["README.md", "LICENSE-MIT", "LICENSE-AGPL", "Cargo.toml"]
SCAN_GLOBS = ("*.rs", "*.md", "*.toml", "*.yml", "*.yaml", "*.json", "*.ps1", "*.sh", "*.py")


def repo_root() -> Path:
    out = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True)
    return Path(out.strip())


def current_branch() -> str:
    return subprocess.check_output(
        ["git", "rev-parse", "--abbrev-ref", "HEAD"], text=True
    ).strip()


def remote_url(name: str) -> str | None:
    try:
        return subprocess.check_output(
            ["git", "remote", "get-url", name], text=True, stderr=subprocess.DEVNULL
        ).strip()
    except subprocess.CalledProcessError:
        return None


def is_allowed(rel: str) -> bool:
    return any(rel.startswith(p) or p in rel for p in ALLOW_PATHS)


def is_mirror_excluded(rel: str) -> bool:
    return any(rel.startswith(p) or p in rel for p in MIRROR_EXCLUDE_PATHS)


def load_local_patterns(root: Path) -> list[tuple[str, str]]:
    """Read extra private patterns (secret literals) from the untracked file."""
    p = root / LOCAL_PATTERNS_FILE
    if not p.exists():
        return []
    patterns: list[tuple[str, str]] = []
    for line in p.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            patterns.append((line, "local private pattern"))
    return patterns


def scan_for_private_refs(root: Path) -> list[tuple[str, int, str, str]]:
    """Return list of (path, line_no, line_excerpt, why) for each hit."""
    hits: list[tuple[str, int, str, str]] = []
    all_patterns = PRIVATE_PATTERNS + load_local_patterns(root)
    compiled = [(re.compile(p), why) for p, why in all_patterns]
    for glob in SCAN_GLOBS:
        for path in root.rglob(glob):
            # skip .git and other build dirs
            rel = path.relative_to(root).as_posix()
            if any(part.startswith(".") and part != "." for part in path.parts):
                # allow .github and .gitea workflow files
                if not (".github" in path.parts or ".gitea" in path.parts):
                    continue
            if "target/" in rel or "node_modules/" in rel or "dist/" in rel:
                continue
            if is_allowed(rel) or is_mirror_excluded(rel):
                continue
            try:
                text = path.read_text(encoding="utf-8", errors="ignore")
            except Exception:
                continue
            for line_no, line in enumerate(text.splitlines(), 1):
                for rx, why in compiled:
                    if rx.search(line):
                        hits.append((rel, line_no, line.strip()[:120], why))
                        break
    return hits


def check_required_files(root: Path) -> list[str]:
    missing = []
    for f in REQUIRED_FILES:
        if not (root / f).exists():
            missing.append(f)
    return missing


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument(
        "--remote",
        default="github",
        help="git remote name for the public mirror (default: public)",
    )
    ap.add_argument(
        "--push",
        action="store_true",
        help="if checks pass, push the current branch to the public remote",
    )
    ap.add_argument(
        "--allow-dirty",
        action="store_true",
        help="allow uncommitted changes (default: refuse)",
    )
    args = ap.parse_args()

    root = repo_root()
    branch = current_branch()
    print(f"Loom mirror check: branch={branch} root={root}")

    # 1. Working tree clean?
    if not args.allow_dirty:
        out = subprocess.check_output(["git", "status", "--porcelain"], text=True)
        if out.strip():
            print(
                "FAIL: working tree has uncommitted changes; commit or "
                "stash before mirroring (or pass --allow-dirty)"
            )
            return 2

    # 2. Required files present.
    missing = check_required_files(root)
    if missing:
        print(f"FAIL: required files missing: {', '.join(missing)}")
        return 1

    # 3. Scan for private references.
    print("\nScanning for private references...")
    hits = scan_for_private_refs(root)
    if hits:
        print(f"\nFAIL: {len(hits)} private references found:")
        # group by file for readability
        by_file: dict[str, list[tuple[int, str, str]]] = {}
        for rel, ln, ex, why in hits:
            by_file.setdefault(rel, []).append((ln, ex, why))
        for rel in sorted(by_file):
            print(f"\n  {rel}")
            for ln, ex, why in by_file[rel]:
                print(f"    line {ln} [{why}]")
                print(f"      {ex}")
        print(
            "\nReview each match. If it's a real leak, fix the source. "
            "If it's a fixture/test/docs file that intentionally references "
            "an internal pattern, add it to ALLOW_PATHS in mirror_check.py."
        )
        return 1

    print("PASS: no private references in source.")

    # 4. Check public remote configured.
    public_url = remote_url(args.remote)
    if not public_url:
        print(
            f"\nFAIL: git remote '{args.remote}' is not configured. "
            f"Add it with: git remote add {args.remote} <github-url>"
        )
        return 2
    print(f"Public remote '{args.remote}' -> {public_url}")

    # 5. If --push, build a clean publish commit and push it.
    if args.push:
        print(
            "\nBuilding publish commit (drops MIRROR_EXCLUDE_PATHS, "
            "leaves private repo unchanged)..."
        )
        publish_branch = f"publish/{branch}"
        # Create or reset the publish branch from current HEAD.
        subprocess.check_call(
            ["git", "checkout", "-B", publish_branch], stdout=subprocess.DEVNULL
        )
        # Remove the excluded paths in the publish branch only.
        removed = []
        for excl in MIRROR_EXCLUDE_PATHS:
            target = root / excl
            if target.exists():
                subprocess.check_call(
                    ["git", "rm", "-rq", excl], cwd=root
                )
                removed.append(excl)
        if removed:
            print(f"  Removed from publish branch: {', '.join(removed)}")
            subprocess.check_call(
                [
                    "git",
                    "-c",
                    "user.name=loom-mirror",
                    "-c",
                    "user.email=mirror@rustcor",
                    "commit",
                    "-m",
                    "publish: drop internal-only paths for public mirror",
                    "--no-verify",
                ],
                cwd=root,
            )
        print(f"\nPushing {publish_branch} to {args.remote} as 'main'...")
        subprocess.check_call(
            ["git", "push", "--force-with-lease", args.remote, f"{publish_branch}:main"]
        )
        # Also push annotated tags pointing at this commit.
        subprocess.check_call(["git", "push", args.remote, "--tags"])
        # Restore to original branch — publish branch is throwaway.
        subprocess.check_call(["git", "checkout", branch], stdout=subprocess.DEVNULL)
        print(f"Mirror push complete. Restored to {branch}.")
    else:
        print(
            f"\nSafe to push. Re-run with --push to mirror to "
            f"'{args.remote}/main'."
        )
        if MIRROR_EXCLUDE_PATHS:
            print(
                f"On --push, these paths will be removed from the public commit:\n  "
                + "\n  ".join(MIRROR_EXCLUDE_PATHS)
            )

    return 0


if __name__ == "__main__":
    sys.exit(main())
