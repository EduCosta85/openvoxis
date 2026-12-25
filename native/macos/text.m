#include <unistd.h>
#import <Vision/Vision.h>
#import <Foundation/Foundation.h>
char *ov_read(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithURL:url options:@{}];
        VNRecognizeTextRequest *request = [VNRecognizeTextRequest new];
        request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
        if (![handler performRequests:@[request] error:nil]) return NULL;
        NSMutableArray *lines = [NSMutableArray array];
        for (VNRecognizedTextObservation *item in request.results) {
            VNRecognizedText *candidate = [item topCandidates:1].firstObject;
            if (candidate) [lines addObject:candidate.string];
        }
        return strdup([[lines componentsJoinedByString:@"\n"] UTF8String]);
    }
}
void ov_release(char *text) { free(text); }

#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <AppKit/AppKit.h>
#import "share.h"

// Called from the blocking pool, never from the AppKit event loop.
char *ov_windows(const char *selection, const char *destination, const uint8_t *margins) {
    @autoreleasepool {
        if (@available(macOS 14.0, *)) {
            NSString *target = selection ? [NSString stringWithUTF8String:selection] : nil;
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            __block SCShareableContent *content = nil;
            [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES completionHandler:^(SCShareableContent *value, NSError *error) {
                content = error ? nil : value;
                dispatch_semaphore_signal(done);
            }];
            if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 8*NSEC_PER_SEC)) || !content) return NULL;
            NSMutableArray *choices = [NSMutableArray array];
            for (SCWindow *w in content.windows) {
                SCRunningApplication *app = w.owningApplication;
                if (!app || w.windowLayer != 0 || !w.title.length || app.processID == getpid() ||
                    w.frame.size.width < 240 || w.frame.size.height < 120) continue;
                NSString *key = [NSString stringWithFormat:@"%d/%u", app.processID, w.windowID];
                if (!target) {
                    [choices addObject:@[key, [NSString stringWithFormat:@"%@ · %@", app.applicationName, w.title]]];
                    continue;
                }
                if (![target isEqualToString:key]) continue;
                if (!destination) return ov_share(w, margins != NULL);
                SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:w];
                SCStreamConfiguration *config = [SCStreamConfiguration new];
                double scale = MIN(1., 1920./MAX(w.frame.size.width,w.frame.size.height));
                config.width = w.frame.size.width * scale;
                config.height = w.frame.size.height * scale;
                config.showsCursor = NO;
                config.ignoreShadowsSingleWindow = YES;
                if (!margins) return NULL;
                const int left=margins[0], top=margins[1], right=margins[2], bottom=margins[3];
                __block NSData *png = nil;
                [SCScreenshotManager captureImageWithFilter:filter configuration:config completionHandler:^(CGImageRef image, NSError *error) {
                    if (image && !error) {
                        const size_t w=CGImageGetWidth(image), h=CGImageGetHeight(image);
                        CGRect bounds=CGRectMake((w*left+99)/100,(h*top+99)/100,
                            w*(100-right)/100-(w*left+99)/100,h*(100-bottom)/100-(h*top+99)/100);
                        CGImageRef cut=CGImageCreateWithImageInRect(image,bounds);
                        if (cut) {
                            NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc] initWithCGImage:cut];
                            png = [bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
                            CGImageRelease(cut);
                        }
                    }
                    dispatch_semaphore_signal(done);
                }];
                if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 8*NSEC_PER_SEC)) ||
                    ![png writeToFile:[NSString stringWithUTF8String:destination] atomically:YES]) return NULL;
                return strdup("[]");
            }
            if (target) return NULL;
            NSData *data = [NSJSONSerialization dataWithJSONObject:choices options:0 error:nil];
            return strdup([[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] UTF8String]);
        }
        return NULL;
    }
}

#import <CoreAudio/CoreAudio.h>
int ov_teams_input(void) {
    @autoreleasepool {
        if (@available(macOS 14.2, *)) {
            AudioObjectPropertyAddress list = {kAudioHardwarePropertyProcessObjectList,kAudioObjectPropertyScopeGlobal,kAudioObjectPropertyElementMain};
            AudioObjectPropertyAddress input = {kAudioProcessPropertyIsRunningInput,kAudioObjectPropertyScopeGlobal,kAudioObjectPropertyElementMain};
            AudioObjectPropertyAddress bundle = {kAudioProcessPropertyBundleID,kAudioObjectPropertyScopeGlobal,kAudioObjectPropertyElementMain};
            UInt32 bytes = 0;
            if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject,&list,0,NULL,&bytes) || !bytes) return 0;
            NSMutableData *buffer = [NSMutableData dataWithLength:bytes];
            AudioObjectID *ids = buffer.mutableBytes;
            if (AudioObjectGetPropertyData(kAudioObjectSystemObject,&list,0,NULL,&bytes,ids)) return 0;
            for (size_t i=0;i<bytes/sizeof(AudioObjectID);i++) {
                UInt32 active = 0, size = sizeof(active);
                if (AudioObjectGetPropertyData(ids[i],&input,0,NULL,&size,&active) || !active) continue;
                CFStringRef value = NULL;
                size = sizeof(value);
                if (AudioObjectGetPropertyData(ids[i],&bundle,0,NULL,&size,&value) || !value) continue;
                NSString *name = [CFBridgingRelease(value) lowercaseString];
                for (NSString *idPrefix in @[@"com.microsoft.teams2", @"com.microsoft.teams"]) {
                    if ([name isEqualToString:idPrefix] || [name hasPrefix:[idPrefix stringByAppendingString:@"."]]) return 1;
                }
            }
        }
        return 0;
    }
}

#import <AVFoundation/AVFoundation.h>
// Query only. The user decides when to start capture and grant access.
int ov_capture_access(void) {
    int flags = (CGPreflightScreenCaptureAccess() ? 4 : 0) | (AXIsProcessTrusted() ? 8 : 0);
    switch ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]) {
        case AVAuthorizationStatusAuthorized: return flags | 1;
        case AVAuthorizationStatusDenied: return flags | 2;
        case AVAuthorizationStatusRestricted: return flags | 3;
        default: return flags;
    }
}

// Check the Teams process directly, without requesting Apple Events access
// to System Events or exposing the contents of other applications to Rust.
static BOOL ov_meeting_title(NSString *title) {
    if (![title isKindOfClass:NSString.class]) return NO;
    for (NSString *marker in @[@"Meeting", @"Reunião", @"Call with", @"Chamada com"]) {
        if ([title localizedCaseInsensitiveContainsString:marker]) return YES;
    }
    return NO;
}

int ov_teams_windows(void) {
    @autoreleasepool {
        int result = 0;
        for (NSString *bundle in @[@"com.microsoft.teams2", @"com.microsoft.teams"]) {
            for (NSRunningApplication *app in [NSRunningApplication runningApplicationsWithBundleIdentifier:bundle]) {
                if (app.terminated) continue;
                if (!AXIsProcessTrusted()) return -1;
                AXUIElementRef process = AXUIElementCreateApplication(app.processIdentifier);
                AXUIElementSetMessagingTimeout(process, 0.35);
                NSArray *windows = ov_attribute(process, kAXWindowsAttribute);
                CFRelease(process);
                if (![windows isKindOfClass:NSArray.class]) {
                    result = -2;
                    continue;
                }
                for (id window in windows) {
                    AXUIElementRef node = (__bridge AXUIElementRef)window;
                    NSString *title = ov_attribute(node,kAXTitleAttribute);
                    if (ov_meeting_title(title)) return 1;
                }
            }
        }
        return result;
    }
}
