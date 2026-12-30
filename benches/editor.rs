use exact_gpu_surface::{Args, Stage};
use koma_data::Editor;
use std::fs::File;
use std::time::{Duration, Instant};
use tiny_skia::{Color, Pixmap};

fn main() {
    for [width, height] in [[1920, 1080], [3840, 2160]] {
        let path = std::env::temp_dir().join(format!("koma-bench-{}.png", std::process::id()));
        let mut image = Pixmap::new(width, height).unwrap();
        image.fill(Color::from_rgba8(80, 120, 160, 255));
        image.save_png(&path).unwrap();
        let file = path.clone();
        let mut stage = Stage::<Editor>::new().unwrap();
        stage.resize([width, height], 1.);
        stage.set_file_opener(move |_| File::open(&file).map_err(|e| e.to_string().into()));
        let args = |strokes: String| {
            Args::default()
                .with_number("pixelWidth", width.into())
                .with_number("pixelHeight", height.into())
                .with_number("ratio", 1.)
                .with_number("x", 20.)
                .with_number("y", 20.)
                .with_number("width", (width - 80).into())
                .with_number("height", (height - 120).into())
                .with_string("displays", r#"[[0,0,"display"]]"#)
                .with_string("strokes", strokes)
        };
        let start = Instant::now();
        stage.args(&args("[]".into())).unwrap();
        stage.run(Duration::ZERO).unwrap();
        let opened = start.elapsed();
        std::fs::remove_file(path).unwrap();
        let mut times = Vec::new();
        for i in 0..6 {
            let strokes = format!(
                r##"[["pixelate","#ff0000",4,0,61,61,366,131,[],""],["pen","#ff0000",4,0,90,90,{},275,[[150,170],[240,110]],""]]"##,
                width - 300 + i * 20
            );
            let start = Instant::now();
            stage.args(&args(strokes)).unwrap();
            stage.run(Duration::from_millis(17)).unwrap();
            times.push(start.elapsed());
        }
        times.sort();
        println!(
            "{width}x{height} decode and first frame {opened:?}, median edit frame {:?} (CPU and command recording)",
            times[times.len() / 2]
        );
    }
}
