//! iOS: the web view is made to fill its parent view's bounds (wry creates it with the parent's `frame`, which is in
//! the parent's parent's coordinates), and the window and the view controller's view get a background, so what the page
//! does not cover shows the system's (light or dark with the device), or on an iPad the page's own (`page_ground`), instead
//! of the window's unset colour. Its scroll view cannot be pinch-zoomed: an app is not a document, and a zoomed-out page
//! left the screen black around it. Its scroll view adds no safe-area inset of its own (the page owns the safe areas), or
//! WebKit lays the page out 96 points short of the screen and the strip below it shows black. On an iPad it ends where the
//! keyboard starts (`end_at_keyboard`). The window is only there once the view is on screen, so this runs again after the
//! page loads. The edge swipe from the left goes back in the page's history (`allow_back_gesture`).
use super::Os;
use block2::RcBlock;
use objc2::{
    available, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
    MainThreadOnly,
};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{
    NSLayoutConstraint, UIColor, UIDevice, UIScrollView,
    UIScrollViewContentInsetAdjustmentBehavior, UIUserInterfaceIdiom, UIView, UIViewController,
};
use tauri::webview::PlatformWebview;

pub struct Native;

/// The web view and the view controller's view, as UIKit objects. `None` if Tauri gave none.
fn views(webview: &PlatformWebview) -> Option<(&UIView, &UIViewController)> {
    let web_view = webview.inner().cast::<UIView>();
    let controller = webview.view_controller().cast::<UIViewController>();
    // SAFETY: Tauri hands the window's live `WKWebView` (a `UIView`) and `UIViewController`, which stay alive while the
    // window does, and this is used on the main thread (`with_webview`), where UIKit objects are.
    unsafe { Some((web_view.as_ref()?, controller.as_ref()?)) }
}

/// A second line against zooming, not the lock: the real one is the page's viewport (`maximum-scale=1, user-scalable=no`,
/// which the web sets when it runs in this app), because WebKit takes `allowsUserScaling` and the zoom range from the
/// viewport at every layer-tree commit and rewrites whatever is set here. Still, the scroll view's pinch recognizer is
/// turned off, the one zoom scale set and the bounce removed, which holds until WebKit next rewrites them; this runs
/// again after each page load. Focus auto-zoom and double-tap are the viewport's too, not this function's.
fn lock_zoom(web_view: &UIView) {
    // SAFETY: `scrollView` is `WKWebView`'s `UIScrollView` property, and `web_view` is the window's `WKWebView`.
    let scroll_view: Option<Retained<UIScrollView>> = unsafe { msg_send![web_view, scrollView] };
    let Some(scroll_view) = scroll_view else {
        return;
    };
    // The page owns the safe areas (`env(safe-area-inset-*)`): the scroll view adds none of its own. With the default
    // (automatic) it adds the status bar's and the home indicator's, and WebKit lays the page out in what is left: 860 of
    // the 956 points of a Pro Max, a strip of the screen the page does not cover.
    scroll_view
        .setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
    scroll_view.setMinimumZoomScale(1.0);
    scroll_view.setMaximumZoomScale(1.0);
    scroll_view.setZoomScale(1.0);
    scroll_view.setBouncesZoom(false);
    if let Some(pinch) = scroll_view.pinchGestureRecognizer() {
        pinch.setEnabled(false);
    }
}

/// An iPad's web view fills its view down to the keyboard, by the system's own guide, which follows it as it comes, goes,
/// changes height or the device turns; with no keyboard (or one that floats) the guide is the view's bottom edge. Left to
/// itself WebKit keeps the page its full height under the keyboard and scrolls the whole of it to show the focused field,
/// which takes the page's header off the screen, and does not scroll again when the device turns or a minimized keyboard
/// comes back: what is typed stays behind the keyboard. Only on an iPad, where that was seen: an iPhone keeps WebKit's way.
/// `false` where it does not apply: an iPhone, or before iOS 17, whose guide stops at the home indicator.
fn end_at_keyboard(web_view: &UIView, container: &UIView) -> bool {
    if !available!(ios = 17.0)
        || UIDevice::currentDevice(container.mtm()).userInterfaceIdiom()
            != UIUserInterfaceIdiom::Pad
    {
        return false;
    }
    // Once is enough: the constraints hold for as long as the views do.
    if web_view.translatesAutoresizingMaskIntoConstraints() {
        let keyboard = container.keyboardLayoutGuide();
        keyboard.setUsesBottomSafeArea(false);
        web_view.setTranslatesAutoresizingMaskIntoConstraints(false);
        NSLayoutConstraint::activateConstraints(
            &NSArray::from_retained_slice(&[
                web_view
                    .topAnchor()
                    .constraintEqualToAnchor(&container.topAnchor()),
                web_view
                    .leftAnchor()
                    .constraintEqualToAnchor(&container.leftAnchor()),
                web_view
                    .rightAnchor()
                    .constraintEqualToAnchor(&container.rightAnchor()),
                web_view
                    .bottomAnchor()
                    .constraintEqualToAnchor(&keyboard.topAnchor()),
            ]),
            container.mtm(),
        );
    }
    true
}

/// The page's own ground (the interface's `--sv-bg`), which is light whatever the device is set to. An iPad shows it under the
/// web view that ends at the keyboard: around a minimized keyboard's bar, and at a docked one's round corners.
fn page_ground() -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(252.0 / 255.0, 252.0 / 255.0, 254.0 / 255.0, 1.0)
}

