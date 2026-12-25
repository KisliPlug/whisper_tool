//! Which device, program and file the start ends up with.

use tool_core::speech::{Device, EngineEvent, StartFailure};
use tool_fixtures::harness::Test;
use tool_speech::protocol::FailureKind;

use crate::fixture::{Fixture, not_ready, ready, say};
use crate::scripted_engine::Step;

pub(crate) const TESTS: &[Test] = &[
    ("the_graphics_card_is_used_when_it_works", the_graphics_card_is_used_when_it_works),
    ("the_processor_takes_over_with_its_own_file", the_processor_takes_over_with_its_own_file),
    ("the_processor_gets_the_large_file_on_request", the_processor_gets_the_large_file_on_request),
    ("a_lost_process_is_a_reason_for_the_processor", a_lost_process_is_a_reason_for_the_processor),
    ("a_missing_program_is_a_reason_for_the_processor", a_missing_program_is_a_reason_for_the_processor),
    ("a_wrong_model_file_is_final", a_wrong_model_file_is_final),
    ("a_damaged_model_file_is_deleted", a_damaged_model_file_is_deleted),
    ("a_damaged_silence_model_is_deleted", a_damaged_silence_model_is_deleted),
    ("a_failure_on_the_processor_is_final", a_failure_on_the_processor_is_final),
    ("the_larger_file_will_do_without_a_network", the_larger_file_will_do_without_a_network),
    ("a_start_without_a_model_says_what_is_missing", a_start_without_a_model_says_what_is_missing),
    ("the_error_output_is_added_to_the_log", the_error_output_is_added_to_the_log),
];

const EXACT_FILE: (&str, u64) = ("ggml-tiny.bin", 77_691_713);
const SMALL_FILE: (&str, u64) = ("ggml-tiny-q8_0.bin", 43_537_433);

/// The exit code of a program without one of its libraries.
const MISSING_LIBRARY: i32 = if cfg!(windows) { 0xC000_0135_u32.cast_signed() } else { 127 };

fn loading(model: &str, device: Device, compute: &str) -> EngineEvent {
    EngineEvent::Loading { model: model.to_owned(), device, compute: compute.to_owned() }
}

fn the_graphics_card_is_used_when_it_works() {
    let fixture = Fixture::new(&[vec![ready()]]).with_tiny_model(&[EXACT_FILE, SMALL_FILE]).on_device("auto");
    let running = fixture.start();
    assert_eq!((running.report.device, running.report.compute.as_str()), (Device::Cuda, "float16"));
    assert!(running.transcribe(&[]).unwrap().starts_with("ggml-tiny.bin,"));
    assert_eq!(running.stop(), [loading("tiny", Device::Cuda, "float16")]);
}

fn the_processor_takes_over_with_its_own_file() {
    for compute_type in ["float16", "float32"] {
        let scripts = [vec![not_ready(FailureKind::Device, "no card")], vec![ready()]];
        let mut fixture = Fixture::new(&scripts).with_tiny_model(&[EXACT_FILE, SMALL_FILE]).on_device("cuda");
        fixture.options.compute_type = compute_type.to_owned();
        let running = fixture.start();
        let report = &running.report;
        assert_eq!(
            (report.model.as_str(), report.device, report.compute.as_str()),
            ("tiny", Device::Cpu, "int8")
        );
        assert_eq!((report.load.as_millis(), report.warm_up.as_millis()), (1500, 250));
        assert!(running.transcribe(&[]).unwrap().starts_with("ggml-tiny-q8_0.bin,"));
        let expected = [
            loading("tiny", Device::Cuda, "float16"),
            EngineEvent::Fallback { reason: "no card".to_owned() },
            loading("tiny", Device::Cpu, "int8"),
        ];
        assert_eq!(running.stop(), expected);
    }
}

fn the_processor_gets_the_large_file_on_request() {
    let mut fixture = Fixture::new(&[vec![ready()]]).with_tiny_model(&[EXACT_FILE, SMALL_FILE]);
    fixture.options.compute_type = "float32".to_owned();
    let running = fixture.start();
    assert_eq!((running.report.device, running.report.compute.as_str()), (Device::Cpu, "float16"));
    assert!(running.transcribe(&[]).unwrap().starts_with("ggml-tiny.bin,"));
}

/// The reason why the graphics card has not been used, after a successful start on the processor.
fn fallback_reason(fixture: &Fixture) -> String {
    let running = fixture.start();
    assert_eq!(running.report.device, Device::Cpu);
    let is_fallback = |event| match event {
        EngineEvent::Fallback { reason } => Some(reason),
        _ => None,
    };
    running.stop().into_iter().find_map(is_fallback).unwrap()
}

