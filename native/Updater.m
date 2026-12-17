#import <AppKit/AppKit.h>
#import <dispatch/dispatch.h>
#import <objc/runtime.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

@class SPUUpdater;
@class SUAppcastItem;

// Sparkle 2.10 public Objective-C ABI resolved dynamically at runtime.
@interface SPUStandardUpdaterController : NSObject
- (instancetype)initWithStartingUpdater:(BOOL)startUpdater
                       updaterDelegate:(nullable id)updaterDelegate
                    userDriverDelegate:(nullable id)userDriverDelegate;
@property (nonatomic, readonly) SPUUpdater *updater;
- (void)checkForUpdates:(nullable id)sender;
@end

@interface SPUUpdater : NSObject
@property (nonatomic) BOOL automaticallyChecksForUpdates;
@property (nonatomic) BOOL automaticallyDownloadsUpdates;
@property (nonatomic) BOOL sendsSystemProfile;
@property (nonatomic, readonly) BOOL canCheckForUpdates;
@property (nonatomic, readonly) BOOL sessionInProgress;
- (BOOL)startUpdater:(NSError * __autoreleasing _Nullable *)error;
@end

@interface SUAppcastItem : NSObject
@property (nonatomic, readonly, nullable) NSString *displayVersionString;
@end

@class BDUpdaterDelegate;

static NSBundle *gSparkleBundle;
static SPUStandardUpdaterController *gUpdaterController;
static BDUpdaterDelegate *gUpdaterDelegate;
static SPUUpdater *gUpdater;
static NSString *gState = @"unavailable";
static NSString *gMessage = @"Updater has not been initialized.";
static NSString *gVersion;
static BOOL gEnabled;
static BOOL gPermanentlyDisabled;
static BOOL gCanCheck;
static BOOL gPostponementObserved;
static BOOL gInstallApproved;
static BOOL gResumeQueued;
static BOOL gRelaunchBlocked;
static BOOL gInstallStarted;
static BOOL gTerminationCallbackActive;
static bool (*gTerminationHandler)(void);
static NSError *gNoUpdateError;
static void (^gPendingInstall)(void);

static NSApplicationTerminateReply BDApplicationShouldTerminate(id delegate, SEL selector, NSApplication *application) {
    (void)delegate;
    (void)selector;
    (void)application;
    bool (*handler)(void);
    @synchronized ([NSObject class]) {
        if (!gInstallStarted) return NSTerminateNow;
        if (!NSThread.isMainThread || gTerminationCallbackActive || gTerminationHandler == NULL) return NSTerminateCancel;
        handler = gTerminationHandler;
        gTerminationCallbackActive = YES;
    }
    bool allowed = handler();
    @synchronized ([NSObject class]) {
        gTerminationCallbackActive = NO;
        if (!allowed) {
            gState = @"error";
            gMessage = @"Termination was cancelled before the update could install. Retry when ready.";
            gCanCheck = !gRelaunchBlocked && gEnabled && gUpdater.canCheckForUpdates;
        }
    }
    return allowed ? NSTerminateNow : NSTerminateCancel;
}

static BOOL BDInstallTerminationGuard(NSApplication *application) {
    id<NSApplicationDelegate> delegate = application.delegate;
    if (application == nil || delegate == nil) return NO;
    Class delegateClass = object_getClass(delegate);
    SEL selector = @selector(applicationShouldTerminate:);
    Method existingMethod = class_getInstanceMethod(delegateClass, selector);
    if (existingMethod != NULL) {
        return method_getImplementation(existingMethod) == (IMP)BDApplicationShouldTerminate;
    }
    if ([delegate respondsToSelector:selector]) return NO;
    struct objc_method_description signature = protocol_getMethodDescription(@protocol(NSApplicationDelegate), selector, NO, YES);
    if (signature.types == NULL || !class_addMethod(delegateClass, selector, (IMP)BDApplicationShouldTerminate, signature.types)) return NO;
    application.delegate = nil;
    application.delegate = delegate;
    return YES;
}

