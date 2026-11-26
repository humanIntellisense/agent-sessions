#!/usr/bin/env bash
# Stand-in for `claude`, used only to render README screenshots (scripts/demo/screenshots.sh).
# It reports status through the same hooks Claude Code calls, writes a tiny transcript so the
# tab shows a token count, and prints a short illustrative screen for the preview pane.
id=""; name=""
while [ $# -gt 0 ]; do
  case "$1" in
    --session-id|--resume) id="$2"; shift 2 ;;
    -n) name="$2"; shift 2 ;;
    --remote-control|--settings) shift 2 ;;
    *) shift ;;
  esac
done
hook() { printf '%s' "$2" | "$SESSIONS_BIN" hook "$1" >/dev/null 2>&1; }
transcript="$DEMO_DIR/transcripts/$id.jsonl"
mkdir -p "$(dirname "$transcript")"
tokens() {
  printf '{"type":"assistant","message":{"usage":{"input_tokens":%s,"output_tokens":0}}}\n' "$1" >> "$transcript"
}
hook SessionStart "{\"session_id\":\"$id\",\"transcript_path\":\"$transcript\"}"

c() { printf '\033[%sm' "$1"; }
R=$(c 0); DIM=$(c '38;2;108;112;134'); ACC=$(c '38;2;217;119;87'); OK=$(c '38;2;166;227;161')
BOLD=$(c 1); ASK=$(c '38;2;250;179;135')

clear
case "$name" in
  server-admin)
    tokens 48213
    printf '%s> %sNginx returns 502 after the upgrade, find out why and fix it\n\n' "$DIM" "$R"
    printf '  %s●%s Read /etc/nginx/sites-enabled/app.conf\n' "$ACC" "$R"
    printf '  %s●%s Bash journalctl -u app --since "10 min ago"\n' "$ACC" "$R"
    printf '    %sapp.service: listening on /run/app.sock (was :8080)%s\n\n' "$DIM" "$R"
    printf '  The upstream moved to a Unix socket. I updated proxy_pass.\n\n'
    printf '  %s%sAllow Bash: sudo systemctl restart nginx ?%s\n' "$BOLD" "$ASK" "$R"
    printf '  %s❯ 1. Yes%s\n    2. Yes, and don'"'"'t ask again\n    3. No, tell me what to do\n' "$BOLD" "$R"
    hook Notification '{"notification_type":"permission_prompt","message":"Allow Bash: sudo systemctl restart nginx?"}'
    ;;
  api-refactor)
    tokens 103420
    printf '%s> %sSplit the orders module into service + repository layers\n\n' "$DIM" "$R"
    printf '  %s●%s Edit src/orders/service.rs  (+184 −0)\n' "$ACC" "$R"
    printf '  %s●%s Edit src/orders/repository.rs  (+97 −0)\n' "$ACC" "$R"
    printf '  %s●%s Edit src/orders/mod.rs  (+12 −291)\n' "$ACC" "$R"
    printf '  %s●%s Bash cargo test orders\n' "$ACC" "$R"
    printf '    %srunning 38 tests …%s\n' "$DIM" "$R"
    hook UserPromptSubmit '{}'
    ;;
  backup-scripts)
    tokens 12877
    printf '%s> %sMake the nightly backup skip node_modules and target/\n\n' "$DIM" "$R"
    printf '  %s●%s Edit backup.sh  (+3 −1)\n' "$ACC" "$R"
    printf '  %s●%s Bash ./backup.sh --dry-run\n' "$ACC" "$R"
    printf '    %s%s✓ 1,204 files, 3.1 GB (was 9.8 GB)%s\n\n' "$DIM" "$OK" "$R"
    printf '  Done. The excludes are in backup.sh:14.\n'
    hook Stop '{}'
    ;;
  blog)
    tokens 31544
    printf '%s> %sWrite a draft post about our move to Postgres 17\n\n' "$DIM" "$R"
    printf '  %s●%s Write posts/2026-11-postgres-17.md\n\n' "$ACC" "$R"
    printf '  Draft is ready: 1,150 words, 4 sections, 2 code samples.\n'
    hook Stop '{}'
    ;;
  *)
    tokens 6120
    printf '%s> %sHello\n\n  Ready.\n' "$DIM" "$R"
    hook Stop '{}'
    ;;
esac

# Answer sleep's hand-off request and /exit like the real thing.
while IFS= read -r line; do
  case "$line" in
    *"/exit"*) exit 0 ;;
    *"Write the notes to: "*) p="${line#*Write the notes to: }"; printf '# Hand-off\n' > "$p"; hook Stop '{}' ;;
  esac
done
