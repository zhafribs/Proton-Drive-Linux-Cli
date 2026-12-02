# NixOS module: installs the desktop app system-wide.
# For the background sync unit (and per-user installs) use the Home Manager
# module instead: `programs.proton-drive.enable = true;`
{ package }:
{ config, lib, ... }:
let
  cfg = config.services.proton-drive;
in
{
  options.services.proton-drive = {
    enable = lib.mkEnableOption "the Proton Drive desktop app";
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ package ];
  };
}
