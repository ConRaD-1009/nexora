#!/usr/bin/env bash
set -euo pipefail
umask 022

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"
packaging="$root/packaging/debian"

# Build against the Debian runtime used for this package.
if [[ "$(dpkg-vendor --query Vendor)" != Debian || "$(dpkg --print-architecture)" != amd64 ]] ||
   ! grep -qx 'VERSION_ID="13"' /etc/os-release; then
    echo "Build the amd64 package on Debian 13." >&2
    exit 1
fi

export CARGO_HOME="$root/build/cargo"
export RUSTUP_HOME="$root/build/rustup"
export CARGO_TARGET_DIR="$root/build/target"
export PATH="$CARGO_HOME/bin:$PATH"
node scripts/web.mjs
cargo build --locked --release

package=nexora-workbench
revision="${NEXORA_DEB_REVISION:-1}"
[[ "$revision" =~ ^[1-9][0-9]*$ ]]
version="$(sed -nE 's/^version = "([^"]+)"$/\1/p' Cargo.toml | head -n 1)-$revision"
dpkg --validate-version "$version"
output="$root/build/packages"
mkdir -p "$output"
work="$(mktemp -d "$output/.deb-build.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
stage="$work/root"
mkdir -p "$stage/DEBIAN" "$work/debian"

install -D -m 0755 "$CARGO_TARGET_DIR/release/nexora" "$stage/usr/lib/$package/nexora"
strip --strip-unneeded "$stage/usr/lib/$package/nexora"
install -D -m 0644 "$packaging/$package.service" "$stage/usr/lib/systemd/system/$package.service"
for unit in nexora-upgrade.service nexora-upgrade.path; do
    install -D -m 0644 "$packaging/$unit" "$stage/usr/lib/systemd/system/$unit"
done
install -D -m 0644 "$packaging/install-update.py" "$stage/usr/lib/$package/install-update.py"
install -D -m 0644 "$packaging/$package.sysusers" "$stage/usr/lib/sysusers.d/$package.conf"
install -D -m 0600 "$packaging/nexora.env" "$stage/etc/$package/nexora.env"
chmod 0750 "$stage/etc/$package"
install -d -m 0755 "$stage/usr/share/$package/web"
cp -R -- "$root/build/web/dist/." "$stage/usr/share/$package/web/"
find "$stage/usr/share/$package/web" -type d -exec chmod 0755 {} +
find "$stage/usr/share/$package/web" -type f -exec chmod 0644 {} +

for script in postinst prerm postrm; do
    install -m 0755 "$packaging/$script" "$stage/DEBIAN/$script"
done
printf '%s\n' "/etc/$package/nexora.env" > "$stage/DEBIAN/conffiles"

install -m 0644 "$packaging/control" "$work/debian/control"
deps="$(cd "$work" && dpkg-shlibdeps -O -e"$stage/usr/lib/$package/nexora")"
deps="${deps#shlibs:Depends=}"
[[ -n "$deps" ]]
size="$(du -sk "$stage" | cut -f1)"
{
    printf 'Version: %s\nInstalled-Size: %s\n' "$version" "$size"
    sed -n '/^Package:/,$p' "$packaging/control" |
        sed -e 's/^Architecture: any$/Architecture: amd64/' -e "s/\${shlibs:Depends}/$deps/"
    printf 'Section: web\nPriority: optional\n'
    sed -n '/^Maintainer:/p' "$packaging/control"
} > "$stage/DEBIAN/control"

docdir="$stage/usr/share/doc/$package"
install -D -m 0644 "$packaging/copyright" "$docdir/copyright"
install -m 0644 LICENSE "$docdir/LICENSE"
install -m 0644 README.md "$docdir/"
install -d -m 0755 "$docdir/docs"
install -m 0644 docs/*.md "$docdir/docs/"
epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
export SOURCE_DATE_EPOCH="$epoch"
{
    printf '%s (%s) unstable; urgency=medium\n\n' "$package" "$version"
    printf '  * Build the Nexora Workbench service and bundled console.\n\n'
    printf ' -- Nexora Contributors <conrad@ziteng.vip>  %s\n' "$(date -Ru -d "@$epoch")"
} | gzip -n -9 > "$docdir/changelog.Debian.gz"

(
    cd "$stage"
    find etc usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums
)
artifact="${package}_${version}_amd64.deb"
dpkg-deb --root-owner-group --build "$stage" "$work/$artifact"
mv -- "$work/$artifact" "$output/$artifact"
(cd "$output" && sha256sum "$artifact" > "$artifact.sha256")
if [[ -n "${NEXORA_SIGNING_KEY:-}" ]]; then
    gpg --batch --yes --local-user "$NEXORA_SIGNING_KEY" --armor --detach-sign \
        --output "$output/$artifact.asc" "$output/$artifact"
    printf '%s\n' "$output/$artifact.asc"
fi
printf '%s\n' "$output/$artifact" "$output/$artifact.sha256"
