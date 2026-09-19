#!/usr/bin/env bash
# Publish the CURRENT tree as a fresh, single-commit public mirror.
#
# The private repo's full history never leaves the building — the public repo
# gets exactly one commit containing the scrubbed working tree. Re-running
# replaces the public main with a new single commit (force push).
#
# Prereqs:
#   - Clean checkout of the branch you want to publish (usually main).
#   - `git remote add github <public-repo-url>` (empty or replaceable repo).
#   - mirror_check.py passes (this script runs it first and aborts on FAIL).
#
# Usage:
#   bash script/loom/publish_fresh_mirror.sh [--remote github] [--tag v0.1.8]

set -euo pipefail

REMOTE=github
TAG=""
while [ $# -gt 0 ]; do
  case "$1" in
    --remote) REMOTE="$2"; shift 2 ;;
    --tag)    TAG="$2";    shift 2 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

if [ -n "$(git status --porcelain)" ]; then
  echo "FAIL: working tree not clean — commit or stash first." >&2
  exit 2
fi

if ! git remote get-url "$REMOTE" >/dev/null 2>&1; then
  echo "FAIL: remote '$REMOTE' not configured. git remote add $REMOTE <url>" >&2
  exit 2
fi

echo "== 1/4 mirror_check scan =="
python script/loom/mirror_check.py --allow-dirty

# Paths excluded from the public mirror (MIRROR_EXCLUDE_PATHS in mirror_check.py).
# tr -d '\r': Python on Windows emits CRLF; a trailing \r makes every path
# match nothing and --ignore-unmatch swallows it silently (real bug we hit).
EXCLUDES=$(python - <<'EOF' | tr -d '\r'
import importlib.util
spec = importlib.util.spec_from_file_location("mc", "script/loom/mirror_check.py")
mc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mc)
print("\n".join(mc.MIRROR_EXCLUDE_PATHS))
EOF
)
[ -n "$EXCLUDES" ] || { echo "FAIL: could not read MIRROR_EXCLUDE_PATHS" >&2; exit 2; }

echo "== 2/4 building public tree (excludes applied) =="
SRC_COMMIT=$(git rev-parse HEAD)
export GIT_INDEX_FILE="$ROOT/.git/mirror-index"
rm -f "$GIT_INDEX_FILE"
git read-tree HEAD
while IFS= read -r p; do
  if [ -n "$p" ]; then
    git rm -r -q --cached --ignore-unmatch "$p"
    echo "  stripped: $p"
  fi
done <<< "$EXCLUDES"
TREE=$(git write-tree)

# Hard verify: refuse to publish if any excluded path survived in the tree.
LEFTOVER=$(git ls-tree -r --name-only "$TREE" | while IFS= read -r f; do
  while IFS= read -r p; do
    [ -n "$p" ] && case "$f" in "$p"*|*"$p"*) echo "$f"; break;; esac
  done <<< "$EXCLUDES"
done | head -5)
if [ -n "$LEFTOVER" ]; then
  echo "FAIL: excluded paths still present in the public tree:" >&2
  echo "$LEFTOVER" >&2
  unset GIT_INDEX_FILE; rm -f "$ROOT/.git/mirror-index"
  exit 2
fi
unset GIT_INDEX_FILE
rm -f "$ROOT/.git/mirror-index"

echo "== 3/4 creating single public commit =="
MSG="Loom${TAG:+ $TAG} — public source release

Squashed public mirror of the Rustcor Loom tree (source commit ${SRC_COMMIT:0:10}).
Loom is a fork of Warp's OSS release; see LICENSE-MIT / LICENSE-AGPL and the
preserved copyright headers for upstream attribution."
COMMIT=$(git commit-tree "$TREE" -m "$MSG")
echo "public commit: $COMMIT (tree $TREE)"

echo "== 4/4 pushing to $REMOTE =="
git push --force "$REMOTE" "$COMMIT:refs/heads/main"
if [ -n "$TAG" ]; then
  git push --force "$REMOTE" "$COMMIT:refs/tags/$TAG"
fi

echo "DONE. Public repo now has exactly one commit on main."
echo "Verify on GitHub, then flip visibility to public if it isn't already."
