#!/bin/sh
set -eu

if [ "$#" -ne 3 ]; then
    echo "Uso: $0 ARQUIVO.deb CHAVE_GPG DIRETORIO_DO_REPOSITORIO" >&2
    exit 2
fi

package=$(realpath -e "$1")
signing_key=$2
repository=$(realpath -m "$3")
base_url=https://vitorvscr.github.io/acer-fan-control
if [ "$(dpkg-deb -f "$package" Package)" != acer-fan-control ] ||
   [ "$(dpkg-deb -f "$package" Architecture)" != amd64 ]; then
    echo "Esperado um pacote acer-fan-control para amd64." >&2
    exit 1
fi
version=$(dpkg-deb -f "$package" Version)
index=dists/stable/main/binary-amd64
mkdir -p "$repository/$index" "$repository/pool/main/a/acer-fan-control"
cd "$repository"
install -m644 "$package" "pool/main/a/acer-fan-control/acer-fan-control_${version}_amd64.deb"

dpkg-scanpackages --multiversion pool /dev/null > "$index/Packages"
gzip -n -c "$index/Packages" > "$index/Packages.gz"
(
    cd dists/stable
    printf '%s\n' 'Origin: Acer Fan Control' 'Label: Acer Fan Control' \
        'Suite: stable' 'Codename: stable' 'Architectures: amd64' 'Components: main'
    printf 'Date: %s\n' "$(LC_ALL=C date -u -R)"
    printf 'Valid-Until: %s\n' "$(LC_ALL=C date -u -R --date='+1 year')"
    printf 'Description: Acer Fan Control for Ubuntu amd64\n'
    for algorithm in SHA256 SHA512; do
        printf '%s:\n' "$algorithm"
        for path in main/binary-amd64/Packages main/binary-amd64/Packages.gz; do
            case "$algorithm" in
                SHA256) hash=$(sha256sum "$path") ;;
                SHA512) hash=$(sha512sum "$path") ;;
            esac
            printf ' %s %16s %s\n' "${hash%% *}" "$(wc -c < "$path")" "$path"
        done
    done
) > dists/stable/Release

gpg --batch --yes --local-user "$signing_key" --digest-algo SHA256 \
    --output dists/stable/InRelease --clearsign dists/stable/Release
gpg --batch --yes --local-user "$signing_key" --digest-algo SHA256 \
    --output dists/stable/Release.gpg --detach-sign dists/stable/Release
gpg --batch --yes --armor --output acer-fan-control-archive.asc --export "$signing_key"

cat > acer-fan-control.sources <<SOURCE
Types: deb
URIs: $base_url/
Suites: stable
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/acer-fan-control-archive.asc
SOURCE

: > .nojekyll
cat > index.html <<'HTML'
<!doctype html>
<html lang="pt-BR">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Acer Fan Control · APT</title>
<h1>Acer Fan Control · APT</h1>
<p>Repositório assinado para Ubuntu amd64. Consulte as <a href="https://github.com/vitorvscr/acer-fan-control#atualizações-via-apt">instruções de instalação</a>.</p>
<ul>
  <li><a href="acer-fan-control-archive.asc">Chave pública OpenPGP</a></li>
  <li><a href="acer-fan-control.sources">Arquivo de configuração do APT</a></li>
</ul>
</html>
HTML
