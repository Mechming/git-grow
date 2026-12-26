#!/bin/sh
# Installs git-grow for Linux and macOS:
#
#     curl -fsSL https://mechming.github.io/git-grow/install.sh | sh
#
# It goes to ~/.local/bin. Set GIT_GROW_FOLDER for another folder.
set -eu

main() {
  case $(uname -s) in
    Linux) system=Linux ;;
    Darwin) system=macOS ;;
    *) stop "There is no installer for this system. Look at https://github.com/Mechming/git-grow/releases/latest" ;;
  esac
  case $(uname -m) in
    x86_64 | amd64) machine=X64 ;;
    aarch64 | arm64) machine=ARM64 ;;
    *) stop "There is no finished program for this processor. Try: cargo install --git https://github.com/Mechming/git-grow" ;;
  esac
  folder=${GIT_GROW_FOLDER:-$HOME/.local/bin}
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  curl --fail --silent --show-error --location --output "$work/git-grow.tar.gz" \
    "https://github.com/Mechming/git-grow/releases/latest/download/git-grow-$system-$machine.tar.gz"
  tar -xzf "$work/git-grow.tar.gz" -C "$work"
  mkdir -p "$folder"
  mv "$work/git-grow" "$folder/git-grow"
  echo "Installed $("$folder/git-grow" --version) to $folder"
  case ":$PATH:" in
    *":$folder:"*) echo "Run it in a repository: git grow" ;;
    *) echo "Add $folder to your PATH, then run it in a repository: git grow" ;;
  esac
}

stop() {
  echo "$1" >&2
  exit 1
}

# At the end, so that a download that breaks off does nothing.
main
