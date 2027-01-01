#!/usr/bin/env bash
# Checks a running frontend container the way the public proxy uses it: every address in the pages
# starts with /pandemic, and every request reaches the container with that prefix removed.
#   bash scripts/smoke-frontend.sh http://127.0.0.1:8090
set -euo pipefail
host=${1:?usage: smoke-frontend.sh http://host:port}
base=/pandemic
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "smoke test: $*" >&2
  exit 1
}

# expect <path> <status> <content type prefix>
expect() {
  local got
  got=$(curl -sS -o "$work/body" -w '%{http_code} %{content_type}' "$host$1")
  case "$got" in
    "$2 $3"*) ;;
    *) fail "$1 answered '$got', expected '$2 $3'" ;;
  esac
}

curl -fsS -o /dev/null --retry 30 --retry-delay 1 --retry-all-errors "$host/"

expect / 200 text/html
cp "$work/body" "$work/index.html"
for path in /play /play/BCDF '/play?mode=local' /replay/6f9619ff-8b86-4d01-b42d-00cf4fc964ff /party/3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90; do
  expect "$path" 200 text/html
  cmp -s "$work/body" "$work/index.html" || fail "$path is not the app shell"
done

refs=$(grep -oE '(href|src|import\()="?[^" )]*|import\("[^"]*' "$work/index.html" | sed -E 's/^[^"]*"//' | sort -u)
[ -n "$refs" ] || fail "the app shell refers to no files"
for ref in $refs; do
  case "$ref" in
    "$base"/*) ;;
    *) fail "the app shell refers to $ref, outside $base/" ;;
  esac
  case "$ref" in
    *.js) type=application/javascript ;;
    *.css) type=text/css ;;
    *.webmanifest) type=application/manifest+json ;;
    *) type=image/ ;;
  esac
  expect "${ref#"$base"}" 200 "$type"
done

expect /service-worker.js 200 application/javascript
expect /_app/immutable/missing.js 404 text/html

# Opened directly, without a proxy that removes the prefix.
expect "$base/" 200 text/html
expect "$base/service-worker.js" 200 application/javascript
location=$(curl -sS -o /dev/null -w '%{http_code} ' -D - "$host$base" | tr -d '\r' | sed -n 's/^[Ll]ocation: //p')
[ "$location" = "$base/" ] || fail "$base redirects to '$location'"

# A shared replay is not cached, indexed or named to other sites, and says where its data is.
token=0123456789abcdef0123456789abcdef01234567
for prefix in '' "$base"; do
  headers=$(curl -sSI "$host$prefix/shared/$token?x" | tr -d '\r')
  for line in 'HTTP/1.1 200 OK' 'Content-Type: text/html' 'Cache-Control: no-store' 'Referrer-Policy: no-referrer' \
    'X-Content-Type-Options: nosniff' 'X-Robots-Tag: noindex, nofollow, noarchive' \
    "Link: <$base/api/shared/$token>; rel=\"alternate\"; type=\"application/json\""; do
    grep -qxF "$line" <<<"$headers" || fail "$prefix/shared/ has no header '$line'"
  done
  if curl -sSI "$host$prefix/shared/${token}0%0d%0aX-Bad:1" | grep -qiE '^(link|x-bad):'; then
    fail "a bad token gets into the Link header"
  fi
done

headers=$(curl -sSI "$host/service-worker.js")
if grep -qi '^service-worker-allowed:' <<<"$headers"; then fail "the worker may control more than $base/"; fi
echo "smoke test: ok"
