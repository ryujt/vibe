#import <Cocoa/Cocoa.h>

// Finder sends reopen events to the running application when its Dock icon is clicked.
@interface VibeDelegate : NSObject <NSApplicationDelegate>
@property (strong) NSTask *server;
@end

@implementation VibeDelegate
- (void)openBrowser:(id)sender {
    NSTask *task = [NSTask new];
    task.executableURL = [[NSBundle mainBundle] URLForAuxiliaryExecutable:@"vibe-server"];
    NSError *error = nil;
    if (![task launchAndReturnError:&error]) {
        [NSApp presentError:error];
        return;
    }
    if (!self.server || !self.server.running) {
        self.server = task;
        task.terminationHandler = ^(NSTask *finished) {
            if (finished.terminationStatus != 0 && finished.terminationReason == NSTaskTerminationReasonExit) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    NSAlert *alert = [NSAlert new];
                    alert.messageText = @"Vibe를 시작할 수 없습니다.";
                    alert.informativeText = @"앱 데이터 폴더의 접근 권한과 실행 중인 Vibe를 확인해 주세요.";
                    [alert runModal];
                    [NSApp terminate:nil];
                });
            }
        };
    }
}
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    NSMenu *menu = [NSMenu new];
    NSMenuItem *item = [menu addItemWithTitle:@"Vibe" action:nil keyEquivalent:@""];
    NSMenu *actions = [NSMenu new];
    NSMenuItem *open = [actions addItemWithTitle:@"브라우저에서 열기" action:@selector(openBrowser:) keyEquivalent:@"o"];
    open.target = self;
    [actions addItemWithTitle:@"Vibe 종료" action:@selector(terminate:) keyEquivalent:@"q"];
    item.submenu = actions;
    NSApp.mainMenu = menu;
    [self openBrowser:nil];
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)visible {
    [self openBrowser:nil];
    return YES;
}
- (void)applicationWillTerminate:(NSNotification *)notification {
    if (self.server.running) {
        [self.server terminate];
        [self.server waitUntilExit];
    }
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        VibeDelegate *delegate = [VibeDelegate new];
        app.delegate = delegate;
        [app setActivationPolicy:NSApplicationActivationPolicyRegular];
        [app run];
        (void)delegate;
    }
    return 0;
}
