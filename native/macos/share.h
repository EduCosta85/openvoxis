#import <ApplicationServices/ApplicationServices.h>

static id ov_attribute(AXUIElementRef node, CFStringRef attr) {
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(node, attr, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}

// Only inspect the selected Teams window. Ambiguous titles never authorize capture.
static char *ov_share(SCWindow *window, BOOL region) {
    NSString *bundle = window.owningApplication.bundleIdentifier.lowercaseString;
    if (!AXIsProcessTrusted() || !([bundle isEqual:@"com.microsoft.teams2"] ||
        [bundle isEqual:@"com.microsoft.teams"])) return NULL;
    AXUIElementRef application = AXUIElementCreateApplication(window.owningApplication.processID);
    AXUIElementSetMessagingTimeout(application, 0.25);
    NSArray *windows = ov_attribute(application,kAXWindowsAttribute);
    CFRelease(application);
    id selected = nil;
    for (id candidate in windows) {
        AXUIElementRef node = (__bridge AXUIElementRef)candidate;
        if ([ov_attribute(node,kAXTitleAttribute) isEqual:window.title]) {
            if (selected) return NULL;
            selected = candidate;
        }
    }
    if (!selected) return NULL;
    NSMutableArray *queue = [NSMutableArray arrayWithObject:selected];
    NSTimeInterval deadline = NSProcessInfo.processInfo.systemUptime + 3.0;
    NSArray *match = nil;
    NSMutableSet *seen = [NSMutableSet set];
    for (NSUInteger i=0; i<queue.count; ++i) {
        if (i>=1500) return strdup("");
        if (NSProcessInfo.processInfo.systemUptime > deadline) return strdup("");
        AXUIElementRef node = (__bridge AXUIElementRef)queue[i];
        NSString *role = ov_attribute(node,kAXRoleAttribute);
        for (NSString *attribute in @[@"AXTitle",@"AXDescription"]) {
            NSString *label = ov_attribute(node,(__bridge CFStringRef)attribute);
            if (![label isKindOfClass:NSString.class]) continue;
            label = [label stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
            if (!region && [role isEqual:@"AXButton"] && ([label isEqual:@"Stop sharing"] ||
               [label isEqual:@"Parar de compartilhar"] || [label isEqual:@"Parar compartilhamento"])) return strdup("you");
            for (NSString *prefix in @[@"Content shared by ",@"Conteúdo compartilhado por "]) {
                if ([label hasPrefix:prefix] && label.length>prefix.length && label.length<160 &&
                    ([role isEqual:@"AXGroup"] || [role isEqual:@"AXImage"] || [role isEqual:@"AXWebArea"])) {
                    NSString *speaker = [label substringFromIndex:prefix.length];
                    if (!region) return strdup(speaker.UTF8String);
                    if ([seen containsObject:queue[i]]) continue;
                    if (match) return strdup("");
                    [seen addObject:queue[i]];
                    id pos = ov_attribute(node,kAXPositionAttribute);
                    id size = ov_attribute(node,kAXSizeAttribute);
                    CGRect box = CGRectZero, frame = window.frame;
                    if (!pos || !size || CFGetTypeID((__bridge CFTypeRef)pos)!=AXValueGetTypeID() ||
                        CFGetTypeID((__bridge CFTypeRef)size)!=AXValueGetTypeID() ||
                        !AXValueGetValue((__bridge AXValueRef)pos,kAXValueCGPointType,&box.origin) ||
                        !AXValueGetValue((__bridge AXValueRef)size,kAXValueCGSizeType,&box.size)) return strdup("");
                    match = @[speaker,@[@(frame.size.width),@(frame.size.height),
                        @(box.origin.x-frame.origin.x),@(box.origin.y-frame.origin.y),
                        @(box.size.width),@(box.size.height)]];
                }
            }
        }
        NSArray *children = ov_attribute(node,kAXChildrenAttribute);
        if ([children isKindOfClass:NSArray.class]) {
            if (region && queue.count+children.count>1500) return strdup("");
            if (queue.count<1500) [queue addObjectsFromArray:children];
        }
    }
    if (match) {
        NSData *json = [NSJSONSerialization dataWithJSONObject:match options:0 error:NULL];
        if (json) return strdup([[[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding] UTF8String]);
    }
    return strdup("");
}
