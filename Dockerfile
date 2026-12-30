# The cyex.tv services (PLAN.md Phase 9): one build of the workspace, then one small image per
# service. Build a service with its target:
#   docker build --target api -t cyex-tv-api .
#   docker build --target events -t cyex-tv-events .
#   docker build --target worker -t cyex-tv-worker .
#   docker build --target media-worker -t cyex-tv-media-worker .
# The images carry no secrets; configuration comes from the environment (see .env.example).

FROM rust:1.98.1-bookworm AS build
WORKDIR /src
# Only what the Rust build reads, so a change to the website, docs or CI doesn't rebuild it.
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY apps/api apps/api
COPY apps/events apps/events
COPY apps/worker apps/worker
COPY apps/media-worker apps/media-worker
COPY crates crates
# Builds on the production host share its cores with the live services: BUILD_JOBS caps the
# compiler (empty = every core, as in CI; not CARGO_BUILD_JOBS, which cargo reads itself and
# rejects when empty). The registry and target/ are BuildKit cache mounts that outlive the build,
# so a deploy recompiles only the crates that changed, not every dependency.
# A C compiler is already here (libwebp for the worker is built from source).
ARG BUILD_JOBS=
# Set by CI, which only tries the images: compiles in half the time, for slower programs. Never for
# production.
ARG QUICK_BUILD=
# The commit GET /v1/meta shows (apps/api/build.rs); .git isn't in the build context.
ARG CYEX_TV_BUILD_SHA=
RUN --mount=type=cache,id=cyextv-cargo-registry,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,id=cyextv-cargo-git,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,id=cyextv-target,target=/src/target,sharing=locked \
    cargo build --release --locked ${BUILD_JOBS:+--jobs "$BUILD_JOBS"} \
        ${QUICK_BUILD:+--config profile.release.lto=false --config profile.release.codegen-units=16 \
            --config profile.release.package.cyex-tv-api.opt-level=1 \
            --config profile.release.package.cyex-tv-db.opt-level=1} \
        --bin cyex-tv-api --bin cyex-tv-events --bin cyex-tv-worker \
        --bin cyex-tv-media-worker \
    && mkdir /out \
    && cp target/release/cyex-tv-api target/release/cyex-tv-events target/release/cyex-tv-worker \
        target/release/cyex-tv-media-worker /out/

FROM debian:bookworm-slim AS runtime
# libwebp's runtime libraries: the encoder links to the system copy rust:bookworm builds with.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
        libwebp7 libwebpmux3 libwebpdemux2 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home cyextv
USER cyextv
ENV CYEX_TV_LOG_FORMAT=json

FROM runtime AS api
COPY --from=build /out/cyex-tv-api /usr/local/bin/cyex-tv-api
# It starts on a database that a later build has migrated. infra's scripts/deploy.sh looks for this before it
# goes back to an image.
LABEL tv.cyex.later-database=ok
EXPOSE 8080
# No shell around it: the api runs without an init, and a shell that is stopped leaves its curl behind.
HEALTHCHECK --interval=15s --timeout=3s --retries=3 CMD ["curl", "-fs", "http://127.0.0.1:8080/health"]
ENTRYPOINT ["cyex-tv-api"]

FROM runtime AS events
COPY --from=build /out/cyex-tv-events /usr/local/bin/cyex-tv-events
ENV CYEX_TV_BIND=0.0.0.0:8081
EXPOSE 8081
HEALTHCHECK --interval=15s --timeout=3s --retries=3 CMD curl -fs http://127.0.0.1:8081/health || exit 1
ENTRYPOINT ["cyex-tv-events"]

FROM runtime AS worker
COPY --from=build /out/cyex-tv-worker /usr/local/bin/cyex-tv-worker
ENTRYPOINT ["cyex-tv-worker"]

# ffmpeg for the media worker (ADR 0093), from source and as small as the job: only the readers,
# decoders and filters it uses, no network, no devices. Debian's own is too old to read animated
# WebP and brings hundreds of decoders strangers' files could reach. To update: another release's
# commit here (this is n9.0.3), then CI converts one of each format with the new image.
FROM debian:bookworm-slim AS ffmpeg
RUN apt-get update \
    && apt-get install -y --no-install-recommends build-essential ca-certificates git nasm \
        pkg-config libdav1d-dev libvpx-dev libwebp-dev libx264-dev libzimg-dev zlib1g-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
ARG FFMPEG_COMMIT=76c070aa057b590b75343e848f8b98b03c496572
ARG BUILD_JOBS=
RUN git init -q . \
    && git fetch -q --depth 1 https://github.com/FFmpeg/FFmpeg.git "$FFMPEG_COMMIT" \
    && git checkout -q FETCH_HEAD \
    && ./configure --prefix=/opt/ffmpeg \
        --disable-everything --disable-autodetect --disable-network --disable-doc --disable-debug \
        --disable-ffplay \
        --enable-gpl --enable-zlib --enable-libdav1d --enable-libvpx --enable-libwebp \
        --enable-libx264 --enable-libzimg \
        --enable-protocol=file,pipe \
        --enable-demuxer=mov,matroska,gif,apng,webp_anim \
        --enable-demuxer=image_png_pipe,image_jpeg_pipe,image_webp_pipe \
        --enable-decoder=h264,hevc,vp8,vp9,libdav1d,libvpx_vp8,libvpx_vp9 \
        --enable-decoder=gif,png,apng,mjpeg,webp,webp_anim \
        --enable-parser=h264,hevc,vp8,vp9,av1,gif,png,mjpeg,webp \
        --enable-encoder=libx264,libwebp,wrapped_avframe \
        --enable-muxer=mp4,webp,null \
        --enable-filter=fps,trim,scale,zscale,tonemap,format,setsar,setparams,premultiply \
        --enable-filter=select,tile,signalstats,photosensitivity,metadata \
        --enable-filter=transpose,hflip,vflip,rotate \
    && make -j"${BUILD_JOBS:-$(nproc)}" \
    && make install

FROM runtime AS media-worker
USER root
RUN apt-get update \
    && apt-get install -y --no-install-recommends libdav1d6 libvpx7 libx264-164 libzimg2 zlib1g \
    && rm -rf /var/lib/apt/lists/*
COPY --from=ffmpeg /opt/ffmpeg/bin/ffmpeg /opt/ffmpeg/bin/ffprobe /usr/local/bin/
COPY --from=build /out/cyex-tv-media-worker /usr/local/bin/cyex-tv-media-worker
USER cyextv
ENTRYPOINT ["cyex-tv-media-worker"]
