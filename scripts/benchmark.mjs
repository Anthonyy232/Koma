import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";

const app = resolve(import.meta.dir, "..");
const check = process.argv.includes("--check");
process.env.EXACT_FEEDBACK = "0";
delete process.env.EXACT_WINDOWS_BIN;
const out = resolve(app, process.env.CARGO_TARGET_DIR ?? "target", "koma-benchmark");
process.env.EXACT_WINDOWS_OUTPUT = out;
execFileSync(process.execPath, ["exact.mjs", "windows", "--out", out], { cwd: app, stdio: "inherit" });
process.env.EXACT_PAINTER ??= "ink";
const { open } = await import("../.exact/checkout/scripts/agent-session.mjs");

function usage(pid) {
  const command = `Get-Process -Id ${pid} | Select-Object CPU,PeakWorkingSet64 | ConvertTo-Json -Compress`;
  return JSON.parse(execFileSync("powershell.exe", ["-NoProfile", "-Command", command], { windowsHide: true }));
}

async function run(width, height, verifyResize = false) {
  const display = {
    left: 0, top: 0, width, height, availLeft: 0, availTop: 0, availWidth: width, availHeight: height,
    devicePixelRatio: 1, isPrimary: true, isInternal: true, label: "Benchmark",
  };
  const screen = { ...display, clientRect: { x: 0, y: 0, width, height } };
  let pid;
  const s = await open({
    app, host: "windows", size: [width, height], storage: check ? "koma-check" : "koma-benchmark",
    env: { EXACT_AGENT_STORAGE_FRESH: "1", EXACT_SCALE: "1" },
    substitutes: {
      "screen-capture.screens": [screen],
      "window-management.getScreenDetails": { screens: [display], currentScreen: display },
      "window-management.getPointerPosition": { clientX: 120, clientY: 120, screenX: 120, screenY: 120, screen },
    },
    onProcess(child) { pid = child.pid; },
  });
  try {
    const drag = async (from, dx, dy, over = 180) => {
      await s.tap("stage", { drag: { from, dx, dy, over } });
      await s.clock("data");
    };
    const before = check ? null : usage(pid);
    const start = performance.now();
    await s.clock("+1");
    await s.clock("data");
    await s.clock("settle");
    const frozen = performance.now();
    await drag([20, 20], width - 80, height - 120);
    const selected = performance.now();
    await s.tap("Pixelate");
    await drag([61, 61], 305, 70);
    await drag([48, 50], width - 145, height - 190);
    const marked = performance.now();
    const redacted = await s.op({ op: "state" });
    assert.deepEqual(redacted.slots.marks.map(m => m.tool), ["pixelate", "pixelate"]);
    const masked = redacted.canvas.find(c => c.surface === "ink");
    assert.ok(masked && !masked.error && !masked.refused && !masked.brokenImages.length);
    const drawing = performance.now();
    await s.tap("Pen");
    await drag([90, 90], width - 245, 185, 240);
    await drag([120, 310], 300, 28, 145);
    const drawn = performance.now();
    const state = await s.op({ op: "state" });
    assert.equal(state.slots.marks.length, 4);
    const ink = state.canvas.find(c => c.surface === "ink");
    assert.ok(ink && !ink.error && !ink.refused && !ink.brokenImages.length);
    assert.equal(ink.draws - masked.draws, 2, "Expected one ink update per stroke");
    const pen = state.slots.marks.at(-1);
    assert.equal(pen.tool, "pen");
    assert.ok(pen.path.length > 0);
    assert.ok(ink.ops <= pen.path.length + 16, "Second stroke replayed previous marks");
    if (verifyResize) {
      await s.tap("stage", { down: true, at: [width - 60, 180] });
      for (const x of [width / 3, width / 2, width - 60]) {
        await s.pointer("move", { x, y: 180 });
        const moving = await s.op({ op: "state" });
        assert.equal(moving.slots.w, x - 20);
        const preview = moving.canvas.find(c => c.surface === "crop");
        assert.equal(preview?.draws, 1, "Expected a single drawing of the resize preview");
      }
      await s.pointer("up");
      await s.clock("data");
    }
    if (check) {
      const copy = await s.tap("Copy");
      const save = await s.tap("Save");
      assert.equal(save.clock, copy.clock);
      await s.clock("data");
      await s.clock("settle");
      const { slots, sent } = await s.op({ op: "state" });
      assert.equal(sent.picture.times, 1);
      assert.equal(slots.copied, true);
      assert.equal(sent.save, undefined, "Save redirected an outstanding copy");
      return;
    }
    const saving = performance.now();
    await s.tap("Save");
    await s.clock("data");
    await s.clock("settle");
    const saved = performance.now();
    const after = usage(pid);
    assert.ok((await s.op({ op: "state" })).slots.saved);
    return {
      painter: state.painter.installed,
      totalMs: marked - start + drawn - drawing + saved - saving, cpuMs: (after.CPU - before.CPU) * 1000,
      peakMiB: after.PeakWorkingSet64 / 1048576, freezeMs: frozen - start, selectMs: selected - frozen,
      pixelateMs: marked - selected, penMs: drawn - drawing, saveMs: saved - saving,
      penCommands: ink.ops, penBytes: ink.bytes, inkDraws: ink.draws,
    };
  } finally {
    await s.close();
  }
}

for (const [width, height] of [[1920, 1080], [3840, 2160]]) {
  const warmup = await run(width, height, true);
  if (check) continue;
  const runs = [];
  for (let i = 0; i < 5; ++i) {
    const { painter, ...sample } = await run(width, height);
    assert.equal(painter, warmup.painter);
    runs.push(sample);
  }
  const median = {};
  for (const key of Object.keys(runs[0])) {
    median[key] = Number(runs.map(r => r[key]).sort((a, b) => a - b)[2].toFixed(2));
  }
  console.log(JSON.stringify({ width, height, painter: warmup.painter, median }));
}
