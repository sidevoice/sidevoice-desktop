#!/bin/bash
cd "$(dirname "$0")"
CC="xcrun --sdk iphonesimulator clang -fobjc-arc -target arm64-apple-ios15.0-simulator -framework UIKit -framework WebKit -framework CoreGraphics -framework Foundation -Wno-deprecated-declarations"
$CC -dynamiclib probe.m -o probe.dylib && codesign -s - -f probe.dylib 2>/dev/null; echo probe $?
for v in b1 b2 b3 b4 b5 b6 b7 b8; do V=$(echo $v | tr a-z A-Z); mkdir -p $V.app
$CC -D$V "-DVARIANT=\"$V\"" scratch.m -o $V.app/$V && echo built $V
python3 -I - $v $V <<'PY'
import plistlib, sys
v, V = sys.argv[1:]
d = dict(CFBundleIdentifier=f"test.svfix.{v}", CFBundleExecutable=V, CFBundleName=V, CFBundlePackageType="APPL", CFBundleShortVersionString="1", CFBundleVersion="1",
    MinimumOSVersion="15.0", UIDeviceFamily=[1], UILaunchScreen={},
    UISupportedInterfaceOrientations=["UIInterfaceOrientationPortrait","UIInterfaceOrientationLandscapeLeft","UIInterfaceOrientationLandscapeRight"])
if v in ("b1","b2"): d["UIApplicationSceneManifest"] = dict(UIApplicationSupportsMultipleScenes=False)
plistlib.dump(d, open(f"{V}.app/Info.plist","wb"))
PY
codesign -s - -f $V.app 2>/dev/null; done
vtool -show-build B3.app/B3 | grep -E "platform|minos|sdk"
