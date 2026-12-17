# M2 validation report

## Timing contract

Sub-tick resolution over `(from, to]`. Actions at integer seconds fire even between tick boundaries. Verified: walk@0 + stop@15 + 10 s ticks + 1 m/s → final position 15 m.

## Numerical contract

Micrometre quantization. Axis-aligned exact arrival verified. Diagonal / interrupt-resume covered in `gates_hardening.rs`.

## Suites

- Unit + M1 gates + M2 gates + hardening gates: all passed
- Release build: passed
- Replay/compare: identical

## Commit

`3a55d68` — `:sparkles: feat: implement deterministic single-agent scripted simulation`
