#!/usr/bin/env bash
set -euo pipefail
umask 022

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"
packaging="$root/packaging/debian"

# 使用安装包目标环境的 Debian 运行库和架构构建。
if [[ "$(dpkg-vendor --query Vendor)" != Debian || "$(dpkg --print-architecture)" != amd64 ]] ||
   ! grep -qx 'VERSION_ID="13"' /etc/os-release; then
    echo "Build the amd64 package on Debian 13." >&2
    exit 1
fi

export CARGO_HOME="$root/build/cargo"
export RUSTUP_HOME="$root/build/rustup"
export CARGO_TARGET_DIR="$root/build/target"
export PATH="$CARGO_HOME/bin:$PATH"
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

signer="${NEXORA_SIGNING_KEY:-}"
secondary_signer="${NEXORA_SECONDARY_SIGNING_KEY:-}"
public_key="${NEXORA_RELEASE_PUBLIC_KEY:-$packaging/keys/nexora-release.asc}"
if [[ -z "${NEXORA_RELEASE_PUBLIC_KEY:-}" && ! -e "$public_key" && ! -L "$public_key" ]]; then
    public_key="$root/key/nexora-release.asc"
fi
if [[ -n "$secondary_signer" && -z "$signer" ]]; then
    echo "指定第二个签名密钥前，须先设置 NEXORA_SIGNING_KEY。" >&2
    exit 1
fi
if [[ -n "$signer" || -n "${NEXORA_RELEASE_PUBLIC_KEY:-}" || -e "$public_key" || -L "$public_key" ]]; then
    if [[ ! -s "$public_key" ]] || ! grep -Fq -- '-----BEGIN PGP PUBLIC KEY BLOCK-----' "$public_key"; then
        echo "签名发布或显式配置公钥时，需要 OpenPGP ASCII 公钥文件：$public_key" >&2
        exit 1
    fi

    # 独立钥匙环只导出公开证书，避免打包发布机的私钥或其他证书。
    keyhome="$work/public-gnupg"
    install -d -m 0700 "$keyhome"
    public_gpg=(gpg --no-options --homedir "$keyhome" --batch)
    "${public_gpg[@]}" --import "$public_key"
    secret_entries="$("${public_gpg[@]}" --with-colons --list-secret-keys)"
    if grep -q '^sec:' <<< "$secret_entries"; then
        echo "发布公钥文件不得包含私钥。" >&2
        exit 1
    fi
    "${public_gpg[@]}" --export > "$work/release-keys.gpg"
    test -s "$work/release-keys.gpg"
    install -D -m 0644 "$work/release-keys.gpg" "$stage/usr/share/$package/release-keys.gpg"
fi

node scripts/web.mjs
cargo build --locked --release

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
if [[ -n "$signer" ]]; then
    signing_args=(--local-user "$signer")
    if [[ -n "$secondary_signer" ]]; then
        signing_args+=(--local-user "$secondary_signer")
    fi
    gpg --batch --armor --detach-sign "${signing_args[@]}" \
        --output "$work/$artifact.asc" "$work/$artifact"
    if [[ "$(wc -c < "$work/$artifact.asc")" -gt 4096 ]]; then
        echo "生成的签名超过升级接口的 4 KiB 上限。" >&2
        exit 1
    fi
fi

mv -- "$work/$artifact" "$output/$artifact"
(cd "$output" && sha256sum "$artifact" > "$artifact.sha256")
if [[ -n "$signer" ]]; then
    mv -- "$work/$artifact.asc" "$output/$artifact.asc"
    printf '%s\n' "$output/$artifact.asc"
else
    # 同一版本重新构建为未签名包时，不保留指向旧文件的分离签名。
    rm -f -- "$output/$artifact.asc"
fi
printf '%s\n' "$output/$artifact" "$output/$artifact.sha256"
