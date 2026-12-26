// Apple object ownership and writer backpressure stay on this side of the FFI.
#import <AVFoundation/AVFoundation.h>
#import <Metal/Metal.h>
#import <VideoToolbox/VideoToolbox.h>

// The rendering thread owns the FIFO. Metal only publishes completion for a
// single frame and retains its Core Video resources even if export is cancelled.
enum { MaxFramesInFlight = 3 };

@interface RayrollFrame : NSObject {
@public
    CVMetalTextureRef texture;
    CVPixelBufferRef pixels;
    uint32_t index;
    dispatch_semaphore_t ready;
    NSString *gpuError;
}
@end

@implementation RayrollFrame
- (void)dealloc {
    if (texture) CFRelease(texture);
    if (pixels) CFRelease(pixels);
}
@end

@interface RayrollTarget : NSObject {
@public
    id<MTLDevice> device;
    id<MTLCommandQueue> queue;
    AVAssetWriter *writer;
    AVAssetWriterInput *input;
    AVAssetWriterInputPixelBufferAdaptor *adaptor;
    CVMetalTextureCacheRef cache;
    RayrollFrame *current;
    NSMutableArray<RayrollFrame *> *pending;
    size_t width, height;
    NSDictionary *pixelAttributes;
    int fps;
    NSString *error;
}
@end

@implementation RayrollTarget
- (void)dealloc {
    if (cache) CFRelease(cache);
    if (writer.status == AVAssetWriterStatusWriting) [writer cancelWriting];
}
@end

void *vel_create(void **device, void **queue) {
    RayrollTarget *t = [RayrollTarget new];
    t->device = MTLCreateSystemDefaultDevice();
    t->queue = [t->device newCommandQueue];
    if (!t->queue) return NULL;
    *device = (__bridge void *)t->device;
    *queue = (__bridge void *)t->queue;
    return (__bridge_retained void *)t;
}

void vel_drop(void *ptr) {
    RayrollTarget *t = (__bridge_transfer RayrollTarget *)ptr;
    (void)t;
}

static const char *failure(RayrollTarget *t, NSString *message) {
    t->error = [NSString stringWithFormat:@"%@ (%@)", message,
                t->writer.error.localizedDescription ?: @"hardware backend"];
    return t->error.UTF8String;
}

const char *vel_start(void *ptr, const char *path, int width, int height, int fps) {
    RayrollTarget *t = (__bridge RayrollTarget *)ptr;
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
        // Allocate IOSurfaces directly. The writer-owned pool can trap in
        // CVPixelBufferPoolCreatePixelBuffer during repeated segment exports.
        t->width = width;
        t->height = height;
        t->pixelAttributes = @{
            (id)kCVPixelBufferIOSurfacePropertiesKey: @{},
            (id)kCVPixelBufferMetalCompatibilityKey: @YES
        };
        t->adaptor = [[AVAssetWriterInputPixelBufferAdaptor alloc] initWithAssetWriterInput:t->input
                                                        sourcePixelBufferAttributes:nil];
        if (![t->writer canAddInput:t->input]) return failure(t, @"Unsupported H.264 settings");
        [t->writer addInput:t->input];
        if (![t->writer startWriting]) return failure(t, @"Cannot start VideoToolbox");
        [t->writer startSessionAtSourceTime:kCMTimeZero];
        if (!t->adaptor ||
            CVMetalTextureCacheCreate(NULL, NULL, t->device, NULL, &t->cache) != kCVReturnSuccess)
            return failure(t, @"Cannot create Metal texture cache");
        return NULL;
    } @catch (NSException *ex) { return failure(t, ex.reason); }
}

static const char *drain_oldest(RayrollTarget *t) {
    RayrollFrame *frame = t->pending.firstObject;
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
    RayrollTarget *t = (__bridge RayrollTarget *)ptr;
    @try {
        RayrollFrame *frame = [RayrollFrame new];
        frame->ready = dispatch_semaphore_create(0);
        if (t->writer.status != AVAssetWriterStatusWriting)
            return failure(t, @"VideoToolbox writer unavailable");
        if (CVPixelBufferCreate(NULL, t->width, t->height, kCVPixelFormatType_32BGRA,
                (__bridge CFDictionaryRef)t->pixelAttributes, &frame->pixels) != kCVReturnSuccess)
            return failure(t, @"Cannot allocate shared frame");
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
    RayrollTarget *t = (__bridge RayrollTarget *)ptr;
    @try {
        // Skia has committed this frame on the same queue. A marker after it
        // lets us wait for the oldest frame without synchronizing newer draws.
        id<MTLCommandBuffer> marker = [t->queue commandBuffer];
        if (!marker) return failure(t, @"Cannot create Metal completion marker");
        RayrollFrame *frame = t->current;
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
    RayrollTarget *t = (__bridge RayrollTarget *)ptr;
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
