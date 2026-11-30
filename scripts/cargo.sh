#!/bin/sh
set -eu

project_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
if [ -x "$project_root/.tools/cargo/bin/cargo" ]; then
    export CARGO_HOME="$project_root/.tools/cargo"
    export RUSTUP_HOME="$project_root/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
cd "$project_root"
exec cargo "$@"
