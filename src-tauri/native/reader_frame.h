#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>

// Returns a retained, display-immediately video frame. offset and next use UTF-16 indices.
CMSampleBufferRef NRCreateFrame(NSString *text, NSUInteger offset, NSUInteger *next);
