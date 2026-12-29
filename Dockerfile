FROM docker.io/library/node:22-alpine AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM docker.io/library/rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
# Build dependencies separately, so that they are cached.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs && cargo build --release --locked && rm -r src
COPY build.rs ./
COPY migrations ./migrations
COPY src ./src
COPY docs/openapi.json ./docs/
COPY --from=web /web/dist ./web/dist
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM docker.io/library/alpine:3
RUN apk add --no-cache ca-certificates && adduser -D -u 1000 wobbo && install -d -o wobbo /data
COPY --from=server /src/target/release/wobbo /usr/local/bin/wobbo
USER wobbo
WORKDIR /data
ENV WOBBO_LISTEN=0.0.0.0:8080 WOBBO_DATABASE_URL=sqlite:///data/wobbo.db?mode=rwc
EXPOSE 8080
HEALTHCHECK CMD wget -qO /dev/null "http://127.0.0.1:${WOBBO_LISTEN##*:}/healthz" || exit 1
CMD ["wobbo"]
