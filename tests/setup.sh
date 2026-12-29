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
    "--get-values connection.uuid connection show Home") echo $home ;;
    "--get-values connection.uuid connection show Cafe") echo $open ;;
    *"connection.type connection show uuid"*) echo 802-11-wireless ;;
    *"key-mgmt connection show uuid $home") echo wpa-psk ;;
    *"connection.id connection show uuid $home") echo Home ;;
    "connection modify"*) echo "$*" >>"$CALLS" ;;
esac
END
stub sudo <<'END'
#!/bin/sh
exec "$@"
END
stub firewall-cmd <<'END'
#!/bin/sh
echo "$*" >>"$CALLS"
case "$*" in --get-zone-of-interface=*) exit 1 ;; --get-default-zone) echo public; exit ;; *--permanent*) ;; *) exit 0 ;; esac
n=$#
while [ $n -gt 0 ]; do
    a=$1; shift; n=$((n - 1))
    case $a in --permanent | --quiet) ;; *) set -- "$@" "$a" ;; esac
done
exec unshare -r firewall-offline-cmd --system-config "$REMOTEANYTHING_ETC/firewalld" "$@"
END
export PATH="$work/bin:$PATH" CALLS="$work/calls" REMOTEANYTHING_ETC="$work/etc"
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

out=$(setup --print --no-tailscale)
check "without a chosen network nothing is opened" '! echo "$out" | grep -q firewall-cmd'
out=$(setup --print)
check "nothing is opened for everyone" '! echo "$out" | grep -E -- "--add-(port|service)"'
out=$(setup --print --home Home --no-tailscale)
check "the shared zone is never extended" '! echo "$out" | grep -E -- "--zone=public --add-"'
check "the chosen network moves to its own zone" 'echo "$out" | grep -qx "nmcli connection modify uuid 11111111-aaaa connection.zone remoteanything"'
check "a Wi-Fi without a password is refused" '! setup --print --home Cafe 2>/dev/null'
check "an unknown network is refused" '! setup --print --home Nowhere 2>/dev/null'
for port in 0 65536 99999 08080 99999999999999999999 x '' '1;id'; do
    check "port '$port' is refused" '! setup --print --port "$port" 2>/dev/null'
done
check "port 65535 is accepted" 'setup --print --port 65535 >/dev/null'

if command -v firewall-offline-cmd >/dev/null && unshare -r true 2>/dev/null; then
    [ -w /dev/uinput ] || { echo "skip  /dev/uinput is not writable, the setup would change it"; exit $failed; }
    : >"$CALLS"
    setup --home Home >/dev/null
    zones=$work/etc/firewalld/zones
    check "the new zone has the port and mDNS" 'grep -q "port=\"9797\" protocol=\"tcp\"" $zones/remoteanything.xml && grep -q "\"mdns\"" $zones/remoteanything.xml'
    check "the new zone keeps ssh and port 9512" 'grep -q "\"ssh\"" $zones/remoteanything.xml && grep -q "port=\"9512\"" $zones/remoteanything.xml'
    check "the shared zone has the port only in rules for Tailscale" '[ "$(sed "/<rule/,/<\/rule>/d" $zones/public.xml | grep -c "9797\|mdns")" = 0 ]'
    if [ -e /sys/class/net/tailscale0 ]; then
        check "Tailscale is let in" '[ "$(grep -A2 -E "source address=\"(100.64.0.0/10|fd7a:115c:a1e0::/48)\"" $zones/public.xml | grep -c "port=\"9797\"")" = 2 ]'
        check "a second run has nothing to do" 'setup | grep -q "^Nothing to do"'
    fi
fi

touch "$work/etc/no-firewalld"; echo "ENABLED=yes" >"$work/etc/ufw/ufw.conf"
check "ufw is opened on the Tailscale interface only" '! setup --print --home Home | grep "^ufw allow" | grep -v "in on tailscale0"'
exit $failed
