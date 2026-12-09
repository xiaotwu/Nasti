#import "playback.h"
#import "playback-outputs.h"
#import "spectrum.h"

#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <QuartzCore/QuartzCore.h>
#import <WebKit/WebKit.h>
#include <math.h>

@interface NastiVideoSurface : NSView
@property(nonatomic, readonly) AVPlayerLayer *playerLayer;
@end

@implementation NastiVideoSurface

- (instancetype)initWithFrame:(NSRect)frame {
    self = [super initWithFrame:frame];
    if (self) {
        self.wantsLayer = YES;
        self.layer.cornerRadius = 16.0;
        self.layer.masksToBounds = YES;
        self.layer.backgroundColor = NSColor.blackColor.CGColor;
        _playerLayer = [AVPlayerLayer playerLayerWithPlayer:nil];
        _playerLayer.videoGravity = AVLayerVideoGravityResizeAspect;
        _playerLayer.frame = self.bounds;
        [self.layer addSublayer:_playerLayer];
    }
    return self;
}

- (void)layout {
    [super layout];
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.playerLayer.frame = self.bounds;
    [CATransaction commit];
}

- (NSView *)hitTest:(NSPoint)point {
    (void)point;
    return nil;
}

@end

static NSView *findWebView(NSView *view) {
    if ([view isKindOfClass:WKWebView.class]) {
        return view;
    }
    for (NSView *child in view.subviews) {
        NSView *found = findWebView(child);
        if (found) {
            return found;
        }
    }
    return nil;
}

static uint64_t milliseconds(CMTime time) {
    double value = CMTimeGetSeconds(time) * 1000.0;
    return isfinite(value) && value > 0.0 && value < (double)INT64_MAX ? (uint64_t)llround(value) : 0;
}

static NSDictionary *spectrumDictionary(MTAudioProcessingTapRef tap) {
    NastiSpectrum spectrum;
    if (!NastiReadSpectrum(tap, &spectrum)) {
        return nil;
    }
    NSMutableArray<NSNumber *> *bars = [NSMutableArray arrayWithCapacity:NASTI_SPECTRUM_BANDS];
    for (size_t i = 0; i < NASTI_SPECTRUM_BANDS; ++i) {
        [bars addObject:@(spectrum.bars[i])];
    }
    return @{
        @"rms": @(spectrum.rms),
        @"subBass": @(spectrum.subBass),
        @"midRange": @(spectrum.midRange),
        @"highPresence": @(spectrum.highPresence),
        @"bars32": bars
    };
}

@interface NastiPlayerController : NSObject
- (void)loadURL:(NSURL *)url companion:(NSURL *)companion identifier:(NSString *)identifier video:(BOOL)video
     positionMs:(uint64_t)position playbackRequested:(BOOL)requested source:(NastiPlaybackSource)source;
- (void)setPlaybackRequested:(BOOL)requested;
- (void)setPlaybackRequested:(BOOL)requested fade:(NSTimeInterval)seconds;
- (void)fadeGainTo:(float)target over:(NSTimeInterval)seconds then:(dispatch_block_t)done;
- (float)userVolume;
- (void)startAlignedAtMilliseconds:(uint64_t)position;
- (void)seekMilliseconds:(uint64_t)position;
- (void)setVolume:(float)volume;
@property(nonatomic, copy) NSString *mediaTitle;
@property(nonatomic, copy) NSString *mediaArtist;
- (void)setAudioOutputUID:(NSString *)identifier;
- (BOOL)setVideoFrame:(NSRect)rect window:(NSWindow *)window;
- (void)clearVideoFrame;
- (NSDictionary *)snapshot;
- (void)shutdown;
@end

static void *itemStatusContext = &itemStatusContext;

@implementation NastiPlayerController {
    AVPlayer *_player;
    AVURLAsset *_asset;
    AVURLAsset *_companion;
    AVPlayerItem *_item;
    MTAudioProcessingTapRef _tap;
    id _endNotification;
    id _errorNotification;
    NSString *_identifier;
    NSString *_playbackError;
    NastiVideoSurface *_videoSurface;
    NastiPlaybackSource _source;
    uint64_t _requestedPosition;
    uint64_t _seekRevision;
    /// Attempts left to finish the current seek when AVPlayer reports it interrupted (#9).
    NSUInteger _seekRetries;
    BOOL _videoMode;
    BOOL _wantsPlaying;
    BOOL _transportUsed;
    BOOL _positionPending;
    BOOL _itemReady;
    BOOL _ended;
    /// Decision D20: the volume you set, times a fade gain that ramps for transitions.
    float _userVolume;
    float _gain;
    dispatch_source_t _fadeTimer;
    /// Fade in over this long the next time playback actually starts.
    NSTimeInterval _pendingFadeIn;
    /// Fading out before a pause: reported as paused, still audible until the fade ends.
    BOOL _pausing;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _player = [[AVPlayer alloc] init];
        _player.automaticallyWaitsToMinimizeStalling = NO;
        _player.actionAtItemEnd = AVPlayerActionAtItemEndPause;
        _userVolume = 1.0f;
        _gain = 1.0f;
    }
    return self;
}

