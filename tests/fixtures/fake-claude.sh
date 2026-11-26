#!/usr/bin/env bash
# Stand-in for `claude` in integration tests.
# Logs argv + cwd to $FAKE_LOG_DIR/$SESSIONS_ID.log, simulates hooks via "$SESSIONS_BIN" hook <Event>.
log="$FAKE_LOG_DIR/${SESSIONS_ID:-noid}.log"
mkdir -p "$FAKE_LOG_DIR"
{ for a in "$@"; do printf '%s\n' "$a"; done; printf 'pwd=%s\n---\n' "$(pwd)"; } >> "$log"
id=""; prompt=""
while [ $# -gt 0 ]; do
  case "$1" in
    --session-id|--resume) id="$2"; shift 2 ;;
    -n|--remote-control|--settings) shift 2 ;;
    *) prompt="$1"; shift ;;
  esac
done
case "$id" in missing*) exit 1 ;; esac
if [ -f "$FAKE_LOG_DIR/fail-once" ]; then rm -f "$FAKE_LOG_DIR/fail-once"; exit 1; fi
if [ -n "$FAKE_TRUST" ]; then
  echo " Quick safety check: Is this a project you created or one you trust?"
  echo "   Yes, I trust this folder"
  read -r _
fi
hook() { printf '%s' "$2" | "$SESSIONS_BIN" hook "$1" >/dev/null 2>&1; }
hook SessionStart "{\"session_id\":\"$id\",\"source\":\"startup\",\"transcript_path\":\"$FAKE_LOG_DIR/$id.jsonl\"}"
echo "fake claude ready"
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