static BOOL BDTerminationGuardIsActive(void) {
    id delegate = NSApp.delegate;
    Method method = delegate == nil ? NULL : class_getInstanceMethod(object_getClass(delegate), @selector(applicationShouldTerminate:));
    return method != NULL && method_getImplementation(method) == (IMP)BDApplicationShouldTerminate;
}

static void BDSetStatus(NSString *state, NSString *message, NSString * _Nullable version, BOOL canCheck) {
    @synchronized ([NSObject class]) {
        gState = [state copy];
        gMessage = [message copy];
        gVersion = [version copy];
        gCanCheck = canCheck;
    }
}

static BOOL BDIsEnabled(void) {
    @synchronized ([NSObject class]) {
        return gEnabled;
    }
}

@interface BDUpdaterDelegate : NSObject
@end

@implementation BDUpdaterDelegate

- (BOOL)updater:(SPUUpdater *)updater mayPerformUpdateCheck:(NSInteger)updateCheck error:(NSError * __autoreleasing _Nullable *)error {
    (void)updater;
    if (BDIsEnabled() && updateCheck == 0) return YES;
    if (error != NULL) {
        *error = [NSError errorWithDomain:@"BatchDiffUpdater" code:1 userInfo:@{
            NSLocalizedDescriptionKey: @"Only manual update checks are enabled."
        }];
    }
    return NO;
}

- (BOOL)updaterShouldPromptForPermissionToCheckForUpdates:(SPUUpdater *)updater {
    (void)updater;
    return NO;
}

- (NSArray<NSString *> *)allowedSystemProfileKeysForUpdater:(SPUUpdater *)updater {
    (void)updater;
    return @[];
}

- (void)updater:(SPUUpdater *)updater didFindValidUpdate:(SUAppcastItem *)item {
    if (!BDIsEnabled()) return;
    NSString *version = item.displayVersionString;
    BDSetStatus(@"available", version.length ? [NSString stringWithFormat:@"Version %@ is available.", version] : @"An update is available.", version, updater.canCheckForUpdates);
}

- (void)updaterDidNotFindUpdate:(SPUUpdater *)updater error:(NSError *)error {
    if (!BDIsEnabled()) return;
    gNoUpdateError = error;
    BDSetStatus(@"current", @"No compatible update is currently available.", nil, updater.canCheckForUpdates);
}

- (BOOL)updater:(SPUUpdater *)updater shouldPostponeRelaunchForUpdate:(SUAppcastItem *)item untilInvokingBlock:(void (^)(void))installHandler {
    (void)updater;
    NSString *version = item.displayVersionString;
    @synchronized ([NSObject class]) {
        if (!gEnabled) return YES;
        gPostponementObserved = YES;
        gInstallApproved = NO;
        gPendingInstall = [installHandler copy];
        gState = @"install_pending";
        gVersion = [version copy];
        gMessage = @"The update is ready to install and relaunch.";
        gCanCheck = NO;
    }
    return YES;
}

- (BOOL)updaterShouldRelaunchApplication:(SPUUpdater *)updater {
    (void)updater;
    @synchronized ([NSObject class]) {
        if (!gEnabled) return NO;
        if (!BDTerminationGuardIsActive()) {
            gRelaunchBlocked = YES;
            gPendingInstall = nil;
            BDSetStatus(@"error", @"The application's termination guard changed; the update cannot safely relaunch.", nil, NO);
            return NO;
        }
        gInstallStarted = YES;
        if (!gPostponementObserved) return YES;
        if (gInstallApproved) {
            gInstallApproved = NO;
            return YES;
        }
        gRelaunchBlocked = YES;
        gPendingInstall = nil;
        gState = @"error";
        gMessage = @"Relaunch was blocked because this installation attempt was not approved.";
        gCanCheck = NO;
        return NO;
    }
}

