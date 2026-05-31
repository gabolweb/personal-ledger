FROM rust:1-slim-bookworm AS builder

WORKDIR /app
COPY . .

RUN cargo build --release -p finance_api

FROM debian:bookworm-slim

WORKDIR /app

COPY --from=builder /app/target/release/finance_api /usr/local/bin/finance_api

EXPOSE 3000

CMD ["finance_api"]
