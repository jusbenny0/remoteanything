#!/bin/sh
# Installs, updates and removes a package in a clean container, as root:
#
#   docker run --rm -v "$PWD:/src:ro" fedora:latest sh /src/tests/packages.sh /src/target/release-files
set -eu
files=$1 failed=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }
listed() { find /usr /etc -name '*remoteanything*' -not -path '/usr/share/doc/*' | sort; }
if command -v dnf >/dev/null; then
    install="dnf -y -q install $files/remoteanything-x86_64.rpm" remove="dnf -y -q remove remoteanything"
    again="dnf -y -q reinstall $files/remoteanything-x86_64.rpm" kind=rpm
else
    export DEBIAN_FRONTEND=noninteractive
    apt-get -qq update
    install="apt-get -qq -y install $files/remoteanything-amd64.deb" remove="apt-get -qq -y purge remoteanything"
    again="dpkg -i $files/remoteanything-amd64.deb" kind=deb
fi
# Somebody who has a copy from install.sh already, with a paired phone. Its programs
# only say their name.
here=$(cd "$(dirname "$0")/.." && pwd) home=/home/person
units=$home/.config/systemd/user
echo "person:x:1000:1000::$home:/bin/sh" >>/etc/passwd; echo "person:x:1000:" >>/etc/group
# runuser comes with the package on Fedora.
as_person() { chroot --userspec=1000:1000 / env HOME=$home "$@"; }
copy() {
    rm -rf /tmp/copy; mkdir -p /tmp/copy/bin
    cp -r "$here/install.sh" "$here/uninstall.sh" "$here/packaging" "$here/examples" /tmp/copy/
    for p in remoteanythingd ractl remoteanything-mcp remoteanything; do
        printf '#!/bin/sh\necho %s 0.0.1\n' $p >/tmp/copy/bin/$p; chmod 755 /tmp/copy/bin/$p
    done
    chmod -R go=rX /tmp/copy
    as_person sh /tmp/copy/install.sh --no-start >/tmp/out 2>&1
}
mkdir -p $home/.local/state/remoteanything; echo phone >$home/.local/state/remoteanything/devices.json; chown -R 1000:1000 $home
check "nothing is there before" '[ -z "$(listed)" ]'
check "a copy from install.sh is there" 'copy && [ -x $home/.local/bin/ractl ] && [ -e $units/remoteanything.service ]'
as_person mkdir -p $units/graphical-session.target.wants
as_person ln -s $units/remoteanything.service $units/graphical-session.target.wants/remoteanything.service
mkdir -p /etc/udev/rules.d /etc/modules-load.d
touch /etc/udev/rules.d/60-remoteanything.rules /etc/modules-load.d/remoteanything.conf
$install >/tmp/out 2>&1 || { cat /tmp/out; exit 1; }
check "the package takes its place" '[ ! -e $home/.local/bin/ractl ] && [ ! -e $home/.local/lib/remoteanything ] && [ ! -e $units/remoteanything.service ] && [ ! -e $home/.local/share/applications/remoteanything.desktop ]'
check "at the next login too" '[ "$(readlink $units/graphical-session.target.wants/remoteanything.service)" = /usr/lib/systemd/user/remoteanything.service ] && [ -e $units/graphical-session.target.wants/remoteanything-tray.service ]'
check "with the paired phone and what the setup did" '[ "$(cat $home/.local/state/remoteanything/devices.json)" = phone ] && [ -e /etc/udev/rules.d/60-remoteanything.rules ]'
check "it knows what it came in" '[ "$(cat /usr/share/remoteanything/package)" = $kind ]'
check "install.sh puts no second copy beside it" '! copy && grep -q "sudo .* ./remoteanything-.*\.$kind" /tmp/out && [ ! -e $home/.local/bin/ractl ]'
for program in remoteanythingd ractl remoteanything remoteanything-mcp; do
    check "$program finds its libraries" '! ldd "$(command -v $program)" | grep "not found"'
done
check "the versions fit" '[ "$(ractl --version | cut -d " " -f 2)" = "$(remoteanything --version | cut -d " " -f 2)" ]'
check "the units are valid" '! systemd-analyze --user verify /usr/lib/systemd/user/remoteanything.service /usr/lib/systemd/user/remoteanything-tray.service 2>&1 | grep -i "remoteanything.*\(unknown\|not executable\|failed\)"'
check "nobody gets it started without asking" '[ -z "$(find /etc/systemd /usr/lib/systemd -path "*wants*" -name "*remoteanything*")" ]'
check "the menu has it" 'grep -qx "Exec=/usr/bin/remoteanything" /usr/share/applications/remoteanything.desktop'
check "the panel has its icons" '[ -s /usr/share/icons/hicolor/symbolic/apps/remoteanything-symbolic.svg ] && [ -s /usr/share/icons/hicolor/symbolic/apps/remoteanything-paused-symbolic.svg ]'
check "all belongs to root and only root may change it" '[ -z "$(find $(listed) \( ! -user root -o -perm /022 \) ! -type l)" ]'

$again >/tmp/out 2>&1 || { cat /tmp/out; failed=1; }
check "an update keeps the access to the mouse" '[ -e /etc/udev/rules.d/60-remoteanything.rules ] && [ -x /usr/bin/remoteanythingd ]'
# A copy that came in spite of that, from an older install.sh.
mv /usr/share/remoteanything/package /tmp/package; copy; mv /tmp/package /usr/share/remoteanything/package
$remove >/tmp/out 2>&1 || { cat /tmp/out; failed=1; }
check "removing the package leaves another copy and what it needs" '[ -x $home/.local/bin/ractl ] && [ -e $units/remoteanything.service ] && [ -e /etc/udev/rules.d/60-remoteanything.rules ] && [ ! -e /usr/bin/ractl ]'
$install >/tmp/out 2>&1 || { cat /tmp/out; exit 1; }
$remove >/tmp/out 2>&1 || { cat /tmp/out; failed=1; }
check "removed, nothing stays ($kind)" '[ -z "$(listed)" ]'
[ $failed = 0 ] || { listed; exit 1; }
