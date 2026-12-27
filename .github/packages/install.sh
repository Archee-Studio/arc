set -eu
version=$(cat /arc/VERSION)
case "$(uname -m)" in
  aarch64 | arm64) target=linux-arm64 ;;
  *) target=linux-x86_64 ;;
esac
file="/arc/dist/arc-$version-$target"
home=https://packages.archee.studio
if command -v apt-get >/dev/null; then
  apt-get update -qq
  if [ "${FROM:-file}" = packages ]; then
    apt-get install -y -qq curl ca-certificates
    curl -fsSL "$home/apt/archee.sources" > /etc/apt/sources.list.d/archee.sources
    apt-get update -qq
    apt-get install -y -qq archee-arc
  else
    apt-get install -y -qq "$file.deb"
  fi
elif [ "${FROM:-file}" = packages ]; then
  curl -fsSL "$home/rpm/archee.repo" > /etc/yum.repos.d/archee.repo
  dnf install -y -q archee-arc
else
  dnf install -y -q "$file.rpm"
fi
cd /tmp
test "$(arc --version)" = "arc $version"
arc init drive reducer
arc verify reducer | grep "536 checks pass"
sed -i "s/in power = 3 kW assumed .*/in power = 11 kW given \"what the person asked for\"/" reducer/calc/plan.arcl
if arc verify reducer --only fail > told; then exit 1; fi
grep "the tooth faces pit; use harder steel, a larger centre distance or wider wheels" told
sed -i "s/in module = 3 mm assumed .*/in module = 4 mm assumed \"3 mm pits at 11 kW\"/" reducer/calc/plan.arcl
sed -i 's/"sizes": \[\]/"sizes": [{ "name": "centre", "target_mm": 126.0, "tol_mm": 0.1, "part": "plan" }]/' reducer/contract.json
if arc verify reducer --only fail > told; then exit 1; fi
grep "contract size .drive.sums.centre. drifted: expected 126.000 mm (±0.100 mm), got 168.000 mm" told
sed -i "s/126\.0/168.0/" reducer/contract.json
arc verify reducer | grep ^pass
arc render reducer/drive.arcl --to dxf,pdf,png,step -o out/drive
for kind in dxf pdf png step; do test -s "out/drive.$kind"; done
