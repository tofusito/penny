#!/bin/sh
# Follows "Install" in the README on a clean checkout, with made-up values, and checks that a new
# person can sign in, add a card and record payments. Refuses to run where there is already a .env.
# It deletes the volume it creates. Meant for CI.
set -eu
cd "$(dirname "$0")/.."
[ ! -e .env ] || { echo "There is already a .env: not touching it."; exit 1; }
export COMPOSE_PROJECT_NAME=penny-install-test
U=http://127.0.0.1:8080
JAR=$(mktemp)
trap 'docker compose logs --tail 20; docker compose down -v; rm -f .env "$JAR"' EXIT
KEY=$(openssl rand -hex 32)
PASS=$(openssl rand -hex 12)
sed -e "s/^APP_PASSWORD=.*/APP_PASSWORD='$PASS'/" -e "s/^APP_IPHONE_KEY=.*/APP_IPHONE_KEY=$KEY/" .env.example > .env
docker compose up -d --build --wait

is() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; exit 1; fi; }
send() { curl -sS "$@" -H 'Content-Type: application/json'; }
pay() { send "$U/ingest" -H "Authorization: Bearer $KEY" -d "{\"merchant\":\"Example\",\"amount\":\"$1\",\"card\":\"$2\",\"occurred_at\":\"$(date -u +%Y-%m-%dT%H:%M:%SZ)\"}"; }

is "closed without a password" "$(curl -s -o /dev/null -w '%{http_code}' $U/api/settings)" 401
send $U/api/session -c "$JAR" -d "{\"password\":\"$PASS\"}" -o /dev/null -f
is "no cards to begin with" "$(curl -sS -b "$JAR" $U/api/settings | grep -c '"cards":\[\]')" 1
send -X PUT $U/api/settings/cards -b "$JAR" -d '[{"last4":"1111","name":"Mine","type":"debit","account_id":null}]' -f
is "my card is saved" "$(pay '12,50 €' 1111)" '{"saved":true}'
is "another card is ignored" "$(pay '9,00 €' 9999 | grep -c '"ignored":true')" 1
is "only one payment" "$(curl -sS -b "$JAR" $U/api/payments | grep -o '"merchant":"Example"' | wc -l | tr -d ' ')" 1
