#import <AVFoundation/AVFoundation.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <math.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void (*helpy_sck_audio_cb)(
    const float *samples,
    size_t len,
    double sample_rate,
    void *user_data
);

static void helpy_write_error(char *err_buf, size_t err_buf_len, const char *msg) {
    if (err_buf == NULL || err_buf_len == 0) {
        return;
    }
    if (msg == NULL) {
        err_buf[0] = '\0';
        return;
    }
    snprintf(err_buf, err_buf_len, "%s", msg);
}

@interface HelpySckStreamDelegate : NSObject <SCStreamOutput, SCStreamDelegate>
// Atomic (default) so the audio queue and the stopping thread never race on these.
@property(assign) helpy_sck_audio_cb callback;
@property(assign) void *userData;
@property(assign) BOOL active;
@end

static NSObject *g_sck_lock = nil;
static SCStream *g_sck_stream = nil;
static HelpySckStreamDelegate *g_sck_delegate = nil;
static dispatch_queue_t g_sck_queue = nil;
// Atomic so the audio queue can update it without taking g_sck_lock (which a
// draining thread may hold while waiting for that same queue).
static atomic_bool g_sck_running = false;
static BOOL g_sck_prompted_once = NO;
static BOOL g_mic_prompted_once = NO;
static atomic_bool g_sck_warned_unsupported_format = false;

// Blocks until every audio callback already queued has finished. Callers must not
// free the callback context before this returns. The queue is created once at load,
// so no lock is taken here (a callback may hold g_sck_lock while we wait on it).
static void helpy_sck_drain_audio_queue(void) {
    if (g_sck_queue != nil) {
        dispatch_sync(g_sck_queue, ^{});
    }
}

static void helpy_sck_stop_stream(SCStream *stream) {
    if (stream == nil) {
        return;
    }
    dispatch_semaphore_t stopSem = dispatch_semaphore_create(0);
    [stream stopCaptureWithCompletionHandler:^(NSError * _Nullable error) {
        (void)error;
        dispatch_semaphore_signal(stopSem);
    }];
    dispatch_semaphore_wait(
        stopSem,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(5 * NSEC_PER_SEC))
    );
}

// Marks the delegate inert first so late callbacks bail out without touching userData.
static void helpy_sck_detach_delegate(HelpySckStreamDelegate *delegate) {
    if (delegate == nil) {
        return;
    }
    delegate.active = NO;
    delegate.callback = NULL;
    delegate.userData = NULL;
}

int helpy_sck_preflight_access(void) {
    return CGPreflightScreenCaptureAccess() ? 1 : 0;
}

int helpy_sck_request_access_once(void) {
    if (CGPreflightScreenCaptureAccess()) {
        return 1;
    }
    if (g_sck_prompted_once) {
        return 0;
    }
    g_sck_prompted_once = YES;
    return CGRequestScreenCaptureAccess() ? 1 : 0;
}

int helpy_mic_auth_status(void) {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusAuthorized) {
        return 1;
    }
    if (status == AVAuthorizationStatusNotDetermined) {
        return 0;
    }
    return 2;
}

int helpy_mic_request_auth(void) {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusAuthorized) {
        return 1;
    }
    if (status != AVAuthorizationStatusNotDetermined) {
        return 2;
    }
    if (g_mic_prompted_once) {
        return 0;
    }
    g_mic_prompted_once = YES;
    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    __block BOOL grantedAccess = NO;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
        grantedAccess = granted;
        dispatch_semaphore_signal(sem);
    }];
    dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, 15LL * NSEC_PER_SEC));
    return grantedAccess ? 1 : 2;
}

__attribute__((constructor))
static void helpy_sck_init(void) {
    g_sck_lock = [[NSObject alloc] init];
    g_sck_queue = dispatch_queue_create("com.helpy.sck.audio", DISPATCH_QUEUE_SERIAL);
}

@implementation HelpySckStreamDelegate

