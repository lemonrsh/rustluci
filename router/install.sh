#!/bin/sh
# Run this ON the OpenWrt router.
mkdir -p /www/cgi-bin
[ -s /etc/routerview.token ] || head -c 12 /dev/urandom | hexdump -e '12/1 "%02x"' > /etc/routerview.token
chmod 600 /etc/routerview.token

cat > /www/cgi-bin/routerview <<'CGI'
#!/bin/sh
if [ "$QUERY_STRING" != "token=$(cat /etc/routerview.token)" ]; then
  printf 'Status: 403 Forbidden\r\n\r\n'; exit
fi
. /lib/functions/network.sh
network_flush_cache
network_find_wan IF
network_get_device WAN "$IF"
num() { cat "/sys/class/net/$WAN/statistics/$1" 2>/dev/null || echo 0; }
ONLINE=false
{ ping -c1 -W1 1.1.1.1 || ping -c1 -W1 8.8.8.8; } >/dev/null 2>&1 && ONLINE=true
read UP _ </proc/uptime
WIFI=$(for i in $(iwinfo 2>/dev/null | awk '/ESSID/{print $1}'); do iwinfo "$i" assoclist; done |
  grep -oE '^([0-9A-F]{2}:){5}[0-9A-F]{2}' | tr 'A-F\n' 'a-f ')

printf 'Content-Type: application/json\r\n\r\n'
printf '{"up":%s,"rx":%s,"tx":%s,"online":%s,"devices":[' "$UP" "$(num rx_bytes)" "$(num tx_bytes)" "$ONLINE"
touch /tmp/dhcp.leases
ip -4 neigh show | awk -v wan="$WAN" -v wifi="$WIFI" '
  FILENAME != "-" { n=$4; gsub(/[^A-Za-z0-9._-]/, "", n); name[tolower($2)]=n; next }
  $3 != wan && $4 == "lladdr" && $NF != "FAILED" {
    m=tolower($5); if (seen[m]++) next
    printf "%s{\"name\":\"%s\",\"ip\":\"%s\",\"mac\":\"%s\",\"wifi\":%s}", sep, name[m], $1, m, index(wifi, m) ? "true" : "false"
    sep=","
  }' /tmp/dhcp.leases -
printf ']}'
CGI
chmod +x /www/cgi-bin/routerview
echo "Done. Your token: $(cat /etc/routerview.token)"