- (void)applyVolume {
    _player.volume = fmaxf(0.0f, fminf(1.0f, _userVolume * _gain));
}

- (float)userVolume {
    return _userVolume;
}

- (void)cancelFade {
    if (_fadeTimer) {
        dispatch_source_cancel(_fadeTimer);
        _fadeTimer = nil;
    }
}

/// Ramp the fade gain to `target`. Equal-power: a rise follows sin and a fall cos, so two
/// overlapping tracks keep their combined loudness. `done` runs only if the ramp completes.
- (void)fadeGainTo:(float)target over:(NSTimeInterval)seconds then:(dispatch_block_t)done {
    [self cancelFade];
    target = fmaxf(0.0f, fminf(1.0f, target));
    float from = _gain;
    if (seconds <= 0.001 || fabsf(from - target) < 0.001f) {
        _gain = target;
        [self applyVolume];
        if (done) done();
        return;
    }
    CFTimeInterval start = CACurrentMediaTime();
    dispatch_source_t timer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
    _fadeTimer = timer;
    dispatch_source_set_timer(timer, DISPATCH_TIME_NOW, NSEC_PER_SEC / 60, NSEC_PER_MSEC);
    __weak NastiPlayerController *weakSelf = self;
    dispatch_source_set_event_handler(timer, ^{
        NastiPlayerController *player = weakSelf;
        if (!player || player->_fadeTimer != timer) {
            dispatch_source_cancel(timer);
            return;
        }
        double t = fmin(1.0, (CACurrentMediaTime() - start) / seconds);
        double shape = target > from ? sin(t * M_PI_2) : 1.0 - cos(t * M_PI_2);
        player->_gain = (float)(from + (target - from) * shape);
        [player applyVolume];
        if (t >= 1.0) {
            dispatch_source_cancel(timer);
            player->_fadeTimer = nil;
            if (done) done();
        }
    });
    dispatch_resume(timer);
}

- (void)replaceCurrentAsset {
    _seekRevision += 1;
    [self cancelFade];
    _pausing = NO;
    _pendingFadeIn = 0;
    _gain = 1.0f;
    [self applyVolume];
    [_asset cancelLoading];
    [_companion cancelLoading];
    [_player pause];
    _videoSurface.hidden = YES;
    _videoSurface.playerLayer.player = nil;
    if (_item) {
        [_item cancelPendingSeeks];
        [_item removeObserver:self forKeyPath:@"status" context:itemStatusContext];
    }
    if (_endNotification) {
        [NSNotificationCenter.defaultCenter removeObserver:_endNotification];
        _endNotification = nil;
    }
    if (_errorNotification) {
        [NSNotificationCenter.defaultCenter removeObserver:_errorNotification];
        _errorNotification = nil;
    }
    [_player replaceCurrentItemWithPlayerItem:nil];
    _item = nil;
    _asset = nil;
    _companion = nil;
    if (_source.release) {
        _source.release(_source.context);
        _source = (NastiPlaybackSource){0};
    }
    if (_tap) {
        CFRelease(_tap);
        _tap = NULL;
    }
    _itemReady = NO;
    _ended = NO;
}

- (void)reportError:(NSError *)error {
    _wantsPlaying = NO;
    _positionPending = NO;
    _playbackError = error
        ? [NSString stringWithFormat:@"媒体播放失败（%@ %ld）", error.domain, (long)error.code]
        : @"媒体播放失败";
    [_player pause];
    _videoSurface.hidden = YES;
    if (_source.finish) {
        _source.finish(_source.context);
    }
}

- (void)loadURL:(NSURL *)url companion:(NSURL *)companion identifier:(NSString *)identifier video:(BOOL)video
     positionMs:(uint64_t)position playbackRequested:(BOOL)requested source:(NastiPlaybackSource)source {
    [self replaceCurrentAsset];
    _source = source;
    _identifier = [identifier copy];
    _videoMode = video;
    _playbackError = nil;
    _wantsPlaying = requested;
    _transportUsed = requested;
    _requestedPosition = position;
    _positionPending = position != 0;
    if (!url || (!url.isFileURL && !([url.scheme isEqualToString:@"http"] &&
                                    [url.host isEqualToString:@"127.0.0.1"]))) {
        _playbackError = @"授权曲目缺少有效媒体地址";
        if (_source.finish) {
            _source.finish(_source.context);
        }
        return;
    }

    AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:nil];
    _asset = asset;
    if (companion) {
        if (!video || ![companion.scheme isEqualToString:@"http"] || ![companion.host isEqualToString:@"127.0.0.1"]) {
            [self reportError:nil];
            return;
        }
        [self loadVideoAsset:asset companion:[AVURLAsset URLAssetWithURL:companion options:nil]];
        return;
    }
    __weak NastiPlayerController *weakSelf = self;
    [asset loadTracksWithMediaType:AVMediaTypeAudio completionHandler:^(NSArray<AVAssetTrack *> *tracks, NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            NastiPlayerController *player = weakSelf;
            if (!player || player->_asset != asset) {
                return;
            }
            if (error) {
                [player reportError:error];
                return;
            }
            [player attachItem:[AVPlayerItem playerItemWithAsset:asset] audioTrack:tracks.firstObject];
        });
    }];
}

