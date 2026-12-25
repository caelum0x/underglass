# Runs inside the machine: processes with something to see in each, and a BPF program.
cd /root
echo underglass >/root/ug-open
cat >/root/bpf.pl <<'P'
my $insns = pack("C C s l C C s l", 0xb7, 0, 0, 0, 0x95, 0, 0, 0);
my $license = "GPL\0";
my $attr = pack("L L P P L L Q L L Z16 x64", 1, 2, $insns, $license, 0, 0, 0, 0, 0, "ugproof");
my $fd = syscall(321, 5, $attr, length($attr));
die "bpf: $!" if $fd < 0;
sleep 3000;
P
cat >/root/listen.pl <<'P'
use Socket;
socket(my $t, PF_INET, SOCK_STREAM, 0) or die;
bind($t, sockaddr_in(7777, INADDR_ANY)) or die;
listen($t, 1) or die;
socket(my $u, PF_UNIX, SOCK_STREAM, 0) or die;
bind($u, sockaddr_un("/tmp/ug.sock")) or die;
listen($u, 1) or die;
open(my $f, "<", "/root/ug-open") or die;
accept(my $c, $t);
P
setsid perl /root/listen.pl </dev/null >/dev/null 2>&1 &
setsid perl /root/bpf.pl </dev/null >/root/bpf.err 2>&1 &
setsid setpriv --reuid=1000 --regid=1000 --clear-groups sleep 3001 </dev/null >/dev/null 2>&1 &
setsid sh -c 'sleep 3002 | sleep 3003' </dev/null >/dev/null 2>&1 &
sleep 3
cat /root/bpf.err