- (void)stream:(SCStream *)stream
    didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer
                   ofType:(SCStreamOutputType)type {
    (void)stream;
    if (!self.active || self.callback == NULL || sampleBuffer == NULL) {
        return;
    }
    if (@available(macOS 13.0, *)) {
        if (type != SCStreamOutputTypeAudio) {
            return;
        }
    } else {
        return;
    }

    if (!CMSampleBufferIsValid(sampleBuffer) || !CMSampleBufferDataIsReady(sampleBuffer)) {
        return;
    }

    CMFormatDescriptionRef fmt = CMSampleBufferGetFormatDescription(sampleBuffer);
    if (fmt == NULL) {
        return;
    }
    const AudioStreamBasicDescription *asbd =
        CMAudioFormatDescriptionGetStreamBasicDescription(fmt);
    if (asbd == NULL) {
        return;
    }

    size_t bufferListSizeNeeded = 0;
    OSStatus status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
        sampleBuffer,
        &bufferListSizeNeeded,
        NULL,
        0,
        NULL,
        NULL,
        0,
        NULL
    );
    if (status != noErr || bufferListSizeNeeded == 0) {
        return;
    }

    AudioBufferList *abl = (AudioBufferList *)malloc(bufferListSizeNeeded);
    if (abl == NULL) {
        return;
    }

    CMBlockBufferRef blockBuffer = NULL;
    status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
        sampleBuffer,
        NULL,
        abl,
        bufferListSizeNeeded,
        NULL,
        NULL,
        kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment,
        &blockBuffer
    );
    if (status != noErr || abl->mNumberBuffers == 0) {
        if (blockBuffer != NULL) {
            CFRelease(blockBuffer);
        }
        free(abl);
        return;
    }

    helpy_sck_audio_cb cb = self.callback;
    void *userData = self.userData;
    if (cb == NULL) {
        // helpy_sck_stop detached the delegate while this buffer was in flight.
        if (blockBuffer != NULL) {
            CFRelease(blockBuffer);
        }
        free(abl);
        return;
    }
    const BOOL isFloat = (asbd->mFormatFlags & kAudioFormatFlagIsFloat) != 0;
    const BOOL isSignedInt = (asbd->mFormatFlags & kAudioFormatFlagIsSignedInteger) != 0;
    const BOOL isNonInterleaved = (asbd->mFormatFlags & kAudioFormatFlagIsNonInterleaved) != 0;
    const UInt32 bitsPerChannel = asbd->mBitsPerChannel;

    if (isFloat && bitsPerChannel == 32) {
        if (isNonInterleaved && abl->mNumberBuffers > 1) {
            size_t frames = abl->mBuffers[0].mDataByteSize / sizeof(float);
            if (frames > 0 && abl->mBuffers[0].mData != NULL) {
                float *mono = (float *)calloc(frames, sizeof(float));
                if (mono != NULL) {
                    UInt32 validChannels = 0;
                    for (UInt32 ch = 0; ch < abl->mNumberBuffers; ch++) {
                        if (abl->mBuffers[ch].mData != NULL &&
                            abl->mBuffers[ch].mDataByteSize >= frames * sizeof(float)) {
                            const float *chPtr = (const float *)abl->mBuffers[ch].mData;
                            for (size_t i = 0; i < frames; i++) {
                                mono[i] += chPtr[i];
                            }
                            validChannels++;
                        }
                    }
                    if (validChannels > 0) {
                        float scale = 1.0f / (float)validChannels;
                        for (size_t i = 0; i < frames; i++) {
                            mono[i] *= scale;
                        }
                        cb(mono, frames, asbd->mSampleRate, userData);
                    }
                    free(mono);
                }
            }
        } else {
            const AudioBuffer *buf = &abl->mBuffers[0];
            if (buf->mData != NULL && buf->mDataByteSize >= sizeof(float)) {
                UInt32 channels = buf->mNumberChannels > 0 ? buf->mNumberChannels : 1;
                size_t totalFloats = buf->mDataByteSize / sizeof(float);
                const float *src = (const float *)buf->mData;
                if (channels == 1) {
                    cb(src, totalFloats, asbd->mSampleRate, userData);
                } else {
                    size_t frames = totalFloats / channels;
                    if (frames > 0) {
                        float *mono = (float *)malloc(frames * sizeof(float));
                        if (mono != NULL) {
                            float scale = 1.0f / (float)channels;
                            for (size_t i = 0; i < frames; i++) {
                                float sum = 0.0f;
                                for (UInt32 ch = 0; ch < channels; ch++) {
                                    sum += src[i * channels + ch];
                                }
                                mono[i] = sum * scale;
                            }
                            cb(mono, frames, asbd->mSampleRate, userData);
                            free(mono);
                        }
                    }
                }
            }
        }
    } else if (isSignedInt && bitsPerChannel == 16) {
        const AudioBuffer *buf = &abl->mBuffers[0];
        if (buf->mData != NULL && buf->mDataByteSize >= sizeof(int16_t)) {
            UInt32 channels = buf->mNumberChannels > 0 ? buf->mNumberChannels : 1;
            size_t totalSamples = buf->mDataByteSize / sizeof(int16_t);
            size_t frames = totalSamples / channels;
            const int16_t *src = (const int16_t *)buf->mData;
            if (frames > 0) {
                float *mono = (float *)malloc(frames * sizeof(float));
                if (mono != NULL) {
                    float scale = 1.0f / (32768.0f * (float)channels);
                    for (size_t i = 0; i < frames; i++) {
                        int32_t sum = 0;
                        for (UInt32 ch = 0; ch < channels; ch++) {
                            sum += (int32_t)src[i * channels + ch];
                        }
                        mono[i] = (float)sum * scale;
                    }
                    cb(mono, frames, asbd->mSampleRate, userData);
                    free(mono);
                }
            }
        }
    } else if (!atomic_exchange(&g_sck_warned_unsupported_format, true)) {
        NSLog(
            @"[Helpy] Unsupported ScreenCaptureKit audio format "
             "(flags=0x%x, bits=%u, rate=%.0f, channels=%u); dropping system audio",
            (unsigned)asbd->mFormatFlags,
            (unsigned)bitsPerChannel,
            asbd->mSampleRate,
            (unsigned)asbd->mChannelsPerFrame
        );
    }

    if (blockBuffer != NULL) {
        CFRelease(blockBuffer);
    }
    free(abl);
}

- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    (void)stream;
    (void)error;
    // Lock-free: this may run on the audio queue while another thread drains it.
    self.active = NO;
    atomic_store(&g_sck_running, false);
}

@end

int helpy_sck_start(
    helpy_sck_audio_cb callback,
    void *user_data,
    char *err_buf,
    size_t err_buf_len
) {
    if (callback == NULL) {
        helpy_write_error(err_buf, err_buf_len, "ScreenCaptureKit audio callback must not be null");
        return -1;
    }

    if (!CGPreflightScreenCaptureAccess()) {
        helpy_write_error(err_buf, err_buf_len, "Screen Recording permission not granted");
        return -2;
    }

    if (@available(macOS 13.0, *)) {
        @synchronized(g_sck_lock) {
            if (atomic_load(&g_sck_running)) {
                helpy_write_error(err_buf, err_buf_len, "ScreenCaptureKit audio capture is already running");
                return -1;
            }

            __block SCShareableContent *capturedContent = nil;
            __block NSError *contentError = nil;
            dispatch_semaphore_t contentSem = dispatch_semaphore_create(0);

            [SCShareableContent getShareableContentExcludingDesktopWindows:NO
                                                      onScreenWindowsOnly:NO
                                                        completionHandler:^(SCShareableContent * _Nullable content,
                                                                            NSError * _Nullable error) {
                capturedContent = content;
                contentError = error;
                dispatch_semaphore_signal(contentSem);
            }];

            long contentWait = dispatch_semaphore_wait(
                contentSem,
                dispatch_time(DISPATCH_TIME_NOW, (int64_t)(10 * NSEC_PER_SEC))
            );
            if (contentWait != 0) {
                helpy_write_error(err_buf, err_buf_len, "Timed out querying ScreenCaptureKit shareable content");
                return -1;
            }
            if (contentError != nil || capturedContent == nil) {
                const char *msg = contentError != nil
                    ? contentError.localizedDescription.UTF8String
                    : "Failed to retrieve shareable content";
                helpy_write_error(err_buf, err_buf_len, msg);
                return -1;
            }

            SCDisplay *display = capturedContent.displays.firstObject;
            if (display == nil) {
                helpy_write_error(err_buf, err_buf_len, "No active display available for ScreenCaptureKit audio capture");
                return -1;
            }

            SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:display excludingWindows:@[]];
            SCStreamConfiguration *config = [[SCStreamConfiguration alloc] init];
            config.capturesAudio = YES;
            config.excludesCurrentProcessAudio = YES;
            config.sampleRate = 16000;
            config.channelCount = 1;
            config.width = 2;
            config.height = 2;
            config.minimumFrameInterval = CMTimeMake(1, 1);

            HelpySckStreamDelegate *delegate = [[HelpySckStreamDelegate alloc] init];
            delegate.callback = callback;
            delegate.userData = user_data;
            delegate.active = YES;

            SCStream *stream = [[SCStream alloc] initWithFilter:filter configuration:config delegate:delegate];
            NSError *outputError = nil;
            BOOL added = [stream addStreamOutput:delegate
                                            type:SCStreamOutputTypeAudio
                              sampleHandlerQueue:g_sck_queue
                                           error:&outputError];
            if (!added || outputError != nil) {
                helpy_sck_detach_delegate(delegate);
                helpy_sck_drain_audio_queue();
                const char *msg = outputError != nil
                    ? outputError.localizedDescription.UTF8String
                    : "Failed to attach ScreenCaptureKit audio stream output";
                helpy_write_error(err_buf, err_buf_len, msg);
                return -1;
            }

            __block NSError *startError = nil;
            dispatch_semaphore_t startSem = dispatch_semaphore_create(0);
            [stream startCaptureWithCompletionHandler:^(NSError * _Nullable error) {
                startError = error;
                dispatch_semaphore_signal(startSem);
            }];

            long startWait = dispatch_semaphore_wait(
                startSem,
                dispatch_time(DISPATCH_TIME_NOW, (int64_t)(10 * NSEC_PER_SEC))
            );
            if (startWait != 0) {
                // The start may still complete later; stop it instead of leaking a live
                // stream that would call back into a context Rust is about to free.
                helpy_sck_detach_delegate(delegate);
                helpy_sck_stop_stream(stream);
                helpy_sck_drain_audio_queue();
                helpy_write_error(err_buf, err_buf_len, "Timed out starting ScreenCaptureKit audio capture");
                return -1;
            }
            if (startError != nil) {
                helpy_sck_detach_delegate(delegate);
                helpy_sck_drain_audio_queue();
                helpy_write_error(err_buf, err_buf_len, startError.localizedDescription.UTF8String);
                return -1;
            }

            g_sck_delegate = delegate;
            g_sck_stream = stream;
            atomic_store(&g_sck_running, true);
            helpy_write_error(err_buf, err_buf_len, "");
            return 0;
        }
    } else {
        helpy_write_error(err_buf, err_buf_len, "ScreenCaptureKit audio capture requires macOS 13.0 or newer");
        return -1;
    }
}

void helpy_sck_stop(void) {
    SCStream *streamToStop = nil;
    HelpySckStreamDelegate *delegateToDetach = nil;

    @synchronized(g_sck_lock) {
        delegateToDetach = g_sck_delegate;
        streamToStop = g_sck_stream;
        g_sck_delegate = nil;
        g_sck_stream = nil;
        atomic_store(&g_sck_running, false);
    }

    // Detach first so any callback that starts late bails out immediately, then stop
    // the stream and drain its serial queue. Only after the drain may the caller free
    // the callback context (Rust does this right after helpy_sck_stop returns).
    helpy_sck_detach_delegate(delegateToDetach);
    helpy_sck_stop_stream(streamToStop);
    helpy_sck_drain_audio_queue();
}

bool helpy_sck_is_running(void) {
    return atomic_load(&g_sck_running);
}
