import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const app = resolve(import.meta.dir, "..");
const check = process.argv.includes("--check");
const dir = mkdtempSync(join(tmpdir(), "koma-benchmark-"));
const file = join(dir, "benchmark.test.contract");

function journeys(width, height) {
  const display = { left: 0, top: 0, width, height };
  const image = "app:/data/modules/screen-capture/0.png";
  const snapshot = {
    ...display, pointerX: 120, pointerY: 120,
    displays: [{ ...display, image, primary: true, scale: 1 }],
  };
  return `size ${width}x${height}
answer call "captureScreens" with ${JSON.stringify(snapshot)}
answer events "hotkey" with [at 0 {"registered":true,"reason":"","presses":0}]
answer events "login" with [at 0 {"enabled":false,"status":"notRegistered","launchedAtLogin":false}]
answer call "releaseScreens" with true
answer call "discardPicture" with false
answer call "saveScreenshot" with "saved"

test "select, redact, draw and resize":
  clock +1
  clock data
  tap "stage" drag ${width - 80} ${height - 120} from 20 20 over 180
  tap "Pixelate"
  tap "stage" drag 305 70 from 61 61 over 180
  tap "stage" drag ${width - 145} ${height - 190} from 48 50 over 180
  expect state marks.0.tool == "pixelate"
  expect state marks.1.tool == "pixelate"
  tap "Pen"
  tap "stage" drag ${width - 245} 185 from 90 90 over 240
  tap "stage" drag 300 28 from 120 310 over 1
  expect state marks.length == 4
  expect state marks.2.tool == "pen"
  expect state marks.3.tool == "pen"
  expect state marks.3.x1 == 420
  expect state marks.3.path == "[420,338]"
  tap "Move"
  tap "stage" drag ${width / 3 - (width - 60)} 0 from ${width - 60} 180
  expect state w == ${width / 3 - 20}
  tap "stage" drag ${width / 6} 0 from ${width / 3} 180
  expect state w == ${width / 2 - 20}
  tap "stage" drag ${width / 2 - 60} 0 from ${width / 2} 180
  expect state w == ${width - 80}
  expect state marks.2.x1 == ${width - 155}
  expect layout "ink" width == ${width}
  expect no failures

test "save a full display":
  clock +1
  clock data
  tap "Save"
  clock settle
  expect sent saveScreenshot.0.path == "${image}"
  expect sent releaseScreens times == 1
  expect tree missing "stage"
  expect no failures
`;
}

function run() {
  const start = performance.now();
  const output = execFileSync("cargo", [
    "run", "--locked", "--quiet", "--manifest-path", "vendor/exact3/cli/Cargo.toml", "--",
    "test", file, "--target", "windows", "--json",
  ], { cwd: app, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] });
  const elapsed = performance.now() - start;
  const { tests } = JSON.parse(output).result;
  assert.equal(tests.length, 2);
  for (const test of tests) assert.deepEqual(test.failures, [], test.name);
  return elapsed;
}

try {
  for (const [width, height] of [[1920, 1080], [3840, 2160]]) {
    writeFileSync(file, journeys(width, height));
    run();
    if (check) {
      console.log(`Passed ${width}x${height} hostless editing and save journeys`);
    } else {
      const times = Array.from({ length: 5 }, run).sort((a, b) => a - b);
      console.log(JSON.stringify({ width, height, medianHostlessCommandMs: Number(times[2].toFixed(2)) }));
    }
  }
} finally {
  rmSync(dir, { recursive: true });
}
