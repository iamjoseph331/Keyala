FROM rust:1-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY migrations ./migrations
COPY src ./src
RUN cargo build --release

# Typst renders the PDF statements. Pinned release, SHA-256 checked (hashes of the official v0.15.1 musl builds).
FROM debian:bookworm-slim AS typst
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl xz-utils && rm -rf /var/lib/apt/lists/*
RUN set -e; \
    case "$TARGETARCH" in \
      arm64) A=aarch64; H=5aa8d74a3d906e60ea12a66ac2f37f8eef1b14cbad7182a745e393a10c23dcee ;; \
      *)     A=x86_64;  H=a6d077d0a95eed5a2eba715b2dae06be954f624ccbf85758a03f389ded33118c ;; \
    esac; \
    curl -fsSL -o /typst.tar.xz "https://github.com/typst/typst/releases/download/v0.15.1/typst-$A-unknown-linux-musl.tar.xz"; \
    echo "$H  /typst.tar.xz" | sha256sum -c -; \
    tar -xJf /typst.tar.xz -C / && mv /typst-$A-unknown-linux-musl/typst /typst && chmod 755 /typst

FROM debian:bookworm-slim
# fonts-noto-cjk = Noto Sans CJK (SIL OFL) for the Traditional Chinese and Japanese statements
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates sqlite3 fonts-noto-cjk && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 mk && mkdir -p /data /var/data && chown mk /data /var/data
COPY --from=build /app/target/release/keyala-server /usr/local/bin/keyala-server
COPY --from=typst /typst /usr/local/bin/typst
ENV KEYALA_TYPST_BIN=/usr/local/bin/typst KEYALA_FONT_DIR=/usr/share/fonts/opentype/noto
ENV PORT=8080 KEYALA_DATABASE_URL=sqlite:///data/keyala.db?mode=rwc
EXPOSE 8080
# A mounted disk (Render: /var/data) arrives owned by root: hand it to mk, then run as mk.
CMD ["sh", "-c", "chown mk /var/data 2>/dev/null; exec setpriv --reuid=mk --regid=mk --init-groups keyala-server"]
