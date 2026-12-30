# Why a phone keeps its upright safe area in landscape

Simulators: iPhone 17 Pro Max (`max`), iPhone 16 (`di`), iPhone SE 3rd generation (`se`), iOS 27.3.
`sidevoice` is the CI app (main 8508e577, iOS SDK 26.5), unmodified, with `probe/probe.m` injected to read values.
`b*` are the scratch app `probe/scratch.m`, marked as linked against iOS SDK 26.5 (linked against 27.3, the ones
without a scene manifest crash at launch: scene life cycle required).

Cases: B1 scene manifest, default `prefersStatusBarHidden`. B2 manifest, returns NO. B3 no manifest, returns NO,
window made in the app delegate and attached by the system. B6 as tao: no manifest, window, root controller and
`makeKeyAndVisible` before any scene exists, the scene delegate sets `windowScene`. B7 is B6 plus re-attaching the
root controller after that. B4, B5 (tao's launch-end workaround) and B8 (B6 with the default status bar) were run on
the Pro Max only: B4 and B5 were correct, B8 kept the upright insets with the status bar hidden.

Steps: 1 cold launch upright, 2 rotated left, 3 rotated right, 4 upright again, 5 cold launch left, 6 cold launch right.
`-simctl.png` is `simctl io screenshot`, untouched. `-xcui.png` is XCUIScreen, rewritten upright from its orientation tag.

## Safe area in landscape (top / left / bottom / right)

| Case | Pro Max | iPhone 16 | SE | Status bar drawn |
|---|---|---|---|---|
| Sidevoice | 62/0/34/0 | 59/0/34/0 | 20/0/0/0 | yes |
| B1, B2, B3 | 0/62/20/62 | 0/59/20/59 | 0/0/0/0 | no |
| B6 (as tao) | 62/0/34/0 | 59/0/34/0 | 20/0/0/0 | yes |
| B7 (re-attach) | 0/62/20/62 | 0/59/20/59 | 0/0/0/0 | no |

Upright, every case: 62/0/34/0, 59/0/34/0 and 20/0/0/0. The page's `env()` always equals the window's insets.

Files: `summary.txt`, `probe-lines.txt`, `app-log-lines.txt` (the app logs only at launch, so rotation rows repeat the
last launch), `experiments.txt` (one behaviour changed per run inside the real app), `launch-order.txt`.
