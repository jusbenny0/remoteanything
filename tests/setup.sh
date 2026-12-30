#!/bin/sh
# Runs remoteanything-setup against a copy of a firewalld configuration, with
# stand-ins for everything that would change the system. Needs no root.
# With firewall-offline-cmd installed, the commands are really carried out on
# the copy.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/etc/firewalld/zones" "$work/etc/ufw"
failed=0
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; failed=1; fi; }

stub() { cat >"$work/bin/$1"; chmod +x "$work/bin/$1"; }
stub systemctl <<'END'
#!/bin/sh
[ "$*" = "is-active --quiet firewalld" ] && [ ! -e "$REMOTEANYTHING_ETC/no-firewalld" ]
END
stub nmcli <<'END'
#!/bin/sh
home=11111111-aaaa cafe=22222222-bbbb open=33333333-cccc
case "$*" in
    "--get-values connection.uuid connection show Home" | \
    "--get-values connection.uuid connection show $home") echo $home ;;
    *"connection.zone connection show uuid $home") cat "$REMOTEANYTHING_ETC/zone" 2>/dev/null ;;
    "--get-values connection.uuid connection show Cafe") echo $open ;;
    *"connection.type connection show uuid"*) echo 802-11-wireless ;;
    *"key-mgmt connection show uuid $home") echo wpa-psk ;;
    *"connection.id connection show uuid $home") echo Home ;;
    "connection modify uuid $home connection.zone "*) echo "$*" >>"$CALLS"; echo "$6" >"$REMOTEANYTHING_ETC/zone" ;;
esac
END
stub sudo <<'END'
#!/bin/sh
exec "$@"
END
stub getent <<'END'
#!/bin/sh
[ "$*" = "passwd person" ] && echo "person:x:1000:1000::$XDG_CONFIG_HOME/person:/bin/sh"
END
stub firewall-cmd <<'END'
#!/bin/sh
echo "$*" >>"$CALLS"
case "$*" in
    --get-zone-of-interface=home0) cat "$REMOTEANYTHING_ETC/zone" 2>/dev/null; exit ;;
    --get-zone-of-interface=*) exit 1 ;; --get-default-zone) echo public; exit ;; *--permanent*) ;; *) exit 0 ;; esac
n=$#
while [ $n -gt 0 ]; do
    a=$1; shift; n=$((n - 1))
    case $a in --permanent | --quiet) ;; *) set -- "$@" "$a" ;; esac
done
[ -z "${BREAK-}" ] || case "$*" in $BREAK) echo "broken on purpose" >&2; exit 1 ;; esac
case "$*" in
    *--add-rich-rule=) echo "Error: INVALID_RULE: empty rule" >&2; exit 122 ;;
    # Some versions print an empty line when there is no rule.
    *--list-rich-rules) echo ;;
esac
exec unshare -r firewall-offline-cmd --system-config "$REMOTEANYTHING_ETC/firewalld" "$@"
END
export XDG_CONFIG_HOME="$work/config"
export PATH="$work/bin:$PATH" CALLS="$work/calls" REMOTEANYTHING_ETC="$work/etc"
export REMOTEANYTHING_ZONES="$work/vendor"
# Writable, so that the setup never touches the real one.
export REMOTEANYTHING_UINPUT="$work/uinput"; : >"$work/uinput"
setup() { sh "$here/packaging/remoteanything-setup" "$@" </dev/null; }

echo "DefaultZone=public" >"$work/etc/firewalld/firewalld.conf"
cat >"$work/etc/firewalld/zones/public.xml" <<'END'
<?xml version="1.0" encoding="utf-8"?>
<zone>
  <short>Public</short>
  <service name="ssh"/>
  <port port="9512" protocol="tcp"/>
</zone>
END

state() { setup --port "${2:-9797}" --check "$1" | cut -d ' ' -f 1; }
zone() { mkdir -p "$work/vendor"; echo "<zone>$1</zone>" >"$work/vendor/trial.xml"; echo trial >"$work/etc/zone"; }
mdns='<service name="mdns"/>'
zone "$mdns<port port=\"9700-9800\" protocol=\"tcp\"/>"
check "a range opens the port" '[ "$(state home0) $(state home0 9801)" = "open closed" ]'
zone '<port protocol="tcp" port="1025-65535"/><port protocol="udp" port="1025-65535"/>'
check "the zone of Fedora Workstation is open" '[ "$(state home0)" = open ]'
zone '<port port="9797" protocol="tcp"/><port port="5353" protocol="tcp"/>'
check "without mDNS the computer is hidden" '[ "$(state home0)" = hidden ]'
zone "$mdns<port port=\"9797\" protocol=\"udp\"/>"
check "UDP does not count" '[ "$(state home0)" = closed ]'
zone "$mdns<rule><source address=\"100.64.0.0/10\"/><port port=\"9797\" protocol=\"tcp\"/><accept/></rule>"
check "a rule for Tailscale does not open it at home" '[ "$(state home0)" = closed ]'
echo '<zone target="ACCEPT"></zone>' >"$work/vendor/trial.xml"
check "a zone that accepts everything is open" '[ "$(state home0)" = open ]'
check "then the setup leaves the firewall alone" '! setup --print --home Home --no-tailscale | grep -q firewall-cmd'
rm -r "$work/vendor" "$work/etc/zone"

