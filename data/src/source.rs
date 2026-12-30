use crate::{
    ink,
    shapes::{Mark, Point},
};
use exact_gpu_surface::{
    device::{ByteRange, Rect, Size, atlas_texture},
    *,
};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use std::io::Read;
use tiny_skia::{IntRect, Pixmap, PixmapPaint, Transform};

#[derive(Deserialize)]
struct Display {
    x: i32,
    y: i32,
    image: String,
}

struct Picture {
    previous: Option<IntRect>,
    ink: ink::Ink,
    texture: Handle<Texture>,
    group: Handle<BindGroup>,
}

#[derive(Default)]
pub struct Editor {
    desktop: Option<Pixmap>,
    displays: String,
    area: Option<IntRect>,
    marks: Vec<Mark>,
    picture: Option<Picture>,
    scale: f64,
}

fn parse<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, Refusal> {
    serde_json::from_str(value).map_err(|e| Refusal(e.to_string()))
}

fn desktop(cx: &Cx, args: &Args) -> Result<Pixmap, Refusal> {
    let width = args.number("pixelWidth")? as u32;
    let height = args.number("pixelHeight")? as u32;
    let mut image = Pixmap::new(width, height).ok_or("Invalid desktop dimensions")?;
    let displays: Vec<Display> = parse(args.string("displays")?)?;
    if displays.is_empty() {
        return Err("No captured display".into());
    }
    for display in displays {
        let mut png = Vec::new();
        cx.open_granted_file(&display.image)?
            .read_to_end(&mut png)
            .map_err(|e| e.to_string())?;
        let still = Pixmap::decode_png(&png).map_err(|e| e.to_string())?;
        image.draw_pixmap(
            display.x,
            display.y,
            still.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    Ok(image)
}

impl Picture {
    fn new(gpu: &mut Gpu<'_>, source: &Pixmap) -> Result<Self, Refusal> {
        let size = Size {
            width: source.width(),
            height: source.height(),
        };
        let texture = gpu.handle();
        let view = gpu.handle();
        let group = gpu.handle();
        let layout = gpu.layout(0)?;
        let binding = Binding {
            binding: 0,
            resource: BindingResource::Texture(view),
        };
        gpu.frame().commands.extend([
            Command::CreateTexture(texture, atlas_texture(size)),
            Command::CreateTextureView(view, texture),
            Command::CreateBindGroup(group, layout, vec![binding]),
        ]);
        let picture = Self {
            previous: None,
            ink: ink::Ink::default(),
            texture,
            group,
        };
        picture.upload(gpu.frame(), source, 0, 0);
        Ok(picture)
    }

    fn upload(&self, frame: &mut Frame, pixels: &Pixmap, x: u32, y: u32) {
        let width = pixels.width();
        let height = pixels.height();
        let region = Rect {
            x,
            y,
            width,
            height,
        };
        let bytes = ByteRange {
            offset: frame.bytes.len() as u32,
            length: pixels.data().len() as u32,
        };
        frame.bytes.extend_from_slice(pixels.data());
        frame.commands.push(Command::WriteTexture(
            self.texture,
            region,
            bytes,
            width * 4,
            0,
        ));
    }
}

impl Surface for Editor {
    const ARGS: &'static [Arg] = &[
        Arg::number("pixelWidth"),
        Arg::number("pixelHeight"),
        Arg::number("ratio"),
        Arg::number("x"),
        Arg::number("y"),
        Arg::number("width"),
        Arg::number("height"),
        Arg::string("displays"),
        Arg::string("strokes"),
    ];
    const PIPELINES: &'static [Pipeline] = &[Pipeline {
        wgsl: wgsl!("desktop.wgsl"),
        vertex: "corner",
        fragment: "pixel",
        instance: &[],
        bindings: &[BindingLayout {
            binding: 0,
            visibility: Stages::Fragment,
            kind: BindingKind::Texture,
        }],
        topology: Topology::TriangleStrip,
        blend: Blend::Replace,
    }];

    fn new(_: &mut Cx) -> Result<Self, Refusal> {
        Ok(Self::default())
    }

    fn device(&mut self, _: &mut Gpu<'_>) -> Result<(), Refusal> {
        self.picture = None;
        Ok(())
    }

    fn args(&mut self, args: &Args, cx: &mut Cx) -> Result<(), Refusal> {
        let displays = args.string("displays")?;
        if displays != self.displays {
            self.desktop = Some(desktop(cx, args)?);
            displays.clone_into(&mut self.displays);
            self.picture = None;
        }
        self.scale = args.number("ratio")?;
        let px = |name| args.number(name).map(|v| (v * self.scale).round());
        self.area = IntRect::from_xywh(
            px("x")? as i32,
            px("y")? as i32,
            px("width")? as u32,
            px("height")? as u32,
        );
        self.marks = parse(args.string("strokes")?)?;
        for mark in &mut self.marks {
            mark.text = percent_decode_str(&mark.text)
                .decode_utf8()
                .map_err(|e| e.to_string())?
                .into_owned();
        }
        Ok(())
    }

    fn draw(&mut self, view: &View, gpu: &mut Gpu<'_>) -> Result<Next, Refusal> {
        let source = self.desktop.as_ref().ok_or("No screenshot")?;
        let [width, height] = view.size;
        if width.abs_diff(source.width()) > 1 || height.abs_diff(source.height()) > 1 {
            return Err("Display layout changed. Take a new screenshot.".into());
        }
        let picture = match &mut self.picture {
            Some(picture) => picture,
            None => self.picture.insert(Picture::new(gpu, source)?),
        };
        let area = self.area.filter(|_| !self.marks.is_empty());
        if let Some(old) = picture.previous.filter(|old| Some(*old) != area) {
            picture.ink = ink::Ink::default();
            let original = source.clone_rect(old).ok_or("Invalid previous selection")?;
            picture.upload(gpu.frame(), &original, old.x() as u32, old.y() as u32);
        }
        if let Some(area) = area {
            let mut crop = source.clone_rect(area).ok_or("Invalid selection")?;
            let origin = Point {
                x: area.x() as f64 / self.scale,
                y: area.y() as f64 / self.scale,
            };
            picture
                .ink
                .paint(&mut crop, &self.marks, &origin, self.scale)?;
            picture.upload(gpu.frame(), &crop, area.x() as u32, area.y() as u32);
        }
        picture.previous = area;
        gpu.pass([0.; 4], |pass| {
            pass.pipeline(0);
            pass.bind(picture.group);
            pass.draw(4, 1);
        })?;
        Ok(Next::Rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn args(strokes: &str) -> Args {
        Args::default()
            .with_number("pixelWidth", 32.)
            .with_number("pixelHeight", 16.)
            .with_number("ratio", 2.)
            .with_number("x", 9.)
            .with_number("y", 1.)
            .with_number("width", 6.)
            .with_number("height", 6.)
            .with_string("displays", r#"[[0,0,"left"],[16,0,"right"]]"#)
            .with_string("strokes", strokes)
    }

    #[test]
    fn fail_when_the_capture_cannot_be_read() {
        let mut stage = Stage::<Editor>::new().unwrap();
        stage.resize([32, 16], 2.);
        assert!(stage.args(&args("[]")).is_err());
    }

    #[test]
    fn editing_the_second_display_and_undoing_after_device_loss_restores_its_pixels() {
        let mut stage = Stage::<Editor>::new().unwrap();
        stage.resize([32, 16], 2.);
        stage.set_file_opener(|name| {
            assert!(matches!(name, "left" | "right"));
            std::fs::File::open("assets/icon-16.png").map_err(|e| e.to_string().into())
        });
        let next = Duration::from_millis(17);
        stage
            .args(&args(r##"[["line","#ff0000",2,0,9,4,15,4,[],""]]"##))
            .unwrap();
        stage.run(next).unwrap();
        stage.lose();
        stage.run(next).unwrap();
        let center = |frame: &Frame| {
            frame
                .commands
                .iter()
                .rev()
                .find_map(|command| {
                    let Command::WriteTexture(_, region, bytes, stride, _) = command else {
                        return None;
                    };
                    let x = 24_u32.checked_sub(region.x)?;
                    let y = 8_u32.checked_sub(region.y)?;
                    if x >= region.width || y >= region.height {
                        return None;
                    }
                    let offset = (bytes.offset + y * stride + x * 4) as usize;
                    Some(frame.bytes[offset..offset + 4].to_vec())
                })
                .unwrap()
        };
        assert_eq!(center(stage.frames().last().unwrap()), [255, 0, 0, 255]);
        stage.args(&args("[]")).unwrap();
        stage.run(next).unwrap();
        let icon = Pixmap::load_png("assets/icon-16.png").unwrap();
        let pixel = icon.pixel(8, 8).unwrap();
        assert_eq!(
            center(stage.frames().last().unwrap()),
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        );
    }
}
