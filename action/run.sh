#!/usr/bin/env bash
# Runs repo-stats for the checked out repository in a GitHub workflow.
set -euo pipefail

if [[ -z "$HTML$SVG" ]]; then
  echo "::error::Set html or svg, so that there is something to write."
  exit 1
fi
if [[ $(git rev-parse --is-shallow-repository) == true ]]; then
  echo "::error::Use actions/checkout with fetch-depth: 0. Otherwise the history is missing."
  exit 1
fi

# The version of the program is that of the action.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ACTION/Cargo.toml" | head -n 1)
name="repo-stats-$RUNNER_OS-$RUNNER_ARCH"
folder="$RUNNER_TEMP/repo-stats-$version"
releases=https://github.com/Mechming/repo-stats/releases/download
mkdir -p "$folder"
if curl --fail --silent --show-error --location --retry 3 \
  --output "$folder/program.tar.gz" "$releases/v$version/$name.tar.gz"; then
  # Not with the whole path, because tar takes the D: of Windows for a computer.
  (cd "$folder" && tar -xzf program.tar.gz)
  program="$folder/repo-stats"
else
  echo "There is no finished program for this version and system, so it is built now."
  cargo install --quiet --locked --path "$ACTION" --root "$folder"
  program="$folder/bin/repo-stats"
fi

options=(--no-fetch --no-open --plain)
[[ -n "$SVG" ]] && options+=(--svg "$SVG")
while IFS= read -r pattern; do
  [[ -n "$pattern" ]] && options+=(--exclude "$pattern")
done <<< "$EXCLUDE"
"$program" . "${options[@]}"
if [[ -n "$HTML" ]]; then
  "$program" . "${options[@]}" --html="$HTML"
fi
