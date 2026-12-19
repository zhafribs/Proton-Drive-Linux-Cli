# Package definition for Proton Drive for Linux.
#
# `src` is the repository itself (the flake passes `self`), so a GUI update is
# just a new commit — NixOS users pick it up with `nix flake update`.
# The bundled official Proton CLI version/hashes live in ./sources.nix and are
# refreshed by ./update.sh whenever upstream.lock changes.
{
  lib,
  stdenv,
  fetchurl,
  rustPlatform,
  makeWrapper,
  patchelf,
  libGL,
  libx11,
  libxcursor,
  libxi,
  libxkbcommon,
  libxrandr,
  libsecret,
  fontconfig,
  wayland,
  src ? ../.,
}:

let
  sources = import ./sources.nix;
  system = stdenv.hostPlatform.system;

  cli =
    sources.cli.${system}
      or (throw "proton-drive: Proton ships no official CLI for ${system}");

  # The GUI version is the app's real version; it lives in main.rs.
  guiVersion =
    let
      m = builtins.match ".*GUI_VERSION: &str = \"([^\"]+)\".*" (
        builtins.readFile "${src}/gui/src/main.rs"
      );
    in
    if m == null then sources.cliVersion else builtins.head m;

  # winit and fontique dlopen these at runtime, so they must be on
  # LD_LIBRARY_PATH. fontique's fontconfig lookup provides the system glyph
  # fallback (carets, arrows, checkboxes); NixOS has no /usr/lib copy.
  guiLibs = [
    fontconfig
    libGL
    libx11
    libxcursor
    libxi
    libxkbcommon
    libxrandr
    wayland
  ];
in
rustPlatform.buildRustPackage {
  pname = "proton-drive";
  version = guiVersion;

  inherit src;

  cargoLock.lockFile = "${src}/Cargo.lock";

  # The repo pins a target dir for its AppImage build; use the default so
  # buildRustPackage finds the artifacts.
  postPatch = ''
    rm -f .cargo/config.toml
  '';

  # Tests render headlessly with wgpu/kittest dev-deps; skip them.
  doCheck = false;

  # The Proton CLI is a Bun standalone executable: stdenv's strip would
  # remove the embedded payload and Bun would fall back to acting as Bun.
  dontStrip = true;

  nativeBuildInputs = [
    makeWrapper
    patchelf
  ];

  buildInputs = guiLibs ++ [ stdenv.cc.cc.lib libsecret ];

  postInstall = ''
    install -Dm755 ${fetchurl {
      inherit (cli) url hash;
    }} $out/bin/proton-drive

    install -Dm644 src/io.github.zhafribs.protondrivecli.desktop \
      $out/share/applications/proton-drive.desktop
    sed -i \
      -e 's|^Exec=.*|Exec=proton-drive-gui|' \
      -e '/^X-AppImage-/d' \
      $out/share/applications/proton-drive.desktop

    install -Dm644 gui/src/icon-256.png \
      $out/share/icons/hicolor/256x256/apps/proton-drive.png
    install -Dm644 gui/src/icon-64.png \
      $out/share/icons/hicolor/64x64/apps/proton-drive.png

    # AGPL distribution: ship the project licence and notice with the package.
    install -Dm644 LICENSE $out/share/licenses/proton-drive/LICENSE
    install -Dm644 NOTICE $out/share/licenses/proton-drive/NOTICE
  '';

  # Only set the interpreter on the Bun binary: autoPatchelf rewrites more of
  # the ELF and loses the embedded payload. Rust binaries are already fine.
  postFixup = ''
    patchelf --set-interpreter ${stdenv.cc.bintools.dynamicLinker} \
      $out/bin/proton-drive

    # The CLI loads libsecret at runtime with dlopen; it is not a NEEDED
    # dependency, so it has to be on LD_LIBRARY_PATH.
    mkdir -p $out/libexec
    mv $out/bin/proton-drive $out/libexec/proton-drive
    makeWrapper $out/libexec/proton-drive $out/bin/proton-drive \
      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath [ libsecret ]}" \
      --prefix LD_PRELOAD : "${libsecret}/lib/libsecret-1.so.0"

    wrapProgram $out/bin/proton-drive-gui \
      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath guiLibs}"
  '';

  meta = {
    description = "Unofficial Proton Drive desktop for Linux (GUI + Rust sync engine)";
    homepage = "https://github.com/zhafribs/Proton-Drive-Linux-Cli";
    license = lib.licenses.agpl3Plus;
    platforms = builtins.attrNames sources.cli;
    mainProgram = "proton-drive-gui";
  };
}
