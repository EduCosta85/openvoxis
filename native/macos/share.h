#import <ApplicationServices/ApplicationServices.h>

static id ov_attribute(AXUIElementRef node, CFStringRef attr) {
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(node, attr, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}

// Only inspect the selected Teams window. Ambiguous titles never authorize capture.
static char *ov_share(SCWindow *window) {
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
    for (NSUInteger i=0; i<queue.count && i<1500; ++i) {
        if (NSProcessInfo.processInfo.systemUptime > deadline) return strdup("");
        AXUIElementRef node = (__bridge AXUIElementRef)queue[i];
        NSString *role = ov_attribute(node,kAXRoleAttribute);
        for (NSString *attribute in @[@"AXTitle",@"AXDescription"]) {
            NSString *label = ov_attribute(node,(__bridge CFStringRef)attribute);
            if (![label isKindOfClass:NSString.class]) continue;
            label = [label stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
            if ([role isEqual:@"AXButton"] && ([label isEqual:@"Stop sharing"] ||
               [label isEqual:@"Parar de compartilhar"] || [label isEqual:@"Parar compartilhamento"])) return strdup("you");
            for (NSString *prefix in @[@"Content shared by ",@"Conteúdo compartilhado por "]) {
                if ([label hasPrefix:prefix] && label.length>prefix.length && label.length<160 &&
                    ([role isEqual:@"AXGroup"] || [role isEqual:@"AXImage"] || [role isEqual:@"AXWebArea"])) {
                    return strdup([[label substringFromIndex:prefix.length] UTF8String]);
                }
            }
        }
        NSArray *children = ov_attribute(node,kAXChildrenAttribute);
        if ([children isKindOfClass:NSArray.class] && queue.count<1500)
            [queue addObjectsFromArray:children];
    }
    return strdup("");
}
