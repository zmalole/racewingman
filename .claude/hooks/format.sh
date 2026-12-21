#!/usr/bin/env bash
# PostToolUse (Edit|MultiEdit|Write): format the edited file. Never blocks the edit.
root="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
f=$(jq -r '.tool_input.file_path // empty')
[[ -n "$f" && -f "$f" && "$f" == "$root"/* ]] || exit 0
cd "$root" || exit 0
case "$f" in
  *.rs) rustfmt --config-path "$root/rustfmt.toml" "$f" >/dev/null 2>&1 ;;
  *.ts|*.js|*.mjs|*.svelte|*.css|*.html) npx --no-install prettier --write --ignore-unknown --log-level silent "$f" >/dev/null 2>&1 ;;
esac
exit 0
