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
