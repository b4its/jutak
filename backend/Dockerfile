# syntax=docker/dockerfile:1

FROM rust:1-slim-bookworm AS builder
WORKDIR /app

# Cache crate dependencies separately from application sources
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && printf 'fn main() {}\n' > src/main.rs \
    && cargo build --release --locked \
    && cargo clean -p backend --release \
    && rm -rf src

COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 1000 jutak \
    && useradd --uid 1000 --gid 1000 --create-home --shell /usr/sbin/nologin jutak \
    && mkdir -p /app/media/csv /app/media/json /app/media/merged \
    && chown -R jutak:jutak /app

WORKDIR /app
COPY --from=builder /app/target/release/backend /usr/local/bin/backend

ENV JUTAK_PORT="8080" \
    JUTAK_MEDIA_DIR="/app/media" \
    RUST_LOG="backend=info,tower_http=warn"

USER jutak
EXPOSE 8080
VOLUME ["/app/media"]

HEALTHCHECK --interval=15s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${JUTAK_PORT:-8080}/api/health" || exit 1

CMD ["/usr/local/bin/backend"]
