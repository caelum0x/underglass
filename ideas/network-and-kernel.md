# Network and kernel: "Sealed" (working name, check for clashes before use)

Written 2026-12-25 from the Virtax source at commit bf3935b and docs.virtax.dev. Nothing here has been run yet.
Paths are relative to the Virtax source tree.

## One sentence

An agent in a Virtax machine calls api.github.com with its own TLS stack and the real certificate, holds only a
placeholder, and the real token is written into its TLS records on the worker: no proxy, no CA of ours, and the
token is never in the machine's memory, disk, points or forks.

## Why Virtax needs it

Their own page `build/secrets` says it: "A point (a snapshot with memory) holds the machine's memory, so every point
you capture of the machine holds the file too, and so does every fork." Templates and forks are the product, so this
is a hole in the middle of it. The usual answer elsewhere is a proxy that terminates TLS with a CA installed in the
machine; that breaks pinning and needs every runtime to trust the CA.

## The trick

1. A guest service attaches uprobes to libcrypto and reports one value per TLS handshake: the (EC)DHE shared secret
   (`EVP_PKEY_derive`; `EVP_PKEY_decapsulate` for X25519MLKEM768).
2. The worker sees ClientHello and ServerHello on the wire. With the shared secret it runs the whole TLS 1.3 key
   schedule itself, decrypts the server's flight, and verifies certificate chain, CertificateVerify and Finished.
   Now it knows, cryptographically, who is on the other end of the machine's own TLS session. The guest cannot lie:
   a wrong secret fails to decrypt, and only the real server can sign that transcript.
3. When the machine sends a record holding the placeholder in an allowed header, the worker decrypts it, swaps the
   bytes (same length), and seals it again with the same key and sequence number. TCP sequence numbers do not move.
4. Responses are decrypted too; a server that echoes the token gets it masked back to the placeholder.

Sealing is streaming: CTR decrypts and GHASH accumulates segment by segment, so segments are forwarded as they
arrive and only the tag in the last one is computed at the end. Nothing waits for a whole record, so no deadlock
against the initial congestion window. Only a placeholder that straddles two segments holds one segment.

Related work found by one web search: TLSNotary and DECO share TLS keys for proofs; nothing found that rewrites a
sandbox's records. That search was not exhaustive; claim "we know of none", not "first".

## Where it hooks into Virtax (no change to core)

| Fact | Where |
|---|---|
| A machine's packet for outside goes `route` -> `to_the_host` -> redirect into `virtax-net0` ingress | `worker/ebpf/src/machine.rs:117`, `deliver.rs:57`, `decision.rs:160` |
| From there the host kernel routes it; Virtax only masquerades, in its own table `ip virtax-net` | `worker/network/src/outside.rs:11,28` |
| So a second nftables table with a `forward` hook sees every outside flow of every machine, with its own address | ours: `inet vxseal`, `queue num N` (no `bypass`) |
| After a live move, outbound flows still leave through the old worker, so our state stays where the NAT is | `worker/ebpf/src/from_other_hosts.rs:79,227` |
| A host service learns the calling machine from its address (`WhoIs`), so a secret report cannot be forged for another machine | `worker/bin/src/services/hosted.rs:60` |
| Host service variables may name secrets in Virtax's own secret store | `worker/bin/src/services/host.rs:939`, docs `setup/services` |
| The guest kernel has uprobes; it has no BTF (`CONFIG_DEBUG_INFO_NONE=y`), so probes are written without CO-RE | `guest/linux/configs/6.18.66/x86-64.config:759,5514` |
| Tap programs are TCX links placed `Order::Last`; a program of ours can go first and return TCX_NEXT | `worker/network/src/network.rs:498,2452` |

## What runs where

**Guest** (`vxseal-guest`, a guest service in Rust with aya): finds every libcrypto (and static OpenSSL, such as
node) by inode; uprobe at entry saves the output pointer by thread, uretprobe reads the bytes; sends them to the
host service. It is untrusted: the host verifies everything it says. No app changes, no CA, no proxy variables.

**Host, unprivileged** (`vxseal-api`, a host service at one address): receives shared secrets, resolves the caller
with `WhoIs`, passes them over a unix socket to the daemon. Holds the store secrets it was given as variables.

**Host, root** (`vxsealed`, its own systemd unit, because host services run as an unprivileged user): NFQUEUE
consumer (with GSO), TCP stream follower, TLS 1.3 key schedule, certificate verifier (rustls-webpki), record
re-sealer (aws-lc-rs or ring primitives, AES-GCM and ChaCha20-Poly1305), HTTP/1.1 and h2 parser, policy, audit log.

**Kernel:** nftables set of (machine address, allowed server address) feeding the queue; `ct mark` to release flows
that need nothing; checksum fix for CHECKSUM_PARTIAL skbs. A TCX `Order::First` counter on the tap is optional.

## Data structures

```
Grant    { machine_id, secret_ref, placeholder, names: [dns], methods, path_prefixes, header }
Secret4  { machine_addr, bytes, seen_at }              // short-lived, tried against new handshakes
Flow     { five_tuple, machine_id, state: Hello|ServerFlight|Open|Cut,
           transcript_hash, suite, c_ap, s_ap, c_seq, s_seq,
           record: { header, ctr_offset, ghash_state, orig_tag_state },
           sealed: [(tcp_seq_range, bytes_as_first_sent)],  // until ACKed
           http: parser state, h2: { hpack tables both ways, entries holding a secret } }
Audit    { machine_id, server_name, cert_fingerprint, method, path, bytes, at }
```

