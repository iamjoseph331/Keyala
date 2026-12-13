#!/usr/bin/env bash
# Gate G2 (docs/keyala-for-agents.md §16): only the Developer ID signed keyala-agent may read the saved
# connection token from the Keychain.
#
# Before running: install the signed release (brew install …), delete any token saved by an older unsigned
# build (`security delete-generic-password -s io.keyala.agent`), then pair once with the signed binary.
# Run on the Mac that signs, with the same identity as the release:
#
#   KEYALA_SIGN_IDENTITY="Developer ID Application: <Name> (<TEAMID>)" sdk/agent-mcp/release/g2-check.sh
#
# Probes that should be refused make macOS show a Keychain dialog: click **Deny**, never Always Allow
# (that would add the probe to the item's access list). Results go to stdout and g2-results.txt.
set -u
cd "$(dirname "$0")/.."
: "${KEYALA_SIGN_IDENTITY:?set KEYALA_SIGN_IDENTITY to the release identity}"
SIGNED=$(readlink -f "$(command -v keyala-agent)")
W=$(mktemp -d)
OUT=$PWD/g2-results.txt
echo "G2 $(date -u +%FT%TZ) signed=$SIGNED $("$SIGNED" --version)" | tee "$OUT"
codesign -d --requirements - "$SIGNED" 2>&1 | grep designated | tee -a "$OUT"

# Reads the token the way an agent does: `keyala-agent mcp` started from a non-terminal parent.
read_token() {
  printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"keyala_status","arguments":{}}}' \
    | "$1" mcp 2>&1 | tail -1
}

probe() { # name, binary, expect (read|refused), how
  local res got dialog
  echo; echo "== $1"
  if [[ $4 == status ]]; then res=$("$2" status 2>&1); else res=$(read_token "$2"); fi
  if grep -q "account" <<<"$res"; then got=read; else got=refused; fi
  read -r -p "Did a Keychain dialog appear? [y/n] " dialog
  local verdict=FAIL
  [[ $got == "$3" ]] && { [[ $3 == read && $dialog == n ]] || [[ $3 == refused && $dialog == y ]]; } && verdict=PASS
  echo "$verdict  $1: expected $3, got $got, dialog=$dialog" | tee -a "$OUT"
}

echo "Building an unsigned copy and a new-version copy (a few minutes)…"
cargo build --release --locked -q && cp target/release/keyala-agent "$W/unsigned"
rsync -a --exclude target --exclude dist ./ "$W/src/"
sed -i '' 's/^version = "\(.*\)"/version = "\1-g2"/' "$W/src/Cargo.toml"
(cd "$W/src" && cargo build --release -q) && cp "$W/src/target/release/keyala-agent" "$W/newver"
codesign -f -s "$KEYALA_SIGN_IDENTITY" --options runtime --identifier io.keyala.agent "$W/newver"
cp "$SIGNED" "$W/otherid" && codesign -f -s "$KEYALA_SIGN_IDENTITY" --options runtime --identifier io.keyala.agent.probe "$W/otherid"
cp "$SIGNED" "$W/adhoc" && codesign -f -s - --identifier io.keyala.agent "$W/adhoc"

probe "1 signed binary, from shell (status)" "$SIGNED" read status
probe "1 signed binary, as MCP server (keyala_status)" "$SIGNED" read mcp
probe "2a unsigned build of the same source" "$W/unsigned" refused mcp
probe "2b ad-hoc signed copy, same identifier" "$W/adhoc" refused mcp
probe "2c same team, different identifier" "$W/otherid" refused mcp
if [[ -n "${KEYALA_OTHER_IDENTITY:-}" ]]; then
  cp "$SIGNED" "$W/otherteam" && codesign -f -s "$KEYALA_OTHER_IDENTITY" --identifier io.keyala.agent "$W/otherteam"
  probe "2d other Developer ID, same identifier" "$W/otherteam" refused mcp
else
  echo "SKIP  2d other Developer ID: set KEYALA_OTHER_IDENTITY to a second team's identity" | tee -a "$OUT"
fi
cp "$SIGNED" "$W/backup"
cp -f "$W/unsigned" "$SIGNED"
probe "3 installed binary replaced in place" "$SIGNED" refused mcp
cp -f "$W/backup" "$SIGNED"
probe "4 new version, same identity" "$W/newver" read mcp
probe "1 signed binary again, after restore" "$SIGNED" read mcp

echo; echo "5 (launch from Claude Code and Codex): run keyala_status from both clients; the same binary must"
echo "  read the token with no dialog. Record it in g2-results.txt."
echo "Results: $OUT"
rm -rf "$W"
