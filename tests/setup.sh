#!/bin/sh
# Runs remoteanything-setup against a copy of a firewalld configuration, with
# stand-ins for everything that would change the system. Needs no root.
# With firewall-offline-cmd installed, the commands are really carried out on
# the copy.
#
#   tests/setup.sh [start|stops|ports|rules]   one part, or all of them side by side
set -eu
if [ $# = 0 ]; then
    parts=$(mktemp -d); trap 'rm -rf "${parts:?}"' EXIT
    for part in start stops ports rules; do
        { code=0; sh "$0" $part >"$parts/$part" 2>&1 || code=$?; echo $code >"$parts/$part.code"; } &
    done
    wait
    cat "$parts/start" "$parts/stops" "$parts/ports" "$parts/rules"
    [ "$(cat "$parts"/*.code | sort -u)" = 0 ] || { echo "FAIL  see above"; exit 1; }
    exit 0
fi
part=$1
here=$(cd "$(dirname "$0")/.." && pwd)
script=${SETUP:-$here/packaging/remoteanything-setup}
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
home=11111111-aaaa second=22222222-bbbb open=33333333-cccc
case "$*" in
    "--get-values connection.uuid connection show Home" | \
    "--get-values connection.uuid connection show $home") echo $home ;;
    *"connection.zone connection show uuid $home") cat "$REMOTEANYTHING_ETC/zone" 2>/dev/null ;;
    "--get-values connection.uuid connection show Second" | \
    "--get-values connection.uuid connection show $second") echo $second ;;
    *"connection.zone connection show uuid $second") cat "$REMOTEANYTHING_ETC/zone-second" 2>/dev/null ;;
    *"key-mgmt connection show uuid $second") echo wpa-psk ;;
    *"connection.id connection show uuid $second") echo Second ;;
    "connection modify uuid $second connection.zone "*) echo "$6" >"$REMOTEANYTHING_ETC/zone-second" ;;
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
# Carried out on one of two copies: what is saved, and what is in force now.
echo "$*" >>"$CALLS"
saved=${REMOTEANYTHING_ETC:?}/firewalld now=${REMOTEANYTHING_ETC:?}/now
[ -d "$now" ] || cp -r "$saved" "$now"
case "$*" in
    --get-zone-of-interface=home0) cat "$REMOTEANYTHING_ETC/zone" 2>/dev/null; exit ;;
    --get-zone-of-interface=*) exit 1 ;;
    --get-default-zone) echo public; exit ;;
