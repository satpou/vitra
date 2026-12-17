#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// WebKit stops drawing and running a window it believes is hidden (covered, closed, another
// Space). The player must keep noticing song ends, and --screenshot must get a painted frame.
// App Nap is held off too; the Mac may still go to sleep.
void vitra_macos_keep_drawing(void *webview_ptr) {
    if (!webview_ptr) return;
    WKWebView *wv = (__bridge WKWebView *)webview_ptr;
    SEL off = NSSelectorFromString(@"_setWindowOcclusionDetectionEnabled:");
    if ([wv respondsToSelector:off]) {
        void (*send)(id, SEL, BOOL) = (void (*)(id, SEL, BOOL))[wv methodForSelector:off];
        send(wv, off, NO);
    }
    static id activity = nil;
    activity = [[NSProcessInfo processInfo]
        beginActivityWithOptions:NSActivityUserInitiatedAllowingIdleSystemSleep
                          reason:@"music playback"];
    (void)activity; // held until the app exits
}

// A frame that was never painted is one flat colour.
static BOOL vitra_is_blank(NSBitmapImageRep *rep) {
    NSColor *first = [rep colorAtX:0 y:0];
    for (NSInteger y = 0; y < rep.pixelsHigh; y += 40) {
        for (NSInteger x = 0; x < rep.pixelsWide; x += 40) {
            if (![[rep colorAtX:x y:y] isEqual:first]) return NO;
        }
    }
    return YES;
}

void vitra_macos_capture_webview(void *webview_ptr, const char *path_utf8, void (*done_cb)(int32_t)) {
    if (!webview_ptr || !path_utf8 || !done_cb) {
        fprintf(stderr, "[vitra_shot] null arg\n");
        if (done_cb) done_cb(0);
        return;
    }
    char *path_copy = strdup(path_utf8);
    WKWebView *wv = (__bridge WKWebView *)webview_ptr;
    dispatch_async(dispatch_get_main_queue(), ^{
        [wv layoutSubtreeIfNeeded];
        WKSnapshotConfiguration *cfg = [[WKSnapshotConfiguration alloc] init];
        [wv takeSnapshotWithConfiguration:cfg completionHandler:^(NSImage *image, NSError *error) {
            int32_t ok = 0;
            if (error) {
                fprintf(stderr, "[vitra_shot] snapshot error: %s\n", [[error localizedDescription] UTF8String]);
            }
            if (image && !error) {
                NSData *tiff = [image TIFFRepresentation];
                if (tiff) {
                    NSBitmapImageRep *rep = [NSBitmapImageRep imageRepWithData:tiff];
                    if (rep && !vitra_is_blank(rep)) {
                        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                        if (png) {
                            NSString *dest = [NSString stringWithUTF8String:path_copy];
                            NSString *dir = [dest stringByDeletingLastPathComponent];
                            if (dir.length > 0) {
                                [[NSFileManager defaultManager] createDirectoryAtPath:dir
                                                          withIntermediateDirectories:YES
                                                                           attributes:nil
                                                                                error:nil];
                            }
                            if ([png writeToFile:dest atomically:YES]) {
                                ok = 1;
                            } else {
                                fprintf(stderr, "[vitra_shot] writeToFile failed: %s\n", path_copy);
                            }
                        }
                    }
                }
            } else if (!image) {
                fprintf(stderr, "[vitra_shot] image nil\n");
            }
            free(path_copy);
            done_cb(ok);
        }];
    });
}
