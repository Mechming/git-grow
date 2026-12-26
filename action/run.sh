#!/usr/bin/env bash
# Runs git-grow for the checked out repository in a GitHub workflow.
set -euo pipefail

if [[ -z "$HTML$SVG$PUBLISH_TOKEN" ]]; then
  echo "::error::Set html, svg or publish, so that there is something to write."
  exit 1
fi
if [[ -z "$GARDEN" && $(git rev-parse --is-shallow-repository) == true ]]; then
  echo "::error::Use actions/checkout with fetch-depth: 0. Otherwise the history is missing."
  exit 1
fi

# The version of the program is that of the action.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ACTION/Cargo.toml" | head -n 1)
name="git-grow-$RUNNER_OS-$RUNNER_ARCH"
folder="$RUNNER_TEMP/git-grow-$version"
releases=https://github.com/Mechming/git-grow/releases/download
mkdir -p "$folder"
if curl --fail --silent --show-error --location --retry 3 \
  --output "$folder/program.tar.gz" "$releases/v$version/$name.tar.gz"; then
  # Not with the whole path, because tar takes the D: of Windows for a computer.
  (cd "$folder" && tar -xzf program.tar.gz)
  program="$folder/git-grow"
else
  echo "There is no finished program for this version and system, so it is built now."
  cargo install --quiet --locked --path "$ACTION" --root "$folder"
  program="$folder/bin/git-grow"
fi

options=()
[[ -n "$SVG" ]] && options+=(--svg "$SVG")
while IFS= read -r pattern; do
  [[ -n "$pattern" ]] && options+=(--exclude "$pattern")
done <<< "$EXCLUDE"
if [[ -n "$GARDEN" ]]; then
  # Reads many repositories, so once has to be enough. With = a name can never be
  # another option.
  [[ -n "$HTML" ]] && options+=("--html=$HTML")
  [[ -n "$PUBLISH_TOKEN" ]] && options+=(--publish)
  status=0
  said=$("$program" "--garden=$GARDEN" --no-open --plain "${options[@]}" 2>&1) || status=$?
  # The page of the run shows the result, and what is left to do.
  printf '%s\n' "$said"
  printf '```\n%s\n```\n' "$said" >> "$GITHUB_STEP_SUMMARY"
  [[ $status == 0 ]] || echo "::error::${said##*$'\n'}"
  exit "$status"
fi
options+=(--no-fetch --no-open --plain)
"$program" . "${options[@]}"
if [[ -n "$HTML" ]]; then
  "$program" . "${options[@]}" --html="$HTML"
fi
