# Window controls with the scene patch, and the build that ships

## Defect 3 is not cured by the scene patch

iPad mini, cold launches into a small phone-layout window (394x691 or 401x703, as the resize drag landed). A launch is
bad when the log says `safe area top 10`; in every such launch the first avatar is at y 18, under the window controls.

| Build | Small-window launches | Bad |
|---|---|---|
| with `fix/ios-window-scene-insets` | 67 | 2 |
| without it | 68 | 8 |

Plus one bad launch in 7 in a first short run with the patch (`with-scene-patch-launch-1.png`). The two sets are not
fully alike: 16 of the patched launches were 394x691 (none bad), and every unpatched one was 401x703 straight after a
resize. In that same condition it is 2 of 51 with the patch and 8 of 68 without. Fewer, not gone, and too few to size
the difference. The run stopped at a time limit, after both builds had passed 25. After a few relaunches iPadOS brought
the window back full screen, with both builds; the script resized it again. Full screen stayed at top 32.

## Last check: the build that ships

Old: main (4eea6bd) with web v0.41.1. New: `fix/ios-ipad-keyboard` (623f8c4) with web `fix/desktop-layout-safe-area`
(089c2983). No scene patch. Clock fixed at 9:41.

- `phones/`: iPhone 17 Pro Max (`max`) and iPhone 16 (`di`), main, transcript and Settings, landscape left and right,
  rotated and cold launched; portrait main once. No element moved (`old-vs-new.txt`). Pixel differences: creature and
  avatars, the clock's glyphs, and the black Dynamic Island call pill in the new build's in-call shots. That pill comes
  from the branch predating main's removal of CallKit (#595), not from the web.
- Unchanged also means: on the Pro Max on its side the clock is still drawn over the crash banner's close button during
  a call, as in the old build.
- `ipads/`: mini landscape, Pro 13 portrait and landscape, new build. Sidebar toggle y 33, logo 55, transcript heading
  55, Close 45, Settings Back 44: all below the 32 pt strip. Mini with the keyboard up (web view 1158x328): toggle 33,
  heading 55, Close 45.
