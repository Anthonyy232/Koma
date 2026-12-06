// node readme/build.cjs <koma checkout> : the app icon, the README hero and feature panels (light/dark), the site's images and the social preview
const fs = require('fs');
const path = require('path');
const { fonts, logo, komaCheckout, launch, render } = require('../lib.cjs');

const koma = komaCheckout(process.argv[2]);
const inputs = path.join(__dirname, 'inputs');
const readme = path.join(koma, '.github/readme');
const site = path.join(koma, 'site/img');
const b64 = file => 'data:image/png;base64,' + fs.readFileSync(path.join(inputs, file)).toString('base64');
const mark = logo(koma);

// The small cut up to 32 px, where the master's gap closes; Exact scales the master for the rest.
const ICONS = { 'icon.png': [256, 'logo.svg'], 'icon-32.png': [32, 'logo-small.svg'], 'icon-24.png': [24, 'logo-small.svg'], 'icon-20.png': [20, 'logo-small.svg'], 'icon-16.png': [16, 'logo-small.svg'] };
async function icon(browser) {
  for (const [file, [size, svg]] of Object.entries(ICONS)) {
    const html = `<style>html, body { margin: 0; background: transparent; } svg { display: block; width: ${size}px; height: ${size}px; }</style>${logo(koma, svg)}`;
    await render(browser, html, path.join(koma, 'assets', file), { width: size, height: size, transparent: true });
  }
}

// The captures are 1600x1000 points at 1.25 px a point. Regions in points: [input, left, top, width, height].
const PX = 1.25;
const REGIONS = {
  hero: ['marks', 0, 0, 1600, 900],
  select: ['select', 80, 55, 520, 505],
  marks: ['marks', 590, 182, 545, 540],
  pixelate: ['marks', 135, 424, 465, 291],
  deliver: ['marks', 505, 746, 680, 144],
};
// CSS px a point: the hero at 2 image px a CSS px, the panels at the capture's own pixels.
const HERO_ZOOM = PX / 2;
const PANEL_ZOOM = PX / 1.6;

const base = dark => `<!doctype html><meta charset="utf-8">${fonts}
<style>
  :root { --bg: ${dark ? '#171614' : '#f5f3ee'}; --ink: ${dark ? '#edeae3' : '#1c1b18'}; --muted: ${dark ? '#a09b90' : '#615d55'}; --line: ${dark ? '#edeae326' : '#1c1b1822'};
    --accent: ${dark ? '#ff8566' : '#d93a24'}; --key: ${dark ? '#211f1c' : '#fffefb'};
    --wash: ${dark
      ? 'radial-gradient(60% 80% at 15% 10%, #b2381f 0%, transparent 70%), radial-gradient(55% 70% at 90% 25%, #7a2414 0%, transparent 70%), radial-gradient(70% 70% at 60% 110%, #e5573c 0%, transparent 65%), #40150c'
      : 'radial-gradient(60% 80% at 12% 8%, #ffc2b0 0%, transparent 70%), radial-gradient(55% 70% at 92% 20%, #f7856b 0%, transparent 70%), radial-gradient(70% 70% at 55% 115%, #e5432d 0%, transparent 65%), #ffd9cd'}; }
  * { box-sizing: border-box; }
  html, body { margin: 0; background: transparent; }
  body { width: 1280px; overflow: hidden; color: var(--ink); font-family: system-ui, sans-serif; }
  .card { position: relative; width: 1280px; overflow: hidden; border-radius: 28px; background: var(--bg); }
  .serif { font-family: 'Instrument Serif', Georgia, serif; font-weight: 400; letter-spacing: -0.01em; }
  .serif i { color: var(--accent); }
  .stage { display: grid; place-items: center; overflow: hidden; border-radius: 20px; background: var(--wash); }
  .shot { position: relative; overflow: hidden; border-radius: 12px; box-shadow: 0 30px 70px -20px #0009, 0 0 0 1px #0000001a; }
  .shot img { position: absolute; }
  .keys { display: flex; gap: 8px; font: 600 15px ui-monospace, 'Cascadia Code', monospace; }
  .keys span { display: grid; place-items: center; min-width: 40px; height: 40px; padding: 0 10px; border: 1px solid var(--line); border-bottom-width: 3px; border-radius: 7px; background: var(--key); }
</style>`;
// A region of a capture, whole, at z CSS px a point.
const shot = (name, scheme, z) => {
  const [input, x, y, w, h] = REGIONS[name];
  return `<div class="shot" style="width:${w * z}px;height:${h * z}px"><img src="${b64(`${input}-${scheme}.png`)}" style="left:${-x * z}px;top:${-y * z}px;width:${1600 * z}px"></div>`;
};

// The whole frozen desktop, 16:9, with the stage 28 px in from the card on three sides.
const hero = scheme => `${base(scheme === 'dark')}<style>
  .card { padding: 48px 28px 28px; text-align: center; }
  .brand { display: inline-flex; align-items: center; gap: 10px; font-size: 22px; font-weight: 700; letter-spacing: -0.02em; }
  .brand svg { width: 30px; height: 30px; }
  h1 { margin: 30px 0 0; font-size: 116px; line-height: 0.98; }
  p { margin: 22px auto 0; max-width: 560px; text-wrap: balance; font-size: 20px; line-height: 1.45; color: var(--muted); }
  .stage { margin-top: 56px; padding: 56px 0; }
</style>
<div class="card">
  <div class="brand">${mark}Koma</div>
  <h1 class="serif">your screen, <i>framed</i></h1>
  <p>A screenshot tool for Windows. Freeze the desktop, drag an area, mark it up, then copy or save it.</p>
  <div class="stage">${shot('hero', scheme, HERO_ZOOM)}</div>
</div>`;

