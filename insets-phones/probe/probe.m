#import "report.h"
#import <objc/runtime.h>
// SV_EXP changes ONE behaviour of the running app, to find which one causes the insets.
static void (*origRoot)(id, SEL, id);
static void (*origScreen)(id, SEL, id);
static BOOL yes(id s, SEL c) { return YES; }
static BOOL Is(const char *e) { const char *x = getenv("SV_EXP"); return x && !strcmp(x, e); }
static void (*origKey)(id, SEL);
static void Trace(NSString *what, UIWindow *w) {
    if (!Is("trace")) return;
    FILE *o = fopen(getenv("SV_PROBE_OUT"), "a"); if (!o) return;
    fprintf(o, "TRACE %.3f %s window=%s scene=%s appState=%ld frame=%gx%g safeTop=%g\n", CFAbsoluteTimeGetCurrent() - floor(CFAbsoluteTimeGetCurrent()/1000)*1000, what.UTF8String,
        w ? NSStringFromClass(w.class).UTF8String : "-", w.windowScene ? "yes" : "nil", UIApplication.sharedApplication ? (long)UIApplication.sharedApplication.applicationState : -1,
        w.bounds.size.width, w.bounds.size.height, w.safeAreaInsets.top);
    fclose(o);
}
static void myKey(UIWindow *self, SEL c) { Trace(@"makeKeyAndVisible", self); origKey(self, c); }
static void myRoot(UIWindow *self, SEL c, UIViewController *vc) {
    if (vc && [NSStringFromClass(vc.class) isEqualToString:@"TaoUIViewController"]) {
        SEL p = @selector(prefersStatusBarHidden);
        if (Is("hidden-default")) class_replaceMethod(vc.class, p, method_getImplementation(class_getInstanceMethod(UIViewController.class, p)), "B@:");
        if (Is("hidden-yes")) class_replaceMethod(vc.class, p, (IMP)yes, "B@:");
    }
    if (!vc && Is("no-reroot")) return;
    Trace([NSString stringWithFormat:@"setRootViewController:%@", vc ? NSStringFromClass(vc.class) : @"nil"], self);
    origRoot(self, c, vc);
}
static void myScreen(UIWindow *self, SEL c, id screen) {
    if (Is("no-setscreen") && [NSStringFromClass(self.class) isEqualToString:@"TaoUIWindow"]) return;
    origScreen(self, c, screen);
}
__attribute__((constructor)) static void start(void) {
    Method k = class_getInstanceMethod(UIWindow.class, @selector(makeKeyAndVisible));
    origKey = (void *)method_setImplementation(k, (IMP)myKey);
    for (NSString *n in @[UIApplicationDidFinishLaunchingNotification, UISceneWillConnectNotification, UISceneDidActivateNotification, UIApplicationDidBecomeActiveNotification])
        [NSNotificationCenter.defaultCenter addObserverForName:n object:nil queue:nil usingBlock:^(NSNotification *x) { Trace(x.name, nil); }];
    Method r = class_getInstanceMethod(UIWindow.class, @selector(setRootViewController:));
    origRoot = (void *)method_setImplementation(r, (IMP)myRoot);
    Method m = class_getInstanceMethod(UIWindow.class, @selector(setScreen:));
    origScreen = (void *)method_setImplementation(m, (IMP)myScreen);
    const char *x = getenv("SV_EXP");
    if (x && !strncmp(x, "poke-", 5)) dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 9 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        UIWindow *w = UIApplication.sharedApplication.windows.firstObject; UIViewController *vc = w.rootViewController;
        if (Is("poke-statusbar")) [vc setNeedsStatusBarAppearanceUpdate];
        if (Is("poke-layout")) { [w setNeedsLayout]; [vc.view setNeedsLayout]; [w layoutIfNeeded]; }
        if (Is("poke-hidden")) { w.hidden = YES; w.hidden = NO; }
        if (Is("poke-reroot")) { w.rootViewController = nil; w.rootViewController = vc; }
        if (Is("poke-key")) [w makeKeyAndVisible];
        FILE *o = fopen(getenv("SV_PROBE_OUT"), "a"); if (o) { fprintf(o, "POKED\n"); fclose(o); }
    });
    dispatch_async(dispatch_get_main_queue(), ^{
        [NSTimer scheduledTimerWithTimeInterval:0.5 repeats:YES block:^(NSTimer *t) {
            Report(^(NSString *s) { FILE *o = fopen(getenv("SV_PROBE_OUT"), "a"); if (o) { fprintf(o, "PROBE %s %s\n", [[NSDate.date description] substringWithRange:NSMakeRange(11, 8)].UTF8String, s.UTF8String); fclose(o); } });
        }];
    });
}
