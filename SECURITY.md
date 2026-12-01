# Security

Please report security problems privately, through GitHub's **Report a vulnerability** button on the Security tab of this repository, rather than in a public issue.

Worth knowing about how `sessions` works:

- It runs Claude Code, Codex or your shell with your user's permissions, in folders you choose. It does not add network listeners. Remote access is through your own SSH server and Claude Code's Remote Control.
- The generated `claude-hooks.json` allows Claude to read and write only its hand-off notes folder (`~/.local/state/sessions/handoffs`) without asking. It adds no other permissions.
- Codex sessions get their hooks with `--dangerously-bypass-hook-trust`, which also runs any other Codex hooks you have configured without a trust prompt in those sessions. Their sandbox is given the hand-off notes folder as an extra writable root (`codex.writable_handoffs`).
- `sessions.conf` names programs to run and arguments to pass to them (`claude.program`, `claude.extra_args`, …). Treat it like your shell profile: anyone who can write it can run commands as you.
- Status, notes and settings files are created in your home folder with your default permissions.
