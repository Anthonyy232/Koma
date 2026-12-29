use std::{fs::File, io::BufWriter, path::Path, process::Child, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
        GdiFlush, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT,
        DIB_RGB_COLORS, SRCCOPY,
    },
    System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    },
    System::Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::{
        HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
            GetWindowThreadProcessId, IsWindowVisible, WindowFromPoint, SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        },
    },
};

const USAGE: &str = r"Drives Koma on the real desktop and looks at the result.

  peek run:dist-windows/Koma.exe wait:1500 drag:300,300,900,700 shot:out.png key:escape kill

  run:<exe>[,<arg>...]   launch; while Koma runs, hands over to it and ends
  wait:<ms>
  move:x,y  click:x,y  drag:x,y,x2,y2
  key:<chord>            ctrl, shift, escape, enter, tab, left, right, printscreen or one letter or digit, joined by +
  text:<text>
  global:<chord>         a key chord sent to whatever has the keyboard
  shot:<path>[@x,y,w,h]  the desktop, or a crop of it, as a PNG
  clip:<path>            the clipboard's PNG
  exit                   wait for Koma to end and print its exit code
  kill

Steps run in order. Input goes only to Koma: keys while its window has the keyboard, the
pointer only onto its window, at physical pixels from that window's top left. A `shot` crop
is in the desktop's pixels. `global` is the exception. A refused step stops Koma and exits 2.
";

fn main() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if std::env::args().len() < 2 {
        print!("{USAGE}");
        return;
    }
    let mut child: Option<Child> = None;
    for step in std::env::args().skip(1) {
        let (verb, rest) = step.split_once(':').unwrap_or((&step, ""));
        if let Err(why) = perform(verb, rest, &mut child) {
            eprintln!("peek: {verb}: {why}");
            if let Some(child) = child.as_mut() {
                stop(child);
            }
            std::process::exit(2)
        }
    }
}

fn perform(verb: &str, rest: &str, child: &mut Option<Child>) -> Result<(), String> {
    match verb {
        "run" => {
            let mut parts = rest.split(',');
            let exe = parts.next().unwrap();
            let running = match child {
                Some(koma) => koma.try_wait().map_err(|why| why.to_string())?.is_none(),
                None => false,
            };
            let mut launch = std::process::Command::new(exe)
                .args(parts)
                .spawn()
                .map_err(|why| format!("`{exe}`: {why}"))?;
            if running {
                launch.wait().map_err(|why| why.to_string())?;
            } else {
                *child = Some(launch);
            }
        }
        "wait" => {
            let ms = rest
                .parse()
                .map_err(|_| format!("`{rest}` is not a number of milliseconds"))?;
            sleep(Duration::from_millis(ms));
        }
        "shot" => {
            let (path, rect) = match rest.split_once('@') {
                Some((path, crop)) => (path, desktop().crop(numbers(crop)?)?),
                None => (rest, desktop()),
            };
            shot(path, rect)?;
        }
        "clip" => clipboard_png(rest)?,
        "exit" | "kill" => {
            let Some(mut running) = child.take() else {
                return Err("no `run` before it".into());
            };
            if verb == "kill" {
                stop(&mut running);
            } else {
                println!(
                    "exit: {:?}",
                    running.wait().map_err(|why| why.to_string())?.code()
                );
            }
        }
        "global" => press(&chord(rest)?),
        "key" | "text" => {
            let keys = if verb == "key" {
                chord(rest)?
            } else {
                Vec::new()
            };
            if !is_koma(unsafe { GetForegroundWindow() }) {
                return Err("Koma does not have the keyboard; no input sent".into());
            }
            if verb == "key" {
                press(&keys);
            } else {
                rest.encode_utf16().for_each(|unit| {
                    key(0, unit, KEYEVENTF_UNICODE);
                    key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
                });
            }
        }
        "move" | "click" | "drag" => {
            let [x, y, x2, y2] = if verb == "drag" {
                numbers(rest)?
            } else {
                let [x, y] = numbers(rest)?;
                [x, y, x, y]
            };
            pointer_step(verb, [x, y, x2, y2], screen_point, pointer)?;
        }
        _ => return Err("unknown step".into()),
    }
    Ok(())
}

