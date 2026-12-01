#!/bin/sh
set -eu
repo="humanIntellisense/agent-sessions"
dir="${SESSIONS_INSTALL_DIR:-$HOME/.local/bin}"
version="${SESSIONS_VERSION:-latest}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)               target=x86_64-unknown-linux-musl ;;
  Linux-aarch64|Linux-arm64)  target=aarch64-unknown-linux-musl ;;
  Darwin-arm64)               target=aarch64-apple-darwin ;;
  Darwin-x86_64)              target=x86_64-apple-darwin ;;
  *) echo "No prebuilt binary for $(uname -s) $(uname -m). Build from source: cargo install --git https://github.com/$repo" >&2; exit 1 ;;
esac

if [ "$version" = latest ]; then
  base="https://github.com/$repo/releases/latest/download"
else
  base="https://github.com/$repo/releases/download/$version"
fi
file="sessions-$target.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "Downloading $file …"
curl -fsSL "$base/$file" -o "$tmp/$file"
curl -fsSL "$base/$file.sha256" -o "$tmp/$file.sha256"
expected=$(cut -d' ' -f1 < "$tmp/$file.sha256")
if command -v sha256sum >/dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$file" | cut -d' ' -f1)
else
  actual=$(shasum -a 256 "$tmp/$file" | cut -d' ' -f1)
fi
if [ "$expected" != "$actual" ]; then
  echo "Checksum mismatch for $file; not installing." >&2
  exit 1
fi

tar -xzf "$tmp/$file" -C "$tmp"
mkdir -p "$dir"
install -m 755 "$tmp/sessions" "$dir/sessions"
echo "Installed $dir/sessions ($("$dir/sessions" --version))"

command -v tmux >/dev/null 2>&1 || echo "Note: tmux is not installed yet; sessions needs tmux 3.0 or later."
case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    case "${SHELL##*/}" in
      zsh)  rc="$HOME/.zshrc";    line="export PATH=\"$dir:\$PATH\"" ;;
      bash) rc="$HOME/.bashrc";   line="export PATH=\"$dir:\$PATH\"" ;;
      fish) rc="";                line="" ;;
      *)    rc="$HOME/.profile";  line="export PATH=\"$dir:\$PATH\"" ;;
    esac
    if [ -n "$rc" ]; then
      echo "Note: $dir is not in your PATH. Add it, then open a new terminal:"
      echo "  echo '$line' >> $rc"
    else
      echo "Note: $dir is not in your PATH. Add it: fish_add_path $dir"
    fi ;;
esac
echo "Next: run 'sessions install' once, then 'sessions'."
