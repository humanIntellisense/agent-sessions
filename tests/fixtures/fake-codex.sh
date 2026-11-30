#!/usr/bin/env bash
# Stand-in for `codex` in integration tests. Same log format as fake-claude.sh.
# Codex picks its own session id: a new session gets "codex-<pid>"; `resume <id>` reuses <id>.
log="$FAKE_LOG_DIR/${SESSIONS_ID:-noid}.log"
mkdir -p "$FAKE_LOG_DIR"
{ for a in "$@"; do printf '%s\n' "$a"; done; printf 'pwd=%s\n---\n' "$(pwd)"; } >> "$log"
id=""; prompt=""
if [ "$1" = "resume" ]; then id="$2"; shift 2; fi
while [ $# -gt 0 ]; do
  case "$1" in
    -c) shift 2 ;;
    --dangerously-bypass-hook-trust) shift ;;
    *) prompt="$1"; shift ;;
  esac
done
[ -z "$id" ] && id="codex-$$"
if [ -f "$FAKE_LOG_DIR/fail-once" ]; then rm -f "$FAKE_LOG_DIR/fail-once"; exit 1; fi
hook() { printf '%s' "$2" | "$SESSIONS_BIN" hook "$1" --agent codex >/dev/null 2>&1; }
# Real Codex fires SessionStart only with the first prompt; FAKE_CODEX_LAZY mimics that.
[ -z "$FAKE_CODEX_LAZY" ] && hook SessionStart "{\"session_id\":\"$id\",\"source\":\"startup\",\"transcript_path\":\"$FAKE_LOG_DIR/$id.jsonl\"}"
echo "fake codex ready"
handle() {
  local line="$1"
  printf 'input=%s\n' "$line" >> "$log"
  hook UserPromptSubmit '{}'
  case "$line" in
    *"/exit"*) hook SessionEnd '{}'; exit 0 ;;
    *"Write the notes to: "*)
      if [ -z "$FAKE_NO_NOTES" ]; then p="${line#*Write the notes to: }"; echo "# notes" > "$p"; fi ;;
  esac
  hook Stop '{}'
}
[ -n "$prompt" ] && handle "$prompt"
while IFS= read -r line; do handle "$line"; done
