#import <Cocoa/Cocoa.h>
#import <WebKit/WebKit.h>

@interface VibeDesktop : NSObject <NSApplicationDelegate, NSWindowDelegate, WKNavigationDelegate,
                                   WKUIDelegate, WKScriptMessageHandlerWithReply>
@property(nonatomic, strong) NSURL *launchURL;
@property(nonatomic, strong) NSURL *workspaceURL;
@property(nonatomic, strong) NSStatusItem *statusItem;
@property(nonatomic, strong) NSWindow *window;
@property(nonatomic, strong) WKWebView *web;
@property(nonatomic, copy) NSString *pendingRoute;
@property(nonatomic) BOOL loaded;
@property(nonatomic) BOOL closing;
@property(nonatomic, copy) NSString *loadFailure;
- (void)openWorkspace:(id)sender;
@end

// The Rust activation endpoint may run on a server thread. The delegate is accessed on main only.
static __weak VibeDesktop *desktop;

static NSMenuItem *addCommand(NSMenu *menu, NSString *title, SEL action, NSString *key, id target) {
    NSMenuItem *item = [menu addItemWithTitle:title action:action keyEquivalent:key];
    item.target = target;
    return item;
}

@implementation VibeDesktop

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    self.statusItem = [NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
    NSStatusBarButton *button = self.statusItem.button;
    NSImage *icon = [NSImage imageWithSize:NSMakeSize(18, 18) flipped:NO drawingHandler:^BOOL(NSRect rect) {
        (void)rect;
        NSBezierPath *mark = [NSBezierPath bezierPath];
        [mark moveToPoint:NSMakePoint(2.5, 12.5)];
        [mark lineToPoint:NSMakePoint(7, 4.5)];
        [mark lineToPoint:NSMakePoint(15.5, 14)];
        mark.lineWidth = 3.4;
        mark.lineCapStyle = NSLineCapStyleRound;
        mark.lineJoinStyle = NSLineJoinStyleRound;
        [[NSColor blackColor] setStroke];
        [mark stroke];
        return YES;
    }];
    icon.template = YES;
    button.image = icon;
    button.toolTip = @"Vibe";
    [button setAccessibilityLabel:@"Vibe"];

    NSMenu *statusMenu = [[NSMenu alloc] initWithTitle:@"Vibe"];
    addCommand(statusMenu, @"작업 공간 열기", @selector(openWorkspace:), @"o", self);
    addCommand(statusMenu, @"프로젝트 목록", @selector(openProjects:), @"p", self);
    addCommand(statusMenu, @"설정…", @selector(openSettings:), @",", self);
    [statusMenu addItem:NSMenuItem.separatorItem];
    addCommand(statusMenu, @"Vibe 종료", @selector(terminate:), @"q", NSApp);
    self.statusItem.menu = statusMenu;

    NSMenu *main = [NSMenu new];
    NSMenu *app = [[NSMenu alloc] initWithTitle:@"Vibe"];
    [main addItemWithTitle:@"Vibe" action:nil keyEquivalent:@""].submenu = app;
    addCommand(app, @"설정…", @selector(openSettings:), @",", self);
    addCommand(app, @"창 닫기", @selector(performClose:), @"w", nil);
    addCommand(app, @"Vibe 종료", @selector(terminate:), @"q", NSApp);
    NSMenu *edit = [[NSMenu alloc] initWithTitle:@"편집"];
    [main addItemWithTitle:@"편집" action:nil keyEquivalent:@""].submenu = edit;
    addCommand(edit, @"실행 취소", @selector(undo:), @"z", nil);
    addCommand(edit, @"다시 실행", @selector(redo:), @"Z", nil);
    [edit addItem:NSMenuItem.separatorItem];
    addCommand(edit, @"잘라내기", @selector(cut:), @"x", nil);
    addCommand(edit, @"복사", @selector(copy:), @"c", nil);
    addCommand(edit, @"붙여넣기", @selector(paste:), @"v", nil);
    addCommand(edit, @"모두 선택", @selector(selectAll:), @"a", nil);
    NSApp.mainMenu = main;
    [self prepareWorkspace];
}

- (void)prepareWorkspace {
    if (self.web) return;
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    for (NSString *name in @[@"vibeChooseFolder", @"vibeOpenPreview"]) {
        [config.userContentController addScriptMessageHandlerWithReply:self
                                                          contentWorld:WKContentWorld.pageWorld
                                                                  name:name];
    }
    self.web = [[WKWebView alloc] initWithFrame:NSZeroRect configuration:config];
    self.web.navigationDelegate = self;
    self.web.UIDelegate = self;
    // Redeem the one-time launch grant while it is fresh, without opening a window.
    [self.web loadRequest:[NSURLRequest requestWithURL:self.launchURL]];
}

