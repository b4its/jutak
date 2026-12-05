#!/usr/bin/env bash
#
# Pick unused host ports for the jutak compose stack.
#
# - Starts from FRONTEND_PORT / BACKEND_PORT when they are still free.
# - If a port is held by a container from this same compose project (e.g. an
#   older jutak version still bound to it) that container is removed so the
#   port can be reused.
# - If a port is held by anything else, the next free port is chosen.
#
# Usage:
#   scripts/select-ports.sh               # print FRONTEND_PORT=... lines
#   scripts/select-ports.sh --update-env  # persist the result into .env
#   eval "$(scripts/select-ports.sh)"     # export them into the current shell
#
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ENV_FILE="${ENV_FILE:-$ROOT_DIR/.env}"
ENV_EXAMPLE="$ROOT_DIR/.env.example"
COMPOSE_FILE="${COMPOSE_FILE:-$ROOT_DIR/docker-compose.yml}"
PROJECT_NAME="${COMPOSE_PROJECT_NAME:-jutak}"

PREFERRED_FRONTEND_PORT="${FRONTEND_PORT:-3000}"
PREFERRED_BACKEND_PORT="${BACKEND_PORT:-8080}"

UPDATE_ENV=0
case "${1:-}" in
  --update-env) UPDATE_ENV=1 ;;
  "" ) ;;
  -h|--help) sed -n '2,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) printf 'select-ports: unknown argument: %s\n' "$1" >&2; exit 2 ;;
esac

log() { printf '==> %s\n' "$*" >&2; }

command -v docker >/dev/null 2>&1 || { log "docker is not installed"; exit 1; }
docker info >/dev/null 2>&1 || { log "docker daemon is not reachable"; exit 1; }
command -v ss >/dev/null 2>&1 || { log "ss (iproute2) is required"; exit 1; }

port_in_use() {
  ss -H -ltn "sport = :$1" 2>/dev/null | grep -q .
}

# Print "<container id>\t<compose project>\t<compose service>\t<config files>"
# for the container publishing the given host port, if any.
port_owner() {
  docker ps --filter "publish=$1" \
    --format '{{.ID}}{{"\t"}}{{.Label "com.docker.compose.project"}}{{"\t"}}{{.Label "com.docker.compose.service"}}{{"\t"}}{{.Label "com.docker.compose.project.config_files"}}' \
    | head -n1
}

# select_port <preferred> <label> [exclude]
select_port() {
  local port="$1" label="$2" exclude="${3:-}"
  local owner cid project service config_files

  while (( port <= 65535 )); do
    if [[ -n "$exclude" && "$port" == "$exclude" ]]; then
      port=$((port + 1))
      continue
    fi

    if ! port_in_use "$port"; then
      printf '%s\n' "$port"
      return 0
    fi

    owner="$(port_owner "$port" || true)"
    if [[ -n "$owner" ]]; then
      IFS=$'\t' read -r cid project service config_files <<<"$owner"
      if [[ "$project" == "$PROJECT_NAME" ]]; then
        if [[ -n "$config_files" && ",$config_files," == *",$COMPOSE_FILE,"* ]]; then
          # Our own stack already owns this port; compose recreates it on `up`.
          printf '%s\n' "$port"
          return 0
        fi
        log "Port $port ($label) is held by stale '$PROJECT_NAME' container '${service:-?}' (${cid:0:12}); removing it"
        docker rm -f "$cid" >/dev/null
        if ! port_in_use "$port"; then
          printf '%s\n' "$port"
          return 0
        fi
      fi
    fi

    log "Port $port ($label) is already in use; trying $((port + 1))"
    port=$((port + 1))
  done

  log "no free port found for $label"
  return 1
}

FRONTEND_PORT="$(select_port "$PREFERRED_FRONTEND_PORT" frontend)"
BACKEND_PORT="$(select_port "$PREFERRED_BACKEND_PORT" backend "$FRONTEND_PORT")"
HOST_UID="${HOST_UID:-$(id -u)}"
HOST_GID="${HOST_GID:-$(id -g)}"

log "using FRONTEND_PORT=$FRONTEND_PORT BACKEND_PORT=$BACKEND_PORT HOST_UID=$HOST_UID HOST_GID=$HOST_GID"

if (( UPDATE_ENV )); then
  tmp="$(mktemp)"
  trap 'rm -f "$tmp"' EXIT

  if [[ ! -f "$ENV_FILE" && -f "$ENV_EXAMPLE" ]]; then
    cp "$ENV_EXAMPLE" "$ENV_FILE"
  fi

  if [[ -f "$ENV_FILE" ]]; then
    awk -v fe="$FRONTEND_PORT" -v be="$BACKEND_PORT" -v uid="$HOST_UID" -v gid="$HOST_GID" '
      BEGIN { seen_fe = 0; seen_be = 0; seen_uid = 0; seen_gid = 0 }
      /^[[:space:]]*FRONTEND_PORT[[:space:]]*=/ { print "FRONTEND_PORT=" fe; seen_fe = 1; next }
      /^[[:space:]]*BACKEND_PORT[[:space:]]*=/  { print "BACKEND_PORT=" be;  seen_be = 1; next }
      /^[[:space:]]*HOST_UID[[:space:]]*=/      { print "HOST_UID=" uid;     seen_uid = 1; next }
      /^[[:space:]]*HOST_GID[[:space:]]*=/      { print "HOST_GID=" gid;     seen_gid = 1; next }
      { print }
      END {
        if (!seen_fe) print "FRONTEND_PORT=" fe
        if (!seen_be) print "BACKEND_PORT=" be
        if (!seen_uid) print "HOST_UID=" uid
        if (!seen_gid) print "HOST_GID=" gid
      }
    ' "$ENV_FILE" > "$tmp"
  else
    printf 'FRONTEND_PORT=%s\nBACKEND_PORT=%s\nHOST_UID=%s\nHOST_GID=%s\n' \
      "$FRONTEND_PORT" "$BACKEND_PORT" "$HOST_UID" "$HOST_GID" > "$tmp"
  fi

  mv "$tmp" "$ENV_FILE"
  trap - EXIT
  log "saved ports to $ENV_FILE"
else
  printf 'FRONTEND_PORT=%s\nBACKEND_PORT=%s\nHOST_UID=%s\nHOST_GID=%s\n' \
    "$FRONTEND_PORT" "$BACKEND_PORT" "$HOST_UID" "$HOST_GID"
fi
