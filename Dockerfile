# ── Stage 1: Build the Rust binary ──────────────────────────────────────────
FROM rust:1.83-bookworm AS builder

WORKDIR /build

# Cache dependencies: copy manifests first, then source
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main(){}' > src/main.rs
RUN cargo build --release 2>/dev/null || true
RUN rm -f src/main.rs

COPY src ./src
RUN touch src/main.rs
RUN cargo build --release

# ── Stage 2: Runtime image ───────────────────────────────────────────────────
FROM debian:bookworm-slim

# System libs + Node.js 22 (for Claude Code CLI)
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates curl libssl3 git \
    && curl -fsSL https://deb.nodesource.com/setup_22.x | bash - \
    && apt-get install -y --no-install-recommends nodejs \
    && npm install -g @anthropic-ai/claude-code --loglevel=error \
    && apt-get clean && rm -rf /var/lib/apt/lists/*

# ao binary
COPY --from=builder /build/target/release/ao /usr/local/bin/ao

# Web dashboard static files
COPY web-ui/dist /app/web-ui/dist

# Docker-specific config goes to XDG_CONFIG_HOME so dirs::config_dir() picks it up
COPY docker/config.toml /docker-config/agent-orchestrator/config.toml

# Persistent data directory (mount as volume)
RUN mkdir -p /data/workspaces /root/.claude

WORKDIR /app

# Ports
EXPOSE 7700

# Environment
ENV TERM=xterm-256color \
    COLORTERM=truecolor \
    AO_BIND=0.0.0.0 \
    AO_PORT=7700 \
    AO_STATIC_DIR=/app/web-ui/dist \
    XDG_CONFIG_HOME=/docker-config

ENTRYPOINT ["/usr/local/bin/ao"]
