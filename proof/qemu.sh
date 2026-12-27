#!/bin/bash
# Run on an ARM Linux server with no KVM (scripts/build-box.sh --node): bash proof/qemu.sh; memories land in out/.
# Two real guests of virtax's published kernel under QEMU (x86-64 emulated): one panics, one hangs on a disk
# that stops answering. Each machine's physical memory is saved from outside.
set -eu
H=$PWD/target/qemu; mkdir -p $H/apt/lists/partial $H/apt/archives/partial $H/root out
A="-o Dir::State::Lists=$H/apt/lists -o Dir::Cache=$H/apt -o Debug::NoLocking=1 -o APT::Sandbox::User="
if [ ! -x $H/root/usr/bin/qemu-system-x86_64 ]; then
  apt-get $A update -qq 2>&1 | tail -2
  apt-get $A install -y -qq --download-only --no-install-recommends qemu-system-x86 qemu-system-data seabios ipxe-qemu 2>&1 | tail -3
  for d in $H/apt/archives/*.deb; do dpkg -x "$d" $H/root; done
fi
export LD_LIBRARY_PATH=$H/root/usr/lib/aarch64-linux-gnu:$H/root/lib/aarch64-linux-gnu:$H/root/usr/lib/aarch64-linux-gnu/pulseaudio
export QEMU_MODULE_DIR=$H/root/usr/lib/aarch64-linux-gnu/qemu
Q=$H/root/usr/bin/qemu-system-x86_64
$Q --version | head -1
if [ ! -f $H/bzImage ]; then
  curl -fsSL https://storage.googleapis.com/virtax-releases/releases/0.1.23/virtax-guest-x86_64.tar.gz | tar -xz -C $H ./bzImage
fi
sha256sum $H/bzImage
if [ ! -f $H/busybox ]; then
  M=http://deb.debian.org/debian
  p=$(curl -fsSL $M/dists/bookworm/main/binary-amd64/Packages.gz | gzip -d | awk '/^Package: busybox-static$/{f=1} f&&/^Filename:/{print $2; exit}')
  curl -fsSL $M/$p -o $H/bb.deb; dpkg -x $H/bb.deb $H/bb; cp $H/bb/bin/busybox $H/busybox 2>/dev/null || cp $H/bb/usr/bin/busybox $H/busybox
fi
node - "$H" <<'JS'
// The start programs, packed as an initramfs (newc) without needing root for the device nodes.
const fs = require('fs'), zlib = require('zlib');
const h = process.argv[2];
const box = fs.readFileSync(h + '/busybox');
const common = `#!/bin/busybox sh
/bin/busybox mount -t devtmpfs d /dev
/bin/busybox mount -t proc p /proc
/bin/busybox mount -t sysfs s /sys
exec >/dev/console 2>&1
B=/bin/busybox
$B hostname MACHINE
$B echo "underglass-live: start of MACHINE" > /dev/kmsg
`;
const crash = common.replaceAll('MACHINE', 'crashed') + `$B sleep 3
$B echo "about to take the kernel down" > /dev/kmsg
$B echo c > /proc/sysrq-trigger
$B sleep 1000
`;
const hang = common.replaceAll('MACHINE', 'hung') + `$B echo "writing to a disk that stops answering"
$B mkdir /mnt
$B sh -c '/bin/busybox mount -t ext4 /dev/vda /mnt; i=0; while [ $i -lt 8 ]; do /bin/busybox dd if=/dev/zero of=/mnt/f$i bs=4k count=64 2>/dev/null; /bin/busybox sync; i=$((i+1)); done' &
$B sleep 100000
`;
for (const [label, script] of [['crash', crash], ['hang', hang]]) {
  const parts = []; let n = 0, ino = 1;
  const put = b => { parts.push(b); n += b.length; const pad = (4 - n % 4) % 4; parts.push(Buffer.alloc(pad)); n += pad; };
  const entry = (name, mode, data, maj = 0, min = 0) => {
    const f = [ino++, mode, 0, 0, 1, 0, data.length, 0, 0, maj, min, name.length + 1, 0];
    put(Buffer.from('070701' + f.map(v => v.toString(16).padStart(8, '0')).join('') + name + '\0'));
    put(data);
  };
  for (const d of ['bin', 'dev', 'proc', 'sys']) entry(d, 0o040755, Buffer.alloc(0));
  entry('dev/console', 0o020600, Buffer.alloc(0), 5, 1);
  entry('bin/busybox', 0o100755, box);
  entry('init', 0o100755, Buffer.from(script));
  entry('TRAILER!!!', 0, Buffer.alloc(0));
  fs.writeFileSync(`${h}/${label}.cpio.gz`, zlib.gzipSync(Buffer.concat(parts)));
}
JS
cat > $H/qmp.js <<'JS'
const net = require('net');
const [sock, out] = process.argv.slice(2);
const s = net.connect(sock); let buf = '';
const steps = [{ execute: 'qmp_capabilities' }, { execute: 'pmemsave', arguments: { val: 0, size: 256 * 1048576, filename: out } }, { execute: 'quit' }];
s.on('error', e => { if (steps.length) { console.error(e.message); process.exit(1); } });
const next = () => { if (steps.length) s.write(JSON.stringify(steps.shift()) + '\n'); else s.end(); };
s.on('data', d => {
  buf += d; let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const r = JSON.parse(buf.slice(0, i)); buf = buf.slice(i + 1);
    if (r.error) { console.error(r.error); process.exit(1); }
    if (r.QMP || r.return) next();
  }
});
JS
for m in crash hang; do
  disk=()
  if [ $m = hang ]; then
    rm -f $H/disk.img; truncate -s 64M $H/disk.img; mke2fs -q -F -t ext4 $H/disk.img
    disk=(-drive file=$H/disk.img,if=virtio,format=raw,cache=none,aio=threads,throttling.bps-write=1)
  fi
  rm -f $H/qmp.sock $H/$m.mem
  $Q -L $H/root/usr/share/qemu -L $H/root/usr/share/seabios -M pc -cpu qemu64 -m 256M -smp 1 -nographic -no-reboot -nic none \
     -kernel $H/bzImage -initrd $H/$m.cpio.gz -append "console=ttyS0 panic=0 loglevel=6" "${disk[@]}" \
     -qmp unix:$H/qmp.sock,server=on,wait=off -serial file:out/$m-serial.txt -display none -monitor none > out/$m-qemu.txt 2>&1 &
  q=$!
  if [ $m = crash ]; then want="Kernel panic - not syncing"; else want="blocked for more than"; fi
  for i in $(seq 1 90); do grep -q "$want" out/$m-serial.txt 2>/dev/null && break; kill -0 $q || break; sleep 1; done
  sleep 3
  echo "== $m: waited ${i}s"; tail -n 12 out/$m-serial.txt | cut -c1-200; cat out/$m-qemu.txt | tail -3
  node $H/qmp.js $H/qmp.sock $H/$m.mem
  wait $q || true
  gzip -1 -c $H/$m.mem > out/$m.mem.gz; rm $H/$m.mem
done
ls -l out