const feature = (dark, n, title, text, extra, stage) => `${base(dark)}<style>
  .card { height: 560px; display: grid; grid-template-columns: 1fr 640px; }
  .copy { padding: 0 56px 0 72px; display: flex; flex-direction: column; justify-content: center; }
  .num { font: 500 15px ui-monospace, 'Cascadia Code', monospace; color: var(--muted); }
  h2 { margin: 14px 0 0; font-size: 64px; line-height: 1.02; }
  p { margin: 20px 0 0; font-size: 19px; line-height: 1.5; color: var(--muted); }
  .extra { margin-top: 30px; }
  .legend { margin-top: 10px; font-size: 14px; color: var(--muted); }
  .stage { margin: 28px 28px 28px 0; }
</style>
<div class="card">
  <div class="copy"><div class="num">${n}</div><h2 class="serif">${title}</h2><p>${text}</p>${extra}</div>
  <div class="stage">${stage}</div>
</div>`;

const keys = (caps, legend) => `<div class="extra"><div class="keys">${caps.map(cap => `<span>${cap}</span>`).join('')}</div><div class="legend">${legend}</div></div>`;
const features = scheme => {
  const dark = scheme === 'dark';
  return {
    'feature-select': feature(dark, '01', 'Freeze, then <i>frame</i>', 'PrtSc freezes every display as it is. Drag the area you want, then nudge its edges until the pixel count is right.',
      keys(['PrtSc'], 'starts a capture from anywhere'), shot('select', scheme, PANEL_ZOOM)),
    'feature-marks': feature(dark, '02', 'Say it <i>on</i> the picture', 'Pen, line, arrow, rectangle, ellipse and text, in six colours and three weights. Undo and redo as far as you like.',
      keys(['P', 'L', 'A', 'R', 'E', 'T'], 'pen · line · arrow · rectangle · ellipse · text'), shot('marks', scheme, PANEL_ZOOM)),
    'feature-pixelate': feature(dark, '03', 'Hidden <i>for good</i>', 'Pixelate blends each block with what is far around it and adds noise, so nobody can work back to what was there.',
      keys(['X'], 'pixelate'), shot('pixelate', scheme, PANEL_ZOOM)),
    'feature-deliver': feature(dark, '04', 'Out in <i>one</i> key', 'Enter copies the picture to the clipboard. Ctrl+S saves it to your Screenshots folder. Esc changes your mind.',
      keys(['Enter', 'Ctrl+S', 'Esc'], 'copy · save · cancel'), shot('deliver', scheme, PANEL_ZOOM)),
  };
};

// GitHub's social preview: opaque, square, the copy beside the whole desktop.
const social = `${base(false)}<style>
  .card { height: 640px; display: grid; grid-template-columns: 1fr 720px; border-radius: 0; }
  .copy { padding: 0 32px 0 64px; display: flex; flex-direction: column; justify-content: center; }
  .brand { display: flex; align-items: center; gap: 10px; font-size: 22px; font-weight: 700; letter-spacing: -0.02em; }
  .brand svg { width: 30px; height: 30px; }
  h1 { margin: 24px 0 0; font-size: 92px; line-height: 0.98; }
  p { margin: 22px 0 0; font-size: 20px; line-height: 1.45; color: var(--muted); }
  .stage { margin: 28px 28px 28px 0; }
</style>
<div class="card">
  <div class="copy"><div class="brand">${mark}Koma</div><h1 class="serif">your screen, <i>framed</i></h1><p>A screenshot tool for Windows.</p></div>
  <div class="stage">${shot('hero', 'light', 0.375)}</div>
</div>`;

// The site's pictures: the same regions at the capture's own pixels.
const crop = (file, x, y) => `<style>html, body { margin: 0; } img { position: absolute; left: ${-x}px; top: ${-y}px; width: 1600px; }</style><img src="${b64(file)}">`;

(async () => {
  const browser = await launch();
  await icon(browser);
  fs.mkdirSync(readme, { recursive: true });
  fs.mkdirSync(site, { recursive: true });
  for (const scheme of ['light', 'dark']) {
    for (const [name, [input, x, y, width, height]] of Object.entries(REGIONS)) {
      await render(browser, crop(`${input}-${scheme}.png`, x, y), `${site}/${name}-${scheme}.png`, { width, height, scale: PX });
    }
    await render(browser, hero(scheme), `${readme}/hero-${scheme}.png`, { width: 1280, scale: 1.6, transparent: true });
    for (const [name, html] of Object.entries(features(scheme))) {
      await render(browser, html, `${readme}/${name}-${scheme}.png`, { width: 1280, height: 560, scale: 1.6, transparent: true });
    }
  }
  // GitHub has no API for the social preview; it is uploaded by hand from this file.
  await render(browser, social, path.join(__dirname, '../social-preview.png'), { width: 1280, height: 640 });
  await browser.close();
})();
