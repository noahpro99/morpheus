# Shared helpers for the dev homeserver scripts. Source, don't execute.

HS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The servers and their state live in the main checkout (there is one Synapse, whichever worktree runs the
# script): HS_HOME is its dev/homeserver, which is HS_DIR itself in the main checkout.
HS_HOME="$HS_DIR"
if _common=$(git -C "$HS_DIR" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && [[ -d "${_common%/.git}/dev/homeserver" ]]; then
  HS_HOME="${_common%/.git}/dev/homeserver"
fi
HS_HOME="${MORPHEUS_HS_HOME:-$HS_HOME}"  # tests of this script from a worktree that has not reached the main checkout yet
# MORPHEUS_HS_INSTANCE selects a second homeserver, each its own Synapse with its own data dir and seed markers,
# so lanes never share users or rooms: desk = the desktop and android2 lanes (:8009), desk2 = the desktop2 lane (:8011), phone = the phone2 lane
# (:8010). Unset: the main one on :8008 (the only one with calls, and the one the emulator reaches).
HS_EXTRA=""   # the instance's name when it is not the main one
case "${MORPHEUS_HS_INSTANCE:-}" in
  desk)  HS_EXTRA=desk;  HS_URL="${MORPHEUS_HS_DESK_URL:-http://localhost:8009}" ;;  # not MORPHEUS_HOMESERVER: the dev shell exports it as :8008
  desk2) HS_EXTRA=desk2; HS_URL="${MORPHEUS_HS_DESK2_URL:-http://localhost:8011}" ;;  # a second desktop lane (desktop2)
  phone) HS_EXTRA=phone; HS_URL="${MORPHEUS_HS_PHONE_URL:-http://localhost:8010}" ;;
  "") ;;
  *) echo "unknown MORPHEUS_HS_INSTANCE '${MORPHEUS_HS_INSTANCE}' (desk, desk2 or phone)" >&2; exit 2 ;;
esac
if [[ -n "$HS_EXTRA" ]]; then
  COMPOSE_FILE="$HS_HOME/docker-compose.$HS_EXTRA.yml"
  HS_DATA="$HS_HOME/data-$HS_EXTRA"
  HS_STATE="$HS_HOME/state-$HS_EXTRA"
  mkdir -p "$HS_STATE"
else
  HS_URL="${MORPHEUS_HOMESERVER:-http://localhost:8008}"
  COMPOSE_FILE="$HS_HOME/docker-compose.yml"
  HS_DATA="$HS_HOME/data"
  HS_STATE="$HS_HOME"
fi

compose() {
  if docker compose version >/dev/null 2>&1; then
    docker compose -f "$COMPOSE_FILE" "$@"
  else
    docker-compose -f "$COMPOSE_FILE" "$@"
  fi
}

# register_user <name> <password> [--admin]
register_user() {
  local name="$1" password="$2" flag="${3:---no-admin}"
  local out
  if out=$(compose exec -T synapse register_new_matrix_user \
      -c /data/homeserver.yaml -u "$name" -p "$password" "$flag" http://localhost:8008 2>&1); then
    echo "  + @$name:localhost"
  elif grep -q "already taken" <<<"$out"; then
    echo "  = @$name:localhost (exists)"
  else
    echo "$out" >&2
    return 1
  fi
}

# login <name> <password>  -> prints access token
login() {
  curl -fsS -X POST "$HS_URL/_matrix/client/v3/login" \
    -H 'Content-Type: application/json' \
    -d "$(jq -nc --arg u "$1" --arg p "$2" \
      '{type:"m.login.password", identifier:{type:"m.id.user", user:$u}, password:$p, initial_device_display_name:"seed"}')" \
    | jq -r .access_token
}

# api <token> <method> <path> [json-body]
api() {
  local token="$1" method="$2" path="$3" body="${4:-}"
  if [[ -n "$body" ]]; then
    curl -fsS -X "$method" "$HS_URL$path" -H "Authorization: Bearer $token" \
      -H 'Content-Type: application/json' -d "$body"
  else
    curl -fsS -X "$method" "$HS_URL$path" -H "Authorization: Bearer $token"
  fi
}