- (void)loadVideoAsset:(AVURLAsset *)asset companion:(AVURLAsset *)audioAsset {
    _companion = audioAsset;
    __weak NastiPlayerController *weakSelf = self;
    [asset loadTracksWithMediaType:AVMediaTypeVideo completionHandler:^(NSArray<AVAssetTrack *> *videoTracks, NSError *videoError) {
        [audioAsset loadTracksWithMediaType:AVMediaTypeAudio completionHandler:^(NSArray<AVAssetTrack *> *audioTracks, NSError *audioError) {
            dispatch_async(dispatch_get_main_queue(), ^{
                NastiPlayerController *player = weakSelf;
                if (!player || player->_asset != asset) return;
                AVAssetTrack *video = videoTracks.firstObject;
                AVAssetTrack *audio = audioTracks.firstObject;
                if (videoError || audioError || !video || !audio) {
                    [player reportError:videoError ?: audioError];
                    return;
                }
                AVMutableComposition *composition = [AVMutableComposition composition];
                AVMutableCompositionTrack *image = [composition addMutableTrackWithMediaType:AVMediaTypeVideo preferredTrackID:kCMPersistentTrackID_Invalid];
                AVMutableCompositionTrack *sound = [composition addMutableTrackWithMediaType:AVMediaTypeAudio preferredTrackID:kCMPersistentTrackID_Invalid];
                NSError *error = nil;
                if (![image insertTimeRange:video.timeRange ofTrack:video atTime:kCMTimeZero error:&error] ||
                    ![sound insertTimeRange:audio.timeRange ofTrack:audio atTime:kCMTimeZero error:&error]) {
                    [player reportError:error];
                    return;
                }
                image.preferredTransform = video.preferredTransform;
                [player attachItem:[AVPlayerItem playerItemWithAsset:composition] audioTrack:sound];
            });
        }];
    }];
}

- (void)attachItem:(AVPlayerItem *)item audioTrack:(AVAssetTrack *)track {
    _item = item;
    // Decision D21: YouTube music is stereo, and an audio-only item spatializes multichannel only
    // by default. Allowing stereo lets Control Center's Spatial Audio (fixed or head tracked, on
    // AirPods and other supported headphones) apply to Nasti; whether it is on stays the listener's call.
    item.allowedAudioSpatializationFormats = AVAudioSpatializationFormatMonoStereoAndMultichannel;
    if (track) {
        _tap = NastiCreateSpectrumTap();
        if (_tap) {
            AVMutableAudioMixInputParameters *params = [AVMutableAudioMixInputParameters audioMixInputParametersWithTrack:track];
            params.audioTapProcessor = _tap;
            AVMutableAudioMix *mix = [AVMutableAudioMix audioMix];
            mix.inputParameters = @[params];
            item.audioMix = mix;
        }
    }
    __weak NastiPlayerController *weakSelf = self;
    _endNotification = [NSNotificationCenter.defaultCenter
        addObserverForName:AVPlayerItemDidPlayToEndTimeNotification object:item
        queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notification) {
            NastiPlayerController *player = weakSelf;
            if (player && player->_item == notification.object) {
                player->_ended = YES;
                player->_wantsPlaying = NO;
                player->_positionPending = NO;
                if (player->_source.finish) {
                    player->_source.finish(player->_source.context);
                }
            }
        }];
    _errorNotification = [NSNotificationCenter.defaultCenter
        addObserverForName:AVPlayerItemFailedToPlayToEndTimeNotification object:item
        queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *notification) {
            NastiPlayerController *player = weakSelf;
            if (player && player->_item == notification.object) {
                [player reportError:notification.userInfo[AVPlayerItemFailedToPlayToEndTimeErrorKey]];
            }
        }];
    [item addObserver:self forKeyPath:@"status" options:NSKeyValueObservingOptionInitial | NSKeyValueObservingOptionNew
              context:itemStatusContext];
    [_player replaceCurrentItemWithPlayerItem:item];
}

- (void)observeValueForKeyPath:(NSString *)keyPath ofObject:(id)object
                       change:(NSDictionary<NSKeyValueChangeKey, id> *)change context:(void *)context {
    if (context != itemStatusContext) {
        [super observeValueForKeyPath:keyPath ofObject:object change:change context:context];
        return;
    }
    __weak NastiPlayerController *weakSelf = self;
    dispatch_async(dispatch_get_main_queue(), ^{
        [weakSelf updateItemStatus:object];
    });
}