- (void)updater:(SPUUpdater *)updater didAbortWithError:(NSError *)error {
    if (!BDIsEnabled() || [error isEqual:gNoUpdateError]) return;
    @synchronized ([NSObject class]) {
        gPendingInstall = nil;
        gInstallApproved = NO;
        if (gRelaunchBlocked) return;
    }
    BDSetStatus(@"error", error.localizedDescription.length ? error.localizedDescription : @"The update check failed.", nil, updater.canCheckForUpdates);
}

- (void)updater:(SPUUpdater *)updater didFinishUpdateCycleForUpdateCheck:(NSInteger)updateCheck error:(NSError * _Nullable)error {
    (void)updateCheck;
    if (!BDIsEnabled()) return;
    @synchronized ([NSObject class]) {
        gPendingInstall = nil;
        gInstallApproved = NO;
        gResumeQueued = NO;
        if (gRelaunchBlocked) return;
        gCanCheck = updater.canCheckForUpdates;
        if (error != nil && ![error isEqual:gNoUpdateError]) {
            gState = @"error";
            gMessage = error.localizedDescription.length ? error.localizedDescription : @"The update check failed.";
            gVersion = nil;
        } else if ([gState isEqualToString:@"checking"] || [gState isEqualToString:@"install_pending"]) {
            gState = @"ready";
            gMessage = @"The update session has finished. Check again to continue.";
            gVersion = nil;
        }
    }
}

@end

static void BDSetError(NSString *message) {
    BDSetStatus(@"error", message, nil, NO);
}