out=$(setup --print --no-tailscale)
check "without a chosen network nothing is opened" '! echo "$out" | grep -q firewall-cmd'
out=$(setup --print)
check "nothing is opened for everyone" '! echo "$out" | grep -E -- "--add-(port|service)"'
out=$(setup --print --home Home --no-tailscale)
check "the shared zone is never extended" '! echo "$out" | grep -E -- "--zone=public --add-"'
check "the chosen network moves to its own zone" 'echo "$out" | grep -qx "nmcli connection modify uuid 11111111-aaaa connection.zone remoteanything"'
check "the agent is told about it" 'echo "$out" | grep -qx "11111111-aaaa Home"'
check "nothing is written with --print" '[ ! -e "$work/config/remoteanything/home-networks" ]'
check "a Wi-Fi without a password is refused" '! setup --print --home Cafe 2>/dev/null'
check "an unknown network is refused" '! setup --print --home Nowhere 2>/dev/null'
for port in 0 65536 99999 08080 99999999999999999999 x '' '1;id'; do
    check "port '$port' is refused" '! setup --print --port "$port" 2>/dev/null'
done
mkdir -p "$work/config/person/.config/remoteanything"
echo "port = 9100" >"$work/config/person/.config/remoteanything/config.toml"
check "with sudo the port is that of the person" 'SUDO_USER=person setup --print --home Home | grep -q -- "--add-port=9100/tcp"'
check "a strange directory never reaches a root shell" '! REMOTEANYTHING_ETC="$work/etc'"\\'"';id" setup --print 2>/dev/null'
check "port 65535 is accepted" 'setup --print --port 65535 >/dev/null'

if command -v firewall-offline-cmd >/dev/null && unshare -r true 2>/dev/null; then
    zones=$work/etc/firewalld/zones
    # It may stop anywhere, and the next run has to give the same as one that did not.
    cp -r "$work/etc" "$work/etc-before"
    for BREAK in "*--list-services*" "*--set-target*" "*--add-port=9512*" "*--add-port=9797*" "*--add-service=mdns*" "*--zone=public --add-rich-rule*"; do
        rm -rf "$work/etc" "$work/config/remoteanything"; cp -r "$work/etc-before" "$work/etc"
        if BREAK=$BREAK setup --home Home >/dev/null 2>&1; then
            # Without Tailscale here, there is no such step.
            [ -e /sys/class/net/tailscale0 ] && { echo "FAIL  $BREAK did not break"; failed=1; }
            continue
        fi
        check "stopped at $BREAK, nothing is noted as open" '[ ! -e "$work/etc/remoteanything.port" ]'
        check "and the next run finishes it" 'setup >/dev/null 2>&1 && grep -q "\"ssh\"" $zones/remoteanything.xml && grep -q "port=\"9512\"" $zones/remoteanything.xml && grep -q "port=\"9797\"" $zones/remoteanything.xml && [ "$(cat "$work/etc/zone")" = remoteanything ] && [ "$(state home0)" = open ]'
    done
    unset BREAK
    rm -rf "$work/etc" "$work/config/remoteanything"; mv "$work/etc-before" "$work/etc"
    : >"$CALLS"
    check "a zone without rich rules can be copied" 'setup --home Home >"$work/out" 2>&1 || { cat "$work/out"; false; }'
    check "the new zone has the port and mDNS" 'grep -q "port=\"9797\" protocol=\"tcp\"" $zones/remoteanything.xml && grep -q "\"mdns\"" $zones/remoteanything.xml'
    check "the new zone keeps ssh and port 9512" 'grep -q "\"ssh\"" $zones/remoteanything.xml && grep -q "port=\"9512\"" $zones/remoteanything.xml'
    check "the shared zone has the port only in rules for Tailscale" '[ "$(sed "/<rule/,/<\/rule>/d" $zones/public.xml | grep -c "9797\|mdns")" = 0 ]'
    if [ -e /sys/class/net/tailscale0 ]; then
        check "Tailscale is let in" '[ "$(grep -A2 -E "source address=\"(100.64.0.0/10|fd7a:115c:a1e0::/48)\"" $zones/public.xml | grep -c "port=\"9797\"")" = 2 ]'
        check "only for Tailscale addresses of this computer" '[ "$(grep -c "<source " $zones/public.xml)" = 2 ] && [ "$(grep -cE "destination address=\"(100.64.0.0/10|fd7a:115c:a1e0::/48)\"" $zones/public.xml)" = 2 ]'
        check "a second run has nothing to do" 'setup | grep -q "^Nothing to do"'
    fi

    check "the check agrees" '[ "$(state home0)" = open ] && [ "$(state home0 9000)" = closed ]'
    check "the setup notes what it opened" '[ "$(cut -d " " -f 1 "$work/etc/remoteanything.port")" = 9797 ]'

    mv "$work/etc/zone" "$work/etc/zone-before"
    check "a network chosen earlier is opened when that did not happen" 'setup --print | grep -q "^nmcli connection modify uuid 11111111-aaaa"'
    mv "$work/etc/zone-before" "$work/etc/zone"

    # On Fedora only root can look into /etc/firewalld.
    chmod a-rx "$work/etc/firewalld/zones"
    mkdir -p "$work/vendor"; echo '<zone target="ACCEPT"></zone>' >"$work/vendor/other.xml"
    echo other >"$work/etc/zone.other"; mv "$work/etc/zone" "$work/etc/zone-before"; mv "$work/etc/zone.other" "$work/etc/zone"
    check "the file a zone came with does not count then" '[ "$(state home0)" = unseen ]'
    mv "$work/etc/zone-before" "$work/etc/zone"; rm -r "$work/vendor"
    check "without a look inside, the check agrees too" '[ "$(state home0)" = open ] && [ "$(state home0 9000)" = unseen ]'
    check "and there is nothing to do" 'setup --no-tailscale | grep -q "^Nothing to do"'
    out=$(setup --print --port 9000 --no-tailscale)
    check "a new port is opened and the previous one closed" 'echo "$out" | grep -q -- "--add-port=9000/tcp" && echo "$out" | grep -q -- "--remove-port=9797/tcp"'
    check "only in the zone of the home network" '! echo "$out" | grep -E -- "--zone=public --add-"'
    chmod u+rx "$work/etc/firewalld/zones"

    mkdir -p "$work/config/remoteanything"
    echo "port = 9000" >"$work/config/remoteanything/config.toml"
    : >"$CALLS"
    setup >/dev/null
    check "a new port from config.toml is opened" 'grep -q "port=\"9000\" protocol=\"tcp\"" $zones/remoteanything.xml'
    check "the previous port is closed everywhere" '! grep "port=\"9797\"" $zones/*.xml'
    check "the previous port is closed right away" 'grep -q "^--quiet --zone=public --remove-rich-rule=.*port=9797" $CALLS && grep -q -- "--reload" $CALLS'
    check "other ports stay" 'grep -q "port=\"9512\"" $zones/remoteanything.xml && grep -q "port=\"9512\"" $zones/public.xml'
    setup --port 9001 --no-tailscale >/dev/null
    check "also without Tailscale" '! grep "port=\"9000\"" $zones/*.xml && ! grep "port=\"9001\"" $zones/public.xml'
    rm "$work/config/remoteanything/config.toml"
