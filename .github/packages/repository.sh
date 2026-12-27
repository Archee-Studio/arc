set -eu
here=$(cd "$(dirname "$0")" && pwd)
site=$(realpath -m "$1")
base=${BASE:-https://packages.archee.studio}
signer=$(gpg --show-keys --with-colons "$here/key.asc" | awk -F: '/^fpr/ { print $10; exit }')

mkdir -p "$site/apt/dists/stable" "$site/rpm"
gh release list --repo Archee-Studio/arc --exclude-drafts --exclude-pre-releases --limit 10 --json tagName --jq '.[].tagName' |
  while read -r tag; do
    folder="pool/arc/${tag#v}"
    gh release download "$tag" --repo Archee-Studio/arc --pattern '*.deb' --dir "$site/apt/$folder"
    gh release download "$tag" --repo Archee-Studio/arc --pattern '*.rpm' --dir "$site/rpm/$folder"
  done

cd "$site/apt"
apt-ftparchive packages pool > "$site/Packages"
for arch in amd64 arm64; do
  mkdir -p "dists/stable/main/binary-$arch"
  awk -v RS= -v ORS='\n\n' "/(^|\\n)Architecture: $arch(\\n|\$)/" "$site/Packages" > "dists/stable/main/binary-$arch/Packages"
  test -s "dists/stable/main/binary-$arch/Packages"
  gzip -9nk "dists/stable/main/binary-$arch/Packages"
done
rm "$site/Packages"
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=Archee \
  -o APT::FTPArchive::Release::Label=Archee \
  -o APT::FTPArchive::Release::Suite=stable \
  -o APT::FTPArchive::Release::Codename=stable \
  -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
  -o APT::FTPArchive::Release::Components=main \
  release dists/stable > "$site/Release"
mv "$site/Release" dists/stable/Release
gpg --batch --yes --local-user "$signer" --digest-algo SHA512 --clearsign --output dists/stable/InRelease dists/stable/Release
gpg --batch --yes --local-user "$signer" --digest-algo SHA512 --armor --detach-sign --output dists/stable/Release.gpg dists/stable/Release
{
  printf 'Types: deb\nURIs: %s/apt\nSuites: stable\nComponents: main\nSigned-By:\n' "$base"
  sed 's/^$/./; s/^/ /' "$here/key.asc"
} > archee.sources

cd "$site/rpm"
createrepo_c --quiet .
gpg --batch --yes --local-user "$signer" --digest-algo SHA512 --armor --detach-sign --output repodata/repomd.xml.asc repodata/repomd.xml
printf '[archee]\nname=Archee\nbaseurl=%s/rpm\nenabled=1\ngpgcheck=0\nrepo_gpgcheck=1\ngpgkey=%s/key.asc\n' "$base" "$base" > archee.repo

cp "$here/key.asc" "$site/key.asc"
