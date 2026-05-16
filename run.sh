#!/usr/bin/env bash
# ─────────────────────────────────────────────────────────────────────────────
#  run.sh — Quick launcher for Agent Orchestrator
#
#  Usage:
#    ./run.sh              # build if needed, start TUI (attached)
#    ./run.sh build        # rebuild image only
#    ./run.sh stop         # stop all containers
#    ./run.sh logs         # tail logs without attaching TUI
#    ./run.sh web          # open web dashboard in browser
# ─────────────────────────────────────────────────────────────────────────────
set -e
cd "$(dirname "$0")"

# Load .env if present
[ -f .env ] && export $(grep -v '^#' .env | xargs)

CMD="${1:-start}"

case "$CMD" in
  build)
    docker compose build --no-cache
    ;;

  stop)
    docker compose down
    ;;

  logs)
    docker compose logs -f ao
    ;;

  web)
    open "http://localhost:7700" 2>/dev/null || xdg-open "http://localhost:7700" 2>/dev/null || \
      echo "Open http://localhost:7700 in your browser"
    ;;

  start|*)
    # Build if image doesn't exist
    if ! docker image inspect agent-orchestrator:latest &>/dev/null; then
      echo "→ Image not found, building…"
      docker compose build
    fi

    # Start MCP sidecars in background
    docker compose up -d sequential-thinking 2>/dev/null || true

    echo ""
    echo "  ┌─────────────────────────────────────────┐"
    echo "  │  Agent Orchestrator                      │"
    echo "  │  Web dashboard → http://localhost:7700   │"
    echo "  │  Ctrl-P Ctrl-Q  → detach TUI (keep running) │"
    echo "  │  Ctrl-C         → stop                   │"
    echo "  └─────────────────────────────────────────┘"
    echo ""

    # Run TUI attached (foreground, interactive)
    docker run -it --rm \
      --name ao \
      --network ao-net \
      -p 7700:7700 \
      -v "${HOME}/.claude:/root/.claude" \
      -v "$(pwd)/config/agents.toml:/config/agents.toml:ro" \
      -v "ao-data:/data" \
      --add-host "host.docker.internal:host-gateway" \
      -e ANTHROPIC_API_KEY="${ANTHROPIC_API_KEY}" \
      -e AO_BIND=0.0.0.0 \
      -e AO_PORT=7700 \
      -e AO_STATIC_DIR=/app/web-ui/dist \
      -e TERM=xterm-256color \
      -e COLORTERM=truecolor \
      -e COLUMNS="${COLUMNS:-220}" \
      -e LINES="${LINES:-50}" \
      agent-orchestrator:latest
    ;;
esac
