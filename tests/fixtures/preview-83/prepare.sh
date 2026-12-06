#!/usr/bin/env bash
# Prepare the two rollback readers without changing the working checkout.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
fixture="$root/tests/fixtures/preview-83"
revision=96c5ad25504b5dd57461eb6e7521b251a8515bd3
previous=${1:?supply a new directory for the preview.83 source}
mkdir "$previous"
previous=$(cd "$previous" && pwd)
cd "$root"
if ! git cat-file -e "$revision^{commit}" 2>/dev/null; then
    # PR CI checks out only two commits.
    git fetch --no-tags --depth=1 origin "$revision"
fi
git archive "$revision" | tar -x -C "$previous"
example="$previous/crates/plait-client/examples/preview-83"
mkdir -p "$example"
cp "$fixture/desktop.rs" "$example/"
cp "$fixture/reader.rs" "$example/main.rs"
(cd "$previous" && cargo build --locked --target-dir "$previous/target" -p plait-client --example preview-83)
cp "$previous/target/debug/examples/preview-83" "$previous/desktop-reader"
cp "$fixture/read-host.mjs" "$previous/runtime/"
cp "$root/runtime/test/support/preview-83.ts" "$previous/runtime/test/support/"
(cd "$previous/runtime" && npm ci --ignore-scripts --omit=optional)
