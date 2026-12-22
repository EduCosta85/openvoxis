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
            if (@available(macOS 14.0, *)) {
                input.voiceProcessingOtherAudioDuckingConfiguration =
                    (AVAudioVoiceProcessingOtherAudioDuckingConfiguration){NO, AVAudioVoiceProcessingOtherAudioDuckingLevelMin};
            }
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
        id session = (__bridge_transfer id)pointer;
        (void)session;
    }
}

#import <CoreAudio/CoreAudio.h>
#import <CoreAudio/AudioHardwareTapping.h>
#import <CoreAudio/CATapDescription.h>

// Duplex devices expose a microphone as their input. Use a process tap
// instead of reading that input as if it were the output mix.
API_AVAILABLE(macos(14.2))
@interface OVMixSession : NSObject
@property AudioObjectID tap;
@property AudioObjectID device;
@property AudioDeviceIOProcID proc;
@end

@implementation OVMixSession
- (void)dealloc {
    if (_proc) {
        AudioDeviceStop(_device, _proc);
        AudioDeviceDestroyIOProcID(_device, _proc);
    }
    if (_device) AudioHardwareDestroyAggregateDevice(_device);
    if (_tap) AudioHardwareDestroyProcessTap(_tap);
}
@end

void *ov_mix_start(void *context, Receiver receiver, ReleaseContext releaseContext) {
    @autoreleasepool {
        OVInputBridge *bridge = [OVInputBridge new];
        bridge.context = context;
        bridge.releaseContext = releaseContext;
        bridge.receiver = receiver;
        if (@available(macOS 14.2, *)) {
            OVMixSession *session = [OVMixSession new];
            CATapDescription *mix = [[CATapDescription alloc] initMonoGlobalTapButExcludeProcesses:@[]];
            mix.privateTap = YES;
            mix.name = @"OpenVoxis system audio";
            AudioObjectID tap = 0, device = 0;
            if (AudioHardwareCreateProcessTap(mix, &tap)) return NULL;
            session.tap = tap;
            AudioObjectPropertyAddress addr = {kAudioTapPropertyFormat, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
            AudioStreamBasicDescription fmt = {0};
            UInt32 size = sizeof(fmt);
            if (AudioObjectGetPropertyData(tap, &addr, 0, NULL, &size, &fmt) ||
                fmt.mFormatID != kAudioFormatLinearPCM || !(fmt.mFormatFlags & kAudioFormatFlagIsFloat) ||
                fmt.mChannelsPerFrame != 1 || fmt.mBitsPerChannel != 32 || !fmt.mSampleRate) return NULL;
            NSDictionary *config = @{
                @kAudioAggregateDeviceNameKey: mix.name,
                @kAudioAggregateDeviceUIDKey: NSUUID.UUID.UUIDString,
                @kAudioAggregateDeviceIsPrivateKey: @YES,
                @kAudioAggregateDeviceTapAutoStartKey: @YES,
                @kAudioAggregateDeviceTapListKey: @[@{@kAudioSubTapUIDKey: mix.UUID.UUIDString}]
            };
            if (AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)config, &device)) return NULL;
            session.device = device;
            AudioDeviceIOProcID proc = NULL;
            if (AudioDeviceCreateIOProcIDWithBlock(&proc, device, NULL,
                ^(const AudioTimeStamp *now, const AudioBufferList *in, const AudioTimeStamp *time,
                  AudioBufferList *out, const AudioTimeStamp *end) {
                    (void)now; (void)time; (void)out; (void)end;
                    if (!in || !in->mNumberBuffers) return;
                    AudioBuffer b = in->mBuffers[0];
                    if (b.mData && b.mNumberChannels == 1)
                        bridge.receiver(bridge.context, b.mData, b.mDataByteSize / sizeof(float), fmt.mSampleRate);
                })) return NULL;
            session.proc = proc;
            if (AudioDeviceStart(device, proc)) return NULL;
            return (__bridge_retained void *)session;
        }
        return NULL;
    }
}
