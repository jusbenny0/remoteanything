#!/bin/sh
# Makes a .deb and an .rpm from the programs of the release, so that they are the
# same ones. Called by scripts/release.sh, needs dpkg-deb and rpmbuild:
#
#   scripts/packages.sh UNPACKED_RELEASE OUTPUT_DIR
set -eu
from=$(cd "$1" && pwd) here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$2"; out=$(cd "$2" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -n 1)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
tree=$work/tree
umask 022

mkdir -p "$tree/usr/bin" "$tree/usr/lib/systemd/user" "$tree/usr/share/applications" \
    "$tree/usr/share/icons/hicolor/scalable/apps" "$tree/usr/share/icons/hicolor/symbolic/apps" \
    "$tree/usr/share/remoteanything" "$tree/usr/share/doc/remoteanything"
install -m 755 "$from"/bin/* "$from/packaging/remoteanything-setup" "$tree/usr/bin/"
for unit in remoteanything.service remoteanything-tray.service; do
    sed 's|@BINDIR@|/usr/bin|' "$from/packaging/$unit" >"$tree/usr/lib/systemd/user/$unit"
done
sed 's|@BINDIR@|/usr/bin|' "$from/packaging/remoteanything.desktop" >"$tree/usr/share/applications/remoteanything.desktop"
install -m 644 "$from/packaging/remoteanything.svg" "$tree/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$from"/packaging/remoteanything-*symbolic.svg "$tree/usr/share/icons/hicolor/symbolic/apps/"
cp -r "$from/examples/remotes" "$tree/usr/share/remoteanything/"
cp -r "$from/LICENSE" "$from/README.md" "$from/docs" "$tree/usr/share/doc/remoteanything/"
[ ! -f "$from/LICENSES-libraries.txt" ] || cp "$from/LICENSES-libraries.txt" "$tree/usr/share/doc/remoteanything/"
install -m 755 "$from/uninstall.sh" "$from/packaging/linux/take-over.sh" "$tree/usr/share/remoteanything/"
# Tells install.sh and the agent how it is updated.
echo rpm >"$tree/usr/share/remoteanything/package"
chmod -R u=rwX,go=rX "$tree"

rpmbuild --quiet -bb --target x86_64 --define "_topdir $work/rpm" --define "version_ $version" \
    --define "tree $tree" --define "scripts $here/packaging/linux" "$here/packaging/linux/remoteanything.spec"
cp "$work"/rpm/RPMS/x86_64/*.rpm "$out/remoteanything-x86_64.rpm"

echo deb >"$tree/usr/share/remoteanything/package"
mkdir "$tree/DEBIAN"
cat >"$tree/DEBIAN/control" <<END
Package: remoteanything
Version: $version
Architecture: amd64
Maintainer: RemoteAnything <noreply@github.com>
Installed-Size: $(du -sk "$tree/usr" | cut -f 1)
Depends: libc6 (>= 2.35), libxkbcommon0, systemd
Recommends: pkexec | policykit-1, xdg-utils, wireplumber, wl-clipboard
Section: utils
Priority: optional
Homepage: https://github.com/jusbenny0/remoteanything
Description: Control this computer from your phone
 Mouse, keyboard, media, volume, power and your own remotes, on a page that the
 computer serves to phones in your home network. Open RemoteAnything from the menu
 of applications to connect a phone.
END
cp "$here/packaging/linux/before-remove.sh" "$tree/DEBIAN/prerm"
{ printf '#!/bin/sh\n[ "$1" = configure ] || exit 0\n'; tail -n +2 "$here/packaging/linux/after-install.sh"; } >"$tree/DEBIAN/postinst"
chmod 755 "$tree/DEBIAN/prerm" "$tree/DEBIAN/postinst"
dpkg-deb --root-owner-group -Zxz --build "$tree" "$out/remoteanything-amd64.deb" >/dev/null
(cd "$out" && for file in remoteanything-x86_64.rpm remoteanything-amd64.deb; do sha256sum "$file" >"$file.sha256"; done)
