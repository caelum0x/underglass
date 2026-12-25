#!/usr/bin/env bash
# Puts a single-node virtax on this disposable Linux host, by the steps of docs.virtax.dev, and leaves its address and key in ~/vx.env.
set -euo pipefail
rel=https://storage.googleapis.com/virtax-releases
echo "kernel $(uname -r), $(nproc) processors, $(free -g | awk 'NR==2{print $2}') GB"; ls -l /dev/kvm
read -r card addr < <(ip -4 route get 1.1.1.1 | awk '{for(i=1;i<NF;i++){if($i=="dev")d=$(i+1);if($i=="src")s=$(i+1)}} END{print d,s}')
install -d -m 700 ~/.ssh; [ -f ~/.ssh/id_ed25519 ] || ssh-keygen -q -t ed25519 -N '' -f ~/.ssh/id_ed25519
cat ~/.ssh/id_ed25519.pub >> ~/.ssh/authorized_keys; chmod 600 ~/.ssh/authorized_keys; chmod go-w ~
sudo systemctl start ssh; ssh-keyscan -H "$addr" >> ~/.ssh/known_hosts 2>/dev/null
# hosted runners drop forwarded packets and check return paths strictly
sudo sysctl -qw net.ipv4.conf.all.rp_filter=2
sudo iptables -I FORWARD -s 10.64.0.0/10 -j ACCEPT; sudo iptables -I FORWARD -d 10.64.0.0/10 -m conntrack --ctstate RELATED,ESTABLISHED -j ACCEPT
# virtax holds back every write of a machine while its host has too little room free: a rented runner is full of tools nobody needs here
df -h / | tail -1; sudo rm -rf /usr/share/dotnet /usr/local/lib/android /opt/ghc /usr/local/.ghcup /opt/hostedtoolcache /usr/share/swift /usr/local/share/powershell /usr/share/miniconda /opt/microsoft /opt/google 2>/dev/null || true; df -h / | tail -1
mkdir -p ~/virtax && cd ~/virtax
curl -fsSLO "$rel/latest/virtax-install-linux-x86_64"; curl -fsSLO "$rel/latest/SHA256SUMS"; grep ' virtax-install-linux-x86_64$' SHA256SUMS | sha256sum -c; chmod +x virtax-install-linux-x86_64
./virtax-install-linux-x86_64 init --example single-node
sed -i -e "s/ubuntu@192\.0\.2\.10/$USER@$addr/" -e "s/192\.0\.2\.10/$addr/g" -e "s/^outside = .*/outside = \"$card\"/" cluster.toml
sed -i -e 's/^size = "64GiB"/size = "16GiB"/' cluster.toml; grep -n "^size" cluster.toml
./virtax-install-linux-x86_64 up cluster.toml
curl -fsSL "$rel/install-vx.sh" | sh
key=$(cat .virtax-state/api-key); [ -z "${GITHUB_ACTIONS:-}" ] || echo "::add-mask::$key"
umask 077; printf 'export PATH="$HOME/.local/bin:$PATH" VIRTAX_API=%s VIRTAX_API_KEY=%s\n' "$addr" "$key" > ~/vx.env
. ~/vx.env; vx node list