- (void)updateItemStatus:(AVPlayerItem *)item {
    if (item != _item) {
        return;
    }
    if (item.status == AVPlayerItemStatusFailed) {
        [self reportError:item.error];
        return;
    }
    if (item.status != AVPlayerItemStatusReadyToPlay || _itemReady) {
        return;
    }
    _itemReady = YES;
    if (_videoMode) {
        _videoSurface.playerLayer.player = _player;
        _videoSurface.hidden = NO;
    }
    if (_positionPending) {
        [self seekMilliseconds:_requestedPosition];
    } else {
        [self applyPlaybackIntent];
    }
}

- (void)applyPlaybackIntent {
    if (_itemReady && !_positionPending && !_playbackError && _wantsPlaying) {
        if (_pendingFadeIn > 0) {
            NSTimeInterval seconds = _pendingFadeIn;
            _pendingFadeIn = 0;
            [self cancelFade];
            _gain = 0.0f;
            [self applyVolume];
            [_player play];
            [self fadeGainTo:1.0f over:seconds then:nil];
            return;
        }
        // Full level unless a ramp is under way (an end-of-track fade, a crossfade).
        if (!_fadeTimer && _gain < 1.0f) {
            _gain = 1.0f;
            [self applyVolume];
        }
        [_player play];
    } else if (!_pausing) {
        [_player pause];
    }
}

- (void)setPlaybackRequested:(BOOL)requested {
    [self setPlaybackRequested:requested fade:0];
}

/// Pause after fading out, or start with a fade in, over `seconds` (0 = at once).
- (void)setPlaybackRequested:(BOOL)requested fade:(NSTimeInterval)seconds {
    if (!_identifier || _playbackError) {
        return;
    }
    BOOL audible = _itemReady && _player.timeControlStatus != AVPlayerTimeControlStatusPaused;
    BOOL wasPausing = _pausing;
    _wantsPlaying = requested;
    _transportUsed = YES;
    _pausing = NO;
    if (!requested && seconds > 0 && audible) {
        _pausing = YES;
        __weak NastiPlayerController *weakSelf = self;
        [self fadeGainTo:0.0f over:seconds then:^{
            NastiPlayerController *player = weakSelf;
            if (!player || !player->_pausing) return;
            player->_pausing = NO;
            [player applyPlaybackIntent];
        }];
        return;
    }
    if (requested && wasPausing) {
        // Resumed while still fading out: it never stopped, so come back up from here.
        [self fadeGainTo:1.0f over:seconds then:nil];
        return;
    }
    [self cancelFade];
    _pendingFadeIn = requested ? seconds : 0;
    if (_ended && requested) {
        [self seekMilliseconds:0];
    } else {
        [self applyPlaybackIntent];
    }
}

- (void)startAlignedAtMilliseconds:(uint64_t)position {
    uint64_t duration = milliseconds(_item.duration);
    uint64_t target = duration ? MIN(duration, position) : position;
    _wantsPlaying = YES;
    _transportUsed = YES;
    [_player setRate:1.0f time:CMTimeMake((int64_t)target, 1000) atHostTime:kCMTimeInvalid];
}

- (void)seekMilliseconds:(uint64_t)position {
    if (!_pausing) [self cancelFade];
    _seekRetries = 3;
    [self startSeekTo:position];
}

- (void)startSeekTo:(uint64_t)position {
    if (!_identifier || _playbackError) {
        return;
    }
    if (_ended && _source.restart) {
        _source.restart(_source.context);
    }
    uint64_t duration = _item ? milliseconds(_item.duration) : 0;
    _requestedPosition = duration > 0 ? MIN(position, duration) : MIN(position, (uint64_t)INT64_MAX);
    _positionPending = YES;
    _ended = NO;
    if (!_itemReady) {
        return;
    }
    [_player pause];
    uint64_t revision = ++_seekRevision;
    [_item cancelPendingSeeks];
    CMTime target = CMTimeMake((int64_t)_requestedPosition, 1000);
    __weak NastiPlayerController *weakSelf = self;
    [_player seekToTime:target toleranceBefore:kCMTimeZero toleranceAfter:kCMTimeZero
       completionHandler:^(BOOL finished) {
        dispatch_async(dispatch_get_main_queue(), ^{
            NastiPlayerController *player = weakSelf;
            if (!player || player->_seekRevision != revision) {
                return; // A newer seek or another item took over.
            }
            // Interrupted without a newer seek (e.g. a rate change on a switch candidate): the
            // position is not where it was asked to be yet, so try again before calling it ready.
            if (!finished && player->_seekRetries > 0 && player->_itemReady && !player->_playbackError) {
                player->_seekRetries -= 1;
                [player startSeekTo:player->_requestedPosition];
                return;
            }
            player->_positionPending = NO;
            [player applyPlaybackIntent];
        });
    }];
}

- (void)setVolume:(float)volume {
    _userVolume = fmaxf(0.0f, fminf(1.0f, volume));
    [self applyVolume];
}

