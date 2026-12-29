# syntax=docker/dockerfile:1

# Pinned toolchain image (not a floating `1` tag) for reproducible builds.
FROM rust:1.100-bookworm AS builder
WORKDIR /src

# Copy the lockfile too so `--locked` builds cannot silently drift.
COPY Cargo.toml Cargo.lock ./
COPY crates/fedi3_protocol/Cargo.toml crates/fedi3_protocol/Cargo.toml
COPY crates/fedi3_relay/Cargo.toml crates/fedi3_relay/Cargo.toml
COPY crates/fedi3_relayctl/Cargo.toml crates/fedi3_relayctl/Cargo.toml
COPY crates/fedi3_core/Cargo.toml crates/fedi3_core/Cargo.toml
COPY crates/fedi3_media/Cargo.toml crates/fedi3_media/Cargo.toml
COPY crates/fedi3_p2p_infra/Cargo.toml crates/fedi3_p2p_infra/Cargo.toml
COPY crates/fedi3_push_gateway/Cargo.toml crates/fedi3_push_gateway/Cargo.toml

# Copy sources and every directory embedded by include_str!/include_bytes!
# (the public relay directory, the landing assets and the client favicon).
COPY relays relays
COPY docs/assets docs/assets
COPY app/web/favicon.png app/web/favicon.png
COPY crates/fedi3_protocol crates/fedi3_protocol
COPY crates/fedi3_relay crates/fedi3_relay
COPY crates/fedi3_relayctl crates/fedi3_relayctl
COPY crates/fedi3_core crates/fedi3_core
COPY crates/fedi3_media crates/fedi3_media
COPY crates/fedi3_p2p_infra crates/fedi3_p2p_infra
COPY crates/fedi3_push_gateway crates/fedi3_push_gateway

# The admin CLI ships in the image so `docker compose exec relay relayctl …`
# works with the container's own environment.
RUN cargo build -p fedi3_relay -p fedi3_relayctl --release --locked \
  && strip target/release/fedi3_relay target/release/relayctl

FROM debian:bookworm-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates gosu curl \
  && rm -rf /var/lib/apt/lists/*

RUN useradd -m -u 10001 fedi3
WORKDIR /home/fedi3

COPY --from=builder /src/target/release/fedi3_relay /usr/local/bin/fedi3_relay
COPY --from=builder /src/target/release/relayctl /usr/local/bin/relayctl
COPY deploy/relay/entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh

ENV FEDI3_RELAY_BIND=0.0.0.0:8787
EXPOSE 8787

HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:8787/healthz || exit 1

ENTRYPOINT ["/entrypoint.sh"]
