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
1 came mch_52a9195976d08d4338b7 
2 scan-failed mch_52a9195976d08d4338b7 
3 came mch_fed7d56abcb8a30504ff 
4 scan-recovered mch_52a9195976d08d4338b7 
5 scan-failed mch_fed7d56abcb8a30504ff 
6 scan-recovered mch_fed7d56abcb8a30504ff 
7 captured mch_52a9195976d08d4338b7 
8 came mch_ce3c5ad17486a43b6736 
9 came mch_f48f471408df4911b0b4 
10 came mch_fd76cf61724e64f3f003 
11 notice mch_f48f471408df4911b0b4 tainted
12 notice mch_fed7d56abcb8a30504ff out-of-memory
```

From https://github.com/caelum0x/underglass/actions/runs/51728220825

[All commands](README.md)