- (void)setAudioOutputUID:(NSString *)identifier {
    if (_player.audioOutputDeviceUniqueID != identifier &&
        ![_player.audioOutputDeviceUniqueID isEqualToString:identifier]) {
        _player.audioOutputDeviceUniqueID = identifier;
    }
}

- (BOOL)setVideoFrame:(NSRect)rect window:(NSWindow *)window {
    NSView *webView = findWebView(window.contentView);
    NSView *container = webView.superview;
    if (!container) {
        [self clearVideoFrame];
        return NO;
    }
    if (!webView.isFlipped) {
        rect.origin.y = NSHeight(webView.bounds) - NSMaxY(rect);
    }
    rect = NSIntersectionRect(rect, webView.bounds);
    if (NSIsEmptyRect(rect)) {
        [self clearVideoFrame];
        return YES;
    }
    NSRect frame = [webView convertRect:rect toView:container];
    if (!_videoSurface) {
        _videoSurface = [[NastiVideoSurface alloc] initWithFrame:frame];
    }
    if (_videoSurface.superview != container) {
        [_videoSurface removeFromSuperview];
        [container addSubview:_videoSurface positioned:NSWindowAbove relativeTo:webView];
    }
    if (!NSEqualRects(_videoSurface.frame, frame)) {
        _videoSurface.frame = frame;
    }
    BOOL show = _videoMode && _itemReady && !_playbackError;
    _videoSurface.playerLayer.player = show ? _player : nil;
    _videoSurface.hidden = !show;
    return YES;
}

- (void)clearVideoFrame {
    _videoSurface.playerLayer.player = nil;
    [_videoSurface removeFromSuperview];
    _videoSurface = nil;
}

- (NSString *)status {
    if (!_identifier) {
        return @"idle";
    }
    if (_playbackError) {
        return @"error";
    }
    if (_ended) {
        return @"ended";
    }
    if (!_itemReady || _positionPending) {
        return @"loading";
    }
    if (_pausing) {
        return @"paused";
    }
    switch (_player.timeControlStatus) {
        case AVPlayerTimeControlStatusPlaying:
            return @"playing";
        case AVPlayerTimeControlStatusWaitingToPlayAtSpecifiedRate:
            return @"loading";
        case AVPlayerTimeControlStatusPaused:
            return _transportUsed ? @"paused" : @"ready";
    }
}

- (NSDictionary *)snapshot {
    NSString *status = [self status];
    uint64_t duration = _item ? milliseconds(_item.duration) : 0;
    uint64_t position = _positionPending ? _requestedPosition : milliseconds(_player.currentTime);
    if (_ended && duration > 0) {
        position = duration;
    }
    return @{
        @"videoId": _identifier ?: (id)NSNull.null,
        @"mode": _videoMode ? @"video" : @"audio",
        @"status": status,
        @"positionMs": @(position),
        @"durationMs": @(duration),
        @"volume": @(_userVolume),
        @"error": _playbackError ?: (id)NSNull.null,
        @"spectrum": [status isEqualToString:@"playing"] ? spectrumDictionary(_tap) ?: (id)NSNull.null : (id)NSNull.null
    };
}

- (void)shutdown {
    [self cancelFade];
    [self replaceCurrentAsset];
    [self clearVideoFrame];
}

@end

static NastiPlayerController *controller;
static NastiPlayerController *candidate;
static NastiPlayerController *parkedAudio;
/// Decision D20: the track a crossfade is leaving, fading out under the new current one.
static NastiPlayerController *outgoing;
static NSString *selectedOutput;
static AudioObjectPropertyListenerBlock outputListener;

static void dropOutgoing(void) {
    [outgoing shutdown];
    outgoing = nil;
}

static NastiPlayerController *currentController(void) {
    if (!controller) {
        controller = [[NastiPlayerController alloc] init];
        [controller setAudioOutputUID:selectedOutput];
    }
    return controller;
}

static NSTimer *nowPlayingTimer;
static NSDictionary *lastNowPlaying;
static MPNowPlayingPlaybackState lastNowPlayingState = MPNowPlayingPlaybackStateUnknown;
static NSArray *remoteTargets;

