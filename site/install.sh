#!/bin/sh
# Installs or updates git-grow for Linux and macOS:
#
#     curl -fsSL https://mechming.github.io/git-grow/install.sh | sh
#
# It only writes the file git-grow to ~/.local/bin. For another folder:
#
#     curl -fsSL https://mechming.github.io/git-grow/install.sh | GIT_GROW_FOLDER=/some/folder sh
set -eu

project=https://github.com/Mechming/git-grow

main() {
  case $(uname -s) in
    Linux) system=Linux ;;
    Darwin) system=macOS ;;
    *) stop "There is no installer for this system. Look at $project/releases/latest" ;;
  esac
  case $(uname -m) in
    x86_64 | amd64) machine=X64 ;;
    aarch64 | arm64) machine=ARM64 ;;
    *) stop "There is no finished program for this processor. With Rust you can build it: cargo install --git $project" ;;
  esac
  folder=${GIT_GROW_FOLDER:-$HOME/.local/bin}
  new="$folder/.git-grow-new"
  work=$(mktemp -d)
  trap 'rm -rf "$work" "$new"' EXIT
  curl --fail --silent --show-error --location --output "$work/git-grow.tar.gz" \
    "$project/releases/latest/download/git-grow-$system-$machine.tar.gz" ||
    stop "The download did not work. Try again, or look at $project/releases/latest"
  tar -xzf "$work/git-grow.tar.gz" -C "$work"
  mkdir -p "$folder"
  # Try it first, so that a version that works is never replaced by one that does not.
  mv "$work/git-grow" "$new"
  version=$("$new" --version 2>/dev/null) ||
    stop "The finished program does not run on this system. On Linux it needs glibc 2.34, which Ubuntu 22.04 and Debian 12 have. With Rust you can build it: cargo install --git $project"
  mv -f "$new" "$folder/git-grow"
  echo "Installed $version to $folder"
  case ":$PATH:" in
    *":$folder:"*) ;;
    *) explain_path ;;
  esac
  echo "Run it in any repository: git grow"
}

# Only says what to do, because the files of the shell belong to the user.
explain_path() {
  line="export PATH=\"$folder:\$PATH\""
  case ${SHELL:-} in
    */fish) command="fish_add_path \"$folder\"" ;;
    */zsh) command="echo '$line' >> ~/.zshrc && $line" ;;
    */bash)
      file=.bashrc
      # Terminals on a Mac do not read .bashrc.
      if [ "$system" = macOS ]; then file=.bash_profile; fi
      command="echo '$line' >> ~/$file && $line"
      ;;
    *) command=$line ;;
  esac
  echo
  echo "Your shell does not look into this folder yet. Run this once:"
  echo
  echo "    $command"
  echo
}

stop() {
  echo "$1" >&2
  exit 1
}

# At the end, so that a download that breaks off does nothing.
main
