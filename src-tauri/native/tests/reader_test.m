#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import "../reader_frame.h"
#include <assert.h>

extern bool nr_reader_open(void *, void *, void (*)(void *, bool));
extern void nr_reader_update(void *, const uint8_t *, size_t);

static void closed(void *context, bool failed) {
    assert(!failed);
    ++*(NSUInteger *)context;
}

static void testPages(void) {
    NSString *text = [@"A synthetic meeting question and answer.\n" stringByPaddingToLength:6400
        withString:@"A second synthetic sentence.\n" startingAtIndex:0];
    NSUInteger offset = 0, pages = 0;
    while (offset < text.length) {
        NSUInteger next = 0;
        CMSampleBufferRef sample = NRCreateFrame(text, offset, &next);
        assert(sample && CMSampleBufferDataIsReady(sample));
        assert(next > offset && next <= text.length);
        assert(CVPixelBufferGetPixelFormatType(CMSampleBufferGetImageBuffer(sample)) == kCVPixelFormatType_32BGRA);
        CFRelease(sample);
        offset = next;
        pages++;
    }
    assert(pages > 1);
    assert(!NRCreateFrame(text, text.length + 1, &offset));
}

static void testWindow(void) {
    [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(20, 20, 420, 540)
        styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
    NSView *webview = [[NSView alloc] initWithFrame:window.contentView.bounds];
    [window.contentView addSubview:webview];
    NSUInteger calls = 0;
    void *handle = (__bridge void *)webview;
    assert(!nr_reader_open(handle, &calls, closed));
    [window orderFront:nil];
    assert(nr_reader_open(handle, &calls, closed));
    assert(webview.hidden && !nr_reader_open(handle, &calls, closed));
    NSView *surface = window.contentView.subviews.lastObject;
    AVSampleBufferDisplayLayer *layer = (AVSampleBufferDisplayLayer *)surface.layer;
    assert([layer isKindOfClass:AVSampleBufferDisplayLayer.class] && layer.preventsCapture);
    nr_reader_update(handle, (const uint8_t *)"synthetic answer", 16);
    assert(![[surface valueForKey:@"verified"] boolValue]);
    // Even a previously verified reader must return to the synthetic marker on a display change.
    [surface setValue:@YES forKey:@"verified"];
    [NSNotificationCenter.defaultCenter postNotificationName:NSWindowDidChangeScreenNotification object:window];
    assert(![[surface valueForKey:@"verified"] boolValue]);
    [NSNotificationCenter.defaultCenter postNotificationName:NSWindowWillCloseNotification object:window];
    assert(calls == 1 && !window.isVisible && !webview.hidden && !surface.superview);
    [window orderOut:nil];
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        testPages();
        if (argc > 1 && strcmp(argv[1], "--window") == 0) testWindow();
        puts("Native reader checks passed");
    }
}
