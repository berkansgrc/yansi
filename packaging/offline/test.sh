#!/usr/bin/env bash
# Smoke test all branches of the identical offline installer without network devices.
set -euo pipefail
cd "$(dirname "$0")/../.."
file=${1:-dist/Yansi-0.4.0-1-Pardus-Debian-amd64.run}
test_image() (
    set -e
    c=$(docker run --network none -d --platform linux/amd64 "$3" sleep infinity)
    trap 'docker rm -f "$c" >/dev/null' EXIT
    docker cp "$file" "$c:/tmp/setup.run"
    docker exec -i -e TARGET="$1:$2" -e EXPECTED="${file##*/}" "$c" bash -es <<'INNER'
source /etc/os-release
[[ "$TARGET" == "$ID:${VERSION_ID%%.*}" ]]
# Slim images skip /usr/share/doc, which would hide missing files from dpkg -V.
rm -f /etc/dpkg/dpkg.cfg.d/docker
find /etc/apt -type f \( -name '*.list' -o -name '*.sources' \) -exec sha256sum {} + >/tmp/sources.sha
head -c 30000 /tmp/setup.run >/tmp/truncated.run
if bash /tmp/truncated.run --verify; then exit 1; fi
/tmp/setup.run --check
/tmp/setup.run >/tmp/install.log 2>&1 || { tail -30 /tmp/install.log; exit 1; }
/tmp/setup.run --install >/tmp/repeat.log 2>&1 || { tail -30 /tmp/repeat.log; exit 1; }
sha256sum -c /tmp/sources.sha
test -z "$(find /var/tmp -maxdepth 1 -name 'yansi.*')"
test -z "$(dpkg -V yansi)"
apt-get check -qq
yansi --help
version=$(dpkg-query -W -f='${Version}' yansi)
[[ "$EXPECTED" == "Yansi-$version-Pardus-Debian-amd64.run" ]]
test "$(yansi-doctor --version)" = "yansi-doctor ${version%-*}"
test -s /etc/ssl/certs/ca-certificates.crt
/usr/bin/curl --version | head -1
yansi-doctor --json >/tmp/doctor.json || test $? = 3
grep -A4 '"id": "packages"' /tmp/doctor.json | grep -q '"status": "pass"'
test -z "$(grep 'package:' /tmp/doctor.json)"
grep -A4 '"id": "distribution"' /tmp/doctor.json | grep -q '"status": "pass"'
echo "$TARGET · Yansı $version"
for plugin in rtpjitterbuffer rtpmp2tdepay tsdemux h264parse avdec_h264 avdec_aac autoaudiosink appsink appsrc dvdlpcmdec aacparse decodebin volume audioconvert audioresample videoconvert; do
    gst-inspect-1.0 "$plugin" >/dev/null
done
INNER
)
jobs=()
while read -r distro major image; do
    test_image "$distro" "$major" "$image" &
    jobs+=("$!")
done < packaging/offline/targets.tsv
rc=0
for job in "${jobs[@]}"; do wait "$job" || rc=1; done
exit "$rc"
