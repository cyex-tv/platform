{
  lib,
  buildNpmPackage,
  nodejs_22,
  runCommand,
  curl,
  cacert,
  unzip,
  makeWrapper,
}:
let
  # Its licence keeps this font out of the repository (apps/web/scripts/fetch-fonts.mjs). Only the
  # font file is pinned, because the archive around it may change.
  panchang =
    runCommand "Panchang-Bold.woff2"
      {
        nativeBuildInputs = [
          curl
          unzip
        ];
        SSL_CERT_FILE = "${cacert}/etc/ssl/certs/ca-bundle.crt";
        outputHashMode = "flat";
        outputHashAlgo = "sha256";
        outputHash = "a98a575d98d41afea5a989499e39ecbae79c3210507dfdba81aaa1afb362fdc6";
      }
      ''
        curl -fsSL https://api.fontshare.com/v2/fonts/download/panchang -o fonts.zip
        unzip -p fonts.zip '*Fonts/WEB/fonts/Panchang-Bold.woff2' > $out
      '';
in
buildNpmPackage {
  pname = "cyex-tv-web";
  version = (lib.importJSON ../apps/web/package.json).version;
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../apps/web
      ../openapi
      ../schema
    ];
  };
  sourceRoot = "source/apps/web";

  nodejs = nodejs_22;
  npmDepsHash = "sha256-3iXEIRcKtt/Pl33cbfXlzmBfkgBkJiknA1xUE/8qABc=";
  nativeBuildInputs = [ makeWrapper ];
  preBuild = ''
    cp ${panchang} static/fonts/Panchang-Bold.woff2
  '';
  # sharp and canvas come with prebuilt libraries that break when rewritten.
  dontPatchELF = true;
  dontStrip = true;

  installPhase = ''
    runHook preInstall
    npm prune --omit=dev --ignore-scripts --no-audit --no-fund --offline
    app=$out/lib/cyex-tv-web
    mkdir -p $app/static/fonts
    cp -r build cards node_modules package.json $app/
    cp static/fonts/geist-latin-wght-normal.woff2 static/fonts/Geist-OFL.txt $app/static/fonts/
    # Share pictures it made are kept in the working directory.
    ln -s /var/cache/cyex-tv-web $app/.card-cache
    makeWrapper ${lib.getExe nodejs_22} $out/bin/cyex-tv-web \
      --chdir $app --set NODE_ENV production --add-flags build
    runHook postInstall
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    (cd $out/lib/cyex-tv-web && node --input-type=module -e \
      "import { compose } from './cards/render.mjs'; await compose({ kind:'profile', name:'cyex', roles:[], links:[], total:'0' }, {})")
    runHook postInstallCheck
  '';

  meta.mainProgram = "cyex-tv-web";
}
