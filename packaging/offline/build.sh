#!/usr/bin/env bash
# Run on the build computer, never on the board.
set -euo pipefail
cd "$(dirname "$0")/../.."
app=${1:-dist/yansi_0.3.5-1_amd64.deb}
ca=${CA_BUNDLE:-/etc/ssl/certs/ca-certificates.crt}
[[ -r "$ca" ]] || ca=/etc/ssl/cert.pem
[[ -r "$app" && -r "$ca" ]] || { echo "Yansı .deb veya CA dosyası eksik." >&2; exit 1; }
collect() (
    set -e
    c=$(docker run -d --platform linux/amd64 "$3" sleep infinity)
    trap 'docker rm -f "$c" >/dev/null' EXIT
    docker cp "$app" "$c:/tmp/yansi.deb"
    docker cp -L "$ca" "$c:/tmp/ca.pem"
    docker exec -i -e EXPECTED="$1:$2" "$c" bash -es <<'INNER'
set -o pipefail
source /etc/os-release
[[ "$ID:${VERSION_ID%%.*}" == "$EXPECTED" && $(dpkg --print-architecture) == amd64 ]]
if [[ "$ID" == debian ]]; then
    sed -i 's,http:,https:,g' /etc/apt/sources.list.d/debian.sources
else
    sed -i -e '/^deb-src/d' -e 's,http:,https:,g' /etc/apt/sources.list
fi
echo 'Acquire::https::CaInfo "/tmp/ca.pem";' >/etc/apt/apt.conf.d/99ca
apt-get update -qq -o APT::Update::Error-Mode=any
mkdir -p /repo/partial
targets=(/tmp/yansi.deb mate-polkit pciutils pulseaudio-utils gstreamer1.0-alsa gstreamer1.0-pulseaudio)
touch /tmp/empty
for status in /var/lib/dpkg/status /tmp/empty; do
    apt-get -o Dir::State::status="$status" -o Dir::Cache::archives=/repo -o Acquire::Retries=3 \
        install --download-only --no-install-recommends -y "${targets[@]}"
done
DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends apt-utils
cd /repo
cp /tmp/yansi.deb yansi.deb
for f in *%*.deb; do
    if [[ -f "$f" ]]; then mv "$f" "${f//%/_}"; fi
done
apt-ftparchive packages . >Packages
tar -cf /tmp/bundle.tar Packages *.deb
INNER
    docker cp "$c:/tmp/bundle.tar" "dist/$1-$2.tar"
)
jobs=()
while read -r distro major image; do
    collect "$distro" "$major" "$image" &
    jobs+=("$!")
done < packaging/offline/targets.tsv
rc=0
for job in "${jobs[@]}"; do wait "$job" || rc=1; done
if ((rc)); then exit 1; fi
python3 packaging/offline/assemble.py