static void publishNowPlaying(void) {
    NSDictionary *snapshot = [controller snapshot];
    NSString *status = snapshot[@"status"];
    MPNowPlayingInfoCenter *center = MPNowPlayingInfoCenter.defaultCenter;
    if (!snapshot || snapshot[@"videoId"] == NSNull.null || [status isEqual:@"error"]) {
        if (lastNowPlaying) {
            center.nowPlayingInfo = nil;
            center.playbackState = MPNowPlayingPlaybackStateStopped;
            lastNowPlaying = nil;
            lastNowPlayingState = MPNowPlayingPlaybackStateStopped;
        }
        return;
    }
    BOOL playing = [status isEqual:@"playing"];
    NSDictionary *info = @{
        MPMediaItemPropertyTitle: controller.mediaTitle.length ? controller.mediaTitle : snapshot[@"videoId"],
        MPMediaItemPropertyArtist: controller.mediaArtist ?: @"",
        MPMediaItemPropertyPlaybackDuration: @([snapshot[@"durationMs"] doubleValue] / 1000.0),
        MPNowPlayingInfoPropertyElapsedPlaybackTime: @([snapshot[@"positionMs"] doubleValue] / 1000.0),
        MPNowPlayingInfoPropertyPlaybackRate: @(playing ? 1 : 0),
        MPNowPlayingInfoPropertyMediaType: @([snapshot[@"mode"] isEqual:@"video"] ? MPNowPlayingInfoMediaTypeVideo : MPNowPlayingInfoMediaTypeAudio)
    };
    MPNowPlayingPlaybackState state = playing ? MPNowPlayingPlaybackStatePlaying :
        [status isEqual:@"ended"] ? MPNowPlayingPlaybackStateStopped : MPNowPlayingPlaybackStatePaused;
    if (![info isEqual:lastNowPlaying]) {
        center.nowPlayingInfo = info;
        lastNowPlaying = info;
    }
    if (lastNowPlayingState != state) {
        center.playbackState = state;
        lastNowPlayingState = state;
    }
}

static MPRemoteCommandHandlerStatus requestTransport(BOOL playing, BOOL toggle) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NSDictionary *snapshot = [controller snapshot];
        if (snapshot && snapshot[@"videoId"] != NSNull.null) {
            dropOutgoing();
            BOOL requested = toggle ? ![snapshot[@"status"] isEqual:@"playing"] : playing;
            [controller setPlaybackRequested:requested];
            publishNowPlaying();
        }
    });
    return MPRemoteCommandHandlerStatusSuccess;
}

// Previous / next from Control Center, media keys and AirPods. The queue lives in the web UI, so
// these only report the request; Rust forwards it to the frontend as a `playback-remote` event.
static void (*remoteSkipHandler)(int32_t direction) = NULL;

void nasti_native_set_remote_skip_handler(void (*handler)(int32_t direction)) {
    remoteSkipHandler = handler;
}

static MPRemoteCommandHandlerStatus requestSkip(int32_t direction) {
    if (!remoteSkipHandler) return MPRemoteCommandHandlerStatusCommandFailed;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (remoteSkipHandler) remoteSkipHandler(direction);
    });
    return MPRemoteCommandHandlerStatusSuccess;
}

static void installMediaCommands(void) {
    if (nowPlayingTimer) return;
    MPRemoteCommandCenter *center = MPRemoteCommandCenter.sharedCommandCenter;
    NSArray<MPRemoteCommand *> *commands = @[center.playCommand, center.pauseCommand,
        center.togglePlayPauseCommand, center.changePlaybackPositionCommand,
        center.nextTrackCommand, center.previousTrackCommand];
    for (MPRemoteCommand *command in commands) command.enabled = YES;
    remoteTargets = @[
        [center.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            return requestTransport(YES, NO);
        }],
        [center.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            return requestTransport(NO, NO);
        }],
        [center.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            return requestTransport(NO, YES);
        }],
        [center.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            double seconds = ((MPChangePlaybackPositionCommandEvent *)event).positionTime;
            if (!isfinite(seconds) || seconds < 0 || seconds >= (double)INT64_MAX / 1000)
                return MPRemoteCommandHandlerStatusCommandFailed;
            dispatch_async(dispatch_get_main_queue(), ^{
                dropOutgoing();
                [controller seekMilliseconds:(uint64_t)llround(seconds * 1000)];
                publishNowPlaying();
            });
            return MPRemoteCommandHandlerStatusSuccess;
        }],
        [center.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            return requestSkip(1);
        }],
        [center.previousTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
            (void)event;
            return requestSkip(-1);
        }]
    ];
    nowPlayingTimer = [NSTimer timerWithTimeInterval:1 repeats:YES block:^(NSTimer *timer) {
        (void)timer;
        publishNowPlaying();
    }];
    [NSRunLoop.mainRunLoop addTimer:nowPlayingTimer forMode:NSRunLoopCommonModes];
}

static void removeMediaCommands(void) {
    [nowPlayingTimer invalidate];
    nowPlayingTimer = nil;
    MPRemoteCommandCenter *center = MPRemoteCommandCenter.sharedCommandCenter;
    NSArray<MPRemoteCommand *> *commands = @[center.playCommand, center.pauseCommand,
        center.togglePlayPauseCommand, center.changePlaybackPositionCommand,
        center.nextTrackCommand, center.previousTrackCommand];
    [remoteTargets enumerateObjectsUsingBlock:^(id target, NSUInteger index, BOOL *stop) {
        (void)stop;
        [commands[index] removeTarget:target];
    }];
    remoteTargets = nil;
    publishNowPlaying();
}

