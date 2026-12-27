# underglass watch

The events as they happen: came, captured, found, cleared, notice, went, scan-failed, scan-recovered.

Events are numbered; `--since` continues where a reader stopped. A machine that is still booting can fail one scan and recover.

```text
Follow what the daemon finds, clears and sees go

Usage: underglass watch [OPTIONS]

Options:
      --since <SINCE>      Start with the events after this number
      --all                Start with everything the daemon still keeps
      --for <SECONDS>      End after this many seconds
      --count <COUNT>      End after this many events
```

## Recorded

```text
1 came mch_dc3086bd1fe4f43c869a 
2 scan-failed mch_dc3086bd1fe4f43c869a 
3 came mch_a5dcf6fa175983c65a67 
4 scan-failed mch_a5dcf6fa175983c65a67 
5 scan-recovered mch_dc3086bd1fe4f43c869a 
6 scan-recovered mch_a5dcf6fa175983c65a67 
7 came mch_4ff7c0589147a0b0970e 
8 came mch_925cccc7e917299c178c 
9 captured mch_dc3086bd1fe4f43c869a 
10 came mch_f2df74b2f5e5020872ee 
11 notice mch_f2df74b2f5e5020872ee tainted
12 notice mch_a5dcf6fa175983c65a67 out-of-memory
```

From https://github.com/caelum0x/underglass/actions/runs/52118333258

[All commands](README.md)
