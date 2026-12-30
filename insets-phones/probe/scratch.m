#import "report.h"
@interface VC : UIViewController @property WKWebView *web; @property UILabel *label; @end
@implementation VC
- (void)viewDidLoad {
    self.web = [WKWebView new];
    self.web.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    [self.web loadHTMLString:@"<meta name=viewport content='width=device-width,initial-scale=1,viewport-fit=cover'><body style='background:#e8ecff;margin:0'>" baseURL:nil];
    [self.view addSubview:self.web];
    self.label = [UILabel new]; self.label.numberOfLines = 0; self.label.font = [UIFont monospacedSystemFontOfSize:11 weight:UIFontWeightRegular];
    [self.view addSubview:self.label];
    [NSTimer scheduledTimerWithTimeInterval:0.5 repeats:YES block:^(NSTimer *t) {
        Report(^(NSString *s) { self.label.text = [NSString stringWithFormat:@"%s\n%@", VARIANT, [s stringByReplacingOccurrencesOfString:@" | " withString:@"\n"]]; printf("PROBE - %s\n", s.UTF8String); fflush(stdout); });
    }];
}
- (void)viewDidLayoutSubviews { self.web.frame = self.view.bounds; self.label.frame = CGRectInset(self.view.bounds, 70, 70); }
#if defined(B2) || defined(B3) || defined(B4) || defined(B5) || defined(B6) || defined(B7)
- (BOOL)prefersStatusBarHidden { return NO; }
#endif
@end
#if defined(B6) || defined(B7) || defined(B8)
// tao without a scene manifest: the window exists before any scene, and the first scene to connect adopts it.
static UIWindow *gWindow;
@interface Scene : UIResponder <UIWindowSceneDelegate> @end
@implementation Scene
- (void)scene:(UIScene *)s willConnectToSession:(UISceneSession *)x options:(UISceneConnectionOptions *)o {
    if (!gWindow.windowScene) gWindow.windowScene = (UIWindowScene *)s;
#ifdef B7
    UIViewController *c = gWindow.rootViewController; gWindow.rootViewController = nil; gWindow.rootViewController = c;
#endif
}
@end
@interface App : UIResponder <UIApplicationDelegate> @end
@implementation App
- (BOOL)application:(UIApplication *)a didFinishLaunchingWithOptions:(NSDictionary *)o {
    gWindow = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
    gWindow.rootViewController = [VC new]; [gWindow makeKeyAndVisible]; return YES;
}
- (UISceneConfiguration *)application:(UIApplication *)a configurationForConnectingSceneSession:(UISceneSession *)s options:(UISceneConnectionOptions *)o {
    UISceneConfiguration *c = [UISceneConfiguration configurationWithName:nil sessionRole:s.role]; c.delegateClass = Scene.class; return c;
}
@end
#elif defined(B3) || defined(B4) || defined(B5)
@interface App : UIResponder <UIApplicationDelegate> @property (strong) UIWindow *window; @end
@implementation App
- (BOOL)application:(UIApplication *)a didFinishLaunchingWithOptions:(NSDictionary *)o {
    self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
    self.window.rootViewController = [VC new];
#ifdef B4   // tao's app_state.rs did_finish_launching "window dance"
    UIScreen *scr = self.window.screen;
    [self.window setValue:nil forKey:@"screen"]; self.window.screen = scr;
    UIViewController *c = self.window.rootViewController; self.window.rootViewController = nil; self.window.rootViewController = c;
#endif
#ifdef B5   // only the screen assignment
    UIScreen *scr = self.window.screen; self.window.screen = scr ?: UIScreen.mainScreen;
#endif
    [self.window makeKeyAndVisible]; return YES;
}
@end
#else
@interface Scene : UIResponder <UIWindowSceneDelegate> @property (strong) UIWindow *window; @end
@implementation Scene
- (void)scene:(UIScene *)s willConnectToSession:(UISceneSession *)x options:(UISceneConnectionOptions *)o {
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)s];
    self.window.rootViewController = [VC new]; [self.window makeKeyAndVisible];
}
@end
@interface App : UIResponder <UIApplicationDelegate> @end
@implementation App
- (UISceneConfiguration *)application:(UIApplication *)a configurationForConnectingSceneSession:(UISceneSession *)s options:(UISceneConnectionOptions *)o {
    UISceneConfiguration *c = [UISceneConfiguration configurationWithName:nil sessionRole:s.role]; c.delegateClass = Scene.class; return c;
}
@end
#endif
int main(int argc, char **argv) { @autoreleasepool { return UIApplicationMain(argc, argv, nil, @"App"); } }
