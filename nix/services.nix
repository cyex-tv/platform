# The api, the events service and both workers.
{
  lib,
  rustPlatform,
  pkg-config,
  libwebp,
  buildSha ? "",
}:
rustPlatform.buildRustPackage {
  pname = "cyex-tv-services";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../apps/api
      ../apps/events
      ../apps/worker
      ../apps/media-worker
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ libwebp ];
  cargoBuildFlags = map (name: "--bin=cyex-tv-${name}") [
    "api"
    "events"
    "worker"
    "media-worker"
  ];
  # Shown by GET /v1/meta.
  env.CYEX_TV_BUILD_SHA = buildSha;
  # The tests need PostgreSQL, an S3 server and ffmpeg. CI runs them.
  doCheck = false;

  meta.mainProgram = "cyex-tv-api";
}
