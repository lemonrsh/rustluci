#!/bin/sh
# OpenWrt RouterView agent installer. Run as root on the router.
set -eu
[ "$(id -u)" = 0 ] || { echo "Run as root: sh install.sh" >&2; exit 1; }
command -v ip >/dev/null 2>&1 || { echo "Missing ip command (install ip-full)." >&2; exit 1; }
mkdir -p /www/cgi-bin /etc
if [ ! -s /etc/routerview.token ]; then
  if command -v hexdump >/dev/null 2>&1; then
    head -c 24 /dev/urandom | hexdump -v -e '24/1 "%02x"' > /etc/routerview.token
  else
    echo "hexdump is required (busybox usually provides it)." >&2; exit 1
  fi
fi
chmod 600 /etc/routerview.token
cat > /www/cgi-bin/routerview <<'CGI'
#!/bin/sh
TOKEN=$(cat /etc/routerview.token 2>/dev/null)
case "${QUERY_STRING:-}" in
  "token=$TOKEN") ;;
  *) printf 'Status: 403 Forbidden\r\nContent-Type: application/json\r\n\r\n{"error":"forbidden"}'; exit 0 ;;
esac
export LC_ALL=C
json() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/\r//g; s/\n/ /g'; }
read_num() { v=$(cat "$1" 2>/dev/null || echo 0); case "$v" in ''|*[!0-9]*) echo 0;; *) echo "$v";; esac; }
. /lib/functions/network.sh 2>/dev/null || true
WAN_IF=""
network_flush_cache 2>/dev/null || true
network_find_wan WAN_IF 2>/dev/null || true
WAN_DEV=""
[ -n "$WAN_IF" ] && network_get_device WAN_DEV "$WAN_IF" 2>/dev/null || true
[ -n "$WAN_DEV" ] || WAN_DEV=$(ip route show default 2>/dev/null | awk 'NR==1 {for(i=1;i<=NF;i++) if($i=="dev"){print $(i+1);exit}}')
[ -n "$WAN_DEV" ] || WAN_DEV="wan"
RX=$(read_num "/sys/class/net/$WAN_DEV/statistics/rx_bytes")
TX=$(read_num "/sys/class/net/$WAN_DEV/statistics/tx_bytes")
UP=$(awk '{print $1}' /proc/uptime 2>/dev/null); [ -n "$UP" ] || UP=0
ONLINE=false
if ping -c1 -W1 1.1.1.1 >/dev/null 2>&1 || ping -c1 -W1 8.8.8.8 >/dev/null 2>&1; then ONLINE=true; fi
HOST=$(uci -q get system.@system[0].hostname 2>/dev/null || hostname)
MODEL=$(cat /tmp/sysinfo/model 2>/dev/null || echo OpenWrt)
OPENWRT=$(cat /etc/openwrt_release 2>/dev/null | sed -n "s/^DISTRIB_DESCRIPTION='\(.*\)'/\1/p")
KERNEL=$(uname -r)
LOAD=$(awk '{print $1" "$2" "$3}' /proc/loadavg 2>/dev/null)
MEM_TOTAL=$(awk '/MemTotal/ {print $2}' /proc/meminfo); MEM_FREE=$(awk '/MemAvailable/ {print $2}' /proc/meminfo)
[ -n "$MEM_FREE" ] || MEM_FREE=$(awk '/MemFree/ {print $2}' /proc/meminfo)
TEMP=""
for f in /sys/class/thermal/thermal_zone*/temp; do
  [ -r "$f" ] || continue
  t=$(cat "$f" 2>/dev/null || echo "")
  case "$t" in ''|*[!0-9]*) continue;; esac
  if [ "$t" -gt 1000 ]; then TEMP="$(awk -v n="$t" 'BEGIN{printf "%.1f°C",n/1000}')"; else TEMP="${t}°C"; fi
  break
done
WAN_IP=$(ip -4 addr show dev "$WAN_DEV" 2>/dev/null | awk '/inet /{sub(/\/.*/,"",$2);print $2;exit}')
LAN_IP=$(ip -4 addr show br-lan 2>/dev/null | awk '/inet /{sub(/\/.*/,"",$2);print $2;exit}')
printf 'Content-Type: application/json\r\nCache-Control: no-store\r\n\r\n'
printf '{"up":%s,"rx":%s,"tx":%s,"online":%s,' "$UP" "$RX" "$TX" "$ONLINE"
printf '"hostname":"%s","model":"%s","openwrt":"%s","kernel":"%s","load":"%s",' "$(json "$HOST")" "$(json "$MODEL")" "$(json "$OPENWRT")" "$(json "$KERNEL")" "$(json "$LOAD")"
printf '"mem_total":%s,"mem_free":%s,"temp":"%s","wan_ip":"%s","wan_device":"%s","lan_ip":"%s",' "${MEM_TOTAL:-0}" "${MEM_FREE:-0}" "$(json "$TEMP")" "$(json "$WAN_IP")" "$(json "$WAN_DEV")" "$(json "$LAN_IP")"
printf '"radios":['
first=1
for section in $(uci -q show wireless 2>/dev/null | sed -n "s/^wireless\.\([^.=]*\)=wifi-device$/\1/p"); do
  ssid=$(uci -q get wireless.@wifi-iface[0].ssid 2>/dev/null || true)
  channel=$(uci -q get "wireless.$section.channel" 2>/dev/null || true)
  enc=$(uci -q get wireless.@wifi-iface[0].encryption 2>/dev/null || true)
  [ "$first" = 1 ] || printf ','
  printf '{"name":"%s","ssid":"%s","channel":"%s","encryption":"%s"}' "$(json "$section")" "$(json "$ssid")" "$(json "$channel")" "$(json "$enc")"
  first=0
done
printf '],"devices":['
sep=""
[ -r /tmp/dhcp.leases ] || : > /tmp/dhcp.leases
CLIENTS_TMP="/tmp/routerview-neigh.$$"
ip -4 neigh show 2>/dev/null > "$CLIENTS_TMP" || : > "$CLIENTS_TMP"
while read -r ipaddr devstate rest; do
  mac=$(printf '%s\\n' "$rest" | sed -n 's/.*lladdr \\([0-9a-fA-F:]*\\).*/\\1/p')
  [ -n "$mac" ] || continue
  case "$devstate $rest" in *FAILED*|*INCOMPLETE*) continue;; esac
  name=$(awk -v m="$(printf '%s' "$mac" | tr 'A-F' 'a-f')" '$2==m {print $4;exit}' /tmp/dhcp.leases)
  [ -n "$name" ] || name="$mac"
  wifi=false
  for iface in $(iwinfo 2>/dev/null | awk '/ESSID/{print $1}'); do
    if iwinfo "$iface" assoclist 2>/dev/null | grep -qi "$mac"; then wifi=true; break; fi
  done
  printf '%s{"name":"%s","ip":"%s","mac":"%s","wifi":%s}' "$sep" "$(json "$name")" "$(json "$ipaddr")" "$(json "$mac")" "$wifi"
  sep=","
done < "$CLIENTS_TMP"
rm -f "$CLIENTS_TMP"
printf ']}'
CGI
chmod 755 /www/cgi-bin/routerview
echo "RouterView agent installed."
echo "Router address: $(ip -4 addr show br-lan 2>/dev/null | awk '/inet /{print $2;exit}')"
echo "API token: $(cat /etc/routerview.token)"
echo "Endpoint: http://ROUTER_IP/cgi-bin/routerview?token=TOKEN"
echo "Uninstall: rm -f /www/cgi-bin/routerview /etc/routerview.token"
