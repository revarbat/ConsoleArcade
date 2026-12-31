#!/bin/bash
# Which lines do the tests run? Prints a table, then every line that no test ran. Fails below 100%.
# Runs the ignored tests too: they are tools (screenshots, Crypt's bot), and their output goes to target/coverage.
# Each test is a process of its own: threads that share the line counters make each other very slow.
set -e
cd "$(dirname "$0")/.."
PATH="$PATH:$(echo "$(rustc --print sysroot)"/lib/rustlib/*/bin):/opt/homebrew/opt/llvm/bin:/usr/local/opt/llvm/bin"
out=$PWD/target/coverage
rm -rf "$out/run"; mkdir -p "$out/run"
export RUSTFLAGS="-C instrument-coverage" CARGO_TARGET_DIR="$out/build" LLVM_PROFILE_FILE="$out/run/%p.profraw"
export SHOTS="$out/run" CRYPT_GALLERY="$out/run" CRYPT_RUNS=8
bins=$(cargo test --no-run 2>&1 | tee "$out/run/build.txt" | sed -n 's/.*Executable.*(\(.*\))/\1/p')
[ -n "$bins" ] || { cat "$out/run/build.txt"; exit 1; }
for b in $bins; do "$b" --list --include-ignored 2>/dev/null | sed -n "s|\(.*\): test$|$b \1|p"; done |
    xargs -P 8 -L 1 sh -c '"$0" --exact "$1" --include-ignored > "$SHOTS/$1.log" 2>&1 || { echo "FAILED $1"; cat "$SHOTS/$1.log"; exit 1; }'
llvm-profdata merge -sparse "$out"/run/*.profraw -o "$out/all.profdata"
args=("$(echo "$bins" | head -1)" -object "$out/build/debug/console-arcade" -instr-profile="$out/all.profdata" '--ignore-filename-regex=(registry|rustc|library|tests/)')
llvm-cov report "${args[@]}" | awk 'NR == 1 || /\.rs|TOTAL/ { print $1, (NR == 1 ? "Lines Missed Cover" : $8 " " $9 " " $10) }' | column -t | tee "$out/table.txt"
llvm-cov show "${args[@]}" --show-instantiations=false > "$out/lines.txt"
! awk '/^\/.*:$/ { file = $0 } /^ *[0-9]+\| *0\|/ { print file $0 }' "$out/lines.txt" | grep .
grep -q "^TOTAL.* 0 *100.00%" "$out/table.txt" # also counts one-line closures that never ran
