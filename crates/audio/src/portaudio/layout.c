/* The PortAudio structures as the C compiler lays them out. A test compares them with `bindings.rs`. */

#include <stddef.h>

#include "portaudio.h"

const size_t pa_layout[] = {
    sizeof(PaDeviceInfo),
    offsetof(PaDeviceInfo, name),
    offsetof(PaDeviceInfo, hostApi),
    offsetof(PaDeviceInfo, maxInputChannels),
    offsetof(PaDeviceInfo, defaultHighInputLatency),
    offsetof(PaDeviceInfo, defaultSampleRate),
    sizeof(PaHostApiInfo),
    offsetof(PaHostApiInfo, name),
    sizeof(PaHostErrorInfo),
    offsetof(PaHostErrorInfo, errorCode),
    offsetof(PaHostErrorInfo, errorText),
    sizeof(PaStreamParameters),
    offsetof(PaStreamParameters, channelCount),
    offsetof(PaStreamParameters, sampleFormat),
    offsetof(PaStreamParameters, suggestedLatency),
    offsetof(PaStreamParameters, hostApiSpecificStreamInfo),
};
