# Home Manager module: installs the desktop app and the background sync unit
# the GUI's Start/Stop and "start at login" controls expect.
{ package }:
{ config, lib, ... }:
let
  cfg = config.programs.proton-drive;
in
{
  options.programs.proton-drive = {
    enable = lib.mkEnableOption "Proton Drive desktop app and background folder sync";
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ package ];

    systemd.user.services.proton-sync = {
      Unit = {
        Description = "Proton Drive folder sync (official CLI)";
        After = [ "graphical-session.target" ];
      };
      Service = {
        ExecStart = "${package}/bin/proton-engine --loop";
        Environment = [ "PROTON_DRIVE_BIN=${package}/bin/proton-drive" ];
        Restart = "on-failure";
        RestartSec = "15s";
      };
      Install.WantedBy = [ "default.target" ];
    };
  };
}
