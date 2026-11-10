#!/usr/bin/env bash
# Crash recorder (Puck, 2026-11-01). Samples every 2s, fsyncs each line so the
# last moments survive a hard lockup. Stop: systemctl --user stop puck-crashlog
#
# Lives in Nix since 2026-11-10, not in /home: this host's root is ephemeral, so a
# diagnostic that has to survive the crash it is diagnosing cannot live on `/`.
# Writes go to $CRASHLOG_DIR (default /srv/goodfellow/crashlog), never next to the
# script — a store path is read-only.
set -u
DIR="${CRASHLOG_DIR:-/srv/goodfellow/crashlog}"
mkdir -p "$DIR" || exit 1
STAMP=$(date +%Y%m%dT%H%M%S)
LOG="$DIR/samples-$STAMP.tsv"
KLOG="$DIR/kernel-$STAMP.log"

rd() { local v; v=$(cat "$1" 2>/dev/null) || { echo NA; return; }; echo "$v"; }
milli() { local v; v=$(rd "$1"); [ "$v" = NA ] && echo NA || echo $((v / 1000)); }
psi() { awk -v k="$2" '$1==k{split($2,a,"="); print a[2]}' "/proc/pressure/$1" 2>/dev/null; }

hw() { for h in /sys/class/hwmon/hwmon*; do [ "$(cat $h/name 2>/dev/null)" = "$1" ] && { echo "$h"; return; }; done; }
CPU=$(hw k10temp); GPU=$(hw amdgpu); WIFI=$(hw ath12k_hwmon)
NVME=$(for h in /sys/class/hwmon/hwmon*; do [ "$(cat $h/name 2>/dev/null)" = nvme ] && echo $h; done)
DIMM=$(for h in /sys/class/hwmon/hwmon*; do [ "$(cat $h/name 2>/dev/null)" = spd5118 ] && echo $h; done)

journalctl -k -f -o short-precise --no-pager >>"$KLOG" 2>&1 &
KPID=$!
trap 'kill $KPID 2>/dev/null' EXIT

printf 'time\tcpu_tctl\tcpu_ccd1\tgpu_c\tgpu_w\twifi_c\tnvme_c\tdimm_c\tmem_avail_mb\tzram_used_mb\tload1\tpsi_cpu10\tpsi_mem_some10\tpsi_mem_full10\tpsi_io_full10\tnix_builders\twlan0\tnix_rss_mb\n' >"$LOG"
while :; do
  nv=$(for h in $NVME; do milli $h/temp1_input; done | tr '\n' ',')
  dm=$(for h in $DIMM; do milli $h/temp1_input; done | tr '\n' ',')
  gw=$(rd $GPU/power1_input); [ "$gw" != NA ] && gw=$((gw / 1000000))
  avail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo)
  zram=$(awk 'NR>1{s+=$4} END{print int(s/1024)}' /proc/swaps)
  builders=$(ps -eo user= | grep -c '^nixbld')
  nixrss=$(ps -C nix,nix-daemon -o rss= 2>/dev/null | awk '{s+=$1} END{print int(s/1024)}')
  wl=$(rd /sys/class/net/wlan0/operstate)
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$(date +%H:%M:%S)" "$(milli $CPU/temp1_input)" "$(milli $CPU/temp3_input)" \
    "$(milli $GPU/temp1_input)" "$gw" "$(milli $WIFI/temp1_input)" "$nv" "$dm" \
    "$avail" "$zram" "$(cut -d' ' -f1 /proc/loadavg)" "$(psi cpu some | head -1)" \
    "$(psi memory some)" "$(psi memory full)" "$(psi io full)" "$builders" "$wl" "$nixrss" >>"$LOG"
  sync "$LOG" "$KLOG" 2>/dev/null
  sleep 2
done