void bd_updater_initialize(bool enabled) {
    @synchronized ([NSObject class]) {
        if (!enabled || getenv("BATCHDIFF_CONFIG_DIR") != NULL || gPermanentlyDisabled) {
            gEnabled = NO;
            gPermanentlyDisabled = YES;
            gInstallApproved = NO;
            gResumeQueued = NO;
            gPendingInstall = nil;
            BDSetStatus(@"disabled", @"Updates are disabled for this test instance.", nil, NO);
            return;
        }
    }
    if (![NSThread isMainThread]) {
        BDSetError(@"Updater initialization must run on the main thread.");
        return;
    }

    @synchronized ([NSObject class]) {
        gEnabled = YES;
        if (gUpdaterController != nil) return;
    }

    NSBundle *mainBundle = NSBundle.mainBundle;
    if (![mainBundle.bundleURL.pathExtension.lowercaseString isEqualToString:@"app"]) {
        BDSetStatus(@"unavailable", @"Updates require the packaged macOS application.", nil, NO);
        return;
    }

    id feedURL = [mainBundle objectForInfoDictionaryKey:@"SUFeedURL"];
    id publicKey = [mainBundle objectForInfoDictionaryKey:@"SUPublicEDKey"];
    if (![feedURL isKindOfClass:[NSString class]] || [feedURL length] == 0) {
        BDSetStatus(@"unavailable", @"SUFeedURL is missing from Info.plist.", nil, NO);
        return;
    }
    if (![publicKey isKindOfClass:[NSString class]] || [publicKey length] == 0) {
        BDSetStatus(@"unavailable", @"SUPublicEDKey is not configured yet in Info.plist.", nil, NO);
        return;
    }

    NSString *frameworksPath = mainBundle.privateFrameworksPath;
    NSString *sparklePath = frameworksPath.length ? [frameworksPath stringByAppendingPathComponent:@"Sparkle.framework"] : nil;
    if (sparklePath == nil || ![[NSFileManager defaultManager] fileExistsAtPath:sparklePath]) {
        BDSetStatus(@"unavailable", @"Sparkle.framework is not embedded in this application.", nil, NO);
        return;
    }

    if (gTerminationHandler == NULL || !BDInstallTerminationGuard(NSApp)) {
        BDSetStatus(@"unavailable", @"Updates require a compatible application delegate.", nil, NO);
        return;
    }

    NSError *loadError = nil;
    NSBundle *sparkleBundle = [NSBundle bundleWithPath:sparklePath];
    if (sparkleBundle == nil || ![sparkleBundle loadAndReturnError:&loadError]) {
        NSString *detail = loadError.localizedDescription.length ? loadError.localizedDescription : @"The framework could not be loaded.";
        BDSetStatus(@"unavailable", [NSString stringWithFormat:@"Sparkle.framework is unavailable: %@", detail], nil, NO);
        return;
    }

    Class controllerClass = NSClassFromString(@"SPUStandardUpdaterController");
    if (controllerClass == Nil ||
        ![controllerClass instancesRespondToSelector:@selector(initWithStartingUpdater:updaterDelegate:userDriverDelegate:)] ||
        ![controllerClass instancesRespondToSelector:@selector(updater)] ||
        ![controllerClass instancesRespondToSelector:@selector(checkForUpdates:)]) {
        BDSetStatus(@"unavailable", @"Embedded Sparkle framework lacks required Sparkle 2 API.", nil, NO);
        return;
    }

    BDUpdaterDelegate *delegate = [[BDUpdaterDelegate alloc] init];
    SPUStandardUpdaterController *controller = [[controllerClass alloc] initWithStartingUpdater:NO updaterDelegate:delegate userDriverDelegate:nil];
    if (controller == nil) {
        BDSetStatus(@"unavailable", @"Sparkle could not create its updater controller.", nil, NO);
        return;
    }

    SPUUpdater *updater = controller.updater;
    updater.automaticallyChecksForUpdates = NO;
    updater.automaticallyDownloadsUpdates = NO;
    updater.sendsSystemProfile = NO;

    NSError *startError = nil;
    if (![updater startUpdater:&startError]) {
        NSString *detail = startError.localizedDescription.length ? startError.localizedDescription : @"Sparkle could not start.";
        BDSetStatus(@"unavailable", [NSString stringWithFormat:@"Sparkle could not start: %@", detail], nil, NO);
        return;
    }

    @synchronized ([NSObject class]) {
        gSparkleBundle = sparkleBundle;
        gUpdaterDelegate = delegate;
        gUpdaterController = controller;
        gUpdater = updater;
    }
    BDSetStatus(@"ready", @"Updates are ready for a manual check.", nil, updater.canCheckForUpdates);
}

void bd_updater_check(void) {
    if (![NSThread isMainThread]) {
        BDSetError(@"Update checks must run on the main thread.");
        return;
    }
    @synchronized ([NSObject class]) {
        if (!gEnabled) {
            gState = @"disabled";
            gMessage = @"Updates are disabled for this test instance.";
            gCanCheck = NO;
            return;
        }
        if (gResumeQueued || gRelaunchBlocked) return;
        if (gPendingInstall != nil) {
            gState = @"install_pending";
            gMessage = @"The pending update is ready to install and relaunch.";
            gCanCheck = NO;
            return;
        }
    }
    if (gUpdaterController == nil || gUpdater == nil) return;
    if (!gUpdater.canCheckForUpdates) return;
    if (!gUpdater.sessionInProgress) {
        gNoUpdateError = nil;
        BDSetStatus(@"checking", @"Checking for updates…", nil, NO);
    }
    [gUpdaterController checkForUpdates:nil];
}

