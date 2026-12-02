//! What the interface asks of the desktop.

use crate::{
    ink::{self, Screen},
    modules::clipboard,
    shapes::{ContractValue, Mark, ScreenCapture, Tool},
};
use exact_data::storage::{self, StorageRoots};
use exact_runner::{
    canvas_capture::captured_image,
    exact_canvas::{Context2d, DrawError, Frame},
    Answer, DataError, DataSource, Outcome, Request, Store, Value,
};
use serde_json::json;
use std::path::PathBuf;

#[derive(Default)]
pub struct Koma {
    /// The paths of the stills pixelation read, and what it read from them.
    screen: Option<(Vec<String>, Screen)>,
    /// Set at activation, which comes before any capture.
    roots: Option<StorageRoots>,
}

impl Koma {
    /// `scale` follows from `stills`, so their paths are key enough.
    fn screen(&mut self, stills: &[ScreenCapture], scale: f64) -> Result<&Screen, DrawError> {
        let paths: Vec<_> = stills.iter().map(|still| still.path.clone()).collect();
        let screen = match self.screen.take() {
            Some((read, screen)) if read == paths => screen,
            _ => {
                let roots = self.roots.as_ref().expect("the host sets the roots");
                Screen::read(stills, roots, scale)
                    .map_err(|error| DrawError::Message(error.to_string()))?
            }
        };
        Ok(&self.screen.insert((paths, screen)).1)
    }
}

fn text(value: &Value) -> Result<&str, DataError> {
    value
        .as_str()
        .ok_or_else(|| DataError::BadArguments(format!("{value:?} is not text")))
}

impl DataSource for Koma {
    fn grants(&self) -> &str {
        "device.global-shortcuts
device.login-item
device.screen-recording capture.purpose
device.window-management
fs.read app:/tmp
fs.write app:/tmp
fs.write screenshots:/"
    }

    fn canvas_surfaces(&self) -> Vec<(String, usize)> {
        vec![("screen".into(), 1), ("ink".into(), 5)]
    }

