// Shared by the injected probe and the scratch app: one line, only when something changes.
#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>
static NSString *Ins(UIEdgeInsets i) { return [NSString stringWithFormat:@"t%g l%g b%g r%g", i.top, i.left, i.bottom, i.right]; }
static WKWebView *FindWeb(UIView *v) { if ([v isKindOfClass:WKWebView.class]) return (WKWebView *)v; for (UIView *s in v.subviews) { WKWebView *w = FindWeb(s); if (w) return w; } return nil; }
static NSString *const kEnvJS = @"(()=>{const e=document.createElement('div');for(const s of ['Top','Right','Bottom','Left'])e.style['padding'+s]='env(safe-area-inset-'+s.toLowerCase()+')';document.documentElement.appendChild(e);const c=getComputedStyle(e);const r=`t${parseFloat(c.paddingTop)} l${parseFloat(c.paddingLeft)} b${parseFloat(c.paddingBottom)} r${parseFloat(c.paddingRight)} inner=${innerWidth}x${innerHeight}`;e.remove();return r})()";
static void Report(void (^show)(NSString *)) {
    static NSString *last;
    UIWindow *w = nil;
    for (UIWindow *x in UIApplication.sharedApplication.windows) if (x.rootViewController) { w = x; break; }
    if (!w) return;
    UIViewController *vc = w.rootViewController, *bar = vc;
    while (bar.childViewControllerForStatusBarHidden) bar = bar.childViewControllerForStatusBarHidden;
    UIStatusBarManager *m = w.windowScene.statusBarManager;
    WKWebView *web = FindWeb(w);
    CGRect f = m.statusBarFrame;
    NSString *head = [NSString stringWithFormat:@"orient=%ld window=%gx%g vclass=%ld statusBarVC=%@ prefersHidden=%d isStatusBarHidden=%@ statusBarFrame=%g,%g %gx%g | safeArea window[%@] rootView[%@] webView[%@] webFrame=%g,%g %gx%g adjustment=%ld",
        (long)w.windowScene.interfaceOrientation, w.bounds.size.width, w.bounds.size.height, (long)vc.traitCollection.verticalSizeClass,
        NSStringFromClass(bar.class), bar.prefersStatusBarHidden, m ? (m.statusBarHidden ? @"1" : @"0") : @"nil", f.origin.x, f.origin.y, f.size.width, f.size.height,
        Ins(w.safeAreaInsets), Ins(vc.view.safeAreaInsets), Ins(web.safeAreaInsets), web.frame.origin.x, web.frame.origin.y, web.frame.size.width, web.frame.size.height,
        (long)web.scrollView.contentInsetAdjustmentBehavior];
    [web evaluateJavaScript:kEnvJS completionHandler:^(id r, NSError *e) {
        NSString *s = [NSString stringWithFormat:@"%@ | env[%@]", head, r ?: e.localizedDescription];
        if (![s isEqualToString:last]) { last = s; show(s); }
    }];
}