char *bd_updater_status(void) {
    @autoreleasepool {
        NSDictionary *snapshot;
        @synchronized ([NSObject class]) {
            if (NSThread.isMainThread && gEnabled && gUpdater != nil && !gRelaunchBlocked && !gResumeQueued) {
                gCanCheck = gPendingInstall != nil ? [gState isEqualToString:@"error"] : gUpdater.canCheckForUpdates;
            }
            NSMutableDictionary *fields = [@{
                @"state": gState ?: @"unavailable",
                @"message": gMessage ?: @"Updater status is unavailable.",
                @"can_check": @(gCanCheck)
            } mutableCopy];
            if (gVersion != nil) fields[@"version"] = gVersion;
            snapshot = [fields copy];
        }
        NSData *json = [NSJSONSerialization dataWithJSONObject:snapshot options:0 error:NULL];
        NSString *text = json == nil ? nil : [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding];
        if (text == nil) return strdup("{\"state\":\"error\",\"message\":\"Could not serialize updater status.\",\"can_check\":false}");
        return strdup(text.UTF8String);
    }
}

void bd_updater_resume_install(bool allowed) {
    if (![NSThread isMainThread]) {
        BDSetError(@"Update installation must be resumed on the main thread.");
        return;
    }
    @synchronized ([NSObject class]) {
        if (!gEnabled) return;
        if (gResumeQueued || gRelaunchBlocked) return;
        if (gPendingInstall == nil) {
            gState = @"error";
            gMessage = @"There is no pending update installation to resume.";
            gCanCheck = gUpdater.canCheckForUpdates;
            return;
        }
        if (!allowed) {
            gInstallApproved = NO;
            gState = @"error";
            gMessage = @"The update remains pending. Check again to retry installation.";
            gCanCheck = YES;
            return;
        }
        gResumeQueued = YES;
        gState = @"checking";
        gMessage = @"Sparkle is continuing the installation.";
        gCanCheck = NO;
    }
    dispatch_async(dispatch_get_main_queue(), ^{
        void (^installHandler)(void) = nil;
        @synchronized ([NSObject class]) {
            if (!gResumeQueued) return;
            gResumeQueued = NO;
            if (!gEnabled || gRelaunchBlocked || gPendingInstall == nil) return;
            if (!BDTerminationGuardIsActive()) {
                gRelaunchBlocked = YES;
                BDSetStatus(@"error", @"The application's termination guard changed; the update cannot safely relaunch.", nil, NO);
                return;
            }
            installHandler = gPendingInstall;
            gPendingInstall = nil;
            gInstallStarted = YES;
            gInstallApproved = YES;
        }
        installHandler();
        @synchronized ([NSObject class]) {
            gInstallApproved = NO;
        }
    });
}

void bd_updater_set_termination_handler(bool (*handler)(void)) {
    if (!NSThread.isMainThread) return;
    @synchronized ([NSObject class]) {
        gTerminationHandler = handler;
    }
}

#include <dlfcn.h>
#include <stdint.h>

typedef void *(*BDMainConnectionFn)(void);
typedef int32_t (*BDSetBlurRadiusFn)(void *, NSInteger, int64_t);

int32_t bd_window_set_blur_radius(void *ns_view_ptr, uint32_t radius) {
    if (!NSThread.isMainThread || ns_view_ptr == NULL || radius > 128) {
        return -1;
    }
    NSView *view = (__bridge NSView *)ns_view_ptr;
    NSWindow *window = view.window;
    if (window == nil) {
        return -2;
    }
    BDMainConnectionFn mainConn = (BDMainConnectionFn)dlsym(RTLD_DEFAULT, "CGSMainConnectionID");
    BDSetBlurRadiusFn setRadius = (BDSetBlurRadiusFn)dlsym(RTLD_DEFAULT, "CGSSetWindowBackgroundBlurRadius");
    if (mainConn == NULL || setRadius == NULL) {
        return -3;
    }
    return setRadius(mainConn(), window.windowNumber, (int64_t)radius);
}

int32_t bd_set_application_icon(const uint8_t *bytes, size_t length) {
    if (!NSThread.isMainThread || bytes == NULL || length == 0) {
        return -1;
    }
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:bytes length:length];
        if (data == nil) return -2;
        NSImage *image = [[NSImage alloc] initWithData:data];
        if (image == nil) return -3;
        [NSApp setApplicationIconImage:image];
        return 0;
    }
}
