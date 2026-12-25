//! The part of `portaudio.h` that is used here, under the names of that file.

use std::ffi::{c_char, c_double, c_int, c_long, c_ulong, c_void};

/// Samples from -1 to 1.
pub(super) const PA_FLOAT_32: c_ulong = 0x1;
pub(super) const PA_NO_FLAG: c_ulong = 0;

/// Sound has been lost, because it was not fetched in time.
pub(super) const PA_INPUT_OVERFLOW: c_ulong = 0x2;

pub(super) const PA_CONTINUE: c_int = 0;
pub(super) const PA_ABORT: c_int = 2;

pub(super) const PA_NO_DEVICE: c_int = -1;

/// The driver has reported an error of its own, see [`Pa_GetLastHostErrorInfo`].
pub(super) const PA_UNANTICIPATED_HOST_ERROR: c_int = -9999;
/// The stream is running already.
pub(super) const PA_STREAM_IS_NOT_STOPPED: c_int = -9982;

#[repr(C)]
pub(super) struct PaDeviceInfo {
    pub(super) struct_version: c_int,
    pub(super) name: *const c_char,
    pub(super) host_api: c_int,
    pub(super) max_input_channels: c_int,
    pub(super) max_output_channels: c_int,
    pub(super) default_low_input_latency: c_double,
    pub(super) default_low_output_latency: c_double,
    pub(super) default_high_input_latency: c_double,
    pub(super) default_high_output_latency: c_double,
    pub(super) default_sample_rate: c_double,
}

#[repr(C)]
pub(super) struct PaHostApiInfo {
    pub(super) struct_version: c_int,
    pub(super) type_id: c_int,
    pub(super) name: *const c_char,
    pub(super) device_count: c_int,
    pub(super) default_input_device: c_int,
    pub(super) default_output_device: c_int,
}

#[repr(C)]
pub(super) struct PaHostErrorInfo {
    pub(super) host_api_type: c_int,
    pub(super) error_code: c_long,
    pub(super) error_text: *const c_char,
}

#[repr(C)]
pub(super) struct PaStreamParameters {
    pub(super) device: c_int,
    pub(super) channel_count: c_int,
    pub(super) sample_format: c_ulong,
    pub(super) suggested_latency: c_double,
    pub(super) host_api_specific_stream_info: *mut c_void,
}

pub(super) type PaStreamCallback = extern "C" fn(
    input: *const c_void,
    output: *mut c_void,
    frames: c_ulong,
    time_info: *const c_void,
    status: c_ulong,
    user_data: *mut c_void,
) -> c_int;

unsafe extern "C" {
    pub(super) fn Pa_Initialize() -> c_int;
    pub(super) fn Pa_Terminate() -> c_int;

    pub(super) fn Pa_GetDeviceCount() -> c_int;
    pub(super) fn Pa_GetDefaultInputDevice() -> c_int;
    pub(super) fn Pa_GetDeviceInfo(device: c_int) -> *const PaDeviceInfo;
    pub(super) fn Pa_GetHostApiInfo(host_api: c_int) -> *const PaHostApiInfo;
    pub(super) fn Pa_HostApiTypeIdToHostApiIndex(type_id: c_int) -> c_int;

    pub(super) safe fn Pa_GetErrorText(code: c_int) -> *const c_char;
    pub(super) fn Pa_GetLastHostErrorInfo() -> *const PaHostErrorInfo;

    pub(super) fn Pa_OpenStream(
        stream: *mut *mut c_void,
        input: *const PaStreamParameters,
        output: *const PaStreamParameters,
        sample_rate: c_double,
        frames_per_buffer: c_ulong,
        flags: c_ulong,
        callback: Option<PaStreamCallback>,
        user_data: *mut c_void,
    ) -> c_int;
    pub(super) fn Pa_StartStream(stream: *mut c_void) -> c_int;
    pub(super) fn Pa_IsStreamActive(stream: *mut c_void) -> c_int;
    pub(super) fn Pa_StopStream(stream: *mut c_void) -> c_int;
    pub(super) fn Pa_CloseStream(stream: *mut c_void) -> c_int;
}

#[cfg(all(test, windows))]
mod tests {
    use std::mem::offset_of;

    use super::*;

    unsafe extern "C" {
        safe static pa_layout: [usize; 16];
    }

    #[test]
    fn the_structures_have_the_shape_that_c_gives_them() {
        let shape = [
            size_of::<PaDeviceInfo>(),
            offset_of!(PaDeviceInfo, name),
            offset_of!(PaDeviceInfo, host_api),
            offset_of!(PaDeviceInfo, max_input_channels),
            offset_of!(PaDeviceInfo, default_high_input_latency),
            offset_of!(PaDeviceInfo, default_sample_rate),
            size_of::<PaHostApiInfo>(),
            offset_of!(PaHostApiInfo, name),
            size_of::<PaHostErrorInfo>(),
            offset_of!(PaHostErrorInfo, error_code),
            offset_of!(PaHostErrorInfo, error_text),
            size_of::<PaStreamParameters>(),
            offset_of!(PaStreamParameters, channel_count),
            offset_of!(PaStreamParameters, sample_format),
            offset_of!(PaStreamParameters, suggested_latency),
            offset_of!(PaStreamParameters, host_api_specific_stream_info),
        ];
        assert_eq!(shape, pa_layout);
    }
}