static void applyOutput(NSString *identifier) {
    selectedOutput = [identifier copy];
    [controller setAudioOutputUID:selectedOutput];
    [candidate setAudioOutputUID:selectedOutput];
    [parkedAudio setAudioOutputUID:selectedOutput];
    [outgoing setAudioOutputUID:selectedOutput];
}

static BOOL containsOutput(NSArray<NSDictionary<NSString *, NSString *> *> *outputs, NSString *identifier) {
    for (NSDictionary<NSString *, NSString *> *device in outputs) {
        if ([device[@"id"] isEqualToString:identifier]) return YES;
    }
    return NO;
}

static void validateOutput(NSArray<NSDictionary<NSString *, NSString *> *> *outputs) {
    if (outputs && selectedOutput && !containsOutput(outputs, selectedOutput)) {
        applyOutput(nil);
    }
}

static void observeOutputDevices(void) {
    if (outputListener) return;
    AudioObjectPropertyListenerBlock listener = ^(UInt32 count, const AudioObjectPropertyAddress *addresses) {
        (void)count;
        (void)addresses;
        if (selectedOutput) validateOutput(NastiPlaybackOutputs());
    };
    if (AudioObjectAddPropertyListenerBlock(kAudioObjectSystemObject, &NastiPlaybackDevicesProperty,
                                            dispatch_get_main_queue(), listener) == noErr) {
        outputListener = listener;
    }
}

void nasti_native_load(const char *url, const char *audio_url, const char *video_id, const char *title, const char *artist, bool is_video,
                       uint64_t position_ms, bool autoplay, uint64_t fade_in_ms, NastiPlaybackSource source) {
    @autoreleasepool {
        dropOutgoing();
        [parkedAudio shutdown];
        parkedAudio = nil;
        NSString *urlString = [NSString stringWithUTF8String:url];
        currentController().mediaTitle = [NSString stringWithUTF8String:title];
        currentController().mediaArtist = [NSString stringWithUTF8String:artist];
        installMediaCommands();
        [currentController() loadURL:[NSURL URLWithString:urlString]
                           companion:audio_url ? [NSURL URLWithString:[NSString stringWithUTF8String:audio_url]] : nil
                          identifier:[NSString stringWithUTF8String:video_id]
                               video:is_video positionMs:position_ms playbackRequested:autoplay source:source];
        if (autoplay && fade_in_ms > 0) [currentController() setPlaybackRequested:YES fade:fade_in_ms / 1000.0];
        publishNowPlaying();
    }
}

void nasti_native_prepare(const char *url, const char *audio_url, const char *video_id, const char *title, const char *artist, bool is_video, NastiPlaybackSource source) {
    @autoreleasepool {
        nasti_native_cancel_preparation();
        candidate = [[NastiPlayerController alloc] init];
        candidate.mediaTitle = [NSString stringWithUTF8String:title];
        candidate.mediaArtist = [NSString stringWithUTF8String:artist];
        [candidate setAudioOutputUID:selectedOutput];
        [candidate loadURL:[NSURL URLWithString:[NSString stringWithUTF8String:url]]
                 companion:audio_url ? [NSURL URLWithString:[NSString stringWithUTF8String:audio_url]] : nil
                identifier:[NSString stringWithUTF8String:video_id]
                     video:is_video positionMs:0 playbackRequested:NO source:source];
    }
}

bool nasti_native_prepare_parked_audio(const char *video_id) {
    NSString *identifier = [NSString stringWithUTF8String:video_id];
    NSDictionary *audio = [parkedAudio snapshot];
    if (![audio[@"videoId"] isEqual:identifier] || [audio[@"status"] isEqual:@"error"]) {
        return false;
    }
    nasti_native_cancel_preparation();
    candidate = parkedAudio;
    return true;
}

void nasti_native_seek_preparation(uint64_t position_ms) {
    if (candidate != parkedAudio) [candidate seekMilliseconds:position_ms];
}

bool nasti_native_commit_preparation(bool autoplay, bool align_time, uint64_t position_ms) {
    NSDictionary *prepared = [candidate snapshot];
    BOOL restoring = candidate && candidate == parkedAudio;
    if (!restoring && ![prepared[@"status"] isEqualToString:@"ready"]) {
        return false;
    }
    dropOutgoing();
    NSDictionary *previous = [currentController() snapshot];
    float volume = [previous[@"volume"] floatValue];
    BOOL enteringVideo = [prepared[@"mode"] isEqual:@"video"] && [previous[@"mode"] isEqual:@"audio"]
        && previous[@"videoId"] != NSNull.null && ![previous[@"status"] isEqual:@"error"];
    if (enteringVideo) {
        [parkedAudio shutdown];
        [controller setPlaybackRequested:NO];
        parkedAudio = controller;
    } else {
        [controller shutdown];
        if (restoring) parkedAudio = nil;
        else if ([prepared[@"mode"] isEqual:@"audio"]) {
            [parkedAudio shutdown];
            parkedAudio = nil;
        }
    }
    controller = candidate;
    candidate = nil;
    [controller setVolume:volume];
    if (autoplay && align_time) {
        [controller startAlignedAtMilliseconds:position_ms];
    } else {
        [controller setPlaybackRequested:autoplay];
        if (align_time) {
            uint64_t prepared_position = [prepared[@"positionMs"] unsignedLongLongValue];
            uint64_t drift = MAX(prepared_position, position_ms) - MIN(prepared_position, position_ms);
            if (drift > 80) [controller seekMilliseconds:position_ms];
        }
    }
    installMediaCommands();
    publishNowPlaying();
    return true;
}

