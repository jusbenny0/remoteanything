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
check "nothing is there before" '[ -z "$(listed)" ]'
$install >/tmp/out 2>&1 || { cat /tmp/out; exit 1; }
for program in remoteanythingd ractl remoteanything remoteanything-mcp; do
    check "$program finds its libraries" '! ldd "$(command -v $program)" | grep "not found"'
done
check "the versions fit" '[ "$(ractl --version | cut -d " " -f 2)" = "$(remoteanything --version | cut -d " " -f 2)" ]'
check "the units are valid" '! systemd-analyze --user verify /usr/lib/systemd/user/remoteanything.service /usr/lib/systemd/user/remoteanything-tray.service 2>&1 | grep -i "remoteanything.*\(unknown\|not executable\|failed\)"'
check "nobody gets it started without asking" '[ -z "$(find /etc/systemd /usr/lib/systemd -path "*wants*" -name "*remoteanything*")" ]'
check "the menu has it" 'grep -qx "Exec=/usr/bin/remoteanything" /usr/share/applications/remoteanything.desktop'
check "the panel has its icons" '[ -s /usr/share/icons/hicolor/symbolic/apps/remoteanything-symbolic.svg ] && [ -s /usr/share/icons/hicolor/symbolic/apps/remoteanything-paused-symbolic.svg ]'
check "all belongs to root and only root may change it" '[ -z "$(find $(listed) \( ! -user root -o -perm /022 \) ! -type l)" ]'

# What the setup left, without a firewall.
mkdir -p /etc/udev/rules.d /etc/modules-load.d
touch /etc/udev/rules.d/60-remoteanything.rules /etc/modules-load.d/remoteanything.conf
$again >/tmp/out 2>&1 || { cat /tmp/out; failed=1; }
check "an update keeps the access to the mouse" '[ -e /etc/udev/rules.d/60-remoteanything.rules ] && [ -x /usr/bin/remoteanythingd ]'
$remove >/tmp/out 2>&1 || { cat /tmp/out; failed=1; }
check "removed, nothing stays ($kind)" '[ -z "$(listed)" ]'
[ $failed = 0 ] || { listed; exit 1; }
