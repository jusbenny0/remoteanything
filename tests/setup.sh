#!/bin/sh
# Runs remoteanything-setup against a copy of a firewalld configuration, with
# stand-ins for everything that would change the system. Needs no root.
# With firewall-offline-cmd installed, the commands are really carried out on
# the copy.
#
#   tests/setup.sh [PART]   one part, or all of them side by side
set -eu
if [ $# = 0 ]; then
    parts=$(mktemp -d); trap 'rm -rf "${parts:?}"' EXIT
    all="start stops port9001 port9797 missing changes rules"
    for part in $all; do
        { code=0; sh "$0" $part >"$parts/$part" 2>&1 || code=$?; echo $code >"$parts/$part.code"; } &
    done
    wait
    for part in $all; do cat "$parts/$part"; done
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
# Three networks. Each file holds the subnet, and the network is not connected
# without it. Any change would be noted in the calls.
home=11111111-aaaa second=22222222-bbbb open=33333333-cccc etc=$REMOTEANYTHING_ETC
for last; do :; done
case "$*" in
    "--get-values connection.uuid connection show Home" | *"connection.uuid connection show $home") echo $home ;;
    "--get-values connection.uuid connection show Second" | *"connection.uuid connection show $second") echo $second ;;
    *"connection.uuid connection show Cafe") echo $open ;;
    *"connection.type connection show uuid"*) echo 802-11-wireless ;;
    *"key-mgmt connection show uuid $open") ;;
    *"key-mgmt connection show uuid"*) echo wpa-psk ;;
    *"connection.id connection show uuid $home") echo Home ;;
    *"connection.id connection show uuid $second") echo Second ;;
    *"GENERAL.DEVICES connection show uuid $home") [ ! -e "$etc/home0" ] || echo home0 ;;
    *"GENERAL.DEVICES connection show uuid $second") [ ! -e "$etc/home1" ] || echo home1 ;;
    *"UUID,TYPE connection show --active") printf '%s:802-11-wireless\n' $home $open; echo 44444444-dddd:bridge ;;
    *"IP4.ROUTE,IP6.ROUTE device show home"[01])
        echo "dst = $(cat "$etc/$last"), nh = 0.0.0.0, mt = 600 | dst = 0.0.0.0/0, nh = 192.168.1.1, mt = 600 | dst = 203.0.113.0/24, nh = 0.0.0.0, mt = 600"
        echo "dst = fe80::/64, nh = ::, mt = 1024 | dst = fd00:1::/64, nh = ::, mt = 600 | dst = 2001:db8::/64, nh = ::, mt = 600" ;;
    *modify*) echo "nmcli $*" >>"$CALLS" ;;
esac
END
stub sudo <<'END'
#!/bin/sh
exec "$@"
END
stub pkexec <<'END'
#!/bin/sh
# Takes the place of the window that asks for the password.
printf '%s\n' "$*" >"$REMOTEANYTHING_ETC/pkexec"
[ ! -e "$REMOTEANYTHING_ETC/refused" ] || exit 126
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
    *--query-rich-rule=*) [ ! -e "$REMOTEANYTHING_ETC/stopped" ] || exit 252 ;;
    --get-zone-of-interface=*) exit 1 ;;
    --get-default-zone) echo public; exit ;;
esac
[ -z "${BREAK-}" ] || case "$*" in $BREAK) echo "broken on purpose" >&2; exit 1 ;; esac
case "$*" in *--permanent*) config=$saved ;; *) config=$now ;; esac
n=$#
while [ $n -gt 0 ]; do
    a=$1; shift; n=$((n - 1))
    case $a in --permanent | --quiet) ;; *) set -- "$@" "$a" ;; esac
done
case "$*" in
    *--add-rich-rule=) echo "Error: INVALID_RULE: empty rule" >&2; exit 122 ;;
esac
exec unshare -r firewall-offline-cmd --system-config "$config" "$@"
END
export XDG_CONFIG_HOME="$work/config" XDG_STATE_HOME="$work/state"
export PATH="$work/bin:$PATH" CALLS="$work/calls" REMOTEANYTHING_ETC="$work/etc"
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

state() { setup --port "${2:-9797}" --check "$1" | cut -d ' ' -f 1; }
echo 192.168.1.0/24 >"$work/etc/home0"; echo 192.168.2.0/24 >"$work/etc/home1"
tailscale=no
[ ! -e /sys/class/net/tailscale0 ] || tailscale=yes

