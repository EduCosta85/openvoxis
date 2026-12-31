// No live accessibility queries, capture permissions, or external meeting needed.
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import "../native/macos/share.h"

static id readFixture(AXUIElementRef node, CFStringRef attr) {
    NSDictionary *properties = (__bridge NSDictionary *)node;
    return properties[(__bridge NSString *)attr];
}

static NSString *probe(NSArray *children, BOOL region) {
    NSDictionary *window = @{@"AXTitle":@"Demo", @"AXChildren":children};
    char *value = ov_share_signal(@[window], @"Demo", CGRectMake(-1600,-80,1200,800), region, readFixture);
    if (!value) return nil;
    NSString *result = [NSString stringWithUTF8String:value];
    free(value);
    return result;
}

int main(void) {
    @autoreleasepool {
        CGPoint position = {-1480,0};
        CGSize size = {960,640};
        for (NSString *label in @[@"Content shared by Sam", @"Conteúdo compartilhado por Sam"]) {
            NSDictionary *area = @{
                @"AXRole":@"AXGroup", @"AXTitle":label, @"AXDescription":label,
                @"AXPosition":CFBridgingRelease(AXValueCreate(kAXValueCGPointType,&position)),
                @"AXSize":CFBridgingRelease(AXValueCreate(kAXValueCGSizeType,&size))
            };
            assert([probe(@[area], NO) isEqual:@"Sam"]);
            NSData *json = [probe(@[area], YES) dataUsingEncoding:NSUTF8StringEncoding];
            NSArray *match = [NSJSONSerialization JSONObjectWithData:json options:0 error:NULL];
            NSArray *expected = @[@"Sam", @[@1200,@800,@120,@80,@960,@640]];
            assert([match isEqual:expected]);
            NSMutableDictionary *other = area.mutableCopy;
            assert([probe((@[area,other]), YES) isEqual:@""]);
            other[@"AXDescription"] = @"Content shared by Jo";
            assert([probe(@[other], YES) isEqual:@""]);
            [other removeObjectForKey:@"AXSize"];
            assert([probe(@[other], YES) isEqual:@""]);
        }
        NSDictionary *stop = @{@"AXRole":@"AXButton", @"AXTitle":@"Parar de compartilhar"};
        assert([probe(@[stop], NO) isEqual:@"you"]);
        assert([probe(@[stop], YES) isEqual:@""]);
        assert([probe(@[], NO) isEqual:@""]);
        NSDictionary *candidate = @{@"AXTitle":@"Demo"};
        NSArray *ambiguous = @[candidate,candidate];
        assert(!ov_share_signal(ambiguous,@"Demo",CGRectZero,YES,readFixture));
    }
    return 0;
}