- (void)createWindow {
    [self prepareWorkspace];
    NSRect frame = NSMakeRect(0, 0, 1120, 790);
    NSRect space = NSScreen.mainScreen.visibleFrame;
    if (!NSIsEmptyRect(space)) {
        frame.size.width = MIN(frame.size.width, space.size.width);
        frame.size.height = MIN(frame.size.height, space.size.height - 32);
    }
    self.window = [[NSWindow alloc] initWithContentRect:frame
                                              styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                                        NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                                backing:NSBackingStoreBuffered defer:NO];
    self.window.title = @"Vibe";
    self.window.minSize = NSMakeSize(360, 360);
    self.window.releasedWhenClosed = NO;
    self.window.delegate = self;
    self.window.contentView = self.web;
    [self.window center];
}

- (void)applyRoute {
    if (!self.loaded || !self.pendingRoute) return;
    // All route strings originate in this native menu.
    NSString *script = [NSString stringWithFormat:@"window.location.hash = '%@'", self.pendingRoute];
    self.pendingRoute = nil;
    [self.web evaluateJavaScript:script completionHandler:nil];
}

- (void)showRoute:(NSString *)route {
    if (self.closing) return;
    if (route) self.pendingRoute = route;
    if (!self.window) [self createWindow];
    [self.window deminiaturize:nil];
    [self.window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [self.window makeFirstResponder:self.web];
    [self presentLoadFailure];
    [self applyRoute];
}
- (void)openWorkspace:(id)sender { [self showRoute:nil]; }
- (void)openProjects:(id)sender { [self showRoute:@"/projects"]; }
- (void)openSettings:(id)sender { [self showRoute:@"/setup"]; }

- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible {
    [self openWorkspace:nil];
    return YES;
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return NO; }
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app {
    self.closing = YES;
    // Return to Rust so the server can stop its workers and release its instance lock.
    [app stop:nil];
    [app postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
                                 modifierFlags:0 timestamp:0 windowNumber:0 context:nil
                                       subtype:0 data1:0 data2:0] atStart:NO];
    return NSTerminateCancel;
}

- (BOOL)isWorkspaceURL:(NSURL *)url {
    return [url.scheme isEqual:self.workspaceURL.scheme] && [url.host isEqual:self.workspaceURL.host] &&
           [url.port isEqual:self.workspaceURL.port] && !url.user && !url.password;
}
- (BOOL)isPreviewURL:(NSURL *)url {
    return [url.scheme isEqual:@"http"] && [@[@"127.0.0.1", @"localhost", @"::1"] containsObject:url.host ?: @""] &&
           url.port.integerValue > 0 && !url.user && !url.password && ![self isWorkspaceURL:url];
}
- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    if (![self isWorkspaceURL:web.URL]) return;
    self.loaded = YES;
    self.loadFailure = nil;
    [self applyRoute];
}
- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action
                                          decisionHandler:(void (^)(WKNavigationActionPolicy))decision {
    NSURL *url = action.request.URL;
    if (!action.targetFrame) {
        if ([self isPreviewURL:url]) [NSWorkspace.sharedWorkspace openURL:url];
        decision(WKNavigationActionPolicyCancel);
        return;
    }
    decision([self isWorkspaceURL:url] ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}

- (WKWebView *)webView:(WKWebView *)web createWebViewWithConfiguration:(WKWebViewConfiguration *)configuration
   forNavigationAction:(WKNavigationAction *)action windowFeatures:(WKWindowFeatures *)features {
    if (!action.targetFrame && [self isPreviewURL:action.request.URL]) {
        [NSWorkspace.sharedWorkspace openURL:action.request.URL];
    }
    return nil;
}
- (void)reportNavigationFailure:(NSError *)error {
    if (error.code == NSURLErrorCancelled || self.closing) return;
    NSLog(@"Vibe workspace load failed (%@ %ld)", error.domain, (long)error.code);
    self.loaded = NO;
    self.loadFailure = [NSString stringWithFormat:@"작업 공간 연결 실패 (%@ %ld)", error.domain, (long)error.code];
    if (self.window.visible) [self presentLoadFailure];
}

- (void)presentLoadFailure {
    if (!self.loadFailure || self.window.attachedSheet) return;
    NSAlert *alert = [NSAlert new];
    alert.messageText = self.loadFailure;
    alert.informativeText = @"로컬 서버와 다시 연결할 수 있습니다.";
    [alert addButtonWithTitle:@"다시 연결"];
    [alert addButtonWithTitle:@"닫기"];
    [alert beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse result) {
        if (result == NSAlertFirstButtonReturn) {
            self.loadFailure = nil;
            NSURL *url = self.web.URL;
            if (![self isWorkspaceURL:url]) url = self.launchURL;
            [self.web loadRequest:[NSURLRequest requestWithURL:url]];
        }
    }];
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self reportNavigationFailure:error];
}
- (void)webView:(WKWebView *)web didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    [self reportNavigationFailure:error];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)web {
    self.loaded = NO;
    NSURL *url = web.URL;
    if (![self isWorkspaceURL:url] || [url.path hasPrefix:@"/open/"]) url = self.workspaceURL;
    [web loadRequest:[NSURLRequest requestWithURL:url]];
}

