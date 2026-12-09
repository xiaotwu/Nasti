#include "sound.h"

#include <math.h>
#include <stdatomic.h>
#include <string.h>

static const float bandHz[NASTI_EQ_BANDS] = {32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000};
static const float bandQ = 1.41f;  // about an octave wide each
static const float maxGainDb = 12.0f;
static const float wideSide = 1.4f;

// What the interface asked for. Written on the main thread, read by every tap.
static _Atomic float targetGains[NASTI_EQ_BANDS];
static _Atomic bool targetWiden;
static _Atomic bool targetNight;

void NastiSetSound(const float gains[NASTI_EQ_BANDS], bool widen, bool night) {
    for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) {
        float gain = isfinite(gains[i]) ? gains[i] : 0.0f;
        atomic_store(&targetGains[i], fmaxf(-maxGainDb, fminf(maxGainDb, gain)));
    }
    atomic_store(&targetWiden, widen);
    atomic_store(&targetNight, night);
}

static void peaking(float out[5], double rate, float hz, float gainDb) {
    if (fabsf(gainDb) < 0.01f || hz >= rate * 0.45) {
        out[0] = 1; out[1] = 0; out[2] = 0; out[3] = 0; out[4] = 0;
        return;
    }
    double a = pow(10.0, gainDb / 40.0);
    double w0 = 2.0 * M_PI * hz / rate;
    double alpha = sin(w0) / (2.0 * bandQ);
    double cosine = cos(w0);
    double a0 = 1.0 + alpha / a;
    out[0] = (float)((1.0 + alpha * a) / a0);
    out[1] = (float)(-2.0 * cosine / a0);
    out[2] = (float)((1.0 - alpha * a) / a0);
    out[3] = (float)(-2.0 * cosine / a0);
    out[4] = (float)((1.0 - alpha / a) / a0);
}

void NastiSoundPrepare(NastiSoundState *state, double sampleRate) {
    memset(state, 0, sizeof(*state));
    state->rate = sampleRate;
    state->width = 1.0f;
    state->preamp = 1.0f;
    for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) peaking(state->coefficients[i], sampleRate, bandHz[i], 0.0f);
}

/// Move `value` toward `target` by at most `step`.
static float glide(float value, float target, float step) {
    return value < target ? fminf(target, value + step) : fmaxf(target, value - step);
}

/// A gentle ceiling: untouched below 0.9, then bending smoothly toward 1.
static float soften(float x) {
    float magnitude = fabsf(x);
    if (magnitude <= 0.9f) return x;
    return copysignf(0.9f + 0.1f * tanhf((magnitude - 0.9f) / 0.1f), x);
}

