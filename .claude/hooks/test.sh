#!/usr/bin/env bash
# Stop: run the full test suite when the working tree has changes.
# Exit 2 with failures on stderr makes Claude keep working on them.
input=$(cat)
[[ $(jq -r '.stop_hook_active // false' <<<"$input") == true ]] && exit 0
cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}" || exit 0
[[ -z $(git status --porcelain) ]] && exit 0

log=$(mktemp)
trap 'rm -f "$log"' EXIT
run() {
  if ! "$@" >"$log" 2>&1; then
    { echo "Tests failed: $*"; tail -n 60 "$log"; } >&2
    exit 2
  fi
}
run cargo test --workspace -q
run npm test
run npm run check
exit 0
