#!/usr/bin/env bash
# Makes the profile of virtax's guest kernel on an x86-64 Linux with Docker and pahole.
#
#   profile/make.sh DIRECTORY     writes DIRECTORY/out/<id>.ugp
#
# Symbols: from the kernel image virtax publishes, checked against the hash virtax pins
# (guest/linux/sums). Layouts: from the same kernel source and configuration, compiled by
# the compiler of virtax's own kernel builder, as BTF. Nothing comes from inside a machine.
set -euo pipefail

virtax=c189415981f80989940ab465824fb8fbcee7ba24
release=0.1.23
version=6.18.66
source_sha256=ec20b4abccab56c0656ae93aa869d650b3436edb6a88cf557b66fb44911811a9

here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${1:?usage: profile/make.sh DIRECTORY}"
work=$(cd "$1" && pwd)
mkdir -p "$work/out"
say() { printf '\n== %s (%ss)\n' "$*" "$SECONDS"; }

say "virtax at $virtax"
if [ ! -d "$work/virtax" ]; then
    git clone --quiet --filter=blob:none --no-checkout https://github.com/boxd-sh/virtax "$work/virtax"
fi
git -C "$work/virtax" checkout --quiet "$virtax" -- guest/linux
pinned=$(awk '$1 == "x86-64" { print $2 }' "$work/virtax/guest/linux/sums")

say "the published guest kernel"
curl -fsSL --retry 3 -o "$work/guest.tar.gz" \
    "https://storage.googleapis.com/virtax-releases/releases/$release/virtax-guest-x86_64.tar.gz"
tar -xzf "$work/guest.tar.gz" -C "$work" ./bzImage
echo "$pinned  $work/bzImage" | sha256sum --check

say "linux $version"
curl -fsSL --retry 3 -o "$work/linux.tar.xz" "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-$version.tar.xz"
echo "$source_sha256  $work/linux.tar.xz" | sha256sum --check
[ -f "$work/linux-$version/Makefile" ] || tar -xJf "$work/linux.tar.xz" -C "$work"

say "virtax's kernel builder"
docker build --quiet --tag underglass-kernel-builder - <"$work/virtax/guest/linux/builder/Dockerfile" >/dev/null

say "the layouts"
config=$work/virtax/guest/linux/configs/$version/x86-64.config
cp "$config" "$work/linux-$version/.config"
docker run --rm --user "$(id -u):$(id -g)" --env HOME=/tmp \
    --volume "$work:$work" --volume "$here:$here:ro" --workdir "$work/linux-$version" \
    underglass-kernel-builder bash "$here/types.sh" "$config"

say "BTF"
pahole --version
pahole --btf_encode_detached="$work/out/types.btf" "$work/linux-$version/kernel/underglass_types.o"
ls -l "$work/out/types.btf"

say "the profile"
cp "$config" "$work/out/config"
(cd "$here/.." && cargo build --quiet --release -p ug-cli)
underglass=${CARGO_TARGET_DIR:-$here/../target}/release/underglass
"$underglass" profile make --image "$work/bzImage" --types "$work/out/types.btf" \
    --config "$config" --out "$work/out/x86_64-$version.ugp"
ls -l "$work/out"
sha256sum "$work/out/x86_64-$version.ugp"
