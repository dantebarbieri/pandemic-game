#!/usr/bin/env bash
# Sends requests that carry seat tokens and private links, including ones that fail, and checks that
# none of them shows up in the logs.
#   bash scripts/check-logs.sh nginx http://127.0.0.1:8090 docker logs frontend
#   bash scripts/check-logs.sh server http://127.0.0.1:8091 docker logs backend
set -euo pipefail
usage="usage: check-logs.sh nginx|server http://host:port <command that prints the logs>"
kind=${1:?$usage}
host=${2:?$usage}
shift 2
[ $# -gt 0 ] || { echo "$usage" >&2; exit 2; }
secret=PrivateLink$RANDOM$RANDOM
base=/pandemic

fail() {
  echo "log check: $*" >&2
  exit 1
}

get() { curl -sS -o /dev/null --max-time 10 -H "Referer: http://games.test$base/shared/$secret?token=$secret" "$@"; }

ready=/
[ "$kind" = nginx ] || ready=/api/health
curl -fsS -o /dev/null --retry 30 --retry-delay 1 --retry-all-errors "$host$ready"

for prefix in '' "$base"; do
  for path in "/shared/$secret" "/%73hared/$secret" "/a%0A/shared/$secret" "/party/$secret" "/api/shared/$secret" \
    "/api/party/$secret" "/api/rooms/BCDF/ws?token=$secret" "/play?token=$secret" "/_app/immutable/missing.js?token=$secret"; do
    get "$host$prefix$path"
  done
  get -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' \
    -H 'Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==' "$host$prefix/api/rooms/BCDF/ws?token=$secret"
  # Too large a body, and too long an address.
  head -c 2000000 /dev/zero | get -X POST --data-binary @- "$host$prefix/api/shared/$secret?token=$secret" || true
  get "$host$prefix/shared/$secret?token=$secret$(printf '%09000d' 0)" || true
done
get -H 'Host: a b' "$host/play?token=$secret"
# Requests that are refused before any path is looked up.
address=${host#http://}
for request in "GET /shared/$secret?token=$secret HTTP/9.9" "GET /shared/$secret?token=$secret HTTP/1.1" "BAD! /shared/$secret HTTP/1.1"; do
  exec 3<>"/dev/tcp/${address%:*}/${address##*:}"
  printf '%s\r\nReferer: /?token=%s\r\n\r\n' "$request" "$secret" >&3
  timeout 5 cat <&3 >/dev/null || true
  exec 3>&-
done

sleep 1
logs=$("$@" 2>&1)
if grep -F "$secret" <<<"$logs" >&2; then fail "the $kind log has private links in it"; fi
if [ "$kind" = nginx ]; then
  # The requests above are in the log, and so is what nginx says about itself.
  for line in 'start worker process' 'GET /api/shared/- HTTP/1.1" 50' 'GET /api/rooms/BCDF/ws HTTP/1.1" 50' 'POST /api/shared/- HTTP/1.1" 413'; do
    grep -qF "$line" <<<"$logs" || fail "the log has no line with: $line"
  done
fi
echo "log check ($kind): ok"