- (BOOL)isWorkspaceFrame:(WKFrameInfo *)frame {
    WKSecurityOrigin *origin = frame.securityOrigin;
    return frame.mainFrame && [origin.protocol isEqual:self.workspaceURL.scheme] &&
           [origin.host isEqual:self.workspaceURL.host] && origin.port == self.workspaceURL.port.integerValue;
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message
                                                          replyHandler:(void (^)(id, NSString *))reply {
    if (![self isWorkspaceFrame:message.frameInfo]) { reply(nil, @"작업 공간의 요청만 지원합니다."); return; }
    if ([message.name isEqual:@"vibeOpenPreview"]) {
        NSURL *url = [message.body isKindOfClass:NSString.class] ? [NSURL URLWithString:message.body] : nil;
        if (![self isPreviewURL:url] || ![NSWorkspace.sharedWorkspace openURL:url]) {
            reply(nil, @"실행 결과를 열 수 없습니다.");
        } else {
            reply(@YES, nil);
        }
        return;
    }
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.canChooseFiles = NO;
    panel.canChooseDirectories = YES;
    panel.allowsMultipleSelection = NO;
    panel.canCreateDirectories = YES;
    panel.prompt = @"선택";
    [panel beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse result) {
        reply(result == NSModalResponseOK ? panel.URL.path : NSNull.null, nil);
    }];
}
- (void)webView:(WKWebView *)web runOpenPanelWithParameters:(WKOpenPanelParameters *)parameters
      initiatedByFrame:(WKFrameInfo *)frame completionHandler:(void (^)(NSArray<NSURL *> *))completion {
    if (![self isWorkspaceFrame:frame]) { completion(nil); return; }
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.allowsMultipleSelection = parameters.allowsMultipleSelection;
    panel.canChooseDirectories = parameters.allowsDirectories;
    panel.canChooseFiles = !parameters.allowsDirectories;
    [panel beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse result) {
        completion(result == NSModalResponseOK ? panel.URLs : nil);
    }];
}
@end

int vibe_desktop_run(const char *launch_url) {
    @autoreleasepool {
        if (!NSThread.isMainThread || !launch_url) return 1;
        NSURL *launch = [NSURL URLWithString:[NSString stringWithUTF8String:launch_url]];
        BOOL local = [@[@"localhost", @"127.0.0.1", @"::1"] containsObject:launch.host ?: @""] ||
                     [launch.host hasSuffix:@".localhost"];
        if (![launch.scheme isEqual:@"http"] || !local ||
            launch.port.integerValue < 1 || launch.user || launch.password) return 1;
        NSApplication *app = NSApplication.sharedApplication;
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        VibeDesktop *delegate = [VibeDesktop new];
        delegate.launchURL = launch;
        delegate.workspaceURL = [NSURL URLWithString:@"/" relativeToURL:launch].absoluteURL;
        desktop = delegate;
        app.delegate = delegate;
        [app run];
        for (NSString *name in @[@"vibeChooseFolder", @"vibeOpenPreview"]) {
            [delegate.web.configuration.userContentController removeScriptMessageHandlerForName:name
                                                                                   contentWorld:WKContentWorld.pageWorld];
        }
        if (delegate.statusItem) [NSStatusBar.systemStatusBar removeStatusItem:delegate.statusItem];
        app.delegate = nil;
        desktop = nil;
        return 0;
    }
}

void vibe_desktop_show(void) {
    dispatch_async(dispatch_get_main_queue(), ^{ [desktop openWorkspace:nil]; });
}
