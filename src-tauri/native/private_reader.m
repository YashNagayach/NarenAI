#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import "reader_frame.h"

typedef void (*ReaderClosed)(void *, bool);

@interface NRReader : NSView
@property(nonatomic, weak) NSView *browser;
@property(nonatomic, strong) AVSampleBufferDisplayLayer *video;
@property(nonatomic, copy) NSString *body;
@property(nonatomic) NSUInteger generation, next;
@property(nonatomic, strong) NSMutableArray<NSNumber *> *pages;
@property(nonatomic) BOOL verified, markerReady;
@property(nonatomic) void *context;
@property(nonatomic) ReaderClosed closed;
@end

// NarenAI has one main webview. All access, including disposal, is on AppKit's main thread.
static NRReader *active;
static NSString * const marker = @"BLUE CIRCLE\n\nShare this display with a consenting receiver. Move a harmless document behind this panel.\n\nIf you can read BLUE CIRCLE and the receiver sees only the changing document, press ⌘ Return.\n\nIf they see the panel, any blank area, or a frozen image, press Esc.\n\nEsc hides the panel. Restore after sharing with ⌘⇧Space.";

@implementation NRReader
- (BOOL)acceptsFirstResponder { return YES; }
- (void)finish:(BOOL)failed {
    if (active != self) return;
    self.generation++;
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:self];
    [self.video flushAndRemoveImage];
    NSWindow *window = self.window;
    // Remove the window from the shared desktop before restoring ordinary web controls.
    [window orderOut:nil];
    self.browser.hidden = NO;
    [window makeFirstResponder:self.browser];
    [self removeFromSuperview];
    self.body = @"";
    ReaderClosed callback = self.closed;
    void *context = self.context;
    self.closed = NULL;
    active = nil;
    callback(context, failed);
}
- (void)reset:(NSNotification *)note {
    self.verified = NO;
    self.markerReady = NO;
    self.pages = [NSMutableArray arrayWithObject:@0];
    [self.video flushAndRemoveImage];
    [self render];
}
- (void)visibilityChanged:(NSNotification *)note {
    if (!(self.window.occlusionState & NSWindowOcclusionStateVisible)) [self reset:note];
}
- (void)closing:(NSNotification *)note { [self finish:NO]; }
- (BOOL)canConfirm {
    if ([self.video respondsToSelector:@selector(isReadyForDisplay)]) {
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wunguarded-availability-new"
        return self.markerReady && self.video.readyForDisplay;
#pragma clang diagnostic pop
    }
    return self.markerReady;
}
- (void)failed:(NSNotification *)note { [self finish:YES]; }

- (void)render {
    if (!self.video.preventsCapture || self.video.status == AVQueuedSampleBufferRenderingStatusFailed) {
        [self finish:YES];
        return;
    }
    NSUInteger generation = ++self.generation;
    BOOL verified = self.verified;
    NSString *text = verified ? self.body : marker;
    NSUInteger start = self.pages.lastObject.unsignedIntegerValue;
    // No display link, frame timer or per-token work. Only a new completed answer or page draws.
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSUInteger next = start;
        CMSampleBufferRef frame = NRCreateFrame(text, start, &next);
        dispatch_async(dispatch_get_main_queue(), ^{
            if (active == self && self.generation == generation) {
                if (!frame || !self.video.preventsCapture) {
                    [self finish:YES];
                } else {
                    [self.video flushAndRemoveImage];
                    [self.video enqueueSampleBuffer:frame];
                    self.next = next;
                    self.markerReady = !verified;
                }
            }
            if (frame) CFRelease(frame);
        });
    });
}
- (void)keyDown:(NSEvent *)event {
    if (event.keyCode == 53 || (event.keyCode == 35 &&
        (event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift)) ==
        (NSEventModifierFlagCommand | NSEventModifierFlagShift))) {
        [self finish:NO];
    } else if (!self.verified && [self canConfirm] &&
        event.keyCode == 36 && (event.modifierFlags & NSEventModifierFlagDeviceIndependentFlagsMask) == NSEventModifierFlagCommand) {
        self.verified = YES;
        [self render];
    } else if (self.verified && event.keyCode == 124 && self.next > self.pages.lastObject.unsignedIntegerValue && self.next < self.body.length) {
        [self.pages addObject:@(self.next)];
        [self render];
    } else if (self.verified && event.keyCode == 123 && self.pages.count > 1) {
        [self.pages removeLastObject];
        [self render];
    } else {
        [super keyDown:event];
    }
}
- (void)mouseDown:(NSEvent *)event { [self.window makeFirstResponder:self]; }
@end

bool nr_reader_open(void *webview, void *context, ReaderClosed closed) {
    NSView *browser = (__bridge NSView *)webview;
    NSView *parent = browser.superview;
    NSWindow *window = browser.window;
    if (active || !parent || !window || browser.hidden || !window.isVisible) return false;
    NRReader *view = [[NRReader alloc] initWithFrame:browser.frame];
    AVSampleBufferDisplayLayer *video = [AVSampleBufferDisplayLayer layer];
    video.preventsCapture = YES;
    if (!video.preventsCapture) return false;
    view.wantsLayer = YES;
    view.layer = video;
    view.video = video;
    view.browser = browser;
    view.pages = [NSMutableArray arrayWithObject:@0];
    view.body = @"Waiting for a completed answer.\n\nEsc hides the panel. Restore after sharing with ⌘⇧Space.";
    view.context = context;
    view.closed = closed;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    active = view;
    [parent addSubview:view positioned:NSWindowAbove relativeTo:browser];
    browser.hidden = YES;
    [window makeFirstResponder:view];
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSString *name in @[NSWindowDidMoveNotification, NSWindowDidResizeNotification,
            NSWindowDidChangeScreenNotification, NSWindowDidChangeBackingPropertiesNotification,
            NSWindowDidMiniaturizeNotification]) {
        [center addObserver:view selector:@selector(reset:) name:name object:window];
    }
    [center addObserver:view selector:@selector(reset:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    [center addObserver:view selector:@selector(closing:) name:NSWindowWillCloseNotification object:window];
    [center addObserver:view selector:@selector(visibilityChanged:) name:NSWindowDidChangeOcclusionStateNotification object:window];
    [center addObserver:view selector:@selector(failed:) name:AVSampleBufferDisplayLayerFailedToDecodeNotification object:video];
    [NSWorkspace.sharedWorkspace.notificationCenter addObserver:view selector:@selector(reset:)
        name:NSWorkspaceWillSleepNotification object:nil];
    [view render];
    return true;
}
void nr_reader_update(void *webview, const uint8_t *bytes, size_t length) {
    NRReader *reader = active;
    if (!reader || reader.browser != (__bridge NSView *)webview) return;
    NSString *text = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    reader.body = [@"Latest completed answer   ·   ← → pages   ·   Esc hide\n\n" stringByAppendingString:text ?: @""];
    reader.pages = [NSMutableArray arrayWithObject:@0];
    reader.next = 0;
    if (reader.verified) [reader render];
}
