#!/usr/bin/env bash
# Rerunnable requests for KEYALA-28 (keys, usage, statements) against a LOCAL server on the mock vendor.
#   KEYALA_DEV_LOGIN=1 KEYALA_VENDOR_MOCK=1 KEYALA_MASTER_KEY=$(openssl rand -base64 32) cargo run   # in backend/
#   backend/tests/api/keyala28.sh [http://localhost:8080]
# Fake keys only. Needs curl and jq; a Typst binary (KEYALA_TYPST_BIN) for the statement step.
set -euo pipefail
B=${1:-http://localhost:8080}
j() { curl -sS -H "Authorization: Bearer $SESS" -H 'Content-Type: application/json' "$@"; }
SESS=$(curl -sS -X POST "$B/v1/auth/dev" -d "{\"email\":\"api-$RANDOM@example.com\"}" | jq -r .session_token)
echo "== providers"; curl -sS "$B/v1/providers" | jq -c '.[].id'
echo "== create two keys"
K1=$(j -X POST "$B/v1/me/keys" -d '{"vendor":"openai","name":"Work laptop","project":"Atlas","api_key":"sk-FAKE-work-0001"}' | jq -r .id)
K2=$(j -X POST "$B/v1/me/keys" -d '{"vendor":"openai","name":"CI","api_key":"sk-FAKE-ci-0002"}' | jq -r .id)
echo "== patch, replace secret, check"
j -X PATCH "$B/v1/me/keys/$K2" -d '{"purpose":"nightly"}' | jq -c '{id,name,purpose,key_version}'
j -X PUT "$B/v1/me/keys/$K2/secret" -d '{"api_key":"sk-FAKE-ci-0003"}' | jq -c '{key_version,last4}'
j -X POST "$B/v1/me/keys/$K2/check" | jq -c .check
echo "== connect an app, pick a key, call twice"
APP=$(curl -sS -X POST "$B/v1/apps" -d '{"name":"Demo"}'); SECRET=$(jq -r .app_secret <<<"$APP"); APPID=$(jq -r .app_id <<<"$APP")
CODE=$(curl -sS -X POST "$B/v1/connect" -H "Authorization: Bearer $SECRET" -d '{"vendor":"openai"}' | jq -r .connect_code)
j -X POST "$B/v1/me/connect/$CODE/approve" -d '{}' | jq -c '{error}'   # 409 key_required: two keys
GID=$(j -X POST "$B/v1/me/connect/$CODE/approve" -d "{\"key_id\":\"$K1\",\"policy\":{\"mode\":\"ask\"}}" | jq -r .id)
TOK=$(curl -sS "$B/v1/connect/$CODE" -H "Authorization: Bearer $SECRET" | jq -r .grant_token)
j -X PATCH "$B/v1/me/grants/$GID" -d '{"policy":{"mode":"trust"}}' >/dev/null
for i in 1 2; do curl -sS -X POST "$B/v1/openai/chat/completions" -H "Authorization: Bearer $TOK" -d '{"model":"gpt-4o-mini","messages":[{"role":"user","content":"hi"}],"max_tokens":20}' | jq -c .mock_key_last4; done
j -X PUT "$B/v1/me/grants/$GID/key" -d "{\"key_id\":\"$K2\"}" | jq -c '{key_id,key}'
echo "== usage"
FROM=$(date -u -v-1d +%F 2>/dev/null || date -u -d yesterday +%F); TO=$(date -u -v+1d +%F 2>/dev/null || date -u -d tomorrow +%F)
j "$B/v1/me/usage?from=$FROM&to=$TO&group_by=key" | jq -c '{totals:.totals.requests,cost:.totals.cost_micro,groups:[.groups[]|{label,r:.totals.requests}]}'
echo "== statements"
j "$B/v1/me/statements/options?from=$FROM&to=$TO" | jq -c '.apps'
S=$(j -X POST "$B/v1/me/statements" -d "{\"period\":{\"from\":\"$FROM\",\"to\":\"$TO\"},\"scope\":{\"type\":\"all\",\"id\":null},\"app_ids\":[\"$APPID\"],\"formats\":[\"pdf\",\"csv\"],\"language\":\"en\",\"granularity\":\"key_app_model\"}")
jq -c '{number,files:[.files[]|{format,bytes,sha256}]}' <<<"$S"
SID=$(jq -r .id <<<"$S")
j "$B/v1/me/statements/$SID/files/csv" | head -c 400; echo
j -o /tmp/keyala28.pdf "$B/v1/me/statements/$SID/files/pdf" && file /tmp/keyala28.pdf
j -X DELETE "$B/v1/me/statements/$SID" -o /dev/null -w "delete statement -> %{http_code}\n"
j -X DELETE "$B/v1/me/keys/$K1" -o /dev/null -w "remove key -> %{http_code}\n"
