#!/bin/sh
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml")-2
output=${1:-"$root/dist/yansi_${version}_amd64.deb"}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT HUP INT TERM
install -d "$stage/DEBIAN" "$stage/usr/bin" "$stage/usr/lib/yansi" \
    "$stage/usr/share/applications" "$stage/usr/share/metainfo" "$stage/usr/share/polkit-1/actions" \
    "$stage/usr/share/icons/hicolor/scalable/apps" "$stage/usr/share/doc/yansi"
for entry in yansi yansi-receiver yansi-doctor yansi-player; do
    source="$root/dist/$entry-linux-x86_64"
    # ELF magic, 64-bit little-endian, and x86-64 machine identifier.
    header=$(od -An -tx1 -N20 "$source" | tr -d ' \n')
    case "$header" in 7f454c460201*3e00) ;; *) echo "Geçersiz amd64 ELF: $source" >&2; exit 1;; esac
    case "$entry" in
        yansi|yansi-receiver) destination="$stage/usr/lib/yansi/$entry" ;;
        *) destination="$stage/usr/bin/$entry" ;;
    esac
    install -m 0755 "$source" "$destination"
done
ln -s ../lib/yansi/yansi "$stage/usr/bin/yansi"
install -m 0644 "$root/packaging/assets/org.yansi.Cast.desktop" "$stage/usr/share/applications/"
install -m 0644 "$root/packaging/assets/org.yansi.Cast.metainfo.xml" "$stage/usr/share/metainfo/"
install -m 0644 "$root/packaging/assets/org.yansi.Cast.policy" "$stage/usr/share/polkit-1/actions/"
install -m 0644 "$root/packaging/assets/yansi.svg" "$stage/usr/share/icons/hicolor/scalable/apps/org.yansi.Cast.svg"
install -m 0644 "$root/packaging/copyright" "$stage/usr/share/doc/yansi/copyright"
install -m 0644 "$root/LICENSE" "$stage/usr/share/doc/yansi/LICENSE"
install -m 0644 "$root/packaging/runtime-notices/"*.gz "$stage/usr/share/doc/yansi/"
for doc in packaging/README.md docs/ARAYUZ.md docs/TASARIM.md docs/TESHIS.md docs/ALICI.md docs/MEDYA.md packaging/third-party-notices.txt; do
    gzip -n -c "$root/$doc" > "$stage/usr/share/doc/yansi/$(basename "$doc").gz"
done
size=$(du -sk "$stage/usr" | cut -f1)
sed -e "s/@VERSION@/$version/g" -e "s/@SIZE@/$size/g" "$root/packaging/control.in" > "$stage/DEBIAN/control"
(cd "$stage" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
chmod 0755 "$stage" "$stage/DEBIAN"
dpkg-deb --root-owner-group --build "$stage" "$output"