## Rules that must hold (these are the engineering)

1. **One ciphertext per (key, sequence number) on the wire.** A retransmission is answered with the stored sealed
   bytes, whatever the guest now sends. The queue has no `bypass`; a mid-flow packet of an unknown flow is dropped.
2. **The server address comes from the host.** The daemon resolves the allowed names itself and patches only flows to
   those addresses. See the threat model below; this is not optional.
3. **Name binding.** Certificate name, SNI and HTTP `Host`/`:authority` must all be the granted name.
4. **Strict parsing.** Ambiguous framing (two lengths, bad chunking) cuts the connection.
5. **h2:** Huffman makes length depend on content, so the placeholder is generated to have the same Huffman bit
   length as the secret. Once the server's HPACK table holds the secret, later requests use an index and need no
   patch, so policy is checked on every request that references that entry, and a disallowed one cuts the flow.
6. **Fail closed.** No key, TLS 1.2, 0-RTT, unknown compression: nothing is patched and the server gets the
   placeholder.

## Threat model, said plainly

The machine holds the session keys. So anyone who both controls the machine and can read the bytes between the worker
and the server could decrypt the patched record. A first design without rule 2 is broken: the machine points the
connection at its own TCP relay. With rule 2 the machine cannot choose the path; an attacker needs a tap on the
internet path between the worker and the real server, and control of the machine. A TLS-terminating proxy does not
have this weakness. State it in the README; it is the price of end-to-end TLS with no CA.

Also: a token the server itself reflects in a compressed body cannot be masked; method and path policy is the control.

## Second half of the same engine: clear text of what an agent sends, enforced

For a machine marked `record`, a TLS flow the daemon cannot open within a deadline is cut, and UDP 443 is denied by
the machine's egress rules. Result: every HTTPS request of the agent is in the worker's audit log in clear, without a
CA, and an agent that uses a TLS stack we do not probe gets no connection. It does not stop data hidden inside an
allowed request.

## What the three-minute video shows

1. `echo $GITHUB_TOKEN` in the machine: a placeholder. `curl https://api.github.com/user` returns the real login.
   `curl -v` shows GitHub's own certificate and issuer.
2. Capture a point. Search its fork's memory for the real token: zero hits. Same for the original machine.
3. The fork calls the same URL: 401, it has no grant.
4. `curl https://elsewhere.example -H "Authorization: $GITHUB_TOKEN"`: the other server receives the placeholder.
5. The agent tries to read it back through an echo endpoint: sees the placeholder.
6. Stop the daemon: requests hang or fail, and a capture on the worker's card shows no token ever in a second form.
7. The audit log: the agent's requests in clear, with the verified certificate name.

## First three days

**Day 1: kill the three risks, three hours each, then build the spine.**
- Uprobe on libcrypto prints the shared secret for curl, python, node (any Linux; no KVM needed).
- Offline Rust: pcap plus that secret -> key schedule -> server flight verifies. Test vectors from RFC 8448.
- On a GitHub runner with Virtax: a `forward` queue sees a machine's packets; a same-length rewrite of plain HTTP
  arrives at the server, with GSO on.

**Day 2:** streaming re-sealer and TCP follower (property tests: random segmentation, loss, reordering,
retransmission, invariant 1 checked on every emitted byte); host service and guest service; first real GitHub call.

**Day 3:** HTTP/1.1 policy, host-resolved addresses, name binding, fork and fail-closed cases, one-command installer.

Days 4 to 7: h2 and HPACK, ChaCha20, resumption from tickets of verified flows, record mode, attack suite, README,
video. Test host: GitHub-hosted runner (single node; install seen succeeding in raj921/virtax-ci-test run
51028328886, kernel 7.0.0-azure). The move-while-connected claim needs two workers and cannot be shown there: do not
claim it without a test.

## Risks

| Risk | Check within 3 hours |
|---|---|
| The runner's host firewall or offloads break queued, rewritten packets | Day 1 third check, `tcpdump` both sides, verify TCP checksums |
| The probe point differs between OpenSSL builds, or symbols are stripped (static node, Go, rustls) | Run the probe in the five images we demo. Go and rustls are not in v1; record mode cuts them |
| Certificate compression (RFC 8879) or HelloRetryRequest in the server flight | Capture real flights from the demo endpoints and parse them offline |
| Shared secret arrives after the first request | It cannot matter: the request waits in the queue for a bounded time, then goes unpatched |
| h2 header handling eats the week | Ship HTTP/1.1 first (`curl --http1.1`, many SDKs); h2 is day 4 |
| Judges see rule 2's caveat as fatal | Say it first, show the relay attack being refused |

## Rivals seen (25 December)

Nearest: `mevlanayalcin/vx-branch` (a capability proxy on a host service, the machine calls the proxy) and
`Lambersonistaken/snapreacher` (routes an agent's HTTPS through itself to hold calls). `whp-wessel/shade` uses TCX
`Order::First` on taps and deliberately does not look inside traffic. None of the READMEs read re-seals a machine's own
TLS session. Crowded and to be avoided: metering (`Ankith-m1006/tally`), TCP across forks (`rhedwan/multiverse`,
`GGGODLIN/holdfast`), fault exploration (`JahanzaibMohsin9/ramify`, `swiftbotlabs/blackout`).
