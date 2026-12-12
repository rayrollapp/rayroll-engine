// Apple object ownership and writer backpressure stay on this side of the FFI.
#import <AVFoundation/AVFoundation.h>
#import <Metal/Metal.h>
#import <VideoToolbox/VideoToolbox.h>

// The rendering thread owns the FIFO. Metal only publishes completion for a
// single frame and retains its Core Video resources even if export is cancelled.
enum { MaxFramesInFlight = 3 };

@interface VeloraFrame : NSObject {
@public
    CVMetalTextureRef texture;
    CVPixelBufferRef pixels;
    uint32_t index;
    dispatch_semaphore_t ready;
    NSString *gpuError;
}
@end

@implementation VeloraFrame
- (void)dealloc {
    if (texture) CFRelease(texture);
    if (pixels) CFRelease(pixels);
}
@end

@interface VeloraTarget : NSObject {
@public
    id<MTLDevice> device;
    id<MTLCommandQueue> queue;
    AVAssetWriter *writer;
    AVAssetWriterInput *input;
    AVAssetWriterInputPixelBufferAdaptor *adaptor;
    CVMetalTextureCacheRef cache;
    VeloraFrame *current;
    NSMutableArray<VeloraFrame *> *pending;
    int fps;
    NSString *error;
}
@end

@implementation VeloraTarget
- (void)dealloc {
    if (cache) CFRelease(cache);
    if (writer.status == AVAssetWriterStatusWriting) [writer cancelWriting];
}
@end

void *vel_create(void **device, void **queue) {
    VeloraTarget *t = [VeloraTarget new];
    t->device = MTLCreateSystemDefaultDevice();
    t->queue = [t->device newCommandQueue];
    if (!t->queue) return NULL;
    *device = (__bridge void *)t->device;
    *queue = (__bridge void *)t->queue;
    return (__bridge_retained void *)t;
}

void vel_drop(void *ptr) {
    VeloraTarget *t = (__bridge_transfer VeloraTarget *)ptr;
    (void)t;
}

static const char *failure(VeloraTarget *t, NSString *message) {
    t->error = [NSString stringWithFormat:@"%@ (%@)", message,
                t->writer.error.localizedDescription ?: @"hardware backend"];
    return t->error.UTF8String;
}

const char *vel_start(void *ptr, const char *path, int width, int height, int fps) {
    VeloraTarget *t = (__bridge VeloraTarget *)ptr;
    @try {
        t->fps = fps;
        t->pending = [NSMutableArray arrayWithCapacity:MaxFramesInFlight];
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:NO relativeToURL:nil];
        NSError *error = nil;
        t->writer = [[AVAssetWriter alloc] initWithURL:url fileType:AVFileTypeMPEG4 error:&error];
        if (!t->writer) return failure(t, error.localizedDescription);
        NSDictionary *settings = @{
            AVVideoCodecKey: AVVideoCodecTypeH264,
            AVVideoWidthKey: @(width), AVVideoHeightKey: @(height),
            AVVideoColorPropertiesKey: @{
                AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2
            },
            AVVideoEncoderSpecificationKey: @{
                (__bridge NSString *)kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder: @YES
            },
            AVVideoCompressionPropertiesKey: @{
                AVVideoExpectedSourceFrameRateKey: @(fps),
                AVVideoAverageBitRateKey: @(MAX(1000000., (double)width * height * fps * 0.16)),
                AVVideoAllowFrameReorderingKey: @NO
            }
        };
        t->input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:settings];
        t->input.mediaTimeScale = fps * 1000;
        NSDictionary *attributes = @{
            (id)kCVPixelBufferWidthKey: @(width), (id)kCVPixelBufferHeightKey: @(height),
            (id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
            (id)kCVPixelBufferIOSurfacePropertiesKey: @{},
            (id)kCVPixelBufferMetalCompatibilityKey: @YES
        };
        t->adaptor = [[AVAssetWriterInputPixelBufferAdaptor alloc] initWithAssetWriterInput:t->input
                                                        sourcePixelBufferAttributes:attributes];
        if (![t->writer canAddInput:t->input]) return failure(t, @"Unsupported H.264 settings");
        [t->writer addInput:t->input];
        if (![t->writer startWriting]) return failure(t, @"Cannot start VideoToolbox");
        [t->writer startSessionAtSourceTime:kCMTimeZero];
        if (!t->adaptor.pixelBufferPool ||
            CVMetalTextureCacheCreate(NULL, NULL, t->device, NULL, &t->cache) != kCVReturnSuccess)
            return failure(t, @"Cannot create shared Metal buffer pool");
        return NULL;
    } @catch (NSException *ex) { return failure(t, ex.reason); }
}