void NastiSoundProcess(NastiSoundState *state, AudioBufferList *buffers, size_t frames) {
    if (!state || state->rate <= 0 || frames == 0) return;

    // Take up the targets. Changes glide over a few buffers so nothing clicks.
    float seconds = (float)(frames / state->rate);
    float targets[NASTI_EQ_BANDS];
    float loudest = 0.0f;
    bool flat = true;
    for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) {
        targets[i] = atomic_load(&targetGains[i]);
        loudest = fmaxf(loudest, targets[i]);
        if (fabsf(targets[i]) >= 0.01f || fabsf(state->gains[i]) >= 0.01f) flat = false;
    }
    float targetWidth = atomic_load(&targetWiden) ? wideSide : 1.0f;
    float targetMix = atomic_load(&targetNight) ? 1.0f : 0.0f;
    bool idle = flat && targetWidth == 1.0f && state->width == 1.0f && targetMix == 0.0f && state->night == 0.0f;
    if (idle) {
        if (state->active) {
            memset(state->memory, 0, sizeof(state->memory));
            state->envelope = 0.0f;
            state->preamp = 1.0f;
            state->active = false;
        }
        return;  // Original sound: leave the samples exactly as they are.
    }
    state->active = true;
    for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) {
        float next = glide(state->gains[i], targets[i], 60.0f * seconds);
        if (next != state->gains[i]) {
            state->gains[i] = next;
            peaking(state->coefficients[i], state->rate, bandHz[i], next);
        }
    }
    float fromWidth = state->width, fromMix = state->night, fromPreamp = state->preamp;
    state->width = glide(state->width, targetWidth, 4.0f * seconds);
    state->night = glide(state->night, targetMix, 4.0f * seconds);
    // Headroom for boosts, so a raised band does not push the loudest passages into the ceiling.
    state->preamp = powf(10.0f, -0.5f * loudest / 20.0f);

    // Gather the channels, interleaved or not.
    float *channel[NASTI_SOUND_CHANNELS];
    size_t stride[NASTI_SOUND_CHANNELS];
    size_t count = 0;
    for (UInt32 b = 0; b < buffers->mNumberBuffers && count < NASTI_SOUND_CHANNELS; ++b) {
        AudioBuffer *buffer = &buffers->mBuffers[b];
        size_t channels = buffer->mNumberChannels;
        if (!buffer->mData || channels == 0 || buffer->mDataByteSize / sizeof(float) < frames * channels) continue;
        for (size_t c = 0; c < channels && count < NASTI_SOUND_CHANNELS; ++c) {
            channel[count] = (float *)buffer->mData + c;
            stride[count] = channels;
            ++count;
        }
    }
    if (count == 0) return;

    const float attack = expf(-1.0f / (0.005f * (float)state->rate));
    const float release = expf(-1.0f / (0.25f * (float)state->rate));
    const float threshold = -24.0f, ratio = 3.0f, makeup = 8.0f;
    for (size_t frame = 0; frame < frames; ++frame) {
        float t = (float)(frame + 1) / (float)frames;
        float width = fromWidth + (state->width - fromWidth) * t;
        float mix = fromMix + (state->night - fromMix) * t;
        float preamp = fromPreamp + (state->preamp - fromPreamp) * t;
        float samples[NASTI_SOUND_CHANNELS];
        float peak = 0.0f;
        for (size_t c = 0; c < count; ++c) {
            float x = channel[c][frame * stride[c]];
            if (!isfinite(x)) x = 0.0f;
            x *= preamp;
            for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) {
                const float *k = state->coefficients[i];
                if (k[1] == 0.0f && k[0] == 1.0f) continue;
                float *z = state->memory[i][c];
                float y = k[0] * x + z[0];
                z[0] = k[1] * x - k[3] * y + z[1];
                z[1] = k[2] * x - k[4] * y;
                x = y;
            }
            samples[c] = x;
            peak = fmaxf(peak, fabsf(x));
        }
        if (count == 2 && width != 1.0f) {
            float mid = 0.5f * (samples[0] + samples[1]);
            float side = 0.5f * (samples[0] - samples[1]) * width;
            samples[0] = mid + side;
            samples[1] = mid - side;
        }
        float gain = 1.0f;
        if (mix > 0.0f) {
            float coefficient = peak > state->envelope ? attack : release;
            state->envelope = coefficient * state->envelope + (1.0f - coefficient) * peak;
            float level = 20.0f * log10f(fmaxf(state->envelope, 1.0e-6f));
            float reduction = level > threshold ? (threshold + (level - threshold) / ratio) - level : 0.0f;
            gain = powf(10.0f, mix * (reduction + makeup) / 20.0f);
        }
        for (size_t c = 0; c < count; ++c) {
            channel[c][frame * stride[c]] = soften(samples[c] * gain);
        }
    }
    // Guard against a filter that ran away (it shouldn't): start clean rather than stay silent.
    for (size_t i = 0; i < NASTI_EQ_BANDS; ++i) {
        for (size_t c = 0; c < count; ++c) {
            if (!isfinite(state->memory[i][c][0]) || !isfinite(state->memory[i][c][1])) {
                memset(state->memory, 0, sizeof(state->memory));
                return;
            }
        }
    }
}