fn stop(child: &mut Child) {
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &child.id().to_string()])
        .output();
    let _ = child.wait();
}

fn numbers<const N: usize>(text: &str) -> Result<[i32; N], String> {
    let n = text
        .split(',')
        .map(|n| {
            n.trim()
                .parse()
                .map_err(|_| format!("`{n}` is not a number"))
        })
        .collect::<Result<Vec<i32>, _>>()?;
    n.try_into()
        .map_err(|n: Vec<i32>| format!("{N} numbers wanted, {} given", n.len()))
}

fn is_koma_image(path: &str) -> bool {
    Path::new(path).ends_with("Koma.exe")
}

fn is_koma(window: HWND) -> bool {
    let mut owner = 0;
    let mut name = [0u16; 1024];
    let mut length = name.len() as u32;
    unsafe {
        if GetWindowThreadProcessId(window, &mut owner) == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, owner);
        if process.is_null() {
            return false;
        }
        let found = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut length);
        CloseHandle(process);
        found != 0 && is_koma_image(&String::from_utf16_lossy(&name[..length as usize]))
    }
}

fn largest_koma_window() -> HWND {
    unsafe extern "system" fn visit(window: HWND, largest: LPARAM) -> i32 {
        let (found, area) = &mut *(largest as *mut (HWND, i32));
        let mut rect = RECT::default();
        GetWindowRect(window, &mut rect);
        let size = (rect.right - rect.left) * (rect.bottom - rect.top);
        if size > *area && IsWindowVisible(window) != 0 && is_koma(window) {
            (*found, *area) = (window, size);
        }
        1
    }
    let mut largest: (HWND, i32) = (std::ptr::null_mut(), 0);
    unsafe { EnumWindows(Some(visit), &raw mut largest as LPARAM) };
    largest.0
}

// A display waking mid-drag can move the window between points.
fn screen_point(x: i32, y: i32) -> Result<POINT, String> {
    let window = largest_koma_window();
    let mut point = POINT { x, y };
    if window.is_null() || unsafe { ClientToScreen(window, &mut point) } == 0 {
        return Err("could not locate Koma's window".into());
    }
    if !is_koma(unsafe { WindowFromPoint(point) }) {
        return Err(format!("{x},{y} is not on Koma's window"));
    }
    Ok(point)
}

fn pointer_step(
    verb: &str,
    [x, y, x2, y2]: [i32; 4],
    mut locate: impl FnMut(i32, i32) -> Result<POINT, String>,
    mut emit: impl FnMut(Option<POINT>, u32),
) -> Result<(), String> {
    if verb == "drag" {
        locate(x2, y2)?;
    }
    emit(Some(locate(x, y)?), 0);
    if verb == "move" {
        return Ok(());
    }
    emit(Some(locate(x, y)?), MOUSEEVENTF_LEFTDOWN);
    let mut finish = || {
        if verb == "drag" {
            for i in 1..=12 {
                sleep(Duration::from_millis(20));
                let point = locate(x + (x2 - x) * i / 12, y + (y2 - y) * i / 12)?;
                emit(Some(point), 0);
            }
        }
        sleep(Duration::from_millis(40));
        locate(x2, y2)
    };
    let end = finish();
    emit(end.as_ref().ok().copied(), MOUSEEVENTF_LEFTUP);
    end.map(|_| ())
}

fn absolute_coordinate(position: i32, origin: i32, extent: i32) -> i32 {
    let offset = i64::from(position) - i64::from(origin);
    let extent = i64::from(extent);
    // Windows truncates absolute input to pixels. Rounding down can hit the previous pixel.
    ((offset * 65_536 + extent - 1) / extent) as i32
}

