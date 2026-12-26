#!/bin/sh
# Puts the website without its examples into a folder: sh site/build.sh FOLDER
set -eu
folder=$1
here=$(dirname "$0")
cargo build --locked --release --package repo-stats-web --target wasm32-unknown-unknown
mkdir -p "$folder"
cp "$here"/*.html "$here"/*.css "$here"/*.js "$here"/*.svg "$folder"
target=${CARGO_TARGET_DIR:-$here/../target}
cp "$target/wasm32-unknown-unknown/release/repo_stats_web.wasm" "$folder/engine.wasm"
