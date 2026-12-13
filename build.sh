#!/bin/sh
set -eu
output_dir="$(realpath -m "${1:-dist}")"
cd "$(dirname "$0")"
cargo build --locked --release
target_dir="${CARGO_TARGET_DIR:-target}/release"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
install -Dm644 debian/control "$stage/DEBIAN/control"
for script in postinst prerm postrm; do
    install -Dm755 "debian/$script" "$stage/DEBIAN/$script"
done
install -Dm755 "$target_dir/acer-fan-control" "$stage/usr/bin/acer-fan-control"
install -Dm755 src/acer-fan-setup "$stage/usr/bin/acer-fan-setup"
for executable in authorize fan-service; do
    install -Dm755 "$target_dir/$executable" "$stage/usr/libexec/acer-fan-control/$executable"
done
for unit in acer-fan-control.service acer-fan-control.socket; do
    install -Dm644 "data/$unit" "$stage/usr/lib/systemd/system/$unit"
done
install -Dm644 data/io.github.vitorvscr.AcerFanControl.desktop "$stage/usr/share/applications/io.github.vitorvscr.AcerFanControl.desktop"
for icon in data/icons/*/apps/io.github.vitorvscr.AcerFanControl.png; do
    install -Dm644 "$icon" "$stage/usr/share/icons/hicolor/${icon#data/icons/}"
done
install -Dm644 data/io.github.vitorvscr.AcerFanControl.policy "$stage/usr/share/polkit-1/actions/io.github.vitorvscr.AcerFanControl.policy"
install -Dm644 LICENSE "$stage/usr/share/doc/acer-fan-control/copyright"
mkdir -p "$output_dir"
dpkg-deb --root-owner-group --build "$stage" "$output_dir"
