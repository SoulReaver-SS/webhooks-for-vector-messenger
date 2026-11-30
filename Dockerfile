FROM rust:1-bookworm AS build
WORKDIR /src

# Build dependencies first so they cache separately from the app source.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs \
 && cargo build --release --locked \
 && rm -rf src target/release/webhooks-for-vector-messenger target/release/deps/webhooks_for_vector_messenger-*

COPY src ./src
# touch: copied sources keep their old mtimes, which cargo would take as already built.
RUN touch src/main.rs && cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --create-home --home-dir /data vector
COPY --from=build /src/target/release/webhooks-for-vector-messenger /usr/local/bin/webhooks-for-vector-messenger
USER vector
ENV VECTOR_DATA_DIR=/data \
    WEBHOOK_LISTEN=0.0.0.0:8787
VOLUME /data
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/webhooks-for-vector-messenger"]
