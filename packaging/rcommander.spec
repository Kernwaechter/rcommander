# RPM-Paket aus dem fertigen Release-Binary (siehe tools/build-release.sh).
# Aufruf: rpmbuild -bb --define "_version X" --define "_binary PFAD" ... packaging/rcommander.spec
Name:           rcommander
Version:        %{_version}
Release:        1
Summary:        Modern two-pane file manager for Wayland
License:        GPL-3.0-or-later
URL:            https://rust-werkstatt.de
Recommends:     xdg-utils
Recommends:     ffmpeg
Recommends:     gvfs
Recommends:     gvfs-fuse
AutoReqProv:    no
%global debug_package %{nil}
%global __strip /bin/true

%description
RCommander is a fast two-pane file manager written in Rust (iced), in the
tradition of the classic commanders: tabs, search, multi-rename, folder
synchronisation, converter, viewer with syntax highlighting, SFTP/SMB/FTP/WebDAV
drives. English and German interface. Wayland only.

%install
install -D -m 0755 %{_binary} %{buildroot}%{_bindir}/rcommander
install -D -m 0644 %{_pkgdir}/de.jurzel.rcommander.desktop %{buildroot}%{_datadir}/applications/de.jurzel.rcommander.desktop
install -D -m 0644 %{_pkgdir}/de.jurzel.rcommander.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/de.jurzel.rcommander.svg
install -D -m 0644 %{_pkgdir}/de.jurzel.rcommander.metainfo.xml %{buildroot}%{_datadir}/metainfo/de.jurzel.rcommander.metainfo.xml
install -D -m 0644 %{_pkgdir}/../LICENSE %{buildroot}%{_licensedir}/rcommander/LICENSE

%files
%{_bindir}/rcommander
%{_datadir}/applications/de.jurzel.rcommander.desktop
%{_datadir}/icons/hicolor/scalable/apps/de.jurzel.rcommander.svg
%{_datadir}/metainfo/de.jurzel.rcommander.metainfo.xml
%license %{_licensedir}/rcommander/LICENSE

%changelog
* Tue Dec 22 2026 Rust Werkstatt <kontakt@rust-werkstatt.de> - %{_version}-1
- Release
