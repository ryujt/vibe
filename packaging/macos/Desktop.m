#import <Cocoa/Cocoa.h>
#import <WebKit/WebKit.h>

@interface WorkspaceWebView : WKWebView
@property(nonatomic, copy) NSArray<NSString *> *droppedPaths;
@end

@implementation WorkspaceWebView
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    self.droppedPaths = nil;
    return [super draggingEntered:sender];
}
- (void)captureFileDrop:(NSPasteboard *)pasteboard {
    NSArray<NSURL *> *urls = [pasteboard readObjectsForClasses:@[NSURL.class]
                                options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
    NSMutableArray *paths = [NSMutableArray array];
    for (NSURL *url in urls) {
        if (url.isFileURL && url.path.isAbsolutePath) [paths addObject:url.path];
    }
    self.droppedPaths = paths;
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    [self captureFileDrop:sender.draggingPasteboard];
    BOOL handled = [super performDragOperation:sender];
    if (!handled) self.droppedPaths = nil;
    return handled;
}
@end

@interface VibeDesktop : NSObject <NSApplicationDelegate, NSWindowDelegate, WKNavigationDelegate,
                                   WKUIDelegate, WKScriptMessageHandlerWithReply>
@property(nonatomic, strong) NSURL *launchURL;
@property(nonatomic, strong) NSURL *workspaceURL;
@property(nonatomic, strong) WKWebView *preview;
@property(nonatomic, strong) NSURL *previewURL;
@property(nonatomic, strong) NSView *previewPanel;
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
    [self openWorkspace:nil];
}