static const char *drain_oldest(VeloraTarget *t) {
    VeloraFrame *frame = t->pending.firstObject;
    if (dispatch_semaphore_wait(frame->ready, dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC)))
        return failure(t, [NSString stringWithFormat:@"Metal frame %u timed out", frame->index]);
    if (frame->gpuError)
        return failure(t, [NSString stringWithFormat:@"Metal frame %u: %@", frame->index, frame->gpuError]);

    double deadline = NSProcessInfo.processInfo.systemUptime + 30;
    while (!t->input.readyForMoreMediaData) {
        if (t->writer.status != AVAssetWriterStatusWriting ||
            NSProcessInfo.processInfo.systemUptime >= deadline)
            return failure(t, @"VideoToolbox stopped accepting frames");
        [NSThread sleepForTimeInterval:0.001];
    }
    if (![t->adaptor appendPixelBuffer:frame->pixels withPresentationTime:CMTimeMake(frame->index, t->fps)])
        return failure(t, [NSString stringWithFormat:@"VideoToolbox rejected frame %u", frame->index]);
    [t->pending removeObjectAtIndex:0];
    return NULL;
}

const char *vel_texture(void *ptr, void **result) {
    VeloraTarget *t = (__bridge VeloraTarget *)ptr;
    @try {
        VeloraFrame *frame = [VeloraFrame new];
        frame->ready = dispatch_semaphore_create(0);
        for (;;) {
            CVPixelBufferPoolRef pool = t->adaptor.pixelBufferPool;
            if (!pool || t->writer.status != AVAssetWriterStatusWriting)
                return failure(t, @"VideoToolbox buffer pool unavailable");
            if (CVPixelBufferPoolCreatePixelBuffer(NULL, pool, &frame->pixels) == kCVReturnSuccess)
                break;
            // A small pool may need one of our queued buffers before it can grow.
            if (!t->pending.count) return failure(t, @"Cannot allocate shared frame");
            const char *error = drain_oldest(t);
            if (error) return error;
        }
        NSDictionary *options = @{
            (id)kCVMetalTextureUsage: @(MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead)
        };
        if (CVMetalTextureCacheCreateTextureFromImage(NULL, t->cache, frame->pixels,
                (__bridge CFDictionaryRef)options, MTLPixelFormatBGRA8Unorm,
                CVPixelBufferGetWidth(frame->pixels), CVPixelBufferGetHeight(frame->pixels), 0, &frame->texture))
            return failure(t, @"Cannot map shared frame to Metal");
        t->current = frame;
        *result = (__bridge void *)CVMetalTextureGetTexture(frame->texture);
        return *result ? NULL : failure(t, @"Missing Metal texture");
    } @catch (NSException *ex) { return failure(t, ex.reason); }
}

const char *vel_submit(void *ptr, uint32_t index) {
    VeloraTarget *t = (__bridge VeloraTarget *)ptr;
    @try {
        // Skia has committed this frame on the same queue. A marker after it
        // lets us wait for the oldest frame without synchronizing newer draws.
        id<MTLCommandBuffer> marker = [t->queue commandBuffer];
        if (!marker) return failure(t, @"Cannot create Metal completion marker");
        VeloraFrame *frame = t->current;
        frame->index = index;
        [marker addCompletedHandler:^(id<MTLCommandBuffer> buffer) {
            if (buffer.status != MTLCommandBufferStatusCompleted)
                frame->gpuError = buffer.error.localizedDescription ?: @"Metal completion failed";
            dispatch_semaphore_signal(frame->ready);
        }];
        [marker commit];
        [t->pending addObject:frame];
        t->current = nil;
        return t->pending.count >= MaxFramesInFlight ? drain_oldest(t) : NULL;
    } @catch (NSException *ex) { return failure(t, ex.reason); }
}

const char *vel_finish(void *ptr, uint32_t frames) {
    VeloraTarget *t = (__bridge VeloraTarget *)ptr;
    @try {
        while (t->pending.count) {
            const char *error = drain_oldest(t);
            if (error) return error;
        }
        [t->writer endSessionAtSourceTime:CMTimeMake(frames, t->fps)];
        [t->input markAsFinished];
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [t->writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
        if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC)))
            return failure(t, @"VideoToolbox finish timed out");
        return t->writer.status == AVAssetWriterStatusCompleted ? NULL : failure(t, @"Cannot finalize MP4");
    } @catch (NSException *ex) { return failure(t, ex.reason); }
}