fn pointer(point: Option<POINT>, flags: u32) {
    let mut mouse = MOUSEINPUT {
        dwFlags: flags,
        ..Default::default()
    };
    if let Some(point) = point {
        let PixelRect {
            x: left,
            y: top,
            width,
            height,
        } = desktop();
        mouse.dx = absolute_coordinate(point.x, left, width);
        mouse.dy = absolute_coordinate(point.y, top, height);
        mouse.dwFlags |= MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    }
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: mouse },
    });
}

fn key(vk: u16, scan: u16, flags: u32) {
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    });
}

fn send(input: INPUT) {
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
    sleep(Duration::from_millis(5));
}

fn chord(text: &str) -> Result<Vec<u16>, String> {
    text.split('+')
        .map(|name| match name {
            "ctrl" => Ok(VK_CONTROL),
            "shift" => Ok(VK_SHIFT),
            "escape" => Ok(VK_ESCAPE),
            "enter" => Ok(VK_RETURN),
            "tab" => Ok(VK_TAB),
            "left" => Ok(VK_LEFT),
            "right" => Ok(VK_RIGHT),
            "printscreen" => Ok(VK_SNAPSHOT),
            one if one.len() == 1 && one.as_bytes()[0].is_ascii_alphanumeric() => {
                Ok(one.as_bytes()[0].to_ascii_uppercase() as u16)
            }
            other => Err(format!("unknown key `{other}`; no input sent")),
        })
        .collect()
}

fn press(keys: &[u16]) {
    keys.iter().for_each(|&vk| key(vk, 0, 0));
    keys.iter()
        .rev()
        .for_each(|&vk| key(vk, 0, KEYEVENTF_KEYUP));
}

fn pack_rgb(bgra: &mut [u8]) -> &[u8] {
    let count = bgra.len() / 4;
    for i in 0..count {
        let p = i * 4;
        let rgb = [bgra[p + 2], bgra[p + 1], bgra[p]];
        bgra[3 * i..3 * i + 3].copy_from_slice(&rgb);
    }
    &bgra[..count * 3]
}

fn save(path: &str, rect: PixelRect, rgb: &[u8]) -> Result<(), String> {
    let PixelRect { width, height, .. } = rect;
    let file = File::create(path).map_err(|why| format!("`{path}`: {why}"))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(rgb)?;
            writer.finish()
        })
        .map_err(|why| format!("`{path}`: {why}"))?;
    println!("shot: {path} {width}x{height}");
    Ok(())
}

fn clipboard_png(path: &str) -> Result<(), String> {
    let png = unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("the clipboard is busy".into());
        }
        let handle = GetClipboardData(RegisterClipboardFormatW(windows_sys::w!("PNG")));
        let data = GlobalLock(handle).cast::<u8>();
        let png = (!data.is_null()).then(|| {
            let bytes = std::slice::from_raw_parts(data, GlobalSize(handle)).to_vec();
            GlobalUnlock(handle);
            bytes
        });
        CloseClipboard();
        png.ok_or("no PNG on the clipboard")?
    };
    std::fs::write(path, &png).map_err(|why| format!("`{path}`: {why}"))?;
    println!("clip: {path} {} bytes", png.len());
    Ok(())
}

