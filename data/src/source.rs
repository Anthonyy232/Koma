use crate::{
    ink::{Layer, Screen, CROP, INK, SKETCH},
    modules::clipboard,
    shapes::{ContractValue, DOMRect, Mark, ScreenCapture},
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
    screen: Option<Screen>,
    roots: Option<StorageRoots>,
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
        vec![
            (INK.into(), 5),
            (CROP.into(), 4),
            (SKETCH.into(), 4),
            ("backdrop".into(), 2),
        ]
    }

    fn draw_2d(
        &mut self,
        surface: &str,
        args: &[Value],
        ctx: &Context2d,
        frame: &Frame,
    ) -> Result<bool, DrawError> {
        if frame.cause.is_empty() && self.screen.as_ref().is_some_and(|s| s.complete(surface)) {
            return Ok(false);
        }
        let bad = || DrawError::Message(format!("invalid arguments for `{surface}`"));
        if let ("backdrop", [stills, region]) = (surface, args) {
            let stills = Vec::<ScreenCapture>::from_value(stills).ok_or_else(bad)?;
            let region = DOMRect::from_value(region).ok_or_else(bad)?;
            ctx.clear_rect(0.0, 0.0, frame.width, frame.height);
            crate::ink::desktop(ctx, &stills, &region, Some(&region))?;
            return Ok(false);
        }
        let (surface, marks, region, stills, scale, visible) = match (surface, args) {
            (INK, [marks, region, stills, scale, visible]) => {
                (INK, marks, region, stills, scale, Some(visible))
            }
            (CROP, [marks, region, stills, scale]) => (CROP, marks, region, stills, scale, None),
            (SKETCH, [marks, region, stills, scale]) => {
                (SKETCH, marks, region, stills, scale, None)
            }
            _ => return Err(bad()),
        };
        let region = DOMRect::from_value(region).ok_or_else(bad)?;
        let visible = match visible {
            Some(value) => DOMRect::from_value(value).ok_or_else(bad)?,
            None => region.clone(),
        };
        let layer = Layer {
            marks: Vec::<Mark>::from_value(marks).ok_or_else(bad)?,
            region,
            visible,
        };
        let stills = Vec::<ScreenCapture>::from_value(stills).ok_or_else(bad)?;
        let scale = scale.as_number().ok_or_else(bad)?;
        let roots = self.roots.as_ref().ok_or("storage is not configured")?;
        self.screen
            .take_if(|screen| !screen.matches(&stills, scale));
        let screen = self
            .screen
            .get_or_insert_with(|| Screen::new(stills, scale));
        if let Err(e) = screen.draw(ctx, frame, layer, surface, roots) {
            self.screen = None;
            return Err(e);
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
        self.screen = None;
        self.roots = Some(StorageRoots::new(data, cache, temporary));
        Ok(())
    }

    fn answer(&mut self, _: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match (source, args) {
            ("picture", [path, target]) => {
                let surface = text(target)?;
                if !matches!(surface, INK | CROP) {
                    return Err(DataError::BadArguments(format!(
                        "unknown picture surface: {surface}"
                    )));
                }
                Ok(Answer::Later(Request::capture_canvas(surface, text(path)?)))
            }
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
        args: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        match (source, args) {
            ("picture", [_, target]) => {
                captured_image(&outcome).map_err(DataError::Unavailable)?;
                let surface = text(target)?;
                if !self.screen.as_ref().is_some_and(|s| s.complete(surface)) {
                    return Err(DataError::Unavailable("picture is incomplete".into()));
                }
            }
            ("copy", _) => clipboard::write_reply(&outcome)?,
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
    use exact_runner::exact_canvas::list::{self, Op};
    use std::{fs, path::Path};

    fn black(scratch: &Path) -> ScreenCapture {
        fs::create_dir_all(scratch).unwrap();
        let mut encoder =
            png::Encoder::new(fs::File::create(scratch.join("black.png")).unwrap(), 12, 12);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0; 12 * 12 * 4]).unwrap();
        writer.finish().unwrap();
        let mut black = ScreenCapture {
            path: "app:/tmp/black.png".into(),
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
        let stills = [black(&scratch)];
        let mut koma = Koma::default();
        let ctx = Context2d::new();
        let images = exact_runner::exact_canvas::images_in(&ctx.env().images);
        for path in ["app:/tmp/black.png", "app:/tmp/other.png"] {
            images.answer(path, Ok((12, 12)), &[]);
        }
        let draw = |koma: &mut Koma, stills: &[ScreenCapture], scale: f64| {
            let mark = Mark {
                tool: crate::shapes::Tool::Pixelate,
                x1: 24.0,
                y1: 24.0,
                ..Mark::default()
            };
            let args = [
                vec![mark].to_value(),
                DOMRect {
                    x: 0.,
                    y: 0.,
                    width: 24.,
                    height: 24.,
                }
                .to_value(),
                stills.to_vec().to_value(),
                Value::Number(scale),
                DOMRect {
                    width: 24.,
                    height: 24.,
                    ..Default::default()
                }
                .to_value(),
            ];
            let frame = Frame {
                width: 24.0,
                height: 24.0,
                cause: exact_runner::exact_canvas::Causes::MOUNT,
                ..Frame::default()
            };
            koma.draw_2d(INK, &args, &ctx, &frame)
        };
        assert!(draw(&mut koma, &stills, 1.0).is_err());
        koma.configure_storage("".into(), "".into(), scratch.clone())
            .unwrap();
        let mut wrong_size = stills.clone();
        wrong_size[0].height = 6.0;
        assert!(draw(&mut koma, &wrong_size, 1.0).is_err());
        let path = scratch.join("black.png");
        let mut moved = stills.clone();
        moved[0].screen.client_rect.as_mut().unwrap().x = 12.0;
        let mut other = stills.clone();
        other[0].path = "app:/tmp/other.png".into();
        for (changed, scale) in [(&stills, 2.0), (&moved, 1.0), (&other, 1.0)] {
            black(&scratch);
            draw(&mut koma, &stills, 1.0).unwrap();
            fs::remove_file(&path).unwrap();
            assert!(draw(&mut koma, &stills, 1.0).is_ok());
            assert!(draw(&mut koma, changed, scale).is_err());
            assert!(draw(&mut koma, &stills, 1.0).is_err());
        }
        fs::remove_dir(&scratch).unwrap();
    }

    #[test]
    fn empty_space_is_cleared_once_and_export_reuses_the_bitmap() {
        let ctx = Context2d::new();
        let frame = Frame {
            cause: exact_runner::exact_canvas::Causes::MOUNT,
            width: 300.0,
            height: 200.0,
            ..Default::default()
        };
        let stills = Vec::<ScreenCapture>::new().to_value();
        let mut koma = Koma::default();
        koma.configure_storage("".into(), "".into(), "".into())
            .unwrap();
        let args = [
            Vec::<Mark>::new().to_value(),
            DOMRect {
                x: 0.,
                y: 0.,
                width: 300.,
                height: 200.,
            }
            .to_value(),
            stills,
            Value::Number(1.0),
            DOMRect {
                width: 300.,
                height: 200.,
                ..Default::default()
            }
            .to_value(),
        ];
        koma.draw_2d(INK, &args, &ctx, &frame).unwrap();
        assert!(koma.screen.as_ref().unwrap().complete(INK));
        assert!(!koma.screen.as_ref().unwrap().complete(CROP));
        let lists = ctx.take_lists();
        let first = list::records(&lists[0]).unwrap()[0];
        assert_eq!(first.op, Op::ClearRect);
        assert_eq!(
            first.operands().collect::<Vec<_>>(),
            [0.0, 0.0, 300.0, 200.0]
        );
        let capture = Frame {
            cause: Default::default(),
            ..frame
        };
        koma.draw_2d(INK, &args, &ctx, &capture).unwrap();
        assert!(ctx.take_lists().is_empty());
        koma.draw_2d(CROP, &args[..4], &ctx, &frame).unwrap();
        assert!(koma.screen.as_ref().unwrap().complete(CROP));
        assert!(koma.screen.as_ref().unwrap().complete(INK));
        assert!(!ctx.take_lists().is_empty());
        koma.draw_2d(CROP, &args[..4], &ctx, &capture).unwrap();
        assert!(ctx.take_lists().is_empty());
    }
}
