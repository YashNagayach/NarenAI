#import "reader_frame.h"
#import <CoreText/CoreText.h>
#import <CoreVideo/CoreVideo.h>

CMSampleBufferRef NRCreateFrame(NSString *text, NSUInteger offset, NSUInteger *next) {
    if (offset > text.length) return NULL;
    const size_t width = 720, height = 900;
    CVPixelBufferRef pixels = NULL;
    NSDictionary *attributes = @{ (id)kCVPixelBufferIOSurfacePropertiesKey: @{} };
    if (CVPixelBufferCreate(NULL, width, height, kCVPixelFormatType_32BGRA,
                            (__bridge CFDictionaryRef)attributes, &pixels) != kCVReturnSuccess &&
        CVPixelBufferCreate(NULL, width, height, kCVPixelFormatType_32BGRA, NULL, &pixels) != kCVReturnSuccess) {
        return NULL;
    }
    if (CVPixelBufferLockBaseAddress(pixels, 0) != kCVReturnSuccess) {
        CVPixelBufferRelease(pixels);
        return NULL;
    }
    CGColorSpaceRef colors = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(CVPixelBufferGetBaseAddress(pixels), width, height, 8,
        CVPixelBufferGetBytesPerRow(pixels), colors, kCGBitmapByteOrder32Little | kCGImageAlphaNoneSkipFirst);
    CGColorSpaceRelease(colors);
    if (ctx) {
        CGContextSetRGBFillColor(ctx, 0.06, 0.07, 0.09, 1);
        CGContextFillRect(ctx, CGRectMake(0, 0, width, height));
        CTFontRef font = CTFontCreateUIFontForLanguage(kCTFontUIFontSystem, 28, NULL);
        NSDictionary *style = @{ (id)kCTFontAttributeName: (__bridge id)font,
            (id)kCTForegroundColorAttributeName: (__bridge id)CGColorGetConstantColor(kCGColorWhite) };
        NSAttributedString *body = [[NSAttributedString alloc] initWithString:text attributes:style];
        CTFramesetterRef setter = CTFramesetterCreateWithAttributedString((__bridge CFAttributedStringRef)body);
        CGPathRef path = CGPathCreateWithRect(CGRectMake(28, 28, width - 56, height - 56), NULL);
        CTFrameRef frame = CTFramesetterCreateFrame(setter, CFRangeMake((CFIndex)offset, 0), path, NULL);
        CTFrameDraw(frame, ctx);
        *next = offset + (NSUInteger)CTFrameGetVisibleStringRange(frame).length;
        CFRelease(frame);
        CGPathRelease(path);
        CFRelease(setter);
        CFRelease(font);
        CGContextRelease(ctx);
    }
    CVPixelBufferUnlockBaseAddress(pixels, 0);
    CMVideoFormatDescriptionRef format = NULL;
    CMSampleBufferRef sample = NULL;
    if (ctx && CMVideoFormatDescriptionCreateForImageBuffer(NULL, pixels, &format) == noErr) {
        CMSampleTimingInfo timing = { kCMTimeInvalid, kCMTimeZero, kCMTimeInvalid };
        if (CMSampleBufferCreateReadyWithImageBuffer(NULL, pixels, format, &timing, &sample) == noErr) {
            CFArrayRef attachments = CMSampleBufferGetSampleAttachmentsArray(sample, true);
            CFMutableDictionaryRef first = (CFMutableDictionaryRef)CFArrayGetValueAtIndex(attachments, 0);
            CFDictionarySetValue(first, kCMSampleAttachmentKey_DisplayImmediately, kCFBooleanTrue);
        }
        CFRelease(format);
    }
    CVPixelBufferRelease(pixels);
    return sample;
}