#[derive(Clone, Copy)]
struct PixelRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl PixelRect {
    fn crop(self, [x, y, width, height]: [i32; 4]) -> Result<Self, String> {
        let fits = |start: i32, size: i32, origin: i32, extent: i32| {
            start >= origin
                && size > 0
                && i64::from(start) + i64::from(size) <= i64::from(origin) + i64::from(extent)
        };
        if !fits(x, width, self.x, self.width) || !fits(y, height, self.y, self.height) {
            return Err("the crop is not on the desktop".into());
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }
}

fn desktop() -> PixelRect {
    unsafe {
        PixelRect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

fn shot(path: &str, rect: PixelRect) -> Result<(), String> {
    let bytes = (rect.width as usize)
        .checked_mul(rect.height as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n > 0 && n <= isize::MAX as usize)
        .ok_or("invalid capture size")?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: rect.width,
            // Negative: rows top first.
            biHeight: -rect.height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            memory,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        let previous = SelectObject(memory, bitmap);
        let selected = !previous.is_null() && previous as isize != -1;
        let copied = selected
            && !bits.is_null()
            && BitBlt(
                memory,
                0,
                0,
                rect.width,
                rect.height,
                screen,
                rect.x,
                rect.y,
                SRCCOPY | CAPTUREBLT,
            ) != 0
            && GdiFlush() != 0;
        if selected {
            SelectObject(memory, previous);
        }
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        let result = if copied {
            let bgra = std::slice::from_raw_parts_mut(bits.cast::<u8>(), bytes);
            save(path, rect, pack_rgb(bgra))
        } else {
            Err("could not capture the desktop".into())
        };
        DeleteObject(bitmap);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_executable_name_must_match() {
        assert!(is_koma_image(r"C:\Apps\Koma.exe"));
        assert!(!is_koma_image(r"C:\Apps\OtherKoma.exe"));
        assert!(!is_koma_image(r"C:\Koma.exe\helper.exe"));
    }

    #[test]
    fn absolute_coordinates_land_on_the_checked_pixel() {
        for (origin, extent) in [(0, 1920), (-19_200, 38_400)] {
            for position in origin..origin + extent {
                let code = absolute_coordinate(position, origin, extent);
                assert!((0..=65_535).contains(&code));
                let pixel = i64::from(code) * i64::from(extent) / 65_536;
                assert_eq!(i64::from(origin) + pixel, i64::from(position));
            }
        }
    }

    #[test]
    fn a_blocked_drag_releases_without_moving_onto_the_obstruction() {
        let mut events = Vec::new();
        let result = pointer_step(
            "drag",
            [100, 100, 340, 100],
            |x, y| match x {
                210..=230 => Err("obstruction".into()),
                _ => Ok(POINT { x, y }),
            },
            |point, flags| events.push((point.map(|p| p.x), flags)),
        );
        assert_eq!(result, Err("obstruction".into()));
        assert_eq!(events.pop(), Some((None, MOUSEEVENTF_LEFTUP)));
        assert!(events.contains(&(Some(100), MOUSEEVENTF_LEFTDOWN)));
        for (x, flags) in events {
            assert!(x.unwrap() < 210);
            assert_ne!(flags, MOUSEEVENTF_LEFTUP);
        }
    }

    #[test]
    fn rgb_reuses_the_bitmap_and_ignores_the_unused_fourth_byte() {
        let mut bgra = [
            1, 2, 3, 0, 4, 5, 6, 255, 7, 8, 9, 40, 10, 11, 12, 13, 14, 15, 16, 17,
        ];
        let original = bgra.as_ptr();
        let rgb = pack_rgb(&mut bgra);
        assert_eq!(rgb.as_ptr(), original);
        assert_eq!(rgb, [3, 2, 1, 6, 5, 4, 9, 8, 7, 12, 11, 10, 16, 15, 14]);
    }

    #[test]
    fn crops_can_cross_the_origin_but_must_fit_the_virtual_desktop() {
        let desktop = PixelRect {
            x: -800,
            y: -100,
            width: 1800,
            height: 900,
        };
        assert!(desktop.crop([-800, -100, 1800, 900]).is_ok());
        assert!(desktop.crop([999, 799, 1, 1]).is_ok());
        for crop in [
            [-801, 0, 1, 1],
            [0, -101, 1, 1],
            [0, 0, 0, 1],
            [999, 799, 2, 1],
            [999, 799, 1, 2],
            [i32::MAX, 0, 1, 1],
        ] {
            assert!(desktop.crop(crop).is_err(), "{crop:?}");
        }
    }
}
