#pragma once

#include <CoreAudio/CoreAudioTypes.h>
#include <stdbool.h>

// Decision D21: sound effects applied to every item in the audio tap (equaliser, wider stereo,
// night-time compression). One setting for the whole app; each tap follows it.

enum { NASTI_EQ_BANDS = 10, NASTI_SOUND_CHANNELS = 8 };

/// Gains are in dB, clamped to ±12; `widen` spreads the stereo image; `night` evens out loudness.
void NastiSetSound(const float gains[NASTI_EQ_BANDS], bool widen, bool night);

typedef struct {
    double rate;
    float gains[NASTI_EQ_BANDS];   // current dB, gliding to the target
    float width;                   // current side gain (1 = unchanged)
    float night;                   // current compression mix (0 = off)
    float preamp;                  // current linear headroom gain
    float coefficients[NASTI_EQ_BANDS][5];
    float memory[NASTI_EQ_BANDS][NASTI_SOUND_CHANNELS][2];
    float envelope;
    bool active;
} NastiSoundState;

void NastiSoundPrepare(NastiSoundState *state, double sampleRate);
/// Runs on the audio thread: no locks, no allocation.
void NastiSoundProcess(NastiSoundState *state, AudioBufferList *buffers, size_t frames);