[ "$part" != start ] || {
out=$(setup --print --no-tailscale)
check "without a chosen network nothing is opened" 'echo "$out" | grep -q "^Nothing to do"'
out=$(setup --print --home Home --no-tailscale)
check "the commands are shown" 'echo "$out" | grep -q "firewall-cmd .*--add-" && echo "$out" | grep -q "wanted=.*11111111-aaaa public 192.168.1.0/24 9797/tcp$"'
check "for private networks only, by both kinds of address" '[ "$(echo "$out" | grep -c "^\(.*wanted=.\)\{0,1\}11111111-aaaa public ")" = 3 ] && echo "$out" | grep -q "public fd00:1::/64 9797/tcp"'
check "the agent is told about it" 'echo "$out" | grep -qx "11111111-aaaa Home"'
check "nothing is written with --print" '[ ! -e "$work/config/remoteanything/home-networks" ]'
check "a Wi-Fi without a password is refused" '! setup --print --home Cafe 2>/dev/null'
for odd in "" --print "Home
Cafe"; do
    check "--home takes one name" '! setup --print --home "$odd" >/dev/null 2>"$work/odd" && grep -q "of one connection" "$work/odd"'
done
check "an unknown network is refused" '! setup --print --home Nowhere 2>/dev/null'
for port in 0 65536 99999 08080 99999999999999999999 x '' '1;id'; do
    check "port '$port' is refused" '! setup --print --port "$port" 2>/dev/null'
done
mkdir -p "$work/config/person/.config/remoteanything"
echo "port = 9100" >"$work/config/person/.config/remoteanything/config.toml"
check "with sudo the port is that of the person" 'SUDO_USER=person setup --print --home Home | grep -q " 9100/tcp$"'
check "a strange directory never reaches a root shell" '! REMOTEANYTHING_ETC="$work/etc'"\\'"';id" setup --print 2>/dev/null'
echo 'x;id' >"$work/etc/zone"
check "and neither does a strange zone" '! setup --print --home Home >/dev/null 2>&1'
rm "$work/etc/zone"
check "port 65535 is accepted" 'setup --print --port 65535 >/dev/null'
: >"$work/etc/remoteanything.port"
check "it says how to undo an early version" 'setup --print | grep -q "Early versions"'
rm "$work/etc/remoteanything.port"
plan=$(setup --plan)
check "the plan names the networks and their subnets" 'echo "$plan" | grep -qx "network	11111111-aaaa	wifi	-	unknown	192.168.1.0/24 fd00:1::/64	Home"'
check "and those that cannot be chosen" 'echo "$plan" | grep -q "^network	33333333-cccc	open	-	unknown		"'
check "nothing but networks" '[ "$(echo "$plan" | grep -c ^network)" = 2 ]'
check "what is missing, and the port" 'echo "$plan" | grep -qx "input	\(ok\|missing\)" && echo "$plan" | grep -qx "firewall	firewalld" && echo "$plan" | grep -qx "port	9797"'
check "whether Tailscale is wanted" 'echo "$plan" | grep -qx "allowed	yes"'
check "the plan writes nothing" '[ ! -e "$work/config/remoteanything/home-networks" ]'
}

if command -v firewall-offline-cmd >/dev/null && unshare -r true 2>/dev/null; then
    cp -r "$work/etc" "$work/fresh"
    runs=0
    # Each case gets a configuration of its own.
    fresh() {
        runs=$((runs + 1))
        export REMOTEANYTHING_ETC="$work/run$runs"
        cp -r "$work/fresh" "$REMOTEANYTHING_ETC"
        rm -f "$work/config/remoteanything/home-networks"
        zones=$REMOTEANYTHING_ETC/firewalld/zones ledger=$REMOTEANYTHING_ETC/remoteanything.firewall
        cp -r "$REMOTEANYTHING_ETC/firewalld" "$REMOTEANYTHING_ETC/now"
        now=$REMOTEANYTHING_ETC/now/zones
    }
    run() { setup "$@" >"$work/out" 2>&1 || { [ -n "${BREAK-}" ] || cat "$work/out"; return 1; }; }
    has() { grep -q "$2" "$1" 2>/dev/null; }
    # The rules of a zone, one in a line: SOURCE PORT
    rules() {
        tr -d '\n' <"$1" | sed 's/<rule/\n<rule/g; s/<\/rule>/\n/g' |
            sed -nE 's/^<rule.*<source address="([^"]*)".*<port port="([0-9]*)".*/\1 \2/p' | sort
    }
    home="192.168.1.0/24 5353
