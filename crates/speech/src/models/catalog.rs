//! The models that can be named in `config.yaml`, and their files.

use sha2::{Digest, Sha256};
use tool_core::speech::Device;

use super::ComputeType;

/// A model as it is published: a file in half precision and mostly a smaller, quantized one.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PublishedModel {
    pub(crate) name: &'static str,
    float16: Content,
    q8_0: Option<Content>,
    /// Only when there is no `q8_0`.
    q5_0: Option<Content>,
}

/// Size in bytes and SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Content(u64, &'static str);

/// A file whose content is known in advance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PublishedFile {
    pub(crate) name: String,
    pub(crate) address: String,
    pub(crate) bytes: u64,
    /// Hexadecimal digits in lower case.
    pub(crate) sha256: &'static str,
}

/// A file with weights and the word for their number format in log lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Weights {
    pub(crate) file: PublishedFile,
    pub(crate) compute: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WeightsChoice {
    pub(crate) wanted: Weights,
    /// Slower, but good enough when it is there and the wanted file cannot be fetched.
    pub(crate) substitute: Option<Weights>,
}

/// Both addresses contain the revision, so what is behind them never changes.
const WEIGHTS_FOLDER: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";
const SILENCE_FOLDER: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b";

/// The model that tells speech from silence. It is needed next to all others.
pub(crate) fn silence_model() -> PublishedFile {
    const CONTENT: Content =
        Content(885_098, "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987");
    PublishedFile::new(SILENCE_FOLDER, "ggml-silero-v6.2.0.bin", CONTENT)
}

/// Whether this is the content of the silence model. It is so small that every start can find out.
pub fn is_silence_model(content: &[u8]) -> bool {
    hexadecimal(&Sha256::digest(content)) == silence_model().sha256
}

/// The way checksums are written here.
pub(super) fn hexadecimal(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl PublishedFile {
    fn new(folder: &str, name: &str, Content(bytes, sha256): Content) -> Self {
        Self { name: name.to_owned(), address: format!("{folder}/{name}"), bytes, sha256 }
    }
}

impl PublishedModel {
    pub(crate) fn find(name: &str) -> Option<&'static Self> {
        let name = match name {
            "large" => "large-v3",
            "turbo" => "large-v3-turbo",
            name => name,
        };
        MODELS.iter().find(|model| model.name == name)
    }

    pub(crate) fn names() -> impl Iterator<Item = &'static str> {
        MODELS.iter().map(|model| model.name).chain(["large", "turbo"])
    }

    /// Half precision is slow on a processor. There `float16` stands for quantized weights.
    pub(crate) fn weights(&self, compute_type: ComputeType, device: Device) -> WeightsChoice {
        let exact = self.file("", "float16", self.float16);
        let on_processor = device == Device::Cpu;
        let wants_quantized = match compute_type {
            ComputeType::Float16 => on_processor,
            ComputeType::Float32 => false,
            ComputeType::Int8 | ComputeType::Int8Float16 => true,
        };
        match self.quantized().filter(|_| wants_quantized) {
            Some(wanted) => WeightsChoice { wanted, substitute: on_processor.then_some(exact) },
            None => WeightsChoice { wanted: exact, substitute: None },
        }
    }

    fn quantized(&self) -> Option<Weights> {
        let eight_bits = self.q8_0.map(|content| self.file("-q8_0", "int8", content));
        eight_bits.or_else(|| self.q5_0.map(|content| self.file("-q5_0", "q5_0", content)))
    }

    fn file(&self, suffix: &str, compute: &'static str, content: Content) -> Weights {
        let name = format!("ggml-{}{suffix}.bin", self.name);
        Weights { file: PublishedFile::new(WEIGHTS_FOLDER, &name, content), compute }
    }
}

