%global debug_package %{nil}
# The payload is an AppImage (ELF + appended squashfs). RPM's default
# post-install strip would truncate it, so disable the whole post-install pass;
# this is a binary-only package.
%global __os_install_post %{nil}

Name:           proton-drive
Version:        @GUI_VERSION@
Release:        1
Summary:        Unofficial Proton Drive desktop app with the official CLI
License:        AGPL-3.0-or-later
URL:            https://github.com/zhafribs/Proton-Drive-Linux-Cli
BuildArch:      @ARCH@

# The AppImage runtime needs FUSE 2: fuse-libs on Fedora, libfuse2 on openSUSE.
Requires:       (fuse-libs or libfuse2)
Requires:       (libglvnd or mesa-libGL)

%description
Two-way folder sync, a cloud file manager, photos, recovery and in-app
updates, built on Proton's official unmodified Drive CLI.

This package installs the same AppImage that is published for this release,
plus a /usr/bin/proton-drive launcher. It carries Proton Drive CLI
@CLI_VERSION@ and GUI @GUI_VERSION@.

Unofficial. Not affiliated with, endorsed, sponsored or supported by Proton AG.

%install
install -d %{buildroot}/usr
cp -a %{_stagedir}/usr/. %{buildroot}/usr/

%files
/usr/bin/proton-drive
/usr/lib/proton-drive/ProtonDrive.AppImage
/usr/share/applications/io.github.zhafribs.protondrivecli.desktop
/usr/share/metainfo/io.github.zhafribs.protondrivecli.appdata.xml
/usr/share/icons/hicolor/256x256/apps/proton-drive.png
/usr/share/icons/hicolor/512x512/apps/proton-drive.png
/usr/share/licenses/proton-drive/LICENSE
/usr/share/licenses/proton-drive/NOTICE

%changelog
* @CHANGELOG_DATE@ Zhafri Syazwi <zhafrisbs@users.noreply.github.com> - @GUI_VERSION@-1
- Proton Drive CLI @CLI_VERSION@ with GUI @GUI_VERSION@.