192.168.1.0/24 9797
fd00:1::/64 9797"
    # Whether the zone has exactly these rules, saved and now.
    exactly() { [ "$(rules "$zones/${2:-public}.xml")" = "$1" ] && [ "$(rules "$now/${2:-public}.xml")" = "$1" ]; }
    # A rule of the person, in one of the two configurations.
    mine() {
        sed -i "s|</zone>|<rule family=\"ipv4\"><source address=\"$2\"/><port port=\"9797\" protocol=\"tcp\"/><accept/></rule></zone>|" "$1/public.xml"
    }

    if [ "$part" = start ]; then
        fresh; : >"$CALLS"
        check "the first setup works" 'run --home Home --no-tailscale'
        check "the port is open for this subnet only, saved and now" 'exactly "$home"'
        check "the rest of the zone stays" 'has $zones/public.xml "\"ssh\"" && has $zones/public.xml 9512 && ! sed "/<rule/,/<\/rule>/d" $zones/public.xml | grep "9797\|mdns"'
        check "no network is moved and no zone made" '! grep "nmcli\|zone-from\|--new-zone\|--change" "$CALLS" && [ "$(ls $zones/*.xml)" = $zones/public.xml ]'
        check "the check knows what was opened" '[ "$(state home0) $(state home0 9001) $(state home1)" = "opened unknown unknown" ]'
        once=$(cat $zones/public.xml "$ledger")
        check "a second run changes nothing" 'run --no-tailscale; [ "$once" = "$(cat $zones/public.xml "$ledger")" ] && ! grep "Opened\|Closed" "$work/out"'
        check "removing deletes it all" 'run --remove; exactly "" && [ ! -e "$ledger" ] && has $zones/public.xml 9512'
        fresh; : >"$REMOTEANYTHING_ETC/refused"
        check "without the password nothing in the system changes" '! run --graphical --home Home --no-tailscale 2>/dev/null; exactly "" && grep -q "stays as it was" "$work/out"'
        rm "$REMOTEANYTHING_ETC/refused"
        check "with it the same is done as in the terminal" 'run --graphical --home Home --no-tailscale; exactly "$home"'
        check "the question for the password stays short" '[ "$(wc -c <"$REMOTEANYTHING_ETC/pkexec")" -lt 80 ]'
        check "the plan knows what was opened" 'setup --plan | grep -q "^network	11111111-aaaa	wifi	chosen	opened	"'
        : >"$REMOTEANYTHING_ETC/refused"
        check "without the password no network is forgotten either" '! run --graphical --forget 11111111-aaaa --no-tailscale 2>/dev/null; exactly "$home" && has "$work/config/remoteanything/home-networks" 11111111-aaaa'
        rm "$REMOTEANYTHING_ETC/refused"
        check "a forgotten network is closed and leaves the list" 'run --graphical --forget 11111111-aaaa --no-tailscale; exactly "" && ! has "$work/config/remoteanything/home-networks" 11111111-aaaa'
        check "only a UUID can be forgotten" '! setup --print --forget "Home;id" 2>/dev/null'
        fresh; echo no >"$REMOTEANYTHING_ETC/no-firewalld"
        check "nobody is asked twice who chose nothing" 'run --graphical; has "$work/config/remoteanything/home-networks" "^# no home network"'
        if [ $tailscale = yes ]; then
            fresh; run
            check "Tailscale is let in with both kinds of address, only to its addresses" 'exactly "100.64.0.0/10 9797
