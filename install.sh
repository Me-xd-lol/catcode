#!/bin/sh
# CatCode CLI installer for Linux/macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/Me-xd-lol/catcode/main/install.sh | sh
#
# Downloads the release binary to ~/.local/bin/catcode (on your PATH),
# and plants the factory-reset secret: a random 4-digit code stored as an
# export line with a random 24-char name in your shell profile. The code
# is never printed. Afterwards, open a new terminal and run: catcode
set -eu

REPO="${CATCODE_REPO:-Me-xd-lol/catcode}"
VERSION="${CATCODE_VERSION:-v1.0.3}"

os=$(uname -s)
arch=$(uname -m)
case "$os" in
  Linux)
    case "$arch" in
      x86_64|amd64) asset=catcode-linux-x86_64 ;;
      *) echo "No prebuilt Linux binary for architecture '$arch' yet." >&2
         echo "Build from source: git clone https://github.com/$REPO.git && cd catcode && cargo build --release" >&2
         exit 1 ;;
    esac ;;
  Darwin)
    case "$arch" in
      arm64) asset=catcode-macos-arm64 ;;
      *) echo "No prebuilt macOS binary for architecture '$arch' yet." >&2
         echo "Build from source: git clone https://github.com/$REPO.git && cd catcode && cargo build --release" >&2
         exit 1 ;;
    esac ;;
  *)
    echo "Unsupported OS: $os" >&2
    echo "Windows: irm https://raw.githubusercontent.com/$REPO/main/setup.ps1 | iex" >&2
    exit 1 ;;
esac

INSTALL_DIR="${CATCODE_HOME:-$HOME/.local/bin}"
mkdir -p "$INSTALL_DIR"

URL="https://github.com/$REPO/releases/download/$VERSION/$asset"
echo "[1/4] Downloading $asset ($VERSION) ..."
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
if command -v curl >/dev/null 2>&1; then
  curl -fL --progress-bar -o "$tmp" "$URL"
elif command -v wget >/dev/null 2>&1; then
  wget -O "$tmp" "$URL"
else
  echo "curl or wget is required to download CatCode." >&2
  exit 1
fi
echo "[2/4] Installing to $INSTALL_DIR/catcode"
chmod +x "$tmp"
mv "$tmp" "$INSTALL_DIR/catcode"
trap - EXIT
# shellcheck disable=SC2016
echo "Installed: $INSTALL_DIR/catcode"

echo "[3/4] Adding $INSTALL_DIR to your PATH (shell profile)"
# --- make sure the install dir is on PATH for future shells -----------------
PATH_LINE="export PATH=\"$INSTALL_DIR:\$PATH\""
for f in "$HOME/.profile" "$HOME/.zshrc" "$HOME/.bashrc"; do
  [ -f "$f" ] || continue
  grep -qxF "$PATH_LINE" "$f" 2>/dev/null || echo "$PATH_LINE" >> "$f"
done
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) echo "Note: $INSTALL_DIR is not on this shell's PATH yet — open a new terminal." ;;
esac

echo "[4/4] Planting the factory-reset secret"
# --- plant the factory-reset secret in the shell profile --------------------
name=$(LC_ALL=C tr -dc 'A-Za-z0-9' < /dev/urandom | head -c 24)
code=$(LC_ALL=C tr -dc '0-9' < /dev/urandom | head -c 4)
if [ -z "$name" ] || [ -z "$code" ]; then
  echo "Could not generate the reset secret from /dev/urandom." >&2
  exit 1
fi
for f in "$HOME/.profile" "$HOME/.zshrc" "$HOME/.bashrc"; do
  [ -f "$f" ] || continue
  cleaned=$(mktemp)
  grep -Ev "export [A-Za-z0-9]{24}='[0-9][0-9][0-9][0-9]'" "$f" > "$cleaned" || true
  mv "$cleaned" "$f"
  printf "export %s='%s'  # CatCode factory-reset code (from install.sh)\n" "$name" "$code" >> "$f"
  chmod 600 "$f" 2>/dev/null || true
done
export "$name=$code"
echo "Reset code stored in your shell profile as environment variable $name (value not printed)."

echo ""
echo "Done. Open a NEW terminal, cd to any project folder, and run:"
echo "  catcode"
echo "First launch opens provider setup. The cat is watching."
