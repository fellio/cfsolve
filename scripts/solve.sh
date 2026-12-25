#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
url="${1:?usage: scripts/solve.sh <url> [--tunnel] [--proxy url] [--machine dir] [--wait seconds]}"
shift
now_ms() {
  if [ -n "${EPOCHREALTIME:-}" ]; then
    local seconds="${EPOCHREALTIME%[.,]*}" fraction="${EPOCHREALTIME#*[.,]}"
    echo $(( seconds * 1000 + 10#${fraction:0:3} ))
  else
    echo $(( $(date +%s) * 1000 ))
  fi
}
started=$(now_ms)
elapsed() { echo $(( $(now_ms) - started )); }

binary=target/release/cf-solve
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) binary="$binary.exe" ;; esac
if [ ! -x "$binary" ] || [ -n "$(find src data profiles Cargo.toml -newer "$binary" -print -quit)" ]; then
  if ! build="$(cargo build --release --quiet 2>&1)"; then echo "$build" >&2; exit 1; fi
  started=$(now_ms)
fi

attempts="${CF_ATTEMPTS:-3}"
log="$(mktemp)"
body="$(mktemp)"
for attempt in $(seq 1 "$attempts"); do
  if "$binary" "$url" "$@" > "$body" 2> "$log"; then
    cat "$body"
    sed -n 's/^summary //p' "$log" >&2
    echo "$(elapsed) ms$([ "$attempt" -gt 1 ] && echo ", attempt $attempt")" >&2
    rm -f "$log" "$body"
    exit 0
  fi
  grep -E "^error" "$log" | head -3 >&2
  sed -n 's/^summary //p' "$log" >&2
done
echo "not solved in $attempts attempts, $(elapsed) ms" >&2
rm -f "$log" "$body"
exit 1
