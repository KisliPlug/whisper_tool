//! What the words of `config.yaml` stand for.

use std::path::{Path, PathBuf};

use super::catalog::PublishedModel;

/// The value of `model_size`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Model {
    Published(&'static PublishedModel),
    /// A file of the user, in the format of whisper.cpp.
    Own(PathBuf),
}

impl Model {
    /// Takes a name, or the path of a `.bin` file that exists.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        if let Some(model) = PublishedModel::find(text) {
            return Ok(Self::Published(model));
        }
        let path = Path::new(text);
        if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("bin")) {
            let names: Vec<_> = PublishedModel::names().collect();
            let names = names.join(", ");
            return Err(format!("model_size: expected {names} or the path of a .bin file, got {text:?}"));
        }
        if !path.is_file() {
            return Err(format!("model_size: there is no file {text}"));
        }
        Ok(Self::Own(path.to_owned()))
    }

    /// Such a model cannot tell languages apart and writes English whatever it hears.
    pub(crate) fn knows_only_english(&self) -> bool {
        let name = match self {
            Self::Published(model) => model.name.into(),
            Self::Own(path) => path.file_stem().unwrap_or_default().to_string_lossy(),
        };
        // The number format may follow: `ggml-small.en-q8_0.bin`.
        name.split('-').any(|part| part.ends_with(".en"))
    }
}

/// The value of `compute_type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComputeType {
    Float16,
    Float32,
    Int8,
    Int8Float16,
}

impl ComputeType {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        match text {
            "float16" => Ok(Self::Float16),
            "float32" => Ok(Self::Float32),
            "int8" => Ok(Self::Int8),
            "int8_float16" => Ok(Self::Int8Float16),
            _ => Err(format!("compute_type: expected float16, float32, int8 or int8_float16, got {text:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn other_model_names_are_refused_with_the_list_of_known_ones() {
        for name in ["distil-large-v3", "Systran/faster-whisper-medium", "models/turbo", "Turbo", ""] {
            assert_eq!(
                Model::parse(name).unwrap_err(),
                format!(
                    "model_size: expected tiny, tiny.en, base, base.en, small, small.en, medium, medium.en, \
                     large-v1, large-v2, large-v3, large-v3-turbo, large, turbo or the path of a .bin file, \
                     got {name:?}"
                )
            );
        }
    }

    #[test]
    fn a_file_of_the_user_is_taken_when_it_exists() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("моя модель.BIN");
        let text = path.to_str().unwrap();
        assert_eq!(Model::parse(text).unwrap_err(), format!("model_size: there is no file {text}"));
        fs::write(&path, "weights").unwrap();
        assert_eq!(Model::parse(text), Ok(Model::Own(path)));
    }

    #[test]
    fn english_models_are_known_by_their_name() {
        assert!(Model::parse("small.en").unwrap().knows_only_english());
        assert!(!Model::parse("small").unwrap().knows_only_english());
        assert!(!Model::parse("turbo").unwrap().knows_only_english());
        assert!(Model::Own("D:/models/ggml-base.en-q5_1.bin".into()).knows_only_english());
        assert!(!Model::Own("D:/models.en/ggml-base.bin".into()).knows_only_english());
    }

    #[test]
    fn other_number_formats_are_refused() {
        assert_eq!(ComputeType::parse("int8_float16"), Ok(ComputeType::Int8Float16));
        assert_eq!(
            ComputeType::parse("int16").unwrap_err(),
            r#"compute_type: expected float16, float32, int8 or int8_float16, got "int16""#
        );
    }
}
