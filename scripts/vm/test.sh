#!/bin/bash
# Builds the tests in the container, and runs them in the virtual machine, as some of them start programs:
#   test.sh [what cargo test takes to choose crates, such as -p hub-core]
# The sources are at the same path in there, which is where the tests look for their files.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
vm=$root/scripts/vm/vm.sh
list=$(mktemp)
trap 'rm -f "$list"' EXIT
[ $# -gt 0 ] || set -- --workspace --features hub-input/pad-test
"$root/scripts/vm/build.sh" test --no-run --message-format json-render-diagnostics "$@" >"$list.json"
# Each program of a test, with the folder of its crate; and the programs that tests start.
python3 - "$list.json" >"$list" <<'PY'
import json, os, sys
for line in open(sys.argv[1]):
    if not line.startswith("{"):
        continue
    made = json.loads(line)
    if made.get("reason") == "compiler-artifact" and made.get("executable"):
        kind = "test" if made["profile"]["test"] else "program"
        print(kind, os.path.dirname(made["manifest_path"]), made["executable"], sep="\t")
PY
rm -f "$list.json"
"$vm" root "mkdir -p '$root' '$main/target/vm/build' && chown tester: '$main' && chown -R tester: '$main'"
(cd "$root" && git ls-files -co --exclude-standard | grep -v '^scripts/vm/' >"$list.files" && "$vm" sync "$list.files" "$root")
cut -f3 "$list" >"$list.files"
"$vm" sync "$list.files" /
rm -f "$list.files"
"$vm" run 'cat >tests' <"$list"
"$vm" run 'bash -s' <<'INSIDE'
. /etc/profile
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
passed=0 failed=0
while IFS=$'\t' read -r kind crate program; do
    [ "$kind" = test ] || continue
    cd "$crate" || exit 1
    if out=$(CARGO_MANIFEST_DIR=$crate CARGO_PKG_NAME=${crate##*/} "$program" 2>&1 </dev/null); then :; else
        failed=$((failed + 1))
        printf '%s\n' "== $program" "$out" | tail -n 60
    fi
    count=$(sed -n 's/^test result:.* \([0-9]*\) passed;.*/\1/p' <<<"$out" | tail -n 1)
    passed=$((passed + ${count:-0}))
done <~/tests
echo "$passed tests passed, $failed programs of tests failed"
[ "$failed" = 0 ]
INSIDE