    fn draw_2d(
        &mut self,
        surface: &str,
        args: &[Value],
        ctx: &Context2d,
        frame: &Frame,
    ) -> Result<bool, DrawError> {
        let bad = || DrawError::Message(format!("`{surface}` cannot be drawn with {args:?}"));
        // The canvas keeps what earlier draws left.
        ctx.clear_rect(0.0, 0.0, frame.width, frame.height);
        match (surface, args) {
            ("screen", [stills]) => {
                let stills = Vec::<ScreenCapture>::from_value(stills).ok_or_else(bad)?;
                ink::desktop(ctx, &stills, 0.0, 0.0);
            }
            ("ink", [marks, left, top, stills, scale]) => {
                let (Some(marks), Some(left), Some(top), Some(stills), Some(scale)) = (
                    Vec::<Mark>::from_value(marks),
                    left.as_number(),
                    top.as_number(),
                    Vec::<ScreenCapture>::from_value(stills),
                    scale.as_number(),
                ) else {
                    return Err(bad());
                };
                ink::desktop(ctx, &stills, left, top);
                let screen = if marks.iter().any(|mark| mark.tool == Tool::Pixelate) {
                    Some(self.screen(&stills, scale)?)
                } else {
                    None
                };
                ink::paint(ctx, &marks, left, top, frame.scale, screen);
            }
            _ => return Err(bad()),
        }
        Ok(false)
    }

    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }

    fn configure_storage(
        &mut self,
        data: PathBuf,
        cache: PathBuf,
        temporary: PathBuf,
    ) -> Result<(), DataError> {
        self.roots = Some(StorageRoots::new(data, cache, temporary));
        Ok(())
    }

    fn answer(&mut self, _: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match (source, args) {
            ("picture", [surface, path]) => Ok(Answer::Later(Request::capture_canvas(
                text(surface)?,
                text(path)?,
            ))),
            ("copy", [path]) => {
                let item = clipboard::ClipboardItem {
                    image_png: Some(text(path)?.into()),
                    ..Default::default()
                };
                let write = clipboard::WriteExactOptions {
                    data: vec![item],
                    ..Default::default()
                };
                Ok(Answer::Later(clipboard::write(&write)?))
            }
            ("save", [path, destination]) => {
                let copy = json!({"path": text(path)?, "destination": text(destination)?});
                Ok(Answer::Later(storage::request("fs.copyFile", copy)))
            }
            ("forget", [folder]) => {
                // No summed copy of the desktop outlives its files.
                self.screen = None;
                Ok(Answer::Later(storage::request(
                    "fs.rm",
                    json!({"path": text(folder)?}),
                )))
            }
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }

    fn parse(
        &mut self,
        _: &mut Store,
        source: &str,
        _: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        match source {
            "picture" => {
                captured_image(&outcome).map_err(DataError::Unavailable)?;
            }
            "copy" => clipboard::write_reply(&outcome)?,
            _ => {
                storage::response(outcome).map_err(DataError::Unavailable)?;
            }
        }
        Ok(Answer::Now(Value::Bool(true)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::DOMRect;
    use exact_runner::exact_canvas::list::{self, Op};
    use std::{fs, path::Path};

    /// A 12 px black still at `path`, its file `black.png` in `scratch`.
    fn black(scratch: &Path, path: &str) -> ScreenCapture {
        fs::create_dir_all(scratch).unwrap();
        let mut encoder =
            png::Encoder::new(fs::File::create(scratch.join("black.png")).unwrap(), 12, 12);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0; 12 * 12 * 4]).unwrap();
        writer.finish().unwrap();
        let mut black = ScreenCapture {
            path: path.into(),
            width: 12.0,
            height: 12.0,
            ..Default::default()
        };
        black.screen.client_rect = Some(DOMRect {
            width: 12.0,
            height: 12.0,
            ..Default::default()
        });
        black
    }

    #[test]
    fn pixelation_reads_a_capture_once_and_never_shows_an_earlier_one() {
        let scratch = std::env::temp_dir().join(format!("koma-{}", std::process::id()));
        let black = black(&scratch, "app:/tmp/black.png");
        let other = [ScreenCapture {
            path: "app:/tmp/other.png".into(),
            ..black.clone()
        }];
        let black = [black];
        let mut koma = Koma {
            roots: Some(StorageRoots::new("", "", &scratch)),
            ..Default::default()
        };
        koma.screen(&black, 1.0).unwrap();
        fs::remove_dir_all(&scratch).unwrap();
        // Files gone: only what was read can answer.
        assert!(koma.screen(&black, 1.0).is_ok());
        assert!(koma.screen(&other, 1.0).is_err());
    }

    #[test]
    fn a_still_that_is_not_an_app_file_is_not_read() {
        let scratch = std::env::temp_dir().join(format!("koma-outside-{}", std::process::id()));
        // Its name alone would find a file in the scratch folder.
        let roots = StorageRoots::new("", "", &scratch);
        let read = Screen::read(&[black(&scratch, "black.png")], &roots, 1.0);
        fs::remove_dir_all(&scratch).unwrap();
        assert!(read.is_err());
    }

    #[test]
    fn the_desktop_canvas_is_cleared_where_no_still_lands() {
        let ctx = Context2d::new();
        let frame = Frame {
            width: 300.0,
            height: 200.0,
            ..Default::default()
        };
        let stills = Vec::<ScreenCapture>::new().to_value();
        Koma::default()
            .draw_2d("screen", &[stills], &ctx, &frame)
            .unwrap();
        let lists = ctx.take_lists();
        let first = list::records(&lists[0]).unwrap()[0];
        assert_eq!(first.op, Op::ClearRect);
        assert_eq!(
            first.operands().collect::<Vec<_>>(),
            [0.0, 0.0, 300.0, 200.0]
        );
    }
}
