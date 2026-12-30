# Clips: when each update appears (seconds inside the trimmed clip)

Lock Screen, iPhone 18 Pro simulator, iOS 27.3, commit 23cf0f49 plus a local, uncommitted harness change.
`sent` is the harness app's own log, counted from the first update; `seen` is the first video frame whose pill changed.

## sequence-light.mp4 (13.53 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.03 |
| listening | +2.62 | 3.80 | 0.33 |
| transcribing | +5.25 | 6.43 | 0.31 |
| said | +7.88 | 9.03 | 0.31 |
| listening | +10.50 | 11.68 | 0.35 |

## sequence-dark.mp4 (13.96 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.34 |
| listening | +2.62 | 4.13 | 0.33 |
| transcribing | +5.25 | 6.78 | 0.32 |
| said | +7.88 | 9.43 | 0.32 |
| listening | +10.50 | 12.11 | 0.35 |

## quick-changes-light.mp4 (3.65 s)

The updates overlap on screen, so they cannot be told apart.

Sent: listening +0.00, transcribing +0.16, said +0.31.
Pill moving: 1.50 to 1.61, 1.77 to 2.15.

## quick-changes-dark.mp4 (3.62 s)

The updates overlap on screen, so they cannot be told apart.

Sent: listening +0.00, transcribing +0.16, said +0.31.
Pill moving: 1.50 to 2.12.

## reduce-motion-light.mp4 (13.50 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.00 |
| listening | +2.62 | 4.13 | 0.00 |
| transcribing | +5.25 | 6.73 | 0.00 |
| said | +7.87 | 9.35 | 0.00 |
| listening | +10.50 | 12.00 | 0.00 |

## reduce-motion-dark.mp4 (13.52 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.00 |
| listening | +2.62 | 4.14 | 0.00 |
| transcribing | +5.25 | 6.75 | 0.00 |
| said | +7.87 | 9.37 | 0.00 |
| listening | +10.50 | 12.02 | 0.00 |

## reduce-motion-light-first-take-bad-timestamps.mp4 (11.55 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.00 |
| listening | +2.62 | 4.13 | 0.00 |
| transcribing | +5.25 | 6.76 | 0.00 |
| said | +7.88 | 7.39 | 0.00 |
| listening | +10.50 | 10.05 | 0.00 |

## reduce-motion-dark-first-take-bad-timestamps.mp4 (11.54 s)

| Update | sent | seen at | change lasts |
|---|---|---|---|
| transcribing | +0.00 | 1.50 | 0.00 |
| listening | +2.62 | 4.12 | 0.00 |
| transcribing | +5.25 | 6.75 | 0.00 |
| said | +7.87 | 9.35 | 0.00 |
| listening | +10.50 | 10.04 | 0.00 |
