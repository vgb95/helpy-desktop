#import <EventKit/EventKit.h>
#import <Foundation/Foundation.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static char *helpy_json_payload_to_cstr(NSDictionary *payload) {
    NSError *error = nil;
    NSData *data = [NSJSONSerialization dataWithJSONObject:payload options:0 error:&error];
    if (data == nil || error != nil) {
        const char *fallback = "{\"status\":\"error\",\"events\":[]}";
        return strdup(fallback);
    }

    char *buf = (char *)malloc(data.length + 1);
    if (buf == NULL) {
        return NULL;
    }
    if (data.length > 0) {
        memcpy(buf, data.bytes, data.length);
    }
    buf[data.length] = '\0';
    return buf;
}

static NSString *helpy_extract_first_http_url(NSString *text) {
    if (text == nil || text.length == 0) {
        return nil;
    }
    NSDataDetector *detector = [NSDataDetector dataDetectorWithTypes:NSTextCheckingTypeLink error:nil];
    if (detector == nil) {
        return nil;
    }
    NSArray<NSTextCheckingResult *> *matches =
        [detector matchesInString:text options:0 range:NSMakeRange(0, text.length)];
    for (NSTextCheckingResult *match in matches) {
        NSURL *url = match.URL;
        if (url == nil) {
            continue;
        }
        NSString *scheme = url.scheme.lowercaseString;
        if ([scheme isEqualToString:@"https"] || [scheme isEqualToString:@"http"]) {
            return url.absoluteString;
        }
    }
    return nil;
}

static NSString *helpy_extract_meeting_url(EKEvent *event) {
    if (event.URL != nil && event.URL.absoluteString.length > 0) {
        return event.URL.absoluteString;
    }
    NSString *fromLocation = helpy_extract_first_http_url(event.location);
    if (fromLocation != nil) {
        return fromLocation;
    }
    return helpy_extract_first_http_url(event.notes);
}

static NSString *helpy_extract_participant_email(EKParticipant *participant) {
    if (participant == nil || participant.URL == nil) {
        return nil;
    }
    NSString *scheme = participant.URL.scheme.lowercaseString;
    if ([scheme isEqualToString:@"mailto"]) {
        NSString *spec = participant.URL.resourceSpecifier;
        if (spec.length > 0) {
            return spec;
        }
    }
    return nil;
}

char *helpy_eventkit_upcoming_json(int64_t lookback_secs, int64_t lookahead_secs) {
    @autoreleasepool {
        EKAuthorizationStatus authStatus =
            [EKEventStore authorizationStatusForEntityType:EKEntityTypeEvent];

        if (authStatus == EKAuthorizationStatusNotDetermined) {
            return helpy_json_payload_to_cstr(@{
                @"status": @"not_determined",
                @"events": @[]
            });
        }

        BOOL isAuthorized = NO;
        if (@available(macOS 14.0, *)) {
            isAuthorized = (authStatus == EKAuthorizationStatusFullAccess);
        } else {
            // EKAuthorizationStatusAuthorized shares enum value 3 with FullAccess.
            isAuthorized = ((NSInteger)authStatus == 3);
        }

        if (!isAuthorized) {
            return helpy_json_payload_to_cstr(@{
                @"status": @"denied",
                @"events": @[]
            });
        }

        EKEventStore *store = [[EKEventStore alloc] init];
        NSDate *now = [NSDate date];
        int64_t safeLookback = lookback_secs > 0 ? lookback_secs : 0;
        int64_t safeLookahead = lookahead_secs > 0 ? lookahead_secs : 0;
        NSDate *startDate = [now dateByAddingTimeInterval:-(NSTimeInterval)safeLookback];
        NSDate *endDate = [now dateByAddingTimeInterval:(NSTimeInterval)safeLookahead];

        NSPredicate *predicate =
            [store predicateForEventsWithStartDate:startDate endDate:endDate calendars:nil];
        NSArray<EKEvent *> *events = [store eventsMatchingPredicate:predicate];
        NSArray<EKEvent *> *sortedEvents =
            [events sortedArrayUsingSelector:@selector(compareStartDateWithEvent:)];

        NSMutableArray *serialized = [NSMutableArray arrayWithCapacity:sortedEvents.count];
        for (EKEvent *event in sortedEvents) {
            NSMutableArray *attendees = [NSMutableArray array];
            for (EKParticipant *participant in event.attendees) {
                id nameVal = participant.name.length > 0 ? participant.name : [NSNull null];
                NSString *email = helpy_extract_participant_email(participant);
                id emailVal = email.length > 0 ? email : [NSNull null];
                [attendees addObject:@{
                    @"name": nameVal,
                    @"email": emailVal
                }];
            }

            NSString *eventId = event.eventIdentifier ?: @"";
            NSString *title = event.title.length > 0 ? event.title : @"Untitled Meeting";
            int64_t startAt = event.startDate != nil
                ? (int64_t)[event.startDate timeIntervalSince1970]
                : 0;
            int64_t endAt = event.endDate != nil
                ? (int64_t)[event.endDate timeIntervalSince1970]
                : startAt;
            id notesVal = event.notes.length > 0 ? event.notes : [NSNull null];
            NSString *meetingUrl = helpy_extract_meeting_url(event);
            id urlVal = meetingUrl.length > 0 ? meetingUrl : [NSNull null];

            [serialized addObject:@{
                @"id": eventId,
                @"title": title,
                @"start_at": @(startAt),
                @"end_at": @(endAt),
                @"attendees": attendees,
                @"notes": notesVal,
                @"meeting_url": urlVal
            }];
        }

        return helpy_json_payload_to_cstr(@{
            @"status": @"ok",
            @"events": serialized
        });
    }
}

bool helpy_eventkit_request_access(void) {
    @autoreleasepool {
        EKAuthorizationStatus authStatus =
            [EKEventStore authorizationStatusForEntityType:EKEntityTypeEvent];
        if (@available(macOS 14.0, *)) {
            if (authStatus == EKAuthorizationStatusFullAccess) {
                return true;
            }
            if (authStatus != EKAuthorizationStatusNotDetermined) {
                return false;
            }
            EKEventStore *store = [[EKEventStore alloc] init];
            __block BOOL grantedAccess = NO;
            dispatch_semaphore_t sem = dispatch_semaphore_create(0);
            [store requestFullAccessToEventsWithCompletion:^(BOOL granted, NSError * _Nullable error) {
                (void)error;
                grantedAccess = granted;
                dispatch_semaphore_signal(sem);
            }];
            dispatch_semaphore_wait(
                sem,
                dispatch_time(DISPATCH_TIME_NOW, (int64_t)(30 * NSEC_PER_SEC))
            );
            return grantedAccess;
        } else {
            return ((NSInteger)authStatus == 3);
        }
    }
}

void helpy_eventkit_free_string(char *ptr) {
    if (ptr != NULL) {
        free(ptr);
    }
}
