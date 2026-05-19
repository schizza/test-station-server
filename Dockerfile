FROM rust:1.94-alpine AS builder

RUN apk add --no-cache musl-dev openssl-dev openssl-libs-static pkgconf

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY README.md README-cs.md ./
COPY templates ./templates

RUN cargo build --release


FROM alpine:3.21
RUN apk add --no-cache ca-certificates
COPY --from=builder /app/target/release/test-station-server /usr/local/bin

ENV TEST_STATION_BIND=0.0.0.0:8099
ENV TEST_STATION_BASE_DOMAIN=test-station.schizza.cz
ENV TEST_STATION_SESSION_TTL_SECS=300
ENV TEST_STATION_MAX_BODY_BYTES=65536

EXPOSE 8099

CMD ["test-station-server"]
