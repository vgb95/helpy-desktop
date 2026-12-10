#import <Foundation/Foundation.h>
#import <Speech/Speech.h>
#include <dispatch/dispatch.h>
#include <stddef.h>
#include <string.h>

static BOOL g_speech_prompted_once = NO;

int helpy_apple_speech_auth_status(void) {
    SFSpeechRecognizerAuthorizationStatus status = [SFSpeechRecognizer authorizationStatus];
    if (status == SFSpeechRecognizerAuthorizationStatusAuthorized) {
        return 1;
    }
    if (status == SFSpeechRecognizerAuthorizationStatusNotDetermined) {
        return 0;
    }
    return 2;
}

int helpy_apple_speech_request_auth(void) {
    SFSpeechRecognizerAuthorizationStatus status = [SFSpeechRecognizer authorizationStatus];
    if (status == SFSpeechRecognizerAuthorizationStatusAuthorized) {
        return 1;
    }
    if (status != SFSpeechRecognizerAuthorizationStatusNotDetermined) {
        return 2;
    }
    if (g_speech_prompted_once) {
        return 0;
    }
    g_speech_prompted_once = YES;
    dispatch_semaphore_t authSem = dispatch_semaphore_create(0);
    __block SFSpeechRecognizerAuthorizationStatus resolvedStatus = status;
    void (^askBlock)(void) = ^{
        [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus nextStatus) {
            resolvedStatus = nextStatus;
            dispatch_semaphore_signal(authSem);
        }];
    };
    if ([NSThread isMainThread]) {
        askBlock();
    } else {
        dispatch_async(dispatch_get_main_queue(), askBlock);
    }
    dispatch_semaphore_wait(authSem, dispatch_time(DISPATCH_TIME_NOW, 15LL * NSEC_PER_SEC));
    if (resolvedStatus == SFSpeechRecognizerAuthorizationStatusAuthorized) {
        return 1;
    }
    if (resolvedStatus == SFSpeechRecognizerAuthorizationStatusNotDetermined) {
        return 0;
    }
    return 2;
}

static void helpy_copy_cstr(const char *src, char *dst, size_t dst_len) {
    if (dst == NULL || dst_len == 0) {
        return;
    }
    if (src == NULL) {
        dst[0] = '\0';
        return;
    }
    strncpy(dst, src, dst_len - 1);
    dst[dst_len - 1] = '\0';
}

