#import <ApplicationServices/ApplicationServices.h>

static id ov_attribute(AXUIElementRef node, CFStringRef attr) {
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(node, attr, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}

// The reader is injected so the same selection logic runs against synthetic AX trees.
static char *ov_share_signal(NSArray *windows, NSString *title, CGRect frame, BOOL region,
                             id (*attributeFor)(AXUIElementRef, CFStringRef)) {
    if (!title.length) return NULL;
    id selected = nil;
    for (id candidate in windows) {
        AXUIElementRef node = (__bridge AXUIElementRef)candidate;
        if ([attributeFor(node,kAXTitleAttribute) isEqual:title]) {
            if (selected) return NULL;
            selected = candidate;
        }
    }
    if (!selected) return NULL;
    NSMutableArray *queue = [NSMutableArray arrayWithObject:selected];
    NSTimeInterval deadline = NSProcessInfo.processInfo.systemUptime + 3.0;
    NSArray *match = nil;
    id matchedNode = nil;
    for (NSUInteger i=0; i<queue.count; ++i) {
        if (i>=1500) return strdup("");
        if (NSProcessInfo.processInfo.systemUptime > deadline) return strdup("");
        AXUIElementRef node = (__bridge AXUIElementRef)queue[i];
        NSString *role = attributeFor(node,kAXRoleAttribute);
        for (NSString *attribute in @[@"AXTitle",@"AXDescription"]) {
            NSString *label = attributeFor(node,(__bridge CFStringRef)attribute);
            if (![label isKindOfClass:NSString.class]) continue;
            label = [label stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
            if (!region && [role isEqual:@"AXButton"] && ([label isEqual:@"Stop sharing"] ||
               [label isEqual:@"Parar de compartilhar"] || [label isEqual:@"Parar compartilhamento"])) return strdup("you");
            for (NSString *prefix in @[@"Content shared by ",@"Conteúdo compartilhado por "]) {
                if ([label hasPrefix:prefix] && label.length>prefix.length && label.length<160 &&
                    ([role isEqual:@"AXGroup"] || [role isEqual:@"AXImage"] || [role isEqual:@"AXWebArea"])) {
                    NSString *speaker = [label substringFromIndex:prefix.length];
                    if (!region) return strdup(speaker.UTF8String);
                    if (match) {
                        if (matchedNode == queue[i] && [match[0] isEqual:speaker]) continue;
                        return strdup("");
                    }
                    matchedNode = queue[i];
                    id pos = attributeFor(node,kAXPositionAttribute);
                    id size = attributeFor(node,kAXSizeAttribute);
                    CGRect box = CGRectZero;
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
        NSArray *children = attributeFor(node,kAXChildrenAttribute);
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

// Only inspect the selected Teams window. Ambiguous titles never authorize capture.
static char *ov_share(SCWindow *window, BOOL region) {
    NSString *bundle = window.owningApplication.bundleIdentifier.lowercaseString;
    if (!AXIsProcessTrusted() || !([bundle isEqual:@"com.microsoft.teams2"] ||
        [bundle isEqual:@"com.microsoft.teams"])) return NULL;
    AXUIElementRef application = AXUIElementCreateApplication(window.owningApplication.processID);
    AXUIElementSetMessagingTimeout(application, 0.25);
    NSArray *windows = ov_attribute(application,kAXWindowsAttribute);
    CFRelease(application);
    return ov_share_signal(windows, window.title, window.frame, region, ov_attribute);
}