static MODELS: [PublishedModel; 12] = [
    PublishedModel {
        name: "tiny",
        float16: Content(77_691_713, "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21"),
        q8_0: Some(Content(43_537_433, "c2085835d3f50733e2ff6e4b41ae8a2b8d8110461e18821b09a15c40c42d1cca")),
        q5_0: None,
    },
    PublishedModel {
        name: "tiny.en",
        float16: Content(77_704_715, "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f"),
        q8_0: Some(Content(43_550_795, "5bc2b3860aa151a4c6e7bb095e1fcce7cf12c7b020ca08dcec0c6d018bb7dd94")),
        q5_0: None,
    },
    PublishedModel {
        name: "base",
        float16: Content(147_951_465, "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe"),
        q8_0: Some(Content(81_768_585, "c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9")),
        q5_0: None,
    },
    PublishedModel {
        name: "base.en",
        float16: Content(147_964_211, "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002"),
        q8_0: Some(Content(81_781_811, "a4d4a0768075e13cfd7e19df3ae2dbc4a68d37d36a7dad45e8410c9a34f8c87e")),
        q5_0: None,
    },
    PublishedModel {
        name: "small",
        float16: Content(487_601_967, "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b"),
        q8_0: Some(Content(264_464_607, "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f")),
        q5_0: None,
    },
    PublishedModel {
        name: "small.en",
        float16: Content(487_614_201, "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d"),
        q8_0: Some(Content(264_477_561, "67a179f608ea6114bd3fdb9060e762b588a3fb3bd00c4387971be4d177958067")),
        q5_0: None,
    },
    PublishedModel {
        name: "medium",
        float16: Content(1_533_763_059, "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208"),
        q8_0: Some(Content(823_369_779, "42a1ffcbe4167d224232443396968db4d02d4e8e87e213d3ee2e03095dea6502")),
        q5_0: None,
    },
    PublishedModel {
        name: "medium.en",
        float16: Content(1_533_774_781, "cc37e93478338ec7700281a7ac30a10128929eb8f427dda2e865faa8f6da4356"),
        q8_0: Some(Content(823_382_461, "43fa2cd084de5a04399a896a9a7a786064e221365c01700cea4666005218f11c")),
        q5_0: None,
    },
    PublishedModel {
        name: "large-v1",
        float16: Content(3_094_623_691, "7d99f41a10525d0206bddadd86760181fa920438b6b33237e3118ff6c83bb53d"),
        q8_0: None,
        q5_0: None,
    },
    PublishedModel {
        name: "large-v2",
        float16: Content(3_094_623_691, "9a423fe4d40c82774b6af34115b8b935f34152246eb19e80e376071d3f999487"),
        q8_0: Some(Content(
            1_656_129_691,
            "fef54e6d898246a65c8285bfa83bd1807e27fadf54d5d4e81754c47634737e8c",
        )),
        q5_0: None,
    },
    PublishedModel {
        name: "large-v3",
        float16: Content(3_095_033_483, "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2"),
        q8_0: None,
        q5_0: Some(Content(
            1_081_140_203,
            "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1",
        )),
    },
    PublishedModel {
        name: "large-v3-turbo",
        float16: Content(1_624_555_275, "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69"),
        q8_0: Some(Content(874_188_075, "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1")),
        q5_0: None,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// All files that the publishers offer.
    fn published() -> BTreeMap<String, PublishedFile> {
        let manifest = tool_fixtures::document(env!("CARGO_MANIFEST_DIR"), "model_manifest");
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let file = |entry: &serde_json::Value| PublishedFile {
            name: text(&entry["file"]),
            address: text(&entry["url"]),
            bytes: entry["bytes"].as_u64().unwrap(),
            sha256: text(&entry["sha256"]).leak(),
        };
        manifest["files"].as_array().unwrap().iter().map(file).map(|file| (file.name.clone(), file)).collect()
    }

    #[test]
    fn every_file_is_described_as_it_is_published() {
        let published = published();
        assert_eq!(silence_model(), published["ggml-silero-v6.2.0.bin"]);
        for model in &MODELS {
            let exact = model.weights(ComputeType::Float16, Device::Cuda).wanted.file;
            assert_eq!(exact, published[&exact.name]);
            let small = model.weights(ComputeType::Int8, Device::Cuda).wanted.file;
            assert_eq!(small, published[&small.name]);
            let better = format!("ggml-{}-q8_0.bin", model.name);
            assert!(small.name == better || !published.contains_key(&better), "{better} is not used");
        }
    }

    #[test]
    fn another_content_is_not_the_silence_model() {
        assert!(!is_silence_model(b""));
        assert_eq!(hexadecimal(&[0, 0x0a, 0xff]), "000aff");
    }

    #[test]
    fn every_published_model_can_be_named() {
        let weights = published().into_keys().filter(|name| !name.contains("-q") && !name.contains("silero"));
        for name in weights {
            let name = name.trim_start_matches("ggml-").trim_end_matches(".bin").to_owned();
            assert_eq!(PublishedModel::find(&name).unwrap().name, name);
            assert!(PublishedModel::names().any(|known| known == name));
        }
        assert_eq!(PublishedModel::find("large").unwrap().name, "large-v3");
        assert_eq!(PublishedModel::find("turbo").unwrap().name, "large-v3-turbo");
    }

    fn choice(model: &str, compute_type: ComputeType, device: Device) -> (String, &'static str) {
        let wanted = PublishedModel::find(model).unwrap().weights(compute_type, device).wanted;
        (wanted.file.name, wanted.compute)
    }

    #[test]
    fn number_format_and_device_decide_about_the_file() {
        use ComputeType::{Float16, Float32, Int8, Int8Float16};
        use Device::{Cpu, Cuda};
        let exact = ("ggml-large-v3-turbo.bin".to_owned(), "float16");
        let small = ("ggml-large-v3-turbo-q8_0.bin".to_owned(), "int8");
        assert_eq!(choice("turbo", Float16, Cuda), exact);
        assert_eq!(choice("turbo", Float32, Cuda), exact);
        assert_eq!(choice("turbo", Int8Float16, Cuda), small);
        assert_eq!(choice("turbo", Int8, Cuda), small);
        assert_eq!(choice("turbo", Float16, Cpu), small);
        assert_eq!(choice("turbo", Int8, Cpu), small);
        assert_eq!(choice("turbo", Float32, Cpu), exact);
    }

    #[test]
    fn models_without_eight_bits_take_what_there_is() {
        let five_bits = ("ggml-large-v3-q5_0.bin".to_owned(), "q5_0");
        assert_eq!(choice("large-v3", ComputeType::Int8, Device::Cuda), five_bits);
        let exact = ("ggml-large-v1.bin".to_owned(), "float16");
        assert_eq!(choice("large-v1", ComputeType::Int8, Device::Cpu), exact);
    }

    #[test]
    fn only_the_processor_may_use_another_file() {
        let model = PublishedModel::find("tiny").unwrap();
        let on_processor = model.weights(ComputeType::Float16, Device::Cpu);
        assert_eq!(on_processor.substitute.unwrap().file.name, "ggml-tiny.bin");
        assert_eq!(model.weights(ComputeType::Float16, Device::Cuda).substitute, None);
        assert_eq!(model.weights(ComputeType::Int8, Device::Cuda).substitute, None);
    }
}
