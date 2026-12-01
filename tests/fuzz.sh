#!/bin/bash
# Runs examples/fuzz.rs on N cores for SECONDS, restarting a worker whose
# process died (a stack overflow) and keeping its last input; what is
# found ends up in DIR/crashes.
#
#   tests/fuzz.sh SECONDS [N] [DIR] [FILE.md...]
#
# Without files: mato's documentation and tests/bench, and the private
# bench ($MATO_BENCH_PRIVATE, default ~/src/writing/bench) if there is one.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
secs=${1:?seconds}; n=${2:-$(nproc)}; dir=${3:-$repo/target/fuzz}
shift $(( $# < 3 ? $# : 3 ))
cargo build --release --example fuzz --manifest-path "$repo/Cargo.toml" || exit 1
bin=$repo/target/release/examples/fuzz
files=("$@")
if [ ${#files[@]} = 0 ]; then
    mapfile -t files < <(find "$repo/docs" "$repo/tests/bench" "${MATO_BENCH_PRIVATE:-$HOME/src/writing/bench}" \
        -name '*.md' -not -path '*/site/out/*' 2>/dev/null)
fi
mkdir -p "$dir/crashes"
# diagrams of mutated documents go to a cache of their own
export XDG_CACHE_HOME=$dir/cache
end=$(( $(date +%s) + secs ))
worker() {
    local w=$dir/w$1 seed=$1
    mkdir -p "$w"; cd "$w" || return
    while [ "$(date +%s)" -lt "$end" ]; do
        seed=$(( seed * 6364136223846793005 + 1442695040888963407 ))
        "$bin" $(( end - $(date +%s) )) "${seed#-}" "${files[@]}" 2>/dev/null
        rc=$?
        # killed by a signal (a stack overflow aborts): keep the case
        if [ $rc -ge 128 ]; then
            for f in fuzz-case.md fuzz-case.grout; do
                [ -s "$f" ] && cp "$f" "$dir/crashes/abort-$(md5sum < "$f" | cut -c1-16).${f#fuzz-case.}" \
                    && echo "abort ($rc): $f" >> "$w/fuzz.log"
            done
        fi
        [ -d crashes ] && cp -n crashes/* "$dir/crashes/" 2>/dev/null
    done
}
for i in $(seq 1 "$n"); do worker "$i" & done
wait
awk '{c+=$1} END {print c " cases"}' "$dir"/w*/fuzz.count
ls "$dir/crashes" | grep -v '\.why$' | sed 's/-.*//' | sort | uniq -c
