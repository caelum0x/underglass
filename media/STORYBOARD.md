# The film

`media/underglass.mp4`: 1 minute 59 seconds, 1920x1080, 30 frames a second, -18 LUFS. No camera
and no music: an AI voice tells it, and the main lines stand on screen over terminals filled from
`media/recordings/`. Make it again
with `node media/film.mjs` (Chrome and FFmpeg); `--sheet` draws one frame every four seconds to look
at, `--sound` changes only the sound, `--at=0,4.8` the frames at those seconds.

The first five seconds are the whole story: a virtax machine that answers only `phase: stopped`, and
Underglass's answer, "This machine is waiting for its disk."

| From | Says | Shows | Recording |
|---|---|---|---|
| 0:00 | The machine says nothing. Underglass says why. | `vx machine exec` refused, then `underglass explain` | run 52118395996 |
| 0:09 | It began on 25 December. | `exec` gets nothing, `logs` refuses | run 51713280286 |
| 0:17 | Its memory was still on the host. | its memory read from the host; its init's last line | run 51713280286 |
| 0:27 | The reason was on the host, in one line. | the worker's journal | run 51713280286 |
| 0:35 | That script, made into a tool. | sign and name | |
| 0:38 | Three requests, all of them reads. | the drawing of how it reads | |
| 0:46 | A panicked kernel says why. | a machine that stays down | run 52118327601 |
| 0:56 | virtax restarts a panicked machine at once. | the dead kernel, then the new one | run 52118327601 |
| 1:07 | Down to the function it waits in. | kernel stack and the unanswered write | run 52118395996 |
| 1:16 | The whole worker in one pass. | `underglass top`, 12 machines | run 52118333258 |
| 1:25 | What runs inside, without asking inside. | `underglass proc`: sockets and kernel stack | run 52118395996 |
| 1:34 | A process that takes itself off the lists. | `ps` and `hidden` on a changed copy of memory. Not yet done inside a running machine | run 52118395996 |
| 1:45 | What it does not see. | four limits | |
| 1:54 | The machine says nothing. We can still see why. | sign and address | |

## Rules it is made by

- Every frame is a function of its time (`media/pages/film.js`); nothing runs on a clock.
- One thing moves at a time: a command is typed, its answer rises 10 px in 8 frames, a line that
  matters lands a beat later with one click. No zooms, no slides between scenes, a 9-frame fade out.
- One accent colour, on the lines that answer the question and nowhere else.
- Sound: an AI voice (Deepgram Aura-2, `media/voice.mjs`) speaks `media/voice/script.json`, one line a
  scene, and a soft key click marks each accented line one frame after its picture. No bed, no tones.
- A line on screen is a line of a recording. Two kinds of change are made to them: rows are left out,
  and the ends of some long rows are cut (the values after a PASS, the fields after `address=`). Grey
  sentences in the sans face are ours and are not part of any output.
- The prompts over the lines of 25 December are the commands of `killers/run.sh` at that commit,
  shortened.
