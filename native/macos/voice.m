#import <AVFoundation/AVFoundation.h>

typedef void (*Receiver)(void *, const float *, uint32_t, uint32_t);
typedef void (*ReleaseContext)(void *);

@interface OVInputBridge : NSObject
@property (nonatomic) void *context;
@property (nonatomic) ReleaseContext releaseContext;
@property (nonatomic) Receiver receiver;
@end

@implementation OVInputBridge
- (void)dealloc {
    if (_releaseContext) _releaseContext(_context);
}
@end

@interface OVVoiceSession : NSObject
@property (nonatomic,strong) AVAudioEngine *engine;
@property (nonatomic,strong) id observer;
@property (nonatomic) BOOL installed;
@end

@implementation OVVoiceSession
- (void)dealloc {
    if (_observer) [NSNotificationCenter.defaultCenter removeObserver:_observer];
    [_engine stop];
    if (_installed) [_engine.inputNode removeTapOnBus:0];
}
@end

void *ov_voice_start(void *context, Receiver receiver, ReleaseContext releaseContext) {
    @autoreleasepool {
        OVInputBridge *bridge = [OVInputBridge new];
        bridge.context = context;
        bridge.receiver = receiver;
        bridge.releaseContext = releaseContext;
        @try {
            OVVoiceSession *session = [OVVoiceSession new];
            AVAudioEngine *engine = [AVAudioEngine new];
            session.engine = engine;
            AVAudioInputNode *input = engine.inputNode;
            NSError *error = nil;
            if (![input setVoiceProcessingEnabled:YES error:&error]) return NULL;
            AVAudioFormat *format = [input outputFormatForBus:0];
            if (!format.channelCount || !format.sampleRate || format.isInterleaved ||
                format.commonFormat != AVAudioPCMFormatFloat32) return NULL;
            [input installTapOnBus:0 bufferSize:1024 format:nil
                block:^(AVAudioPCMBuffer *pcm, AVAudioTime *when) {
                    (void)when;
                    if (!pcm.frameLength) return;
                    if (!pcm.floatChannelData || pcm.format.isInterleaved || !pcm.format.sampleRate) {
                        bridge.receiver(bridge.context,NULL,0,0);
                        return;
                    }
                    bridge.receiver(bridge.context,pcm.floatChannelData[0],pcm.frameLength,(uint32_t)pcm.format.sampleRate);
                }];
            session.installed = YES;
            [engine prepare];
            if (![engine startAndReturnError:&error]) return NULL;
            session.observer = [NSNotificationCenter.defaultCenter
                addObserverForName:AVAudioEngineConfigurationChangeNotification object:engine queue:nil
                usingBlock:^(NSNotification *change) {
                    (void)change;
                    bridge.receiver(bridge.context,NULL,0,0);
                }];
            return (__bridge_retained void *)session;
        } @catch (NSException *exception) {
            (void)exception;
            return NULL;
        }
    }
}

void ov_voice_stop(void *pointer) {
    @autoreleasepool {
        OVVoiceSession *session = (__bridge_transfer OVVoiceSession *)pointer;
        (void)session;
    }
}
