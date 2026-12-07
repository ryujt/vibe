#import <Cocoa/Cocoa.h>
#import <WebKit/WebKit.h>

@interface Reader : NSObject <WKNavigationDelegate>
@property(nonatomic,copy) NSString *test;
@property(nonatomic,copy) NSDictionary *routes;
@end
@implementation Reader
- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    if (![web.URL.path isEqualToString:@"/"]) return;
    [web callAsyncJavaScript:self.test arguments:self.routes inFrame:nil
              inContentWorld:WKContentWorld.pageWorld completionHandler:^(id result, NSError *error) {
        if (error) {fprintf(stderr, "WebKit: %s\n", error.description.UTF8String); exit(1);}
        printf("%s\n",[[result description] UTF8String]); exit(0);
    }];
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)nav withError:(NSError *)error {
    fprintf(stderr,"WebKit navigation: %s\n",error.description.UTF8String); exit(1);
}
@end

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        if (argc != 4) return 2;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyProhibited];
        [NSApp finishLaunching];
        Reader *reader=[Reader new];
        reader.test=[NSString stringWithContentsOfFile:@(argv[1]) encoding:NSUTF8StringEncoding error:nil];
        reader.routes=[NSJSONSerialization JSONObjectWithData:[@(argv[3]) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];
        if (![reader.routes isKindOfClass:NSDictionary.class]) return 2;
        WKWebViewConfiguration *config=[WKWebViewConfiguration new];
        config.websiteDataStore=WKWebsiteDataStore.nonPersistentDataStore;
        NSWindow *window=[[NSWindow alloc] initWithContentRect:NSMakeRect(-10000,-10000,1120,790)
                  styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
        WKWebView *web=[[WKWebView alloc] initWithFrame:window.contentView.bounds configuration:config];
        web.navigationDelegate=reader; window.contentView=web;
        [window orderBack:nil];
        [web loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:@(argv[2])]]];
        [NSApp run];
    }
    return 1;
}
