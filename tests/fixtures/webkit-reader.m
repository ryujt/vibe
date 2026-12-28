#import "../../packaging/macos/Desktop.m"
#import <objc/runtime.h>

// Exercise Vibe's navigation delegate without starting the user's browser.
static NSMutableArray<NSString *> *openedURLs;
static BOOL captureOpenURL(NSWorkspace *workspace, SEL command, NSURL *url) {
    [openedURLs addObject:url.absoluteString];
    return YES;
}

@interface Reader : VibeDesktop
@property(nonatomic,copy) NSString *test;
@property(nonatomic,copy) NSDictionary *routes;
@property(nonatomic,strong) NSPasteboard *testPasteboard;
@end
@implementation Reader
- (NSPasteboard *)textPasteboard { return self.testPasteboard; }
// Recording tests inject a synthetic MediaStream. Never allow a fixture to
// turn on real hardware, including when a browser override fails.
- (void)webView:(WKWebView *)web requestMediaCapturePermissionForOrigin:(WKSecurityOrigin *)origin
     initiatedByFrame:(WKFrameInfo *)frame type:(WKMediaCaptureType)type
      decisionHandler:(void (^)(WKPermissionDecision))decision {
    decision(WKPermissionDecisionDeny);
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message
                 replyHandler:(void (^)(id, NSString *))reply {
    if ([message.name isEqual:@"readTestPasteboard"]) {
        if (![self isWorkspaceFrame:message.frameInfo]) { reply(nil, @"작업 공간의 요청만 지원합니다."); return; }
        // Paste into a native text view without touching the user's clipboard.
        NSTextView *destination = [[NSTextView alloc] initWithFrame:NSZeroRect];
        if ([destination readSelectionFromPasteboard:self.testPasteboard type:NSPasteboardTypeString]) {
            reply(destination.string, nil);
        } else {
            reply(nil, @"테스트 텍스트를 붙여넣지 못했습니다.");
        }
        return;
    }
    [super userContentController:controller didReceiveScriptMessage:message replyHandler:reply];
}
- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    if (![web.URL.path isEqualToString:@"/"]) return;
    [web callAsyncJavaScript:self.test arguments:self.routes inFrame:nil
              inContentWorld:WKContentWorld.pageWorld completionHandler:^(id result, NSError *error) {
        [self.testPasteboard releaseGlobally];
        if (error) {fprintf(stderr, "WebKit: %s\n", error.description.UTF8String); exit(1);}
        if (![openedURLs isEqual:(self.routes[@"externalURLs"] ?: @[])]) {
            fprintf(stderr, "Unexpected browser handoff: %s\n", openedURLs.description.UTF8String); exit(1);
        }
        if (self.routes[@"previewText"]) {
            [web findString:self.routes[@"previewText"] withConfiguration:[WKFindConfiguration new]
                 completionHandler:^(WKFindResult *match) {
                if (!match.matchFound) { fprintf(stderr, "Preview text not rendered"); exit(1); }
                printf("%s\n",[[result description] UTF8String]); exit(0);
            }];
            return;
        }
        printf("%s\n",[[result description] UTF8String]); exit(0);
    }];
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)nav withError:(NSError *)error {
    [self.testPasteboard releaseGlobally];
    fprintf(stderr,"WebKit navigation: %s\n",error.description.UTF8String); exit(1);
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 4) return 2;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        [NSApp finishLaunching];
        openedURLs = [NSMutableArray new];
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(openURL:)), (IMP)captureOpenURL);
        Reader *reader=[Reader new];
        reader.test=[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:nil];
        reader.routes=[NSJSONSerialization JSONObjectWithData:[@(argv[3]) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
        if (![reader.routes isKindOfClass:NSDictionary.class]) return 2;
        WKWebViewConfiguration *config=[WKWebViewConfiguration new];
        config.websiteDataStore=WKWebsiteDataStore.nonPersistentDataStore;
        NSString *script = reader.routes[@"frameScript"];
        if (script) {
            NSString *child = [NSString stringWithFormat:@"if (window !== window.top) { %@\n}",script];
            [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:child
                injectionTime:WKUserScriptInjectionTimeAtDocumentEnd forMainFrameOnly:NO]];
        }
        reader.testPasteboard=NSPasteboard.pasteboardWithUniqueName;
        for (NSString *name in @[@"vibeDroppedPaths", @"vibeCopyText", @"readTestPasteboard"]) {
            [config.userContentController addScriptMessageHandlerWithReply:reader contentWorld:WKContentWorld.pageWorld name:name];
        }
        NSWindow *window=[[NSWindow alloc] initWithContentRect:NSMakeRect(-10000,-10000,1120,790)
                  styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        WorkspaceWebView *web=[[WorkspaceWebView alloc] initWithFrame:window.contentView.bounds configuration:config];
        if (reader.routes[@"dropPaths"]) {
            NSPasteboard *board = NSPasteboard.pasteboardWithUniqueName;
            NSMutableArray *urls = [NSMutableArray array];
            for (NSString *path in reader.routes[@"dropPaths"]) [urls addObject:[NSURL fileURLWithPath:path]];
            [board writeObjects:urls];
            [web captureFileDrop:board];
            [board releaseGlobally];
        }
        reader.web=web;
        reader.workspaceURL=[NSURL URLWithString:@"/" relativeToURL:[NSURL URLWithString:@(argv[2])]].absoluteURL;
        web.navigationDelegate=reader; web.UIDelegate=reader; window.contentView=web;
        [window orderBack:nil];
        [web loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:@(argv[2])]]];
        [NSApp run];
    }
    return 1;
}
