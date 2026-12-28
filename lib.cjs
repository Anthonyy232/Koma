const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const sharp = require('sharp');

const figtree = fs.readFileSync(path.join(__dirname, 'fonts', 'figtree-latin.woff2')).toString('base64');
const fonts = `<style>@font-face { font-family: Figtree; font-weight: 300 900;
  src: url(data:font/woff2;base64,${figtree}) format('woff2'); }</style>`;


const logo = (koma, file = 'logo.svg') => fs.readFileSync(path.join(koma, 'assets', file), 'utf8')
  .replace(/<title>.*?<\/title>/, '').replace('width="256" height="256"', '');

function komaCheckout(arg) {
  const dir = path.resolve(arg ?? '');
  if (!arg || !fs.existsSync(path.join(dir, 'assets/logo.svg'))) throw new Error('Pass the path of a Koma checkout of main');
  return dir;
}

// A single raster thread keeps two builds identical to the pixel.
const launch = () => chromium.launch({ args: ['--num-raster-threads=1'] });

async function render(browser, html, file, { width, height, scale = 1, transparent = false }) {
  const page = await browser.newPage({ viewport: { width, height: height ?? 100 }, deviceScaleFactor: scale });
  await page.setContent(html, { waitUntil: 'load' });
  await page.evaluate(() => Promise.all([...document.fonts].map(face => face.load())));
  await page.evaluate(() => Promise.all([...document.images].map(img => img.decode())));
  if (!height) await page.setViewportSize({ width, height: await page.evaluate(() => document.body.scrollHeight) });
  const png = await page.screenshot({ omitBackground: transparent });
  await page.close();
  if (file.endsWith('.webp')) await sharp(png).webp({ lossless: true, effort: 6 }).toFile(file);
  else fs.writeFileSync(file, png);
}

module.exports = { fonts, logo, komaCheckout, launch, render };
