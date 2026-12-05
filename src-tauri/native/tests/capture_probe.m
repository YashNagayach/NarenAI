// Developer acceptance test for one ScreenCaptureKit path, on a physical Mac.
// Capture only two synthetic windows owned by this process. No frames leave memory.
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

extern bool nr_reader_open(void *, void *, void (*)(void *, bool));
static void closed(void *context, bool failed) { (void)context; (void)failed; }
static void tick(void) {
    [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
}
static BOOL waitFor(BOOL (^condition)(void)) {
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:4];
    while (!condition() && end.timeIntervalSinceNow > 0) tick();
    return condition();
}
static NSWindow *testWindow(NSRect rect, NSColor *color) {
    NSWindow *w = [[NSWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskBorderless
        backing:NSBackingStoreBuffered defer:NO];
    w.hasShadow = NO;
    w.opaque = color != NSColor.clearColor;
    w.backgroundColor = color;
    [w orderFront:nil];
    return w;
}
// 1 = entire sample matches, 0 = visible/blank/stale, -1 = unavailable.
static int capture(SCContentFilter *filter, SCStreamConfiguration *config, int channel) {
    __block int result = -2;
    [SCScreenshotManager captureImageWithFilter:filter configuration:config completionHandler:^(CGImageRef img, NSError *error) {
        int observed = -1;
        if (img && !error) {
            unsigned char pixels[32*32*4] = {0};
            CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            CGContextRef ctx = CGBitmapContextCreate(pixels,32,32,8,32*4,space,kCGImageAlphaPremultipliedLast|kCGBitmapByteOrder32Big);
            if (ctx) {
                CGContextDrawImage(ctx,CGRectMake(0,0,32,32),img);
                observed = 1;
                for (size_t i=0; i<sizeof(pixels); i+=4) {
                    if (pixels[i+channel]<200 || pixels[i+(channel+1)%3]>60 ||
                        pixels[i+(channel+2)%3]>60 || pixels[i+3]<240) { observed=0; break; }
                }
                CGContextRelease(ctx);
            }
            CGColorSpaceRelease(space);
        }
        dispatch_async(dispatch_get_main_queue(), ^{result=observed;});
    }];
    return waitFor(^BOOL{return result != -2;}) ? result : -1;
}
static int run(void) {
    [NSApplication sharedApplication];
    NSScreen *screen = NSScreen.mainScreen;
    if (!screen || !CGPreflightScreenCaptureAccess()) return 77;
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
    NSRect rect = NSMakeRect(NSMidX(screen.frame)-150,NSMidY(screen.frame)-150,300,300);
    NSWindow *doc = testWindow(rect,NSColor.greenColor);
    NSWindow *panel = testWindow(rect,NSColor.clearColor);
    NSView *web = [[NSView alloc] initWithFrame:panel.contentView.bounds];
    web.wantsLayer = YES;
    web.layer.backgroundColor = NSColor.redColor.CGColor;
    [panel.contentView addSubview:web];
    [panel displayIfNeeded];
    __block BOOL done = NO;
    __block SCShareableContent *sources = nil;
    [SCShareableContent getCurrentProcessShareableContentWithCompletionHandler:^(SCShareableContent *s,NSError *e){
        dispatch_async(dispatch_get_main_queue(), ^{sources=e ? nil : s; done=YES;});
    }];
    if (!waitFor(^BOOL{return done;})) return 77;
    SCWindow *front=nil,*back=nil;
    for (SCWindow *w in sources.windows) {
        if (w.windowID==panel.windowNumber) front=w;
        if (w.windowID==doc.windowNumber) back=w;
    }
    SCDisplay *display=nil;
    for (SCDisplay *d in sources.displays)
        if (d.displayID==[screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue]) display=d;
    if (!display || !front || !back) return 77;
    SCContentFilter *filter=[[SCContentFilter alloc] initWithDisplay:display includingWindows:@[front,back]];
    SCStreamConfiguration *config=[SCStreamConfiguration new];
    config.sourceRect=CGRectInset(CGRectOffset(front.frame,-display.frame.origin.x,-display.frame.origin.y),4,4);
    config.width=128; config.height=128; config.showsCursor=NO;
    if (capture(filter,config,0)!=1) return 77; // Positive control: ordinary red overlay captured.
    if (!nr_reader_open((__bridge void *)web,NULL,closed)) return 77;
    AVSampleBufferDisplayLayer *video=(id)panel.contentView.subviews.lastObject.layer;
    if (!waitFor(^BOOL{return video.readyForDisplay && video.preventsCapture;})) return 77;
    int first=capture(filter,config,1);
    doc.backgroundColor=NSColor.blueColor;
    [doc display];
    [CATransaction flush];
    int second=capture(filter,config,2);
    [panel orderOut:nil]; [doc orderOut:nil];
    if (first<0 || second<0) return 77;
    return first==1 && second==1 ? 0 : 1;
}
int main(void) {
    @autoreleasepool {
        int code=run();
        puts(code==0 ? "PASS: both underlying colors captured" :
             code==1 ? "FAIL: protected reader did not reveal the changing background in capture" :
             "INCONCLUSIVE: display, existing capture permission, renderer or positive control unavailable");
        return code;
    }
}
