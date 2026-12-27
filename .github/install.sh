set -eu
version=$(cat /arc/VERSION)
case "$(uname -m)" in
  aarch64 | arm64) target=linux-arm64 ;;
  *) target=linux-x86_64 ;;
esac
package="/arc/dist/arc-$version-$target"
if command -v apt-get >/dev/null; then
  apt-get update -qq
  apt-get install -y -qq "$package.deb"
else
  dnf install -y -q "$package.rpm"
fi
cd /tmp
test "$(arc --version)" = "arc $version"
arc init plate demo
arc verify demo/plate.arcl | grep pass:
arc render demo/plate.arcl --to dxf,pdf,step -o demo/plate
test -s demo/plate.dxf
test -s demo/plate.pdf
test -s demo/plate.step