void nasti_native_cancel_preparation(void) {
    if (candidate != parkedAudio) [candidate shutdown];
    candidate = nil;
}

void nasti_native_set_playing(bool playing, uint64_t fade_ms) {
    dropOutgoing();
    [currentController() setPlaybackRequested:playing fade:fade_ms / 1000.0];
    publishNowPlaying();
}

void nasti_native_seek(uint64_t position_ms) {
    dropOutgoing();
    [currentController() seekMilliseconds:position_ms];
    publishNowPlaying();
}

void nasti_native_set_volume(float volume) {
    [currentController() setVolume:volume];
    [outgoing setVolume:volume];
}

void nasti_native_fade(float gain, uint64_t duration_ms) {
    [controller fadeGainTo:gain over:duration_ms / 1000.0 then:nil];
}

bool nasti_native_crossfade_preparation(uint64_t duration_ms) {
    NSDictionary *prepared = [candidate snapshot];
    if (!candidate || candidate == parkedAudio || !controller || ![prepared[@"status"] isEqualToString:@"ready"]
        || ![prepared[@"mode"] isEqual:@"audio"]) {
        return false;
    }
    NSTimeInterval seconds = duration_ms / 1000.0;
    dropOutgoing();
    [parkedAudio shutdown];
    parkedAudio = nil;
    NastiPlayerController *leaving = controller;
    controller = candidate;
    candidate = nil;
    [controller setVolume:[leaving userVolume]];
    [controller setPlaybackRequested:YES fade:seconds];
    outgoing = leaving;
    [leaving fadeGainTo:0.0f over:seconds then:^{
        if (outgoing == leaving) dropOutgoing();
    }];
    installMediaCommands();
    publishNowPlaying();
    return true;
}

bool nasti_native_set_output(const char *identifier) {
    @autoreleasepool {
        NSString *output = identifier ? [NSString stringWithUTF8String:identifier] : nil;
        if (identifier && (!output || !containsOutput(NastiPlaybackOutputs(), output))) {
            return false;
        }
        applyOutput(output);
        if (output) observeOutputDevices();
        return true;
    }
}

bool nasti_native_set_video_frame(void *window, bool shown, double x, double y, double width, double height) {
    @autoreleasepool {
        if (!shown) {
            [controller clearVideoFrame];
            return true;
        }
        return [currentController() setVideoFrame:NSMakeRect(x, y, width, height) window:(__bridge NSWindow *)window];
    }
}

static char *copyJSON(NSDictionary *value) {
    if (!value) return NULL;
    NSData *json = [NSJSONSerialization dataWithJSONObject:value options:0 error:NULL];
    if (!json) {
        return NULL;
    }
    char *buffer = malloc(json.length + 1);
    if (buffer) {
        memcpy(buffer, json.bytes, json.length);
        buffer[json.length] = '\0';
    }
    return buffer;
}

char *nasti_native_copy_snapshot(void) {
    @autoreleasepool {
        return copyJSON([currentController() snapshot]);
    }
}

char *nasti_native_copy_preparation(void) {
    @autoreleasepool {
        return copyJSON([candidate snapshot]);
    }
}

char *nasti_native_copy_outputs(void) {
    @autoreleasepool {
        NSArray *outputs = NastiPlaybackOutputs();
        if (!outputs) return NULL;
        validateOutput(outputs);
        return copyJSON(@{
            @"supported": @YES,
            @"devices": outputs,
            @"defaultDeviceId": NastiDefaultPlaybackOutputID() ?: (id)NSNull.null,
            @"selectedDeviceId": selectedOutput ?: (id)NSNull.null,
        });
    }
}

void nasti_native_free_snapshot(char *text) {
    free(text);
}

void nasti_native_shutdown(void) {
    if (!NSThread.isMainThread) {
        dispatch_async(dispatch_get_main_queue(), ^{ nasti_native_shutdown(); });
        return;
    }
    nasti_native_cancel_preparation();
    dropOutgoing();
    [controller shutdown];
    [parkedAudio shutdown];
    parkedAudio = nil;
    controller = nil;
    if (nowPlayingTimer) removeMediaCommands();
    selectedOutput = nil;
    if (outputListener) {
        AudioObjectRemovePropertyListenerBlock(kAudioObjectSystemObject, &NastiPlaybackDevicesProperty,
                                               dispatch_get_main_queue(), outputListener);
        outputListener = nil;
    }
}