/// Asks the page what it measures (the viewport, the document, the root element and the backgrounds) and logs the answer:
/// the web view's side of a layout the native side cannot see.
/// What `log_page`'s script answers that is logged: sizes in CSS pixels.
#[derive(serde::Deserialize)]
struct PageLayout {
    inner: Option<[f64; 2]>,
    visual: Option<[f64; 2]>,
    client: Option<[f64; 2]>,
    scroll: Option<f64>,
    screen: Option<[f64; 2]>,
}

fn log_page(web_view: &UIView) {
    const SCRIPT: &str = "(() => { const r = (e) => { if (!e) return null; const b = e.getBoundingClientRect(); \
        return [Math.round(b.top), Math.round(b.height), getComputedStyle(e).backgroundColor].join(' '); }; \
        return JSON.stringify({ inner: [innerWidth, innerHeight], visual: window.visualViewport && [visualViewport.width, \
        visualViewport.height], client: [document.documentElement.clientWidth, document.documentElement.clientHeight], \
        scroll: document.documentElement.scrollHeight, html: r(document.documentElement), body: r(document.body), \
        root: r(document.getElementById('root')), screen: [screen.width, screen.height] }); })()";
    let script = NSString::from_str(SCRIPT);
    let done = RcBlock::new(|result: *mut AnyObject, _error: *mut AnyObject| {
        // SAFETY: the result of a script that returns a string is an `NSString`, or null on an error.
        // Only the numbers are read, through a type: the page is script, and its other values (colours, text) stay out of the log.
        if let Some(result) = unsafe { result.cast::<NSString>().as_ref() } {
            match serde_json::from_str::<PageLayout>(&result.to_string()) {
                Ok(page) => tracing::info!(
                    inner = ?page.inner,
                    visual = ?page.visual,
                    client = ?page.client,
                    scroll = ?page.scroll,
                    screen = ?page.screen,
                    "the page's layout was measured"
                ),
                Err(_) => tracing::warn!("the page's layout could not be read"),
            }
        }
    });
    // SAFETY: `evaluateJavaScript:completionHandler:` is `WKWebView`'s; the block takes the result and the error.
    let _: () =
        unsafe { msg_send![web_view, evaluateJavaScript: &*script, completionHandler: &*done] };
}

impl Os for Native {
    fn fill_screen(webview: &PlatformWebview) {
        let Some((web_view, controller)) = views(webview) else {
            return;
        };
        lock_zoom(web_view);
        if let Some(container) = controller.view() {
            let ground = if end_at_keyboard(web_view, &container) {
                page_ground()
            } else {
                web_view.setFrame(container.bounds());
                UIColor::systemBackgroundColor()
            };
            container.setBackgroundColor(Some(&ground));
            if let Some(window) = container.window() {
                window.setBackgroundColor(Some(&ground));
            }
        }
    }

    fn allow_back_gesture(webview: &PlatformWebview) {
        let Some((web_view, _)) = views(webview) else {
            return;
        };
        // The page keeps each level of Settings as a history entry, so the edge swipe from the left, which WebKit turns
        // into a back through the web view's history, goes up a level there and closes Settings from its list. With no
        // entry behind the room the swipe does nothing. `allowsBackForwardNavigationGestures` is off by default, and
        // neither wry nor Tauri has an option for it. It is a property of the web view, which a reload or a lost content
        // process keeps, so once is enough.
        // SAFETY: `setAllowsBackForwardNavigationGestures:` is `WKWebView`'s and takes a `BOOL`; `web_view` is the window's
        // `WKWebView`, used on the main thread (`with_webview`).
        let _: () =
            unsafe { msg_send![web_view, setAllowsBackForwardNavigationGestures: Bool::YES] };
    }

    fn layout(webview: &PlatformWebview) -> Option<String> {
        let (web_view, controller) = views(webview)?;
        let container = controller.view()?;
        let window = container.window();
        let rect = |view: &UIView| {
            let frame = view.frame();
            format!(
                "{}x{} at {},{}",
                frame.size.width, frame.size.height, frame.origin.x, frame.origin.y
            )
        };
        log_page(web_view);
        let insets = web_view.safeAreaInsets();
        let screen = window.as_deref().map_or("none".to_owned(), |w| {
            let bounds = w.screen().bounds();
            format!("{}x{}", bounds.size.width, bounds.size.height)
        });
        // SAFETY: `scrollView` is `WKWebView`'s `UIScrollView` property, and `web_view` is the window's `WKWebView`.
        let scroll_view: Option<Retained<UIScrollView>> =
            unsafe { msg_send![web_view, scrollView] };
        let scroll = scroll_view.as_deref().map_or("none".to_owned(), |s| {
            let adjusted = s.adjustedContentInset();
            format!(
                "{} adjusted inset top {} bottom {}",
                rect(s),
                adjusted.top,
                adjusted.bottom
            )
        });
        Some(format!(
            "screen {screen}, window {}, view {}, web view {}, scroll view {scroll}, safe area top {} bottom {} left {} right {}",
            window.as_deref().map_or("none".to_owned(), |w| rect(w)),
            rect(&container),
            rect(web_view),
            insets.top,
            insets.bottom,
            insets.left,
            insets.right,
        ))
    }

    fn watch_termination(
        builder: tauri::Builder<tauri::Wry>,
        on_lost: fn(&tauri::Webview),
    ) -> tauri::Builder<tauri::Wry> {
        builder.on_web_content_process_terminate(move |webview| {
            tracing::warn!("the web view's content process was terminated by the system; loading the page again");
            on_lost(webview);
        })
    }
}
