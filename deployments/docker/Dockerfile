# Runtime image for the sdkwork-stocks standalone gateway.
#
# The multi-repo Rust workspace (sdkwork-stocks + sdkwork-web-framework +
# sdkwork-iam) is built on the host/Linux CI first; this Dockerfile packages the
# already-built Linux binary. Build from the repository root after
# `cargo build --release -p sdkwork-api-stocks-standalone-gateway`.
FROM debian:bookworm-slim

RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates \
  && rm -rf /var/lib/apt/lists/* \
  && useradd --system --uid 10001 --create-home --home-dir /app app

WORKDIR /app
COPY database /app/database
COPY etc/oem /app/etc/oem
ENV SDKWORK_STOCKS_APP_ROOT=/app
COPY target/release/sdkwork-api-stocks-standalone-gateway /usr/local/bin/sdkwork-api-stocks-standalone-gateway

ENV SDKWORK_STOCKS_APPLICATION_PUBLIC_INGRESS_BIND=0.0.0.0:18083
EXPOSE 18083
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/sdkwork-api-stocks-standalone-gateway"]