static int helpy_run_speech_request(
    SFSpeechRecognizer *recognizer,
    NSURL *audioUrl,
    BOOL onDeviceOnly,
    char *out_buf,
    size_t out_buf_len
) {
    SFSpeechURLRecognitionRequest *request =
        [[SFSpeechURLRecognitionRequest alloc] initWithURL:audioUrl];
    request.shouldReportPartialResults = NO;
    request.taskHint = SFSpeechRecognitionTaskHintDictation;
    if (@available(macOS 13.0, *)) {
        request.addsPunctuation = YES;
    }
    if (@available(macOS 10.15, *)) {
        if (onDeviceOnly && recognizer.supportsOnDeviceRecognition) {
            request.requiresOnDeviceRecognition = YES;
        } else {
            request.requiresOnDeviceRecognition = NO;
        }
    }

    dispatch_semaphore_t doneSem = dispatch_semaphore_create(0);
    __block NSString *finalText = nil;
    __block NSError *recognitionError = nil;
    __block BOOL finished = NO;

    SFSpeechRecognitionTask *task = [recognizer
        recognitionTaskWithRequest:request
                     resultHandler:^(SFSpeechRecognitionResult * _Nullable result,
                                     NSError * _Nullable error) {
                         if (result != nil) {
                             NSString *formatted = result.bestTranscription.formattedString;
                             if (formatted != nil && formatted.length > 0) {
                                 finalText = formatted;
                             }
                             if (result.isFinal) {
                                 finished = YES;
                                 dispatch_semaphore_signal(doneSem);
                                 return;
                             }
                         }
                         if (error != nil) {
                             recognitionError = error;
                             finished = YES;
                             dispatch_semaphore_signal(doneSem);
                         }
                     }];

    long timedOut =
        dispatch_semaphore_wait(doneSem, dispatch_time(DISPATCH_TIME_NOW, 12LL * NSEC_PER_SEC));
    if (timedOut != 0 && !finished) {
        [task cancel];
        helpy_copy_cstr("Apple Speech transcription timed out", out_buf, out_buf_len);
        return -4;
    }

    if (finalText != nil) {
        NSString *trimmed =
            [finalText stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (trimmed.length > 0) {
            helpy_copy_cstr(trimmed.UTF8String, out_buf, out_buf_len);
            return 0;
        }
    }

    if (recognitionError != nil) {
        NSInteger code = recognitionError.code;
        if (code == 1110 || code == 203) {
            return 1;
        }
        helpy_copy_cstr(recognitionError.localizedDescription.UTF8String, out_buf, out_buf_len);
        return -4;
    }

    return 1;
}

/*
 * Transcribes a short 16 kHz mono WAV file using macOS Speech.framework.
 * Prefers on-device recognition and retries cleanly without strict on-device asset
 * requirement if macOS offline dictation assets are absent for the chosen locale.
 *
 * Returns:
 *   0  -> transcribed text written to out_buf
 *   1  -> silence or empty transcription
 *  -1  -> invalid arguments or missing file
 *  -2  -> speech recognition authorization denied or restricted
 *  -3  -> recognizer unavailable for locale
 *  -4  -> recognition failed or timed out
 */
int helpy_apple_speech_transcribe_wav(
    const char *wav_path,
    const char *locale_id,
    char *out_buf,
    size_t out_buf_len
) {
    if (out_buf != NULL && out_buf_len > 0) {
        out_buf[0] = '\0';
    }
    if (wav_path == NULL || wav_path[0] == '\0' || out_buf == NULL || out_buf_len == 0) {
        return -1;
    }

    @autoreleasepool {
        NSString *pathStr = [NSString stringWithUTF8String:wav_path];
        if (pathStr == nil || ![[NSFileManager defaultManager] fileExistsAtPath:pathStr]) {
            helpy_copy_cstr("Audio WAV chunk file not found", out_buf, out_buf_len);
            return -1;
        }

        SFSpeechRecognizerAuthorizationStatus status = [SFSpeechRecognizer authorizationStatus];
        if (status == SFSpeechRecognizerAuthorizationStatusNotDetermined && !g_speech_prompted_once) {
            g_speech_prompted_once = YES;
            dispatch_semaphore_t authSem = dispatch_semaphore_create(0);
            __block SFSpeechRecognizerAuthorizationStatus resolvedStatus = status;
            void (^askBlock)(void) = ^{
                [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus nextStatus) {
                    resolvedStatus = nextStatus;
                    dispatch_semaphore_signal(authSem);
                }];
            };
            if ([NSThread isMainThread]) {
                askBlock();
            } else {
                dispatch_async(dispatch_get_main_queue(), askBlock);
            }
            dispatch_semaphore_wait(authSem, dispatch_time(DISPATCH_TIME_NOW, 15LL * NSEC_PER_SEC));
            status = resolvedStatus;
        }

        if (status != SFSpeechRecognizerAuthorizationStatusAuthorized) {
            helpy_copy_cstr(
                "Speech Recognition permission not granted in macOS System Settings",
                out_buf,
                out_buf_len
            );
            return -2;
        }

        NSString *localeName =
            (locale_id != NULL && locale_id[0] != '\0')
                ? [NSString stringWithUTF8String:locale_id]
                : @"en-US";
        NSLocale *locale = [NSLocale localeWithLocaleIdentifier:localeName];
        SFSpeechRecognizer *recognizer = [[SFSpeechRecognizer alloc] initWithLocale:locale];
        if (recognizer == nil) {
            recognizer = [[SFSpeechRecognizer alloc] init];
        }
        if (recognizer == nil || !recognizer.isAvailable) {
            helpy_copy_cstr("Apple Speech recognizer is currently unavailable", out_buf, out_buf_len);
            return -3;
        }

        NSURL *audioUrl = [NSURL fileURLWithPath:pathStr];
        int rc = helpy_run_speech_request(recognizer, audioUrl, YES, out_buf, out_buf_len);
        if (rc == -4) {
            out_buf[0] = '\0';
            rc = helpy_run_speech_request(recognizer, audioUrl, NO, out_buf, out_buf_len);
        }
        return rc;
    }
}