fd7a:115c:a1e0::/48 9797" && [ "$(grep -cE "destination address=\"(100.64.0.0/10|fd7a:115c:a1e0::/48)\"" $zones/public.xml)" = 2 ]'
            check "and the check knows" '[ "$(state tailscale0)" = opened ]'
            check "--no-tailscale closes it" 'run --no-tailscale; exactly ""'
        fi
    fi
    if [ "$part" = stops ]; then
        # It may stop anywhere. The check must not call that open, and the next run
        # has to finish it.
        for BREAK in "*--permanent*--add-rich-rule=*192*9797*" "--quiet --zone*--add-rich-rule=*192*9797*" "--quiet --zone*--add-rich-rule=*fd00*"; do
            fresh
            export BREAK
            check "a setup stopped at $BREAK" '! run --home Home --no-tailscale; [ "$(state home0)" = unknown ]'
            unset BREAK
            check "is finished by the next one" 'run --no-tailscale; exactly "$home" && [ "$(state home0)" = opened ]'
        done
    fi
    case $part in port9001 | port9797)
        next=${part#port} # the port of the run after the one that stopped
        for BREAK in "--quiet --zone*--add-rich-rule=*192*9001*" "*--permanent*--remove-rich-rule=*192*9797*" "*--quiet --zone*--remove-rich-rule=*192*9797*"; do
            fresh
            stop=$BREAK; unset BREAK; run --home Home --no-tailscale; export BREAK="$stop"
            check "a new port stopped at $BREAK" '! run --port 9001 --no-tailscale; [ "$(state home0) $(state home0 9001)" = "unknown unknown" ]'
            unset BREAK
            check "is finished with port $next" 'run --port $next --no-tailscale; exactly "$(echo "$home" | sed s/9797/$next/)"'
        done ;;
    esac
    if [ "$part" = missing ]; then
        fresh; run --home Home --no-tailscale; : >"$REMOTEANYTHING_ETC/stopped"
        export BREAK=none
        check "without an answer nothing is forgotten" '! run --remove; has "$ledger" "^ours .* 9797/tcp"'
        unset BREAK
        rm "$REMOTEANYTHING_ETC/stopped"
        check "and the next run removes it" 'run --remove; exactly ""'
        fresh; run --home Home --no-tailscale; cp "$zones/public.xml" "$work/saved"
        cp "$work/fresh/firewalld/zones/public.xml" "$now/"
        check "a rule missing now comes back" 'run --no-tailscale; exactly "$home"'
        cp "$work/fresh/firewalld/zones/public.xml" "$zones/"
        check "and so does one missing in what is saved" 'run --no-tailscale; exactly "$home"'
    fi
    if [ "$part" = changes ]; then
        fresh; run --home Home --no-tailscale
        check "a new port replaces the previous one" 'run --port 9001 --no-tailscale; exactly "$(echo "$home" | sed s/9797/9001/)"'
        mv "$REMOTEANYTHING_ETC/home0" "$work/away"
        check "also while the network is not connected" 'run --port 9002 --no-tailscale; exactly "$(echo "$home" | sed s/9797/9002/)"'
        echo 10.1.0.0/16 >"$REMOTEANYTHING_ETC/home0"
        check "another subnet replaces the previous one" 'run --no-tailscale; exactly "10.1.0.0/16 5353
10.1.0.0/16 9797
fd00:1::/64 9797"'
        echo '<zone><service name="ssh"/></zone>' >$zones/strict.xml; cp $zones/strict.xml $now/; echo strict >"$REMOTEANYTHING_ETC/zone"
        mv "$work/away" "$REMOTEANYTHING_ETC/home0"
        check "in another zone the rules follow the network" 'run --no-tailscale; exactly "" && exactly "$home" strict'
        : >"$work/config/remoteanything/home-networks"
        check "a forgotten network is closed" 'run --no-tailscale; exactly "" strict'

        fresh; rm "$REMOTEANYTHING_ETC/home0"
        check "a network never seen stays closed, and it says so" 'run --home Home --no-tailscale; exactly "" && grep -q "is not connected" "$work/out"'
        fresh; cp "$REMOTEANYTHING_ETC/home0" "$REMOTEANYTHING_ETC/home1"
        run --home Home --home Second --no-tailscale; echo "22222222-bbbb" >"$work/config/remoteanything/home-networks"
        check "two connections to one subnet share the rules" 'run --no-tailscale; exactly "$home"'
        : >"$work/config/remoteanything/home-networks"
        check "until both are gone" 'run --no-tailscale; exactly ""'
        fresh; echo gone >"$REMOTEANYTHING_ETC/zone"
        check "a zone that does not exist is explained" 'run --home Home --no-tailscale; grep -q "no saved zone \"gone\"" "$work/out" && [ "$(state home0)" = unknown ]'
    fi
    if [ "$part" = rules ]; then
        fresh; mine $now 192.168.1.0/24
        check "a rule of the person that is not saved is used" 'run --home Home --no-tailscale; exactly "$home" && [ "$(state home0)" = opened ]'
        run --no-tailscale
        check "and stays until the next start, but is not saved" 'run --remove; [ "$(rules $now/public.xml)" = "192.168.1.0/24 9797" ] && [ -z "$(rules $zones/public.xml)" ] && grep -q "9797/tcp .* stays open" "$work/out" && ! grep "Closed port 9797/tcp for 192" "$work/out"'
        fresh; echo 10.0.0.0/8 >"$REMOTEANYTHING_ETC/home0"
        check "it shows first whom it lets in and where" 'run --print --home Home --no-tailscale; sed "/^As root/,\$d" "$work/out" | grep -qx "    from 10.0.0.0/8 to TCP port 9797 and UDP port 5353 (search)"'
        run --home Home --no-tailscale
        check "and what it closes" 'run --print --port 9001 --no-tailscale; sed "/^As root/,\$d" "$work/out" | grep -qx "\* close port 9797/tcp for 10.0.0.0/8 (public)"'
        fresh; echo 203.0.113.0/24 >"$REMOTEANYTHING_ETC/home0"; sed -i s/fd00:1/2001:db8:1/ "$work/bin/nmcli"
        check "a network with public addresses only is explained" 'run --home Home --no-tailscale; exactly "" && grep -q "no private subnet" "$work/out"'
        sed -i s/2001:db8:1/fd00:1/ "$work/bin/nmcli"

        fresh; run --home Home --no-tailscale; touch "$REMOTEANYTHING_ETC/no-firewalld"
        check "removing says what stays in a firewalld that is off" '! run --remove >/dev/null; [ "$(grep -c "^  sudo firewall-offline-cmd --zone=public --remove-rich-rule=" "$work/out")" = 3 ] && ! grep -q "^Done\|^Nothing" "$work/out"'
        echo ENABLED=yes >"$REMOTEANYTHING_ETC/ufw/ufw.conf"
        printf '#!/bin/sh\n' | stub ufw
        check "also with ufw instead of it" '! run --remove >/dev/null; [ "$(grep -c "^  sudo firewall-offline-cmd" "$work/out")" = 3 ]'
        rm "$REMOTEANYTHING_ETC/ufw/ufw.conf"; cp "$work/out" "$work/listed"
        check "--print works with something else to do" 'REMOTEANYTHING_UINPUT="$work/missing" run --print --no-tailscale; grep -q uinput "$work/out" && grep -q "^Note: rules" "$work/out" && ! grep "parameter" "$work/out"'
        mv "$work/listed" "$work/out"; rm "$REMOTEANYTHING_ETC/no-firewalld"
        sed -n "s|^  sudo firewall-offline-cmd|unshare -r firewall-offline-cmd --system-config $REMOTEANYTHING_ETC/firewalld|p; s/^  sudo rm/rm/p" "$work/out" >"$work/by-hand"
        check "those commands remove it" 'sh -eu "$work/by-hand" >/dev/null && [ -z "$(rules $zones/public.xml)" ] && [ ! -e "$ledger" ]'
        for where in both saved; do
            fresh; mine $zones 192.168.1.0/24; [ $where = saved ] || mine $now 192.168.1.0/24
            check "an equal rule of the person is used ($where)" 'run --home Home --no-tailscale; exactly "$home" && [ "$(state home0)" = opened ]'
            check "and stays when the port changes" 'run --port 9001 --no-tailscale; has $zones/public.xml 9797'
            check "and after removing" 'run --remove; [ "$(rules $zones/public.xml)" = "192.168.1.0/24 9797" ]'
        done
        fresh; sed -i 's/9512/9797/' $zones/public.xml $now/public.xml
        check "an open port of the person stays too" 'run --home Home --no-tailscale; run --remove; [ "$(grep -c 9797 $zones/public.xml)" = 1 ]'
        fresh; run --home Home --no-tailscale
        { printf 'ours\nours 11111111-aaaa pub\n* $(id) ;id x y\n'; cat "$ledger"; } >"$work/damaged"; cp "$work/damaged" "$ledger"
        check "damaged lines do no harm" 'run --no-tailscale; exactly "$home" && [ "$(wc -l <"$ledger")" = 4 ]'
    fi
    export REMOTEANYTHING_ETC="$work/etc"
    rm -f "$work/config/remoteanything/home-networks"
else
    echo "skip  the rules themselves, firewall-offline-cmd or unshare is missing"
fi

[ "$part" = start ] || exit $failed
mkdir -p "$work/etc/udev/rules.d" "$work/etc/modules-load.d"
: >"$work/etc/udev/rules.d/60-remoteanything.rules"
check "removing takes back the input permission" 'setup --remove >/dev/null; [ ! -e "$work/etc/udev/rules.d/60-remoteanything.rules" ]'
check "once" 'setup --remove | grep -q "^Nothing to do"'
touch "$work/etc/no-firewalld"
check "without a firewall no administrator is needed for the home network" 'setup --home Home | grep -q "^Nothing to do"'
setup --home Home >/dev/null
check "the home network is noted once" '[ "$(cat "$work/config/remoteanything/home-networks")" = "11111111-aaaa Home" ]'

echo "ENABLED=yes" >"$work/etc/ufw/ufw.conf"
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
rule="ufw allow from 192.168.1.0/24 to any port"
check "the check knows nothing before the setup" '[ "$(state home0)" = unknown ]'
setup --no-tailscale >/dev/null
check "ufw is opened for the home network only" '[ "$(cat "$rules")" = "$rule 9797 proto tcp comment '"'RemoteAnything'"'
ufw allow from fd00:1::/64 to any port 9797 proto tcp comment '"'RemoteAnything'"'" ]'
check "and that is noted" '[ "$(state home0)" = opened ]'
setup --no-tailscale >/dev/null
check "but not opened twice" '[ "$(wc -l <"$rules")" = 2 ]'
: >"$rules"; setup --no-tailscale >/dev/null
check "a rule that somebody deleted comes back" 'grep -q "$rule 9797" "$rules"'
setup --port 9001 --no-tailscale >/dev/null
check "a new port replaces the previous one" 'grep -q "$rule 9001" "$rules" && ! grep -q 9797 "$rules"'
sed -i "s/comment .*/comment 'mine'/" "$rules"
check "a rule the person took over stays" 'setup --remove >"$work/out" && ! grep Closed "$work/out" && [ "$(grep -c mine "$rules")" = 2 ] && [ ! -e "$work/etc/remoteanything.firewall" ]'
echo "$rule 9797 proto tcp" >"$rules"
setup --no-tailscale >/dev/null; setup --remove >/dev/null
check "and so does an equal one that was there before" '[ "$(cat "$rules")" = "$rule 9797 proto tcp" ]'
if [ $tailscale = yes ]; then
    check "--no-tailscale is remembered" '[ "$(state tailscale0)" = refused ] && setup >/dev/null && ! grep tailscale0 "$rules"'
    setup --tailscale >/dev/null
    check "Tailscale is let in on its interface" '[ "$(grep -c "^ufw allow in on tailscale0 from .* to any port 9797 proto tcp" "$rules")" = 2 ]'
    check "and that is remembered too" 'setup >/dev/null; [ "$(state tailscale0)" = opened ]'
fi
: >"$rules"; rm -f "$work/etc/remoteanything.firewall"
mkdir -p "$work/etc/default"; echo IPV6=no >"$work/etc/default/ufw"
setup --no-tailscale >/dev/null
check "ufw without IPv6 gets no such rule" '[ "$(cut -d " " -f 1-10 "$rules")" = "$rule 9797 proto tcp" ] && [ "$(state home0)" = opened ]'

# The firewall is off, or another one is used by now.
mkdir -p "$work/prefix/bin"; cp "$script" "$work/prefix/bin/remoteanything-setup"; cp "$script" "$work/prefix/bin/ractl"
uninstall() { sh "$here/uninstall.sh" --prefix "$work/prefix" </dev/null >"$work/out" 2>&1; }
echo ENABLED=no >"$work/etc/ufw/ufw.conf"
check "uninstalling does not claim to be done while ufw is off" '! uninstall && ! grep "^Removed" "$work/out" && [ -e "$work/prefix/bin/remoteanything-setup" ]'
check "it says what is left" 'grep -qx "  sudo ufw delete allow from 192.168.1.0/24 to any port 9797 proto tcp" "$work/out"'
sed -n 's/^  sudo //p' "$work/out" >"$work/by-hand"
check "those commands remove it" 'sh -eu "$work/by-hand" && [ ! -s "$rules" ] && [ ! -e "$work/etc/remoteanything.firewall" ]'
check "and then it is removed" 'uninstall && grep -q "^Removed" "$work/out" && [ -z "$(ls "$work/prefix/bin")" ]'
exit $failed