- (void)prepareWorkspace {
    if (self.web) return;
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    for (NSString *name in @[@"vibeChooseFolder", @"vibeOpenPreview", @"vibeDroppedPaths", @"vibeCopyText"]) {
        [config.userContentController addScriptMessageHandlerWithReply:self
                                                          contentWorld:WKContentWorld.pageWorld
                                                                  name:name];
    }
    self.web = [[WorkspaceWebView alloc] initWithFrame:NSZeroRect configuration:config];
    self.web.navigationDelegate = self;
    self.web.UIDelegate = self;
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
    if (self.window.contentView != self.web) self.window.contentView = self.web;
    self.window.title = @"Vibe";
    [self.window deminiaturize:nil];
    [self.window makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [self.window makeFirstResponder:self.web];
    [self presentLoadFailure];
    [self applyRoute];
}
- (void)openWorkspace:(id)sender { [self showRoute:nil]; }
- (void)openSettings:(id)sender { [self showRoute:@"/setup"]; }

- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible {
    [self openWorkspace:nil];
    return YES;
}
- (void)windowWillClose:(NSNotification *)notification {
    if (notification.object == self.window && !self.closing) [NSApp terminate:nil];
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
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
    if (web != self.web || ![self isWorkspaceURL:web.URL]) return;
    self.loaded = YES;
    self.loadFailure = nil;
    [self applyRoute];
}
- (void)showPreview:(NSURL *)url {
    if (![self.previewURL isEqual:url]) {
        // Each launched result gets its own ephemeral cookie store and no workspace message handlers.
        WKWebViewConfiguration *config = [WKWebViewConfiguration new];
        config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
        self.preview = [[WKWebView alloc] initWithFrame:NSZeroRect configuration:config];
        self.preview.navigationDelegate = self;
        self.preview.UIDelegate = self;
        self.previewURL = url;

        NSView *panel = [[NSView alloc] initWithFrame:self.web.bounds];
        NSButton *back = [NSButton buttonWithTitle:@"작업 공간으로 돌아가기"
                                           target:self action:@selector(openWorkspace:)];
        back.bezelStyle = NSBezelStyleRounded;
        back.translatesAutoresizingMaskIntoConstraints = NO;
        self.preview.translatesAutoresizingMaskIntoConstraints = NO;
        [panel addSubview:back];
        [panel addSubview:self.preview];
        [NSLayoutConstraint activateConstraints:@[
            [back.leadingAnchor constraintEqualToAnchor:panel.leadingAnchor constant:12],
            [back.topAnchor constraintEqualToAnchor:panel.topAnchor constant:8],
            [self.preview.topAnchor constraintEqualToAnchor:back.bottomAnchor constant:8],
            [self.preview.leadingAnchor constraintEqualToAnchor:panel.leadingAnchor],
            [self.preview.trailingAnchor constraintEqualToAnchor:panel.trailingAnchor],
            [self.preview.bottomAnchor constraintEqualToAnchor:panel.bottomAnchor]
        ]];
        self.previewPanel = panel;
        [self.preview loadRequest:[NSURLRequest requestWithURL:url]];
    }
    self.window.title = @"실행 결과 · Vibe";
    self.window.contentView = self.previewPanel;
    [self.window makeFirstResponder:self.preview];
}

- (BOOL)isCurrentPreviewURL:(NSURL *)url {
    return [self isPreviewURL:url] && [url.host isEqual:self.previewURL.host] &&
           [url.port isEqual:self.previewURL.port];
}

- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action
                                          decisionHandler:(void (^)(WKNavigationActionPolicy))decision {
    NSURL *url = action.request.URL;
    BOOL workspaceLink = web == self.web && [self isWorkspaceFrame:action.sourceFrame];
    BOOL previewLink = web == self.preview && action.sourceFrame.mainFrame &&
                       [self isCurrentPreviewURL:action.sourceFrame.request.URL] &&
                       ![self isCurrentPreviewURL:url];
    if (action.navigationType == WKNavigationTypeLinkActivated && (workspaceLink || previewLink) &&
        [@[@"https", @"http"] containsObject:url.scheme.lowercaseString ?: @""] && url.host.length &&
        !url.user && !url.password && ![self isWorkspaceURL:url]) {
        decision(WKNavigationActionPolicyCancel);
        [NSWorkspace.sharedWorkspace openURL:url];
        return;
    }
    if (web != self.web) {
        BOOL allowed = web == self.preview && [self isCurrentPreviewURL:url];
        if (allowed && !action.targetFrame) [web loadRequest:action.request];
        decision(allowed && action.targetFrame ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
        return;
    }
    if (!action.targetFrame) {
        decision(WKNavigationActionPolicyCancel);
        return;
    }
    decision([self isWorkspaceURL:url] ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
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
    if (web == self.web) [self reportNavigationFailure:error];
    else if (web == self.preview && error.code != NSURLErrorCancelled) [self reportPreviewFailure];
}
- (void)webView:(WKWebView *)web didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    if (web == self.web) [self reportNavigationFailure:error];
    else if (web == self.preview && error.code != NSURLErrorCancelled) [self reportPreviewFailure];
}

- (void)reportPreviewFailure {
    if (self.window.contentView != self.previewPanel || self.window.attachedSheet) return;
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"실행 결과를 열 수 없습니다.";
    [alert addButtonWithTitle:@"다시 열기"];
    [alert addButtonWithTitle:@"작업 공간으로 돌아가기"];
    [alert beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse result) {
        if (result == NSAlertFirstButtonReturn) {
            [self.preview loadRequest:[NSURLRequest requestWithURL:self.previewURL]];
        } else {
            [self openWorkspace:nil];
        }
    }];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)web {
    if (web != self.web) {
        if (web == self.preview) [web loadRequest:[NSURLRequest requestWithURL:self.previewURL]];
        return;
    }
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
- (void)webView:(WKWebView *)web requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
     initiatedByFrame:(WKFrameInfo *)frame type:(WKMediaCaptureType)type
      decisionHandler:(void (^)(WKPermissionDecision))decision {
    BOOL workspace = web == self.web && [self isWorkspaceFrame:frame] &&
        [origin.protocol isEqual:self.workspaceURL.scheme] && [origin.host isEqual:self.workspaceURL.host] &&
        origin.port == self.workspaceURL.port.integerValue;
    decision(workspace && type == WKMediaCaptureTypeMicrophone ? WKPermissionDecisionPrompt : WKPermissionDecisionDeny);
}
- (NSPasteboard *)textPasteboard { return NSPasteboard.generalPasteboard; }
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message
                                                          replyHandler:(void (^)(id, NSString *))reply {
    if (![self isWorkspaceFrame:message.frameInfo]) { reply(nil, @"작업 공간의 요청만 지원합니다."); return; }
    if ([message.name isEqual:@"vibeCopyText"]) {
        if (![message.body isKindOfClass:NSString.class]) { reply(nil, @"텍스트만 복사할 수 있습니다."); return; }
        NSPasteboard *board = self.textPasteboard;
        [board clearContents];
        if ([board setString:message.body forType:NSPasteboardTypeString]) reply(@YES, nil);
        else reply(nil, @"텍스트를 복사하지 못했습니다.");
        return;
    }
    if ([message.name isEqual:@"vibeDroppedPaths"]) {
        WorkspaceWebView *workspace = (WorkspaceWebView *)self.web;
        NSArray *paths = workspace.droppedPaths ?: @[];
        workspace.droppedPaths = nil;
        reply(paths, nil);
        return;
    }
    if ([message.name isEqual:@"vibeOpenPreview"]) {
        NSURL *url = [message.body isKindOfClass:NSString.class] ? [NSURL URLWithString:message.body] : nil;
        if (![self isPreviewURL:url]) {
            reply(nil, @"실행 결과를 열 수 없습니다.");
        } else {
            [self showPreview:url];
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
    BOOL permitted = web == self.web ? [self isWorkspaceFrame:frame] :
                     web == self.preview && frame.mainFrame && [self isCurrentPreviewURL:frame.request.URL];
    if (!permitted) { completion(nil); return; }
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
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        VibeDesktop *delegate = [VibeDesktop new];
        delegate.launchURL = launch;
        delegate.workspaceURL = [NSURL URLWithString:@"/" relativeToURL:launch].absoluteURL;
        desktop = delegate;
        app.delegate = delegate;
        [app run];
        for (NSString *name in @[@"vibeChooseFolder", @"vibeOpenPreview", @"vibeDroppedPaths", @"vibeCopyText"]) {
            [delegate.web.configuration.userContentController removeScriptMessageHandlerForName:name
                                                                                   contentWorld:WKContentWorld.pageWorld];
        }
        app.delegate = nil;
        desktop = nil;
        return 0;
    }
}

void vibe_desktop_show(void) {
    dispatch_async(dispatch_get_main_queue(), ^{ [desktop openWorkspace:nil]; });
}
