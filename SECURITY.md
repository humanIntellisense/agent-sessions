# Security

Please report security problems privately, through GitHub's **Report a vulnerability** button on the Security tab of this repository, rather than in a public issue.

Worth knowing about how `sessions` works:

- It runs Claude Code with your user's permissions, in folders you choose. It does not add network listeners. Remote access is through your own SSH server and Claude Code's Remote Control.
- The generated `claude-hooks.json` allows Claude to read and write only its hand-off notes folder (`~/.local/state/sessions/handoffs`) without asking. It adds no other permissions.
- Status, notes and settings files are created in your home folder with your default permissions.
