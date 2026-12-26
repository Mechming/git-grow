{
  description = "Watch the code of any Git repository grow";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      each = make: nixpkgs.lib.genAttrs systems (system: make nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "git-grow";
          version = (nixpkgs.lib.importTOML ./Cargo.toml).workspace.package.version;
          src = self;
          cargoLock.lockFile = ./Cargo.lock;
          # The rest of the workspace is for the browser.
          cargoBuildFlags = [ "--package=git-grow" ];
          # GitHub runs the tests for every change.
          doCheck = false;
          meta = {
            description = "Watch the code of any Git repository grow";
            homepage = "https://mechming.github.io/git-grow/";
            license = nixpkgs.lib.licenses.mit;
            mainProgram = "git-grow";
          };
        };
      });
    };
}
