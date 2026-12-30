# Packs what scripts/packages.sh has put together; builds nothing.
Name: remoteanything
Version: %{version_}
Release: 1
Summary: Control this computer from your phone
License: MIT
URL: https://github.com/jusbenny0/remoteanything
# The programs find it at run time, so it is named here.
Requires: libxkbcommon.so.0()(64bit), libc.so.6(GLIBC_2.35)(64bit), systemd
Recommends: polkit, xdg-utils, wireplumber, wl-clipboard
AutoReqProv: no
%global _build_id_links none
%global __os_install_post %{nil}

%description
Mouse, keyboard, media, volume, power and your own remotes, on a page that the
computer serves to phones in your home network. Open RemoteAnything from the menu
of applications to connect a phone.

%install
cp -a %{tree}/. %{buildroot}/

%files
%license /usr/share/doc/remoteanything/LICENSE
%doc /usr/share/doc/remoteanything
/usr/bin/*
/usr/lib/systemd/user/remoteanything*.service
/usr/share/applications/remoteanything.desktop
/usr/share/icons/hicolor/scalable/apps/remoteanything.svg
/usr/share/icons/hicolor/symbolic/apps/remoteanything*.svg
/usr/share/remoteanything

%preun
if [ "$1" = 0 ]; then set -- remove; else set -- upgrade; fi
%{lua: print(io.open(rpm.expand("%{scripts}/before-remove.sh")):read("a"))}

%post
if [ "$1" -gt 1 ]; then
%{lua: print(io.open(rpm.expand("%{scripts}/after-update.sh")):read("a"))}
fi
