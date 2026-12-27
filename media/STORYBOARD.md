# The film

`media/underglass.mp4`: 2 minutes 46 seconds, 1920x1080, 30 frames a second. No voice and no camera:
what is said stands on screen, over terminals filled from `media/recordings/`. Make it again with
`node media/film.mjs` (Chrome and FFmpeg); `--sheet` draws one frame every four seconds to look at.

| From | Screen | Says | Recording |
|---|---|---|---|
| 0:00 | date and one sentence | 25 December 2026, 02:59 UTC. A virtax machine is made. | run 51713280286 |
| 0:04 | terminal: `exec` gets nothing, `logs` refuses | It does not answer. | run 51713280286 |
| 0:16 | two lines alone | The machine says nothing. We can still see why. | |
| 0:23 | terminal: its memory read from the host; its init's last line | Its memory is still there. | run 51713280286 |
| 0:38 | the worker's journal, one line | The reason was on the host, in one line. | run 51713280286 |
| 0:46 | sign and name | That script, made into a tool. | |
| 0:53 | `underglass explain` on the machine that never came up | One command says why. Reproduced on purpose. | run 51728223883 |
| 1:16 | the drawing of how it reads | Three requests to virtax's host module, all of them reads. | |
| 1:29 | `underglass top`, eight machines | The whole worker in one pass. | run 51728220825 |
| 1:44 | `underglass proc`: sockets and kernel stack | What runs inside, without asking inside. | run 51728223883 |
| 1:58 | `ps` and `hidden` on a changed copy of memory | A process that takes itself off the lists. Not yet done inside a running machine. | run 51728223883 |
| 2:15 | `underglass sandbox` | It can only read. | run 51728220825 |
| 2:25 | four limits | What it does not see. | |
| 2:36 | sign, the two lines, the address | | |

## Rules it is made by

- Every frame is a function of its time (`media/pages/film.js`); nothing runs on a clock.
- One thing moves at a time: a command is typed, its answer rises 10 px in 8 frames, a line that
  matters lands a beat later with one tick. No zooms, no slides between scenes, a 9-frame fade out.
- One accent colour, on the lines that answer the question and nowhere else.
- Sound is computed (`media/lib/sound.mjs`): a low two-note bed, a knock per scene, a tick per
  accented line one frame after its picture, levelled to -14 LUFS.
- A line on screen is a line of a recording. Two kinds of change are made to them: rows are left out,
  and the ends of some long rows are cut (the values after a PASS, the fields after `address=`). Grey
  sentences in the sans face are ours and are not part of any output.
- The prompts over the lines of 25 December are the commands of `killers/run.sh` at that commit,
  shortened.

## The next cut (not rendered yet)

A judge decides in the first ten seconds, and the file above spends them on a date. The next cut
opens with the answer: 0:00 the command `underglass explain mch_…` and its three lines, 0:06 "Nothing
is installed in the machine", then the silent machine of 25 December as now. Its recording comes from
an open run on a virtax machine; `media/recordings/live-hang.txt` is a QEMU guest and may stand in
only with that said on screen.
