//! Screenshots that go through the editor.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use serde_json::Value;
use tool_core::screen::{
    EditorOutcome, EditorSession, PictureEditor, PreparedEditor, Rect, RgbImage, ScreenError, Screenshot,
};
use tool_os::screen_error;

use crate::orders::Order;
use crate::panics::panic_error;
use crate::saving::{ShotContent, ShotSaver};
use crate::shared::Shared;
use crate::shot::ShotMode;

/// Opens pictures in the editor and saves what the user makes of them.
pub(crate) struct Editing {
    pub(crate) shared: Arc<Shared>,
    pub(crate) editor: Arc<dyn PictureEditor>,
    pub(crate) saver: Arc<ShotSaver>,
}

impl Editing {
    /// For the next picture.
    pub(crate) fn prepare(&self) -> Box<dyn PreparedEditor> {
        self.editor.prepare()
    }

    /// Returns as soon as the editor has the picture. Each editor has a thread that waits for it.
    pub(crate) fn open(&self, editor: Box<dyn PreparedEditor>, shot: Screenshot) {
        let Screenshot { image, region } = shot;
        let log = &self.shared.log;
        log.info(&format!("SHOT_ANNOTATE| region={}x{}, launching annotator", region.width, region.height));
        let picture = Arc::new(image);
        if let Err(error) = self.launch(editor, &picture, region) {
            log.error(&format!("SHOT_ERROR   | failed to launch annotator: {error}"));
            let problem = format!("Could not launch the annotator: {error}");
            self.saver.save_without_notes(&picture, region, &problem);
        }
    }

    fn launch(
        &self,
        editor: Box<dyn PreparedEditor>,
        picture: &Arc<RgbImage>,
        region: Rect,
    ) -> Result<(), ScreenError> {
        let open = self.shared.status.editing();
        let started = Instant::now();
        let session = editor.open(Arc::clone(picture))?;
        let milliseconds = started.elapsed().as_secs_f64() * 1000.0;
        self.shared.log.info(&format!("SHOT_LAUNCH  | annotator spawned in {milliseconds:.0} ms"));
        let shared = Arc::clone(&self.shared);
        let picture = OpenPicture {
            shared: Arc::clone(&shared),
            saver: Arc::clone(&self.saver),
            picture: Arc::clone(picture),
            region,
        };
        let wait = move || {
            // Until the last message about it has been shown.
            let _open = open;
            shared.carry_out(Order::TakeScreenshot(ShotMode::Edit), || {
                picture.wait_for(session);
                Ok(())
            });
        };
        let waiting = thread::Builder::new().name("screen-editor".to_owned()).spawn(wait);
        waiting.map(drop).map_err(|error| screen_error(&error))
    }
}

/// A picture whose editor is open.
struct OpenPicture {
    shared: Arc<Shared>,
    saver: Arc<ShotSaver>,
    picture: Arc<RgbImage>,
    region: Rect,
}

impl OpenPicture {
    fn wait_for(&self, session: Box<dyn EditorSession>) {
        // Whatever happens in the editor, the picture must not get lost.
        let outcome = catch_unwind(AssertUnwindSafe(|| session.wait()))
            .unwrap_or_else(|panic| Err(panic_error(panic.as_ref())));
        match outcome.and_then(checked) {
            Ok(EditorOutcome::Discarded) => self.shared.log.info("SHOT_CANCEL  | annotation aborted"),
            Ok(EditorOutcome::Project { image, annotations }) => {
                self.save(&ShotContent::Project { image: &image, annotations: &annotations });
            }
            Ok(EditorOutcome::Pictures { notes, delivery }) => {
                self.save(&ShotContent::Pictures { notes: &notes, delivery });
            }
            Err(error) => self.rescue(&error),
        }
    }

    fn save(&self, content: &ShotContent<'_>) {
        self.saver.save(ShotMode::Edit, self.region, content);
    }

    fn rescue(&self, error: &ScreenError) {
        self.shared.log.error(&format!("SHOT_ERROR   | annotator session failed: {error}"));
        // At the end of the program an editor may fail because it is being closed. The user has
        // discarded the picture then.
        if !self.shared.status.is_stopping() {
            let problem = format!("Annotator failed before saving: {error}");
            self.saver.save_without_notes(&self.picture, self.region, &problem);
        }
    }
}

/// Refuses a result with which nothing useful can be saved. The editor checks its files as well, but a mistake there
/// would cost the user the picture.
fn checked(outcome: EditorOutcome) -> Result<EditorOutcome, ScreenError> {
    match &outcome {
        EditorOutcome::Pictures { notes, .. } if notes.is_empty() => {
            Err(ScreenError::new("the editor returned no picture"))
        }
        EditorOutcome::Project { annotations, .. } => match serde_json::from_slice::<Value>(annotations) {
            Ok(_) => Ok(outcome),
            Err(error) => Err(ScreenError::new(format!("the annotations are damaged: {error}"))),
        },
        _ => Ok(outcome),
    }
}