esac
[ -z "${BREAK-}" ] || case "$*" in $BREAK) echo "broken on purpose" >&2; exit 1 ;; esac
case "$*" in *--reload) cp "$saved"/zones/*.xml "$now/zones/"; exit ;; *--permanent*) config=$saved ;; *) config=$now ;; esac
n=$#
while [ $n -gt 0 ]; do
    a=$1; shift; n=$((n - 1))
    case $a in --permanent | --quiet) ;; *) set -- "$@" "$a" ;; esac
done
case "$*" in
    *--add-rich-rule=) echo "Error: INVALID_RULE: empty rule" >&2; exit 122 ;;
    # Some versions print an empty line when there is no rule.
    *--list-rich-rules) echo ;;
esac
exec unshare -r firewall-offline-cmd --system-config "$config" "$@"
END
export XDG_CONFIG_HOME="$work/config"
export PATH="$work/bin:$PATH" CALLS="$work/calls" REMOTEANYTHING_ETC="$work/etc"
export REMOTEANYTHING_ZONES="$work/vendor"
# Writable, so that the setup never touches the real one.
export REMOTEANYTHING_UINPUT="$work/uinput"; : >"$work/uinput"
setup() { sh "$script" "$@" </dev/null; }

echo "DefaultZone=public" >"$work/etc/firewalld/firewalld.conf"
cat >"$work/etc/firewalld/zones/public.xml" <<'END'
<?xml version="1.0" encoding="utf-8"?>
<zone>
  <short>Public</short>
  <service name="ssh"/>
  <port port="9512" protocol="tcp"/>
</zone>
END

mdns='<service name="mdns"/>'
state() { setup --port "${2:-9797}" --check "$1" | cut -d ' ' -f 1; }
[ "$part" != start ] || {
zone() { mkdir -p "$work/vendor"; echo "<zone>$1</zone>" >"$work/vendor/trial.xml"; echo trial >"$work/etc/zone"; }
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
check "then the setup leaves the firewall alone" '! setup --print --home Home --no-tailscale | grep -q open_home'
rm -r "$work/vendor" "$work/etc/zone"

out=$(setup --print --no-tailscale)
check "without a chosen network nothing is opened" 'echo "$out" | grep -q "^Nothing to do"'
out=$(setup --print)
check "nothing is opened for everyone" '! echo "$out" | grep "^open_home [0-9]"'
out=$(setup --print --home Home --no-tailscale)
check "the commands are shown" 'echo "$out" | grep -q "firewall-cmd .*--add-" && echo "$out" | grep -qx "open_home 11111111-aaaa public .Home."'
check "the agent is told about it" 'echo "$out" | grep -qx "11111111-aaaa Home"'
check "nothing is written with --print" '[ ! -e "$work/config/remoteanything/home-networks" ]'
check "a Wi-Fi without a password is refused" '! setup --print --home Cafe 2>/dev/null'
check "an unknown network is refused" '! setup --print --home Nowhere 2>/dev/null'
for port in 0 65536 99999 08080 99999999999999999999 x '' '1;id'; do
    check "port '$port' is refused" '! setup --print --port "$port" 2>/dev/null'
done
mkdir -p "$work/config/person/.config/remoteanything"
echo "port = 9100" >"$work/config/person/.config/remoteanything/config.toml"
check "with sudo the port is that of the person" 'SUDO_USER=person setup --print --home Home | grep -q "^port=9100 "'
check "a strange directory never reaches a root shell" '! REMOTEANYTHING_ETC="$work/etc'"\\'"';id" setup --print 2>/dev/null'
check "port 65535 is accepted" 'setup --print --port 65535 >/dev/null'
}

if command -v firewall-offline-cmd >/dev/null && unshare -r true 2>/dev/null; then
    tailscale=no
    [ ! -e /sys/class/net/tailscale0 ] || tailscale=yes
    cp -r "$work/etc" "$work/fresh"
    runs=0
    # Each case gets a configuration of its own.
    fresh() {
        runs=$((runs + 1))
        export REMOTEANYTHING_ETC="$work/run$runs"
        cp -r "$work/fresh" "$REMOTEANYTHING_ETC"
        rm -f "$work/config/remoteanything/home-networks"
        zones=$REMOTEANYTHING_ETC/firewalld/zones own=$REMOTEANYTHING_ETC/firewalld/zones/remoteanything.xml
    }
    # As on Fedora, where only root can look.
    hide() {
        [ -d "$REMOTEANYTHING_ETC/now" ] || cp -r "$REMOTEANYTHING_ETC/firewalld" "$REMOTEANYTHING_ETC/now"
        chmod a-rx "$zones"
    }
    show() { chmod u+rx "$zones"; }
    # Root can always look.
    stub sudo <<'END'
#!/bin/sh
z=$REMOTEANYTHING_ETC/firewalld/zones was=$(stat -c %a "$REMOTEANYTHING_ETC/firewalld/zones")
chmod u+rx "$z"; "$@"; code=$?; chmod "$was" "$z"; exit $code
END
    run() { setup "$@" >"$work/out" 2>&1 || { [ -n "${BREAK-}" ] || cat "$work/out"; return 1; }; }
    has() { grep -q "$2" "$1" 2>/dev/null; }
    saved() { cat "$zones"/*.xml; }
    # What a zone lets in, without what the setup is for.
    allowed() {
        unshare -r firewall-offline-cmd --system-config "$REMOTEANYTHING_ETC/firewalld" --zone="$1" --list-all 2>/dev/null |
            sed 1d | grep -v '100.64\|fd7a' | tr ' ' '\n' | grep -vx 'mdns\|9797/tcp' | sort
    }

    fresh
    run --home Home; once=$(saved)
    if [ "$part" = start ]; then
    fresh
    check "the first setup works, also without rich rules" 'run --home Home'
    check "the new zone has the port and mDNS" 'has $own "port=\"9797\" protocol=\"tcp\"" && has $own "\"mdns\""'
    check "and otherwise the same as the one before" '[ "$(allowed public)" = "$(allowed remoteanything)" ] && has $own "\"ssh\"" && has $own 9512'
    check "the network is in it" '[ "$(cat "$REMOTEANYTHING_ETC/zone")" = remoteanything ]'
    check "it is in force now, not only after a restart" 'has "$REMOTEANYTHING_ETC/now/zones/remoteanything.xml" 9797'
    check "the shared zone has the port only in rules for Tailscale" '! sed "/<rule/,/<\/rule>/d" $zones/public.xml | grep "9797\|mdns"'
    if [ $tailscale = yes ]; then
        check "Tailscale is let in, with both kinds of address" '[ "$(grep -c "port=\"9797\"" $zones/public.xml)" = 2 ]'
        check "only for Tailscale addresses of this computer" '[ "$(grep -c "<source " $zones/public.xml)" = 2 ] && [ "$(grep -cE "destination address=\"(100.64.0.0/10|fd7a:115c:a1e0::/48)\"" $zones/public.xml)" = 2 ]'
    fi
    check "a second run has nothing to do" 'setup | grep -q "^Nothing to do"'
    check "the check agrees" '[ "$(state home0) $(state home0 9001)" = "open closed" ]'
    hide
    check "where only root can look, the check tells what root saw last" '[ "$(state home0) $(state home0 9001)" = "noted unseen" ]'
    check "and the setup looks again and changes nothing" 'run && show && [ "$once" = "$(saved)" ]'

    fi
    if [ "$part" = ports ]; then
    for hidden in no yes; do
        fresh; run --home Home; [ $hidden = no ] || hide
        check "a new port is opened (hidden: $hidden)" 'run --port 9001; show; has $own 9001'
        check "the previous one is closed everywhere, saved and now" '! grep "port=\"9797\"" $zones/*.xml "$REMOTEANYTHING_ETC"/now/zones/*.xml'
        check "other ports stay" 'has $own 9512 && has $zones/public.xml 9512'
    done

    fi
    if [ "$part" = stops ]; then
    # It may stop anywhere, and the next run has to give the same as one that did not.
    for BREAK in "*--path-zone*" "*--new-zone*" "*--reload" "*--permanent*--add-service=mdns" "*--permanent*--add-port=9797/tcp" "*--permanent*--add-rich-rule=*ipv6*"; do
        case $BREAK in *rich*) [ $tailscale = yes ] || continue ;; esac
        fresh
        export BREAK
        check "a setup stopped at $BREAK" '! run --home Home'
        unset BREAK
        check "is finished by the next run" 'run; [ "$once" = "$(saved)" ] && [ "$(state home0)" = open ]'
    done
    fi
    if [ "$part" = ports ]; then
    # A change of the port stops, and the person goes back to the first one.
    for BREAK in "*--permanent*--add-port=9001/tcp" "--quiet --zone=remoteanything --remove-port=9797/tcp" "*--permanent*--add-rich-rule=*9001*"; do
        case $BREAK in *rich*) [ $tailscale = yes ] || continue ;; esac
        fresh; run --home Home; hide
        export BREAK
        check "a new port stopped at $BREAK" '! run --port 9001'
        unset BREAK
        check "is not called open for the first one" '[ "$(state home0) $(state tailscale0)" = "unseen unseen" ]'
        check "and going back opens the first one again" 'run; show; [ "$once" = "$(saved)" ] && [ "$(state home0)" = open ]'
    done

    fi
    if [ "$part" = rules ]; then
    # No network may ever allow more than before. Here the default zone is wide open.
    strict='<zone><service name="ssh"/><icmp-block name="echo-request"/><interface name="x0"/><source address="10.9.0.0/16"/><rule family="ipv4"><source address="10.1.0.0/16"/><port port="7777" protocol="tcp"/><accept/></rule></zone>'
    wide() { fresh; echo '<zone><port port="1025-65535" protocol="tcp"/></zone>' >$zones/public.xml; echo "$strict" >$zones/strict.xml; }
    wide; echo strict >"$REMOTEANYTHING_ETC/zone"; run --home Home
    check "the copy is of the zone the network was in" '! has $own 1025 && has $own 7777 && has $own echo-request && ! has $own "x0\|10.9.0.0"'
    check "and stays that when the port changes" 'run --port 9001; ! has $own 1025 && has $own 9001'
    wide; echo strict >"$REMOTEANYTHING_ETC/zone-second"; run --home Home --no-tailscale
    # The first network stays in its zone, unless that hides the computer.
    run --home Second --no-tailscale
    check "a network does not move into a zone that allows more" '[ "$(cat "$REMOTEANYTHING_ETC/zone-second")" = strict ] && grep -q "left closed" "$work/out"'
    wide; echo strict >"$REMOTEANYTHING_ETC/zone"; echo strict >"$REMOTEANYTHING_ETC/zone-second"
    check "two networks from one zone share the copy" 'run --home Home; run --home Second; [ "$(cat "$REMOTEANYTHING_ETC/zone-second")" = remoteanything ]'
    fresh; echo "<zone>$mdns<port port=\"1025-65535\" protocol=\"tcp\"/></zone>" >$zones/public.xml
    echo public >"$REMOTEANYTHING_ETC/zone"; hide
    check "a network whose zone lets phones in stays there" 'run --home Home; show; [ ! -e $own ] && [ "$(cat "$REMOTEANYTHING_ETC/zone")" = public ]'
    hide; check "and the check knows" '[ "$(state home0)" = noted ]'; show

    # As a version from before the first release left it.
    wide; echo remoteanything >"$REMOTEANYTHING_ETC/zone"
    echo '<zone><service name="ssh"/><service name="mdns"/><port port="9797" protocol="tcp"/></zone>' >$own
    echo 9797 >"$REMOTEANYTHING_ETC/remoteanything.port"
    mkdir -p "$work/config/remoteanything"; echo "11111111-aaaa Home" >"$work/config/remoteanything/home-networks"
    check "after an early version nothing more gets open" 'run --port 9001; ! has $own 1025 && has $own 9001'
    check "and it says how to close what that one left" 'grep -q "zone=remoteanything --remove-port=9797/tcp" "$work/out" && grep -q "remove-rich-rule=.*fd7a.*port=9797" "$work/out"'

    if [ $tailscale = yes ]; then
        mine() { echo "<rule family=\"$1\"><source address=\"$2\"/><destination address=\"$2\"/><port port=\"9797\" protocol=\"tcp\"/><accept/></rule>"; }
        v4=$(mine ipv4 100.64.0.0/10) v6=$(mine ipv6 fd7a:115c:a1e0::/48)
        for hidden in no yes; do
            fresh; echo "<zone>$v4$v6</zone>" >$zones/public.xml; [ $hidden = no ] || hide
            check "equal rules of the person stay (hidden: $hidden)" 'run; run --port 9001; show; [ "$(grep -o "port=\"9797\"" $zones/public.xml | wc -l)" = 2 ] && [ "$(grep -o "port=\"9001\"" $zones/public.xml | wc -l)" = 2 ]'
        done
        fresh; echo "<zone>$v4</zone>" >$zones/public.xml
        check "also when only one of the two is theirs" 'run; run --port 9001; [ "$(grep -o "port=\"9797\"" $zones/public.xml | wc -l)" = 1 ] && has $zones/public.xml "100.64"'
    fi
    fi
    if [ "$part" = stops ]; then
    fresh; sed -i 's/9512/9797/' $zones/public.xml
    check "an equal port of the person stays too" 'run --home Home; run --port 9001; has $zones/public.xml "port=\"9797\""'
    fresh; sed -i 's/port="9512"/port="9000-9900"/' $zones/public.xml
    check "and so does a range around it" 'run --home Home; run --port 9001; has $own "port=\"9000-9900\""'
    fi
    stub sudo <<'END'
#!/bin/sh
exec "$@"
END
    export REMOTEANYTHING_ETC="$work/etc"
    rm -f "$work/config/remoteanything/home-networks"
else
    echo "skip  the rules themselves, firewall-offline-cmd or unshare is missing"
fi

[ "$part" = start ] || exit $failed
touch "$work/etc/no-firewalld"
check "without a firewall no administrator is needed for the home network" 'setup --home Home | grep -q "^Nothing to do"'
setup --home Home >/dev/null
check "the home network is noted once" '[ "$(cat "$work/config/remoteanything/home-networks")" = "11111111-aaaa Home" ]'

echo "ENABLED=yes" >"$work/etc/ufw/ufw.conf"
if [ -e /sys/class/net/tailscale0 ]; then
    stub ufw <<'END'
#!/bin/sh
# Keeps its rules as "ufw show added" prints them.
rules=$REMOTEANYTHING_ETC/ufw/added
case "$*" in
    "show added") cat "$rules" ;;
    "delete allow "*) shift; grep -vF "ufw $*" "$rules" >"$rules.new"; mv "$rules.new" "$rules" ;;
    *" comment RemoteAnything") all="$*"; echo "ufw ${all% comment *} comment 'RemoteAnything'" >>"$rules" ;;
esac
END
    rules=$work/etc/ufw/added; : >"$rules"
    rule="ufw allow in on tailscale0 to any port"
    check "ufw cannot be read, so the check says so" '[ "$(state home0) $(state tailscale0)" = "unseen unseen" ]'
    setup >/dev/null
    check "ufw is opened for Tailscale only" 'grep -q "^$rule 9797 proto tcp comment .RemoteAnything.$" "$rules"'
    check "and that is noted" '[ "$(state home0) $(state tailscale0)" = "unseen noted" ]'
    setup >/dev/null
    check "but not opened twice" '[ "$(wc -l <"$rules")" = 1 ]'
    : >"$rules"; setup >/dev/null
    check "a rule that somebody deleted comes back" 'grep -q "$rule 9797" "$rules"'
    setup --port 9001 >/dev/null
    check "a new port replaces the previous one" 'grep -q "$rule 9001" "$rules" && ! grep -q 9797 "$rules"'
    rm -f "$work/etc/remoteanything.opened"; echo "$rule 9797 proto tcp comment 'mine'" >"$rules"
    setup >/dev/null; setup --port 9001 >/dev/null
    check "a rule of the person is used and never deleted" 'grep -q "9797.*mine" "$rules" && grep -q "$rule 9001" "$rules"'
fi
exit $failed
