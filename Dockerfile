# --- Build stage ---
FROM rust:1.82-bookworm AS builder

WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates crates

# Build release binary
RUN cargo build --release --locked && \
    strip target/release/anandclaw

# --- Runtime stage ---
FROM debian:bookworm-slim

RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        ca-certificates \
        git \
        espeak-ng \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd --create-home --shell /bin/bash anandclaw

COPY --from=builder /build/target/release/anandclaw /usr/local/bin/anandclaw
COPY config.example.toml /home/anandclaw/.anandclaw/config.toml

RUN chown -R anandclaw:anandclaw /home/anandclaw/.anandclaw

USER anandclaw
WORKDIR /home/anandclaw

# Gateway port
EXPOSE 8420

# Default: run the gateway (override with docker run ... anandclaw agent -m "Hi")
ENTRYPOINT ["anandclaw"]
CMD ["gateway"]