fi

rm -rf "$work/config/remoteanything"; touch "$work/etc/no-firewalld"
check "without a firewall no administrator is needed for the home network" 'setup --home Home | grep -q "^Nothing to do"'
setup --home Home >/dev/null
check "the home network is noted once" '[ "$(cat "$work/config/remoteanything/home-networks")" = "11111111-aaaa Home" ]'

rm -f "$work/etc/remoteanything.port"
touch "$work/etc/no-firewalld"; echo "ENABLED=yes" >"$work/etc/ufw/ufw.conf"
check "ufw is opened on the Tailscale interface only" '! setup --print --home Home | grep "^ufw allow" | grep -v "in on tailscale0"'
echo 9001 >"$work/etc/remoteanything.port"
check "ufw cannot be read, so the check says so" '[ "$(state home0) $(state tailscale0)" = "unseen unseen" ]'
echo "9797 tailscale" >"$work/etc/remoteanything.port"
check "ufw is not opened twice" '[ "$(state tailscale0)" = open ] && ! setup --print | grep -q "^ufw"'
echo "9001 tailscale" >"$work/etc/remoteanything.port"
check "ufw closes the previous port" 'setup --print | grep -q "^ufw delete allow in on tailscale0 to any port 9001 proto tcp"'
echo 9001 >"$work/etc/remoteanything.port"
check "but only if this opened it" '! setup --print | grep -q "ufw delete"'
if [ -e /sys/class/net/tailscale0 ]; then
    stub ufw <<'END'
#!/bin/sh
case "$*" in "show added") cat "$REMOTEANYTHING_ETC/ufw/added" ;; *) echo "ufw $*" >>"$CALLS" ;; esac
END
    rule="ufw allow in on tailscale0 to any port 9797 proto tcp"
    : >"$work/etc/ufw/added"; : >"$CALLS"; rm "$work/etc/remoteanything.port"
    setup >/dev/null
    check "ufw is opened and that is noted" 'grep -q "^$rule" "$CALLS" && [ "$(cat "$work/etc/remoteanything.port")" = "9797 tailscale" ]'
    echo "$rule comment 'mine'" >"$work/etc/ufw/added"; : >"$CALLS"; rm "$work/etc/remoteanything.port"
    setup >/dev/null
    check "a rule of the person is used" '[ ! -s "$CALLS" ] && [ "$(state tailscale0)" = open ]'
    setup --port 9001 >/dev/null
    check "and never deleted" 'grep -q "port 9001" "$CALLS" && ! grep -q delete "$CALLS"'
fi
exit $failed