fn a_lost_process_is_a_reason_for_the_processor() {
    let lost: [(Step, &str); 5] = [
        (not_ready(FailureKind::Load, "the model does not fit"), "the model does not fit"),
        (Step::Exit(MISSING_LIBRARY), "a library of the recognition program is missing ("),
        (Step::Exit(3), "the recognition process has ended ("),
        (Step::Say("ggml_cuda_init: ok".to_owned()), "the recognition process has sent something unexpected"),
        (say(&"ready"), "the recognition process has sent something unexpected"),
    ];
    for (step, expected) in lost {
        let fixture = Fixture::new(&[vec![step], vec![ready()]]).on_device("auto");
        let reason = fallback_reason(&fixture);
        assert!(reason.starts_with(expected), "{reason}");
    }
}

fn a_missing_program_is_a_reason_for_the_processor() {
    let mut fixture = Fixture::new(&[vec![ready()], vec![ready()]]).on_device("auto");
    fixture.options.programs.cuda = None;
    assert_eq!(fallback_reason(&fixture), "the program for it is missing");

    let program = fixture.path("no program");
    fixture.options.programs.cuda = Some(program.clone());
    let reason = fallback_reason(&fixture);
    assert!(reason.starts_with(&format!("{} cannot be started: ", program.display())), "{reason}");
}

fn a_wrong_model_file_is_final() {
    let scripts = [vec![not_ready(FailureKind::Input, "not a model")]];
    let fixture = Fixture::new(&scripts).on_device("auto");
    let (failure, events) = fixture.fail();
    assert_eq!(failure, StartFailure::Failed("not a model".to_owned()));
    assert_eq!(events, [loading(&fixture.options.model, Device::Cuda, "custom")]);
    assert_eq!(fixture.starts(), 1);
}

/// Expects that the file has been deleted, that the message says so, and that the processor has not been tried.
fn expect_deleted(fixture: &Fixture, name: &str) {
    let (failure, events) = fixture.fail();
    let path = fixture.path(name);
    let expected =
        format!("{} was damaged. It has been deleted, and the next start downloads it again", path.display());
    assert_eq!(failure, StartFailure::Failed(expected));
    assert!(!path.exists());
    assert_eq!(events, [loading(&fixture.options.model, Device::Cuda, "float16")]);
}

fn a_damaged_model_file_is_deleted() {
    let failures = [
        not_ready(FailureKind::Input, "not a model"),
        not_ready(FailureKind::Load, "the model cannot be loaded"),
        Step::Exit(3),
    ];
    for failure in failures {
        let fixture = Fixture::new(&[vec![failure]]).with_tiny_model(&[EXACT_FILE]).on_device("auto");
        expect_deleted(&fixture, EXACT_FILE.0);
    }
}

fn a_damaged_silence_model_is_deleted() {
    let failure = not_ready(FailureKind::SilenceModel, "the silence model is damaged");
    let fixture = Fixture::new(&[vec![failure]]).with_tiny_model(&[EXACT_FILE]).on_device("auto");
    expect_deleted(&fixture, "ggml-silero-v6.2.0.bin");
    assert!(fixture.path(EXACT_FILE.0).exists());
}

fn a_failure_on_the_processor_is_final() {
    let mut fixture = Fixture::new(&[vec![not_ready(FailureKind::Device, "not enough memory")]]);
    let (failure, events) = fixture.fail();
    assert_eq!(failure, StartFailure::Failed("not enough memory".to_owned()));
    assert_eq!(events, [loading(&fixture.options.model, Device::Cpu, "custom")]);

    fixture.options.programs.cpu = fixture.path("no program");
    let StartFailure::Failed(reason) = fixture.fail().0 else { panic!() };
    assert!(reason.contains("no program cannot be started: "), "{reason}");
}

fn the_larger_file_will_do_without_a_network() {
    let fixture = Fixture::new(&[vec![ready()]]).with_tiny_model(&[EXACT_FILE]);
    let running = fixture.start();
    assert_eq!((running.report.device, running.report.compute.as_str()), (Device::Cpu, "float16"));
    assert!(running.transcribe(&[]).unwrap().starts_with("ggml-tiny.bin,"));
    let log = fixture.error_log();
    assert!(log.starts_with("ggml-tiny-q8_0.bin cannot be downloaded (no network)"), "{log}");
}

fn a_start_without_a_model_says_what_is_missing() {
    let fixture = Fixture::new(&[]).with_tiny_model(&[]);
    let StartFailure::Failed(reason) = fixture.fail().0 else { panic!() };
    assert!(reason.starts_with("ggml-tiny-q8_0.bin cannot be downloaded (no network)"), "{reason}");
    assert_eq!(fixture.starts(), 0);
}

fn the_error_output_is_added_to_the_log() {
    let complain = |text: &str| vec![Step::Complain(text.to_owned()), ready()];
    let fixture = Fixture::new(&[complain("first"), complain("second")]);
    fixture.start().stop();
    fixture.start().stop();
    assert_eq!(fixture.error_log(), "first\nsecond\n");
}
