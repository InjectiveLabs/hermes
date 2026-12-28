# Builds a container image with the `hermes` release binary for post-quantum IBC
# relaying on Injective Frontier and for the interchaintest suites.
#
# Usage (from the repository root):
#   docker build -f Dockerfile.pq -t injectivelabs/hermes-pq:local .
#
# .github/workflows/docker-pq.yml publishes the image to ghcr.io/injectivelabs/hermes-pq.

FROM rust:1.85.0-bookworm AS build-env

ARG PROTOC_VERSION=28.3

WORKDIR /root

# Install protoc matching ci/release/hermes.Dockerfile
RUN ARCH=$(uname -m) && \
    if [ "$ARCH" = "x86_64" ]; then \
        ARCH=x86_64; \
    elif [ "$ARCH" = "aarch64" ]; then \
        ARCH=aarch_64; \
    else \
        echo "Unsupported architecture: $ARCH"; exit 1; \
    fi && \
    apt-get update && \
    apt-get install -y --no-install-recommends clang libssl-dev pkg-config unzip wget && \
    wget -q "https://github.com/protocolbuffers/protobuf/releases/download/v${PROTOC_VERSION}/protoc-${PROTOC_VERSION}-linux-${ARCH}.zip" -O /tmp/protoc.zip && \
    unzip -q /tmp/protoc.zip -d /usr/local && \
    rm -rf /tmp/protoc.zip /var/lib/apt/lists/*

COPY . .

RUN cargo build --release --locked --bin hermes

FROM debian:bookworm-slim

LABEL org.opencontainers.image.title="Injective Hermes PQ Relayer"
LABEL org.opencontainers.image.description="Hermes IBC relayer for chains whose validators sign with several keys, such as Ed25519 and ML-DSA-65"

ARG UID=2000
ARG GID=2000

RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates libssl3 wget && \
    update-ca-certificates && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd -g "${GID}" hermes && \
    useradd -l -m hermes -s /bin/bash -u "${UID}" -g "${GID}"

WORKDIR /home/hermes

COPY --chown=hermes:hermes --from=build-env /root/target/release/hermes /usr/bin/hermes

USER hermes:hermes
ENTRYPOINT ["/usr/bin/hermes"]
