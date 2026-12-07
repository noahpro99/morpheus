#!/usr/bin/env bash
# The OAuth (MAS) homeserver for the QR sign-in e2e (#760): `mas-up.sh [up|down]`. Generates the configs on first run (keys and secrets
# stay in the git-ignored data-mas/), starts Synapse + MAS + Postgres + Caddy, registers alice and bob (password "<name>-password").
# Everything is local at run time; the images are pulled once. The homeserver is http://localhost:8018.
set -euo pipefail
source "$(dirname "$0")/lib.sh"
HS_HOME="${MORPHEUS_HS_HOME:-$HS_DIR}"  # config and data live beside this script (the compose file mounts relative paths)
COMPOSE_FILE="$HS_HOME/docker-compose.mas.yml"
MAS_URL="${MORPHEUS_MAS_HOMESERVER:-http://localhost:8018}"
D="$HS_HOME/data-mas"
export MORPHEUS_UID MORPHEUS_GID
MORPHEUS_UID=$(id -u); MORPHEUS_GID=$(id -g)
MAS_IMAGE=ghcr.io/element-hq/matrix-authentication-service:latest

if [[ "${1:-up}" == down ]]; then compose down; exit 0; fi
if [[ "${1:-up}" == user ]]; then  # `mas-up.sh user <name>`: a fresh account (password "<name>-password") on the running stack, so a test run starts clean
  compose exec -T mas mas-cli manage register-user --yes --ignore-password-complexity --password "${2:?name}-password" "$2" --config /config/config.yaml --config /config/overrides.yaml >/dev/null; exit
fi

mkdir -p "$D/synapse" "$D/mas" "$D/postgres"
cp "$HS_HOME/mas/overrides.yaml" "$D/mas/overrides.yaml"
if [[ ! -f "$D/synapse/homeserver.base.yaml" ]]; then
  echo "generating the synapse config…"
  compose run --rm synapse generate >/dev/null
  cp "$D/synapse/homeserver.yaml" "$D/synapse/homeserver.base.yaml"
fi
cat "$D/synapse/homeserver.base.yaml" "$HS_HOME/mas/synapse-overrides.yaml" >"$D/synapse/homeserver.yaml"
if [[ ! -f "$D/mas/config.yaml" ]]; then
  echo "generating the MAS config (keys and secrets)…"
  docker run --rm "$MAS_IMAGE" config generate 2>/dev/null >"$D/mas/config.yaml"
fi

compose up -d postgres
compose up -d --force-recreate synapse  # the config is rewritten on every run
echo -n "waiting for synapse"
until [[ "$(docker inspect -f '{{.State.Health.Status}}' morpheus-mas-synapse 2>/dev/null)" == healthy ]]; do echo -n .; sleep 2; done; echo
compose run --rm mas database migrate --config /config/config.yaml --config /config/overrides.yaml >/dev/null
compose up -d mas front
echo -n "waiting for the homeserver"
for _ in $(seq 1 60); do
  curl -fsS "$MAS_URL/_matrix/client/versions" >/dev/null 2>&1 && curl -fsS "http://localhost:8019/.well-known/openid-configuration" >/dev/null 2>&1 && break
  echo -n .; sleep 1
done; echo " ready at $MAS_URL"

mas_register() {  # <name> <password>
  local out
  if out=$(compose exec -T mas mas-cli manage register-user --yes --ignore-password-complexity --password "$2" "$1" \
      --config /config/config.yaml --config /config/overrides.yaml 2>&1); then echo "  + @$1:localhost"
  elif grep -qi "already\|exists\|taken" <<<"$out"; then echo "  = @$1:localhost (exists)"
  else echo "$out" >&2; return 1; fi
}
mas_register alice alice-password
mas_register bob bob-password
