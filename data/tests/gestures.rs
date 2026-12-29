use exact_kernel::Kernel;
use exact_runner::{Event, PointerEvent, Runner, Value, Viewport};
use koma_data::{
    shapes::{ContractValue, Mark, Tool},
    Koma,
};
use std::path::Path;

fn stage() -> Runner<Koma> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app.contract");
    let plan = contract::compile_path(&path).unwrap();
    let mut app = Runner::boot(
        plan,
        Koma::default(),
        Kernel::with_monospace(),
        Viewport::sized(1440.0, 900.0),
        "/",
    )
    .unwrap();
    app.act("open", vec![]).unwrap();
    app
}

fn dispatch(app: &mut Runner<Koma>, target: &str, event: Event) {
    let kernel = app.kernel();
    let key = kernel.find_by_test_id(target)[0];
    let id = kernel.node_by_key(key).unwrap().id;
    app.dispatch(id, event).unwrap();
}

fn drag(app: &mut Runner<Koma>, start: [f64; 2], moved: [f64; 2], released: [f64; 2]) {
    let sample = |[x, y]: [f64; 2], button, buttons| PointerEvent {
        offset_x: x,
        offset_y: y,
        button,
        buttons,
        pressure: if buttons == 0.0 { 0.0 } else { 0.5 },
        pointer_type: "mouse".into(),
        pointer_id: 1.0,
        client_x: x,
        client_y: y,
        held: Default::default(),
        is_primary: true,
    };
    dispatch(app, "stage", Event::Pointerdown(sample(start, 0.0, 1.0)));
    dispatch(app, "stage", Event::Pointermove(sample(moved, -1.0, 1.0)));
    dispatch(app, "stage", Event::Pointerup(sample(released, 0.0, 0.0)));
}

#[test]
fn selection_and_resize_check_the_size_at_release() {
    let mut app = stage();
    drag(&mut app, [50.0, 60.0], [52.0, 62.0], [250.0, 160.0]);
    assert_eq!(app.slot("chosen"), Some(&Value::Bool(true)));
    drag(&mut app, [250.0, 160.0], [200.0, 150.0], [52.0, 62.0]);
    assert_eq!(app.slot("w"), Some(&Value::Number(200.0)));
    assert_eq!(app.slot("h"), Some(&Value::Number(100.0)));
}

#[test]
fn pixelation_reaches_the_release_point_beyond_the_last_move() {
    let mut app = stage();
    drag(&mut app, [50.0, 60.0], [250.0, 160.0], [250.0, 160.0]);
    dispatch(&mut app, "Pixelate", Event::Press);
    drag(&mut app, [100.0, 100.0], [190.0, 130.0], [200.0, 140.0]);
    let marks = Vec::<Mark>::from_value(app.slot("marks").unwrap()).unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].tool, Tool::Pixelate);
    assert_eq!((marks[0].x1, marks[0].y1), (200.0, 140.0));
}
