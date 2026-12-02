{
  description = "Proton Drive for Linux — GUI + Rust sync engine (official Proton CLI backend)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];

      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system: f { inherit system; pkgs = nixpkgs.legacyPackages.${system}; }
        );
    in
    {
      packages = forAllSystems (
        { pkgs, ... }:
        let
          pkg = pkgs.callPackage ./nix/package.nix { src = self; };
        in
        {
          default = pkg;
          proton-drive = pkg;
        }
      );

      overlays.default = _final: prev: {
        proton-drive = prev.callPackage ./nix/package.nix { src = self; };
      };

      # `programs.proton-drive.enable = true;`
      homeManagerModules.default =
        { pkgs, ... }:
        import ./nix/hm-module.nix {
          package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        };

      # `services.proton-drive.enable = true;`
      nixosModules.default =
        { pkgs, ... }:
        import ./nix/nixos-module.nix {
          package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        };
    };
}
