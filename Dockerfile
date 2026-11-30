FROM rust:1-bookworm AS build
WORKDIR /src

# Build dependencies first so they cache separately from the app source.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src target/release/vector-webhook target/release/deps/vector_webhook-*

COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --create-home --home-dir /data vector
COPY --from=build /src/target/release/vector-webhook /usr/local/bin/vector-webhook
USER vector
ENV VECTOR_DATA_DIR=/data
VOLUME /data
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/vector-webhook"]
