#!/usr/bin/env bash
# A throwaway Synapse beside the dev one, for e2e tests that need server
# settings the dev one lacks (room directory publishing, URL previews of
# local pages): host networking on port 8020 (so it can fetch pages served
# on localhost), its own data in /tmp/morpheus-spare, users alice, bob and
# carol (password <name>-password) and no rooms. Run the tests against it
# with `just hs=http://localhost:8020 e2e <file>`. `spare.sh down` removes it.
# The port is :8020, not :8010: that is phone2's Synapse (MORPHEUS_HS_INSTANCE=phone). A user "morpheus-spare-marker" exists only
# here, so a test can tell the spare from any other server answering on the port (e2e discover.rs spare_up).
set -euo pipefail
DIR=/tmp/morpheus-spare
NAME=morpheus-synapse-spare
if [[ "${1:-}" == down ]]; then
  docker rm -f "$NAME" >/dev/null 2>&1 || true
  rm -rf "$DIR"
  exit 0
fi
if docker ps --format '{{.Names}}' | grep -qx "$NAME"; then
  echo "already running on http://localhost:8020"
  exit 0
fi
docker rm -f "$NAME" >/dev/null 2>&1 || true
rm -rf "$DIR" && mkdir -p "$DIR"
run=(docker run --rm --user "$(id -u):$(id -g)" -v "$DIR:/data" -e SYNAPSE_SERVER_NAME=localhost -e SYNAPSE_REPORT_STATS=no)
"${run[@]}" matrixdotorg/synapse:latest generate >/dev/null
# The dev overrides (no rate limits, open registration) from up.sh, then ours.
sed -n '/^# ---- morpheus dev overrides/,/^YAML/p' "$(dirname "$0")/up.sh" | grep -v '^YAML' >>"$DIR/homeserver.yaml"
sed -i 's/^  - port: 8008/  - port: 8020/' "$DIR/homeserver.yaml"
cat >>"$DIR/homeserver.yaml" <<'YAML'
allow_guest_access: true
room_list_publication_rules:
  - action: allow
url_preview_enabled: true
url_preview_ip_range_blacklist: ["169.254.0.0/16"]
url_preview_ip_range_whitelist: ["127.0.0.0/8"]
YAML
docker run -d --name "$NAME" --network host --user "$(id -u):$(id -g)" -v "$DIR:/data" \
  -e SYNAPSE_SERVER_NAME=localhost -e SYNAPSE_REPORT_STATS=no matrixdotorg/synapse:latest >/dev/null
for _ in $(seq 1 60); do
  curl -fsS http://localhost:8020/health >/dev/null 2>&1 && break
  sleep 2
done
for u in alice bob carol; do
  docker exec "$NAME" register_new_matrix_user -c /data/homeserver.yaml -u "$u" -p "$u-password" --no-admin http://localhost:8020 >/dev/null
done
docker exec "$NAME" register_new_matrix_user -c /data/homeserver.yaml -u morpheus-spare-marker -p marker-password --no-admin http://localhost:8020 >/dev/null
echo "spare Synapse ready on http://localhost:8020"
