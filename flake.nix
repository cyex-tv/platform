{
  description = "cyex.tv";

  inputs.nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.zst";

  outputs =
    { self, nixpkgs, ... }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      services = pkgs.callPackage ./nix/services.nix {
        buildSha = builtins.substring 0 12 (self.rev or "");
      };
      ffmpeg = pkgs.callPackage ./nix/ffmpeg.nix { };
      web = pkgs.callPackage ./nix/web.nix { };
    in
    {
      packages.${system} = {
        inherit services ffmpeg web;
        default = services;
      };
      checks.${system} = {
        inherit services ffmpeg web;
        media = pkgs.callPackage ./nix/media-test.nix { inherit services ffmpeg; };
      };

      devShells.${system}.default = pkgs.mkShell {
        inputsFrom = [ services ];
        packages = with pkgs; [
          cargo
          rustc
          clippy
          rustfmt
          nodejs_22
        ];
      };
    };
}
